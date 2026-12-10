//! モデルのファイルを、ネイティブ（llama.cpp・whisper.cpp・onnxruntime）に渡す前に確かめる。
//!
//! ネイティブは壊れたファイルで abort・C++ の例外の突き抜け・巨大な確保（PC 全体の OOM）を起こしうる
//! （docs/decisions.md 2026-12-01「壊れたモデル・辞書」）。ここでは形（頭・数・長さ・寸法）がファイルに収まり
//! 矛盾しないかだけを、ファイルの頭と欄の長さを読んで速く確かめる（重みの数値は見ない）。
//! 中身の矛盾で落ちるものは、この後の子プロセスでの試し読み（kanade-server の `probe`）が拾う。

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub type Result<T> = std::result::Result<T, String>;

enum Input<'a> {
    File(BufReader<File>),
    Mem(std::io::Cursor<&'a [u8]>),
}

/// ファイル（かメモリ上のバイト列）を頭から順に読む（読んだ位置と全体の長さを持ち、長さを超えて読まない）
struct Src<'a> {
    r: Input<'a>,
    pos: u64,
    len: u64,
}

impl<'a> Src<'a> {
    fn open(path: &Path) -> Result<Src<'a>> {
        let f = File::open(path).map_err(|e| format!("{} を開けない: {e}", path.display()))?;
        let len = f.metadata().map_err(|e| e.to_string())?.len();
        Ok(Src { r: Input::File(BufReader::with_capacity(1 << 16, f)), pos: 0, len })
    }

    fn bytes_of(b: &'a [u8]) -> Src<'a> {
        Src { r: Input::Mem(std::io::Cursor::new(b)), pos: 0, len: b.len() as u64 }
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        match &mut self.r {
            Input::File(r) => r.read_exact(buf),
            Input::Mem(r) => r.read_exact(buf),
        }
        .map_err(|e| e.to_string())
    }

    fn seek_to(&mut self, to: SeekFrom) -> Result<()> {
        match &mut self.r {
            // 近くへ飛ぶときに読んだ分を捨てない
            Input::File(r) => match to {
                SeekFrom::Current(n) => r.seek_relative(n),
                _ => r.seek(to).map(|_| ()),
            },
            Input::Mem(r) => r.seek(to).map(|_| ()),
        }
        .map_err(|e| e.to_string())
    }

    fn left(&self) -> u64 {
        self.len - self.pos
    }

    fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        if self.left() < N as u64 {
            return Err(format!("途中で切れている（{} バイト目）", self.pos));
        }
        let mut b = [0u8; N];
        self.read_exact(&mut b)?;
        self.pos += N as u64;
        Ok(b)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes::<1>()?[0])
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.bytes()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }

    fn vec(&mut self, n: u64) -> Result<Vec<u8>> {
        if n > self.left() {
            return Err(format!("長さ {n} が残り {} を超える（{} バイト目）", self.left(), self.pos));
        }
        let mut v = vec![0u8; n as usize];
        self.read_exact(&mut v)?;
        self.pos += n;
        Ok(v)
    }

    fn skip(&mut self, n: u64) -> Result<()> {
        if n > self.left() {
            return Err(format!("長さ {n} が残り {} を超える（{} バイト目）", self.left(), self.pos));
        }
        self.seek_to(SeekFrom::Current(n as i64))?;
        self.pos += n;
        Ok(())
    }

    fn seek(&mut self, to: u64) -> Result<()> {
        if to > self.len {
            return Err(format!("位置 {to} がファイルの外"));
        }
        self.seek_to(SeekFrom::Start(to))?;
        self.pos = to;
        Ok(())
    }
}

