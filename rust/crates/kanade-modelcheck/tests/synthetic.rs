//! 小さな作り物の GGUF・whisper の ggml・ONNX・tokens.txt で: 正しいものは通る、どこで切っても誤り、
//! どのバイトを書き換えても panic しない（誤りか通るか）、主な壊し方は誤りになる
use kanade_modelcheck::*;
use std::path::{Path, PathBuf};

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn tmp(tag: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("kanade-modelcheck-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Tmp(d)
}

fn put_str(d: &mut Vec<u8>, s: &[u8]) {
    d.extend_from_slice(&(s.len() as u64).to_le_bytes());
    d.extend_from_slice(s);
}

/// 語彙 3 つ・F32 のテンソル 2 つ（4 と 8×2）の GGUF
fn gguf(tokens: &[&[u8]]) -> Vec<u8> {
    let mut d = b"GGUF".to_vec();
    d.extend_from_slice(&3u32.to_le_bytes());
    d.extend_from_slice(&2u64.to_le_bytes()); // テンソル
    d.extend_from_slice(&2u64.to_le_bytes()); // 鍵
    put_str(&mut d, b"general.name");
    d.extend_from_slice(&8u32.to_le_bytes());
    put_str(&mut d, b"test");
    put_str(&mut d, b"tokenizer.ggml.tokens");
    d.extend_from_slice(&9u32.to_le_bytes());
    d.extend_from_slice(&8u32.to_le_bytes());
    d.extend_from_slice(&(tokens.len() as u64).to_le_bytes());
    for t in tokens {
        put_str(&mut d, t);
    }
    for (name, dims, off) in [(&b"a"[..], &[4u64][..], 0u64), (b"b", &[8, 2], 32)] {
        put_str(&mut d, name);
        d.extend_from_slice(&(dims.len() as u32).to_le_bytes());
        for x in dims {
            d.extend_from_slice(&x.to_le_bytes());
        }
        d.extend_from_slice(&0u32.to_le_bytes());
        d.extend_from_slice(&off.to_le_bytes());
    }
    while !d.len().is_multiple_of(32) {
        d.push(0);
    }
    d.extend(vec![0u8; 32 + 64]);
    d
}

/// 寸法の小さな whisper の ggml（層 1 つずつ）
fn whisper(n_audio_state: i32) -> Vec<u8> {
    let mut d = 0x6767_6d6cu32.to_le_bytes().to_vec();
    // n_vocab n_audio_ctx n_audio_state n_audio_head n_audio_layer n_text_ctx n_text_state n_text_head n_text_layer n_mels ftype
    for v in [3, 2, n_audio_state, 1, 1, 2, 4, 1, 1, 2, 0] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    d.extend_from_slice(&2i32.to_le_bytes());
    d.extend_from_slice(&3i32.to_le_bytes());
    d.extend(vec![0u8; 2 * 3 * 4]);
    d.extend_from_slice(&3i32.to_le_bytes());
    for t in [&b"a"[..], b"bc", b"d"] {
        d.extend_from_slice(&(t.len() as u32).to_le_bytes());
        d.extend_from_slice(t);
    }
    for (name, dims) in [
        ("encoder.positional_embedding", vec![4, 2]),
        ("decoder.positional_embedding", vec![4, 2]),
        ("decoder.token_embedding.weight", vec![4, 3]),
        ("encoder.conv1.weight", vec![3, 2, 4]),
        ("encoder.blocks.0.mlp.weight", vec![4]),
        ("decoder.blocks.0.mlp.weight", vec![4]),
    ] {
        d.extend_from_slice(&(dims.len() as i32).to_le_bytes());
        d.extend_from_slice(&(name.len() as i32).to_le_bytes());
        d.extend_from_slice(&0i32.to_le_bytes());
        for x in &dims {
            d.extend_from_slice(&(*x as i32).to_le_bytes());
        }
        d.extend_from_slice(name.as_bytes());
        d.extend(vec![0u8; 4 * dims.iter().product::<usize>()]);
    }
    d
}

fn varint(d: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        d.push((v as u8) | 0x80);
        v >>= 7;
    }
    d.push(v as u8);
}

fn field(d: &mut Vec<u8>, n: u64, body: &[u8]) {
    varint(d, n << 3 | 2);
    varint(d, body.len() as u64);
    d.extend_from_slice(body);
}