/// ggml の型の (1 ブロックの要素数, 1 ブロックのバイト数)。llama.cpp の `type_traits`（ggml-common.h の構造体の大きさ）と同じ。
/// 知らない型・取り除かれた型は `None`
pub fn ggml_type(t: u32) -> Option<(u64, u64)> {
    Some(match t {
        0 => (1, 4),    // F32
        1 => (1, 2),    // F16
        2 => (32, 18),  // Q4_0
        3 => (32, 20),  // Q4_1
        6 => (32, 22),  // Q5_0
        7 => (32, 24),  // Q5_1
        8 => (32, 34),  // Q8_0
        9 => (32, 36),  // Q8_1
        10 => (256, 84), // Q2_K
        11 => (256, 110),
        12 => (256, 144),
        13 => (256, 176),
        14 => (256, 210),
        15 => (256, 292),
        16 => (256, 66), // IQ2_XXS
        17 => (256, 74),
        18 => (256, 98),
        19 => (256, 50),
        20 => (32, 18),
        21 => (256, 110),
        22 => (256, 82),
        23 => (256, 136),
        24 => (1, 1), // I8
        25 => (1, 2),
        26 => (1, 4),
        27 => (1, 8),
        28 => (1, 8), // F64
        29 => (256, 56),
        30 => (1, 2), // BF16
        34 => (256, 54),
        35 => (256, 66),
        39 => (32, 17),
        40 => (64, 36),
        41 => (128, 18),
        _ => return None,
    })
}

/// テンソルのバイト数（寸法の積が型のブロックで割り切れ、あふれないこと）
fn tensor_bytes(ty: u32, dims: &[u64]) -> Result<u64> {
    let (blk, size) = ggml_type(ty).ok_or_else(|| format!("知らない型 {ty}"))?;
    let first = *dims.first().unwrap_or(&1);
    if !first.is_multiple_of(blk) {
        return Err(format!("寸法 {first} が型 {ty} のブロック {blk} で割り切れない"));
    }
    let mut n = (first / blk) as u128 * size as u128;
    for &d in dims.iter().skip(1) {
        n = n.checked_mul(d as u128).ok_or("寸法が大きすぎる")?;
    }
    u64::try_from(n).map_err(|_| "寸法が大きすぎる".into())
}

// ---------------------------------------------------------------- GGUF

const GGUF_MAX_DIMS: u32 = 4;

/// GGUF（zenz.gguf）: 頭（"GGUF"・版 2/3）・鍵と値・テンソルの表を全部読み、各テンソルが（型の大きさから）ファイルに収まるか、
/// 位置が揃えの倍数か、語彙（`tokenizer.ggml.tokens`）に同じ語が 2 つ無いか（llama.cpp はこれで abort する）を確かめる
pub fn check_gguf(path: &Path) -> Result<()> {
    gguf(&mut Src::open(path)?)
}

/// [`check_gguf`] のメモリ上のバイト列版
pub fn check_gguf_bytes(b: &[u8]) -> Result<()> {
    gguf(&mut Src::bytes_of(b))
}

fn gguf(s: &mut Src) -> Result<()> {
    if &s.bytes::<4>()? != b"GGUF" {
        return Err("GGUF ではない".into());
    }
    let version = s.u32()?;
    if !(2..=3).contains(&version) {
        return Err(format!("GGUF の版 {version} は読まない"));
    }
    let n_tensors = s.u64()?;
    let n_kv = s.u64()?;
    // 1 つの鍵と値・テンソルの欄は少なくとも 8 バイトある
    if n_tensors > s.left() / 8 || n_kv > s.left() / 8 {
        return Err(format!("数が大きすぎる（テンソル {n_tensors}・鍵 {n_kv}）"));
    }
    let mut alignment = 32u64;
    for _ in 0..n_kv {
        let key = gguf_string(s)?;
        let ty = s.u32()?;
        if key == b"general.alignment" {
            if ty != 4 {
                return Err("general.alignment が u32 でない".into());
            }
            alignment = s.u32()? as u64;
            if alignment == 0 || !alignment.is_power_of_two() {
                return Err(format!("揃え {alignment} が 2 の冪でない"));
            }
        } else if key == b"tokenizer.ggml.tokens" {
            if ty != 9 || s.u32()? != 8 {
                return Err("tokenizer.ggml.tokens が文字列の並びでない".into());
            }
            let n = s.u64()?;
            if n > s.left() / 8 {
                return Err(format!("語彙の数 {n} が大きすぎる"));
            }
            let mut seen = HashSet::with_capacity((n as usize).min(4096));
            for i in 0..n {
                if !seen.insert(gguf_string(s)?) {
                    return Err(format!("語彙の {i} 番が前の語と同じ"));
                }
            }
        } else {
            gguf_value(s, ty, 0)?;
        }
    }
    let mut infos = Vec::with_capacity((n_tensors as usize).min(4096));
    let mut names = HashSet::new();
    for _ in 0..n_tensors {
        let name = gguf_string(s)?;
        let n_dims = s.u32()?;
        if n_dims > GGUF_MAX_DIMS {
            return Err(format!("テンソルの次元 {n_dims} が多すぎる"));
        }
        let mut dims = Vec::with_capacity(n_dims as usize);
        for _ in 0..n_dims {
            let d = s.u64()?;
            if d == 0 || d > i64::MAX as u64 {
                return Err(format!("テンソルの寸法 {d} がおかしい"));
            }
            dims.push(d);
        }
        let ty = s.u32()?;
        let offset = s.u64()?;
        let bytes = tensor_bytes(ty, &dims).map_err(|e| format!("テンソル {}: {e}", String::from_utf8_lossy(&name)))?;
        if !names.insert(name.clone()) {
            return Err(format!("テンソル {} が 2 つある", String::from_utf8_lossy(&name)));
        }
        infos.push((name, offset, bytes));
    }
    let data = s.pos.div_ceil(alignment) * alignment;
    if data > s.len {
        return Err("テンソルのデータが無い".into());
    }
    let room = s.len - data;
    for (name, offset, bytes) in infos {
        if offset % alignment != 0 || offset.checked_add(bytes).is_none_or(|end| end > room) {
            return Err(format!("テンソル {} がファイルに収まらない（途中で切れている）", String::from_utf8_lossy(&name)));
        }
    }
    Ok(())
}

fn gguf_string(s: &mut Src<'_>) -> Result<Vec<u8>> {
    let n = s.u64()?;
    s.vec(n)
}

/// 値を読み飛ばす（型 9 の並びは入れ子を 2 段まで）
fn gguf_value(s: &mut Src<'_>, ty: u32, depth: u32) -> Result<()> {
    let fixed = match ty {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4..=6 => 4,
        10..=12 => 8,
        8 => {
            let n = s.u64()?;
            return s.skip(n);
        }
        9 => {
            if depth >= 2 {
                return Err("並びの入れ子が深すぎる".into());
            }
            let inner = s.u32()?;
            let n = s.u64()?;
            if n > s.left() {
                return Err(format!("並びの数 {n} が大きすぎる"));
            }
            return match inner {
                8 | 9 => (0..n).try_for_each(|_| gguf_value(s, inner, depth + 1)),
                _ => {
                    let one = match inner {
                        0 | 1 | 7 => 1,
                        2 | 3 => 2,
                        4..=6 => 4,
                        10..=12 => 8,
                        _ => return Err(format!("知らない値の型 {inner}")),
                    };
                    s.skip(n.checked_mul(one).ok_or("並びが大きすぎる")?)
                }
            };
        }
        _ => return Err(format!("知らない値の型 {ty}")),
    };
    s.skip(fixed)
}

// ---------------------------------------------------------------- whisper の ggml

/// whisper.cpp の ggml（.bin）: 頭の寸法・mel の表・語彙・テンソルを最後まで歩き、テンソルの終わりがファイルの終わりと一致するか、
/// 頭の寸法（whisper.cpp はこれで先に確保する）が実際のテンソルの形と合うか（層の数・幅・語彙・文脈の長さ）を確かめる
pub fn check_whisper(path: &Path) -> Result<()> {
    whisper(&mut Src::open(path)?)
}

/// [`check_whisper`] のメモリ上のバイト列版
pub fn check_whisper_bytes(b: &[u8]) -> Result<()> {
    whisper(&mut Src::bytes_of(b))
}