/// ir_version・graph（node 2 つ・initializer 1 つ）・opset_import の ModelProto
fn onnx() -> Vec<u8> {
    let mut g = Vec::new();
    field(&mut g, 1, b"\x0a\x01x\x12\x01y\x22\x04Relu");
    field(&mut g, 1, b"\x0a\x01y\x12\x01z\x22\x04Relu");
    field(&mut g, 5, &[0x42; 40]);
    let mut d = vec![0x08, 0x07];
    field(&mut d, 7, &g);
    field(&mut d, 8, b"\x10\x0d");
    d
}

/// メモリ上で確かめる（ファイルに書かないので Windows でも速い）。ファイルの口は本物のモデルの試験（real.rs）と下の試験が通す
fn mutate_never_panics(name: &str, good: &[u8], check: fn(&[u8]) -> Result<()>) {
    check(good).unwrap_or_else(|e| panic!("正しい {name} が通らない: {e}"));
    // どこで切っても誤り
    for n in 0..good.len() {
        assert!(check(&good[..n]).is_err(), "{name} を {n} バイトで切ったのに通った");
    }
    // どのバイトを書き換えても panic しない
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    for _ in 0..3000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let mut b = good.to_vec();
        let i = seed as usize % b.len();
        b[i] = (seed >> 32) as u8;
        let _ = check(&b);
    }
}

#[test]
fn file_and_bytes_agree() {
    let t = tmp("file");
    for (name, b, file, bytes) in [
        ("m.gguf", gguf(&[b"a", b"b", b"c"]), check_gguf as fn(&Path) -> Result<()>, check_gguf_bytes as fn(&[u8]) -> Result<()>),
        ("m.bin", whisper(4), check_whisper, check_whisper_bytes),
        ("m.onnx", onnx(), check_onnx, check_onnx_bytes),
    ] {
        let p = t.0.join(name);
        for cut in [b.len(), b.len() / 2] {
            std::fs::write(&p, &b[..cut]).unwrap();
            assert_eq!(file(&p).is_ok(), bytes(&b[..cut]).is_ok(), "{name} {cut}");
        }
    }
}

#[test]
fn gguf_truncation_and_mutation() {
    mutate_never_panics("m.gguf", &gguf(&[b"a", b"b", b"c"]), check_gguf_bytes);
}

#[test]
fn gguf_duplicate_tokens_are_rejected() {
    let t = tmp("dup");
    let p = t.0.join("d.gguf");
    std::fs::write(&p, gguf(&[b"a", b"b", b"a"])).unwrap();
    let e = check_gguf(&p).unwrap_err();
    assert!(e.contains("語彙"), "{e}");
}

#[test]
fn whisper_truncation_and_mutation() {
    mutate_never_panics("m.bin", &whisper(4), check_whisper_bytes);
}

#[test]
fn whisper_header_not_matching_tensors_is_rejected() {
    // 頭の幅だけ大きい（whisper.cpp はこの幅で先に確保する → 巨大な確保になりうる）
    let t = tmp("hdr");
    let p = t.0.join("h.bin");
    let mut b = whisper(4);
    b[12..16].copy_from_slice(&4096i32.to_le_bytes());
    std::fs::write(&p, b).unwrap();
    assert!(check_whisper(&p).is_err());
}

#[test]
fn onnx_truncation_and_mutation() {
    mutate_never_panics("m.onnx", &onnx(), check_onnx_bytes);
}

#[test]
fn tokens_rules() {
    let t = tmp("tok");
    let p = t.0.join("tokens.txt");
    for (text, ok) in [
        ("<blk> 0\na 1\n 2\nb 3\n", true),
        ("<blk> 0\na 1\nb 5\n", false),
        ("<blk> 0\na 0\n", false),
        ("<blk> 0\na\n", false),
        ("", false),
    ] {
        std::fs::write(&p, text).unwrap();
        assert_eq!(check_tokens(&p).is_ok(), ok, "{text:?}");
    }
    std::fs::write(&p, b"a 0\n\xff 1\n").unwrap();
    assert!(check_tokens(&p).is_err());
}

/// 長さの欄が u64 の上限近くでも、足し算があふれて無限ループ・panic にならず誤りで返る
#[test]
fn onnx_length_overflow_is_an_error() {
    let mut b = vec![0x0a];
    // varint で 2^64-11
    let mut v: u64 = u64::MAX - 10;
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            b.push(byte);
            break;
        }
        b.push(byte | 0x80);
    }
    b.extend_from_slice(&[0, 0, 0, 0]);
    assert!(check_onnx_bytes(&b).is_err());
}