fn whisper(s: &mut Src) -> Result<()> {
    if s.u32()? != 0x6767_6d6c {
        return Err("whisper の ggml ではない".into());
    }
    let mut h = [0i64; 11];
    for v in &mut h {
        *v = s.i32()? as i64;
    }
    let [n_vocab, n_audio_ctx, n_audio_state, n_audio_head, n_audio_layer, n_text_ctx, n_text_state, n_text_head, n_text_layer, n_mels, _ftype] = h;
    let within = |v: i64, hi: i64| (1..=hi).contains(&v);
    if !(within(n_vocab, 1 << 20)
        && within(n_audio_ctx, 1 << 16)
        && within(n_text_ctx, 1 << 16)
        && within(n_audio_state, 1 << 14)
        && within(n_text_state, 1 << 14)
        && within(n_audio_head, n_audio_state)
        && within(n_text_head, n_text_state)
        && n_audio_state % n_audio_head == 0
        && n_text_state % n_text_head == 0
        && within(n_audio_layer, 256)
        && within(n_text_layer, 256)
        && within(n_mels, 1024))
    {
        return Err(format!("頭の寸法がおかしい: {h:?}"));
    }
    // mel の表
    let mel = s.i32()? as i64;
    let fft = s.i32()? as i64;
    if !within(mel, 1024) || !within(fft, 1 << 16) {
        return Err(format!("mel の表の大きさがおかしい: {mel}×{fft}"));
    }
    s.skip((mel * fft * 4) as u64)?;
    // 語彙
    let words = s.i32()?;
    if !(0..=1 << 20).contains(&words) {
        return Err(format!("語彙の数 {words} がおかしい"));
    }
    for _ in 0..words {
        let n = s.u32()? as u64;
        s.skip(n)?;
    }
    // テンソル（ファイルの終わりまで）
    let mut shapes: HashMap<String, Vec<u64>> = HashMap::new();
    while s.left() > 0 {
        let n_dims = s.i32()?;
        let name_len = s.i32()?;
        let ty = s.i32()?;
        if !(0..=4).contains(&n_dims) || !(1..=256).contains(&name_len) || ty < 0 {
            return Err(format!("テンソルの頭がおかしい（{} バイト目）", s.pos));
        }
        let mut dims = Vec::with_capacity(n_dims as usize);
        for _ in 0..n_dims {
            let d = s.i32()?;
            if d < 1 {
                return Err(format!("テンソルの寸法 {d} がおかしい"));
            }
            dims.push(d as u64);
        }
        let name = String::from_utf8_lossy(&s.vec(name_len as u64)?).into_owned();
        let bytes = tensor_bytes(ty as u32, &dims).map_err(|e| format!("テンソル {name}: {e}"))?;
        s.skip(bytes).map_err(|e| format!("テンソル {name} が途中で切れている: {e}"))?;
        if shapes.insert(name.clone(), dims).is_some() {
            return Err(format!("テンソル {name} が 2 つある"));
        }
    }
    let (na, nt, nv, nac, ntc, nm) = (n_audio_state as u64, n_text_state as u64, n_vocab as u64, n_audio_ctx as u64, n_text_ctx as u64, n_mels as u64);
    for (name, want) in [
        ("encoder.positional_embedding", vec![na, nac]),
        ("decoder.positional_embedding", vec![nt, ntc]),
        ("decoder.token_embedding.weight", vec![nt, nv]),
        ("encoder.conv1.weight", vec![3, nm, na]),
    ] {
        match shapes.get(name) {
            Some(got) if *got == want => {}
            Some(got) => return Err(format!("{name} の形 {got:?} が頭の寸法 {want:?} と合わない")),
            None => return Err(format!("{name} が無い")),
        }
    }
    for (prefix, want) in [("encoder.blocks.", n_audio_layer), ("decoder.blocks.", n_text_layer)] {
        let layers: HashSet<&str> = shapes.keys().filter_map(|k| k.strip_prefix(prefix)?.split('.').next()).collect();
        if layers.len() as i64 != want {
            return Err(format!("{prefix} の層の数 {} が頭の {want} と合わない", layers.len()));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- ONNX

/// ONNX（protobuf の ModelProto）: 最上位と graph（欄 7）の中の欄を歩き、各欄の長さがファイルに収まりちょうど終わるか、
/// graph と opset_import があるかを確かめる（途中で切れたもの・頭の壊れたものを見つける。重みの中身は見ない。
/// 最後の欄の境目でちょうど切れたもの（opset_import より後の metadata_props など）は見つけられない）
pub fn check_onnx(path: &Path) -> Result<()> {
    onnx(&mut Src::open(path)?)
}

/// [`check_onnx`] のメモリ上のバイト列版
pub fn check_onnx_bytes(b: &[u8]) -> Result<()> {
    onnx(&mut Src::bytes_of(b))
}

fn onnx(s: &mut Src) -> Result<()> {
    let end = s.len;
    let (mut graph, mut opset) = (None, false);
    proto_fields(s, end, |s, field, wire, len| {
        match (field, wire) {
            (7, 2) => graph = Some((s.pos, len)),
            (8, 2) => opset = true,
            _ => {}
        }
        Ok(())
    })?;
    let (at, len) = graph.ok_or("ONNX の graph が無い")?;
    // opset_import は必ずあり、たいてい graph の後に書かれる（欄の境目で切れたものを見つける）
    if !opset {
        return Err("ONNX の opset_import が無い（途中で切れている）".into());
    }
    s.seek(at)?;
    let mut nodes = 0u64;
    proto_fields(s, at.checked_add(len).ok_or("ONNX の graph の長さがおかしい")?, |_, field, wire, _| {
        if field == 1 && wire == 2 {
            nodes += 1;
        }
        Ok(())
    })?;
    if nodes == 0 {
        return Err("ONNX の graph に node が無い".into());
    }
    Ok(())
}

fn varint(s: &mut Src<'_>) -> Result<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let b = s.u8()?;
        v |= ((b & 0x7f) as u64) << (7 * i);
        if b & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err("protobuf の数が長すぎる".into())
}

/// `end` まで欄を歩く（各欄で `f(src, 欄の番号, 型, 長さ)` を呼んだ後、中身を読み飛ばす）
fn proto_fields(s: &mut Src<'_>, end: u64, mut f: impl FnMut(&mut Src<'_>, u64, u64, u64) -> Result<()>) -> Result<()> {
    if end > s.len {
        return Err("欄がファイルの外まで続く".into());
    }
    while s.pos < end {
        let key = varint(s)?;
        let (field, wire) = (key >> 3, key & 7);
        if field == 0 {
            return Err(format!("protobuf の欄の番号が 0（{} バイト目）", s.pos));
        }
        let len = match wire {
            0 => {
                varint(s)?;
                0
            }
            1 => 8,
            2 => varint(s)?,
            5 => 4,
            _ => return Err(format!("protobuf の型 {wire} を読まない（{} バイト目）", s.pos)),
        };
        let next = s.pos.checked_add(len).filter(|&e| e <= end);
        let Some(next) = next else {
            return Err(format!("欄 {field} の長さ {len} が残りを超える（途中で切れている）"));
        };
        f(s, field, wire, len)?;
        s.seek(next)?;
    }
    if s.pos != end {
        return Err("欄の終わりがずれている".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- tokens.txt

/// sherpa-onnx の tokens.txt: UTF-8 で、各行の最後の欄が番号（記号が空白のときは番号だけの行）。番号は 0 から行の数未満で重ならない
pub fn check_tokens(path: &Path) -> Result<()> {
    let f = File::open(path).map_err(|e| format!("{} を開けない: {e}", path.display()))?;
    let mut ids = Vec::new();
    for (i, line) in BufReader::new(f).lines().enumerate() {
        let line = line.map_err(|e| format!("tokens.txt の {} 行目: {e}", i + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        let id = line
            .split_whitespace()
            .last()
            .and_then(|t| t.parse::<u64>().ok())
            .ok_or_else(|| format!("tokens.txt の {} 行目に番号が無い", i + 1))?;
        ids.push(id);
    }
    if ids.is_empty() {
        return Err("tokens.txt が空".into());
    }
    let n = ids.len() as u64;
    let mut seen = vec![false; ids.len()];
    for id in ids {
        if id >= n || std::mem::replace(&mut seen[id as usize], true) {
            return Err(format!("tokens.txt の番号 {id} が重なるか、行の数 {n} の外"));
        }
    }
    Ok(())
}
