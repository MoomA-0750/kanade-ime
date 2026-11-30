//! zenz の物差し（docs/RUST-PHASE2.md 手順 6）。
//!
//! - `lm-check`: Kotlin の `dictool lm-record` の記録（testdata/lm/*.tsv）を、文×方式ごとに [`ReplayModel`] で再生し、
//!   ネイティブとの境の入力が順に同じか・1位が同じかを比べる（段②）
//! - `eval-zenzai`・`eval-context`: 本物の zenz（libkanade_zenz の C の口）で、dictool の同名のコマンドと同じ順に呼んで数える

use kanade_convert::KanaKanjiConverter;
use kanade_lm::replay::Record;
use kanade_lm::reranker::{distinct, ln_rank, Constrained};
use kanade_lm::{LanguageModel, LmError, ReplayModel, Reranker, Zenz, ZenzModel};
use kanade_text::{esc, lossy, u16s, U16String};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// eval-zenzai の方式（Kotlin の `ZENZAI_MODE_CODES` と同じ並び）と、表に出す名前
pub const ZENZAI_MODES: [(&str, &str); 7] = [
    ("rerank10", "並べ替え10件"),
    ("correct1", "直す L=1"),
    ("correct3", "直す L=3"),
    ("correct5", "直す L=5"),
    ("rerank+correct1", "並べ替え＋直す L=1"),
    ("correct3+rerank", "直す L=3＋辞書3件と試した文を並べ替え"),
    ("correct1+rerank", "直す L=1＋辞書3件と試した文を並べ替え"),
];

/// extra の方式（Kotlin の `EXTRA_MODE_CODES`）。eval-zenzai の方式が使わない口: 並べ替え＋生成・予測の並べ替え・プロフィール
pub const EXTRA_MODES: [&str; 5] = [
    "gen-rerank10",
    "predict",
    "profile-rerank10",
    "profile-correct3",
    "profile-long-rerank10",
];
/// extra のプロフィール（Kotlin の `EXTRA_PROFILE`。前後の空白は切られる）
pub const EXTRA_PROFILE: &str = "  東京在住の会社員、30代  ";
/// 25 字を超える長いプロフィール（Kotlin の `EXTRA_PROFILE_LONG`）
pub const EXTRA_PROFILE_LONG: &str = "関西出身で京都在住の研究者です。関西出身で京都在住の研究者です。関西出身で京都在住の研究者です。関西出身で京都在住の研究者です。";
/// extra の予測の並べ替えの左文脈
pub const EXTRA_PREDICT_LEFT: &str = "今日は";
/// extra に使う文の数（評価セットの先頭から）
pub const EXTRA_CASES: usize = 30;

/// 評価セットの1文（Kotlin の `EvalCase`）
#[derive(Debug, Clone)]
pub struct EvalCase {
    pub label: String,
    pub input: U16String,
    pub value: U16String,
    pub command: String,
    pub rank: i64,
}

fn contains(hay: &[u16], needle: &[u16]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

fn split_u16(s: &[u16], sep: u16) -> Vec<&[u16]> {
    s.split(|&c| c == sep).collect()
}

impl EvalCase {
    /// Kotlin の `EvalCase.passes`
    pub fn passes(&self, candidates: &[U16String]) -> bool {
        let empty = Vec::new();
        let top = candidates.first().unwrap_or(&empty);
        let index = candidates
            .iter()
            .position(|c| *c == self.value)
            .map(|i| i as i64);
        match self.command.as_str() {
            "Conversion Match" => contains(top, &self.value),
            "Conversion Not Match" => !contains(top, &self.value),
            "Conversion Expected" => index.is_some_and(|i| i <= self.rank),
            "Conversion Not Expected" => !index.is_some_and(|i| i <= self.rank),
            "Any" => split_u16(&self.value, b'|' as u16).contains(&&top[..]),
            c => panic!("知らない命令 {c}"),
        }
    }
}

/// Kotlin の `readLines()`（`\r\n`・`\n`・`\r` で分ける。最後の空行は数えない）
fn read_lines(text: &str) -> Vec<&str> {
    kanade_dict::user::line_sequence(
        text.strip_suffix('\n')
            .map(|t| t.strip_suffix('\r').unwrap_or(t))
            .unwrap_or(text),
    )
}

/// Kotlin の `loadCases`
pub fn load_cases(text: &str) -> Vec<EvalCase> {
    let mut out = Vec::new();
    for line in read_lines(text) {
        if line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').filter(|s| !s.is_empty()).collect();
        if f.len() == 2 {
            out.push(EvalCase {
                label: "OK".into(),
                input: u16s(f[0]),
                value: u16s(f[1]),
                command: "Any".into(),
                rank: 0,
            });
            continue;
        }
        if f.len() < 4 || !f[3].starts_with("Conversion") {
            continue;
        }
        let mut command = f[3].to_string();
        let mut rank = 0i64;
        if let Some(n) = command.strip_prefix("Conversion Expected ") {
            if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
                rank = n.parse().unwrap_or(0);
                command = "Conversion Expected".into();
            }
        }
        if f.len() > 4 {
            if let Ok(r) = f[4].parse() {
                rank = r;
            }
        }
        let value = if command.ends_with("Match") && f.len() > 4 {
            f[4]
        } else {
            f[2]
        };
        out.push(EvalCase {
            label: f[0].strip_suffix(':').unwrap_or(f[0]).into(),
            input: u16s(f[1]),
            value: u16s(value),
            command,
            rank,
        });
    }
    out
}

/// 1 つの方式を流して1位を返す。`left`・`right` は文脈（eval-zenzai の方式では空）
#[allow(clippy::too_many_arguments)]
pub fn run_mode(
    m: &mut dyn LanguageModel,
    r: &Reranker,
    conv: &KanaKanjiConverter,
    mode: &str,
    reading: &[u16],
    left: &[u16],
    right: &[u16],
) -> Result<Option<U16String>, LmError> {
    let mut constrained = |p: &[u16]| conv.convert_with_prefix(reading, p).map(|c| c.text());
    let c: &mut Constrained<'_> = &mut constrained;
    let base = mode.strip_prefix("left-").unwrap_or(mode);
    let n = if base.starts_with("ctx") { 100 } else { 10 };
    let dict: Vec<U16String> = conv.convert(reading, n).iter().map(|c| c.text()).collect();
    let first = |d: &[U16String]| d.first().cloned().ok_or(LmError::Failed(-200));
    if let Some(profile) = match base {
        "profile-rerank10" | "profile-correct3" => Some(EXTRA_PROFILE),
        "profile-long-rerank10" => Some(EXTRA_PROFILE_LONG),
        _ => None,
    } {
        m.set_profile(&u16s(profile));
        let inner = base.replacen("profile-long-", "", 1).replacen("profile-", "", 1);
        let top = run_mode(m, r, conv, &inner, reading, left, right);
        m.set_profile(&[]);
        return top;
    }
    Ok(match base {
        "gen-rerank10" => r
            .rerank(m, left, reading, &dict, true, right)?
            .candidates
            .first()
            .cloned(),
        "predict" => {
            let items: Vec<(U16String, U16String)> =
                dict.iter().map(|d| (reading.to_vec(), d.clone())).collect();
            r.rank_predictions(m, left, &items)?
                .and_then(|v| v.first().cloned())
        }
        "rerank10" | "ctx-none" | "ctx" => r
            .rerank(m, left, reading, &dict, false, right)?
            .candidates
            .first()
            .cloned(),
        "correct1" | "correct3" | "correct5" => {
            let limit = base[7..].parse().unwrap();
            Some(r.correct(m, left, reading, &first(&dict)?, limit, right, c)?)
        }
        "rerank+correct1" => {
            let ranked = r.rerank(m, left, reading, &dict, false, right)?.candidates;
            Some(r.correct(m, left, reading, &first(&ranked)?, 1, right, c)?)
        }
        "correct3+rerank" | "correct1+rerank" => {
            let limit = if base.starts_with("correct3") { 3 } else { 1 };
            let tried = r.drafts(m, left, reading, &first(&dict)?, limit, right, c)?;
            let pool = distinct(dict.iter().take(3).cloned().chain(tried));
            r.rerank(m, left, reading, &pool, false, right)?
                .candidates
                .first()
                .cloned()
        }
        other => panic!("知らない方式 {other}"),
    })
}

fn top_str(t: &Option<U16String>) -> String {
    t.as_ref().map_or("!".into(), |t| esc(t))
}

/// testdata/lm/*.tsv
pub fn lm_files(root: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root.join("testdata/lm"))
        .map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "tsv"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// いまの環境の版（記録の `meta` と同じキー）。引けないものは `None`
pub fn env_meta(root: &Path, dict: &Path) -> Vec<(&'static str, Option<String>)> {
    let model = std::env::var_os("KANADE_ZENZ_MODEL").map_or_else(
        || root.join("app/build/generated/kanadeAssets/zenz.gguf"),
        PathBuf::from,
    );
    // サブモジュールが取り出されていないと、git -C は親のリポジトリの HEAD を返す（版を取り違える）ので、.git が無ければ「引けない」
    let llama_dir = root.join("third_party/llama.cpp");
    let llama = std::process::Command::new("git")
        .arg("-C")
        .arg(&llama_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success() && llama_dir.join(".git").exists())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    vec![
        ("dict-system", crate::sha256_hex(&dict.join("system.kdic")).ok()),
        (
            "dict-connection",
            crate::sha256_hex(&dict.join("connection.kcon")).ok(),
        ),
        ("gguf", crate::sha256_hex(&model).ok()),
        ("llama", llama),
    ]
}

/// 記録の頭の版と、いまの環境の版を比べる。記録に無い・環境で引けない・違うものは違いとして返す
pub fn check_meta(rec: &Record, env: &[(&'static str, Option<String>)]) -> Vec<String> {
    let mut diffs = Vec::new();
    for (key, now) in env {
        let rec_v = rec.meta.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        match (rec_v, now) {
            (None, _) => diffs.push(format!("{}: 記録の頭に版 {key} が無い", rec.name)),
            (_, None) => diffs.push(format!("{}: 版 {key} をいまの環境で引けない", rec.name)),
            (Some(a), Some(b)) if a != b => {
                diffs.push(format!("{}: 版 {key} が違う: 記録 {a} / 環境 {b}", rec.name))
            }
            _ => {}
        }
    }
    diffs
}

/// 段②: 記録を再生して比べる。戻り値は (列の数, 一致した数, 違いの説明)
pub fn lm_check(
    conv: &KanaKanjiConverter,
    path: &Path,
    env: &[(&'static str, Option<String>)],
) -> Result<(usize, usize, Vec<String>), String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("{} を読めない: {e}", path.display()))?;
    let rec = Record::parse(&text)?;
    let mut diffs = check_meta(&rec, env);
    for (i, &bits) in rec.ln_bits.iter().enumerate() {
        if ln_rank(i).to_bits() != bits {
            diffs.push(format!(
                "ln(1+{i}) のビットが違う: Kotlin {bits:08x} / Rust {:08x}",
                ln_rank(i).to_bits()
            ));
        }
    }
    if rec.ln_bits.len() != 11 {
        diffs.push(format!("ln の行が 11 個でない（{}）", rec.ln_bits.len()));
    }
    let r = Reranker::default();
    let mut matched = 0;
    for s in &rec.sequences {
        let mut m = Zenz::new(ReplayModel::new(s.calls.clone()));
        m.clear_cancel();
        let got = run_mode(&mut m, &r, conv, &s.mode, &s.reading, &s.left, &s.right);
        let finish = m.native.finish();
        let what = format!(
            "{} 文 {} {}（{}）",
            rec.name,
            s.case,
            s.mode,
            lossy(&s.reading)
        );
        match (got, finish) {
            (Ok(top), Ok(())) if top == s.top => matched += 1,
            (Ok(top), Ok(())) => diffs.push(format!(
                "{what}: 1位が違う: Kotlin {} / Rust {}",
                top_str(&s.top),
                top_str(&top)
            )),
            (_, Err(e)) => diffs.push(format!("{what}: {e}")),
            (Err(e), Ok(())) => diffs.push(format!("{what}: {e}")),
        }
    }
    Ok((rec.sequences.len(), matched, diffs))
}

/// 本物の zenz の置き場所（既定は手元の組み立てと app の生成物。KANADE_ZENZ_LIB・KANADE_ZENZ_MODEL で変えられる）
pub fn open_zenz(root: &Path) -> Result<ZenzModel, String> {
    let lib = std::env::var_os("KANADE_ZENZ_LIB").map_or_else(
        || root.join(".cache/host-zenz/libkanade_zenz.so"),
        PathBuf::from,
    );
    let model = std::env::var_os("KANADE_ZENZ_MODEL").map_or_else(
        || root.join("app/build/generated/kanadeAssets/zenz.gguf"),
        PathBuf::from,
    );
    ZenzModel::open(&lib, &model, 4)
}

fn median_line(v: &[f64]) -> String {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    format!(
        "中央値 {:.1}ms、95% {:.1}ms",
        v[v.len() / 2],
        v[v.len() * 95 / 100]
    )
}

/// Kotlin の記録の1位（文の番号, 方式）→ 1位
fn kotlin_tops(
    root: &Path,
    name: &str,
) -> Option<std::collections::HashMap<(i64, String), Option<U16String>>> {
    let text =
        std::fs::read_to_string(root.join("testdata/lm").join(format!("{name}.tsv"))).ok()?;
    let rec = Record::parse(&text).ok()?;
    Some(
        rec.sequences
            .into_iter()
            .map(|s| ((s.case, s.mode), s.top))
            .collect(),
    )
}

/// 方式ごとの結果
pub struct ModeResult {
    pub code: &'static str,
    pub name: &'static str,
    pub pass: usize,
    pub times: Vec<f64>,
    /// 全体からネイティブの呼び出しの時間を引いた残り（ms。文ごと。辞書の探し直し・プロンプトの組み立てなど）
    pub outside: Vec<f64>,
    /// Kotlin の記録と1位が違った文
    pub differ: Vec<String>,
    /// Kotlin の記録と照らした文の数
    pub compared: usize,
    /// Kotlin の記録で引けなかった文の数（0 でなければ失敗）
    pub missing: usize,
}

/// 本物の zenz で eval-zenzai（dictool と同じ順に呼ぶ）。戻り値は (文の数, 辞書だけ, 方式ごと)
pub fn eval_zenzai(
    root: &Path,
    m: &mut ZenzModel,
    conv: &KanaKanjiConverter,
    tsv: &Path,
) -> Result<(usize, usize, Vec<ModeResult>), String> {
    let text =
        std::fs::read_to_string(tsv).map_err(|e| format!("{} を読めない: {e}", tsv.display()))?;
    let cases = load_cases(&text);
    let name = tsv.file_stem().unwrap().to_string_lossy().to_string();
    let kotlin = kotlin_tops(root, &name);
    let r = Reranker::default();
    let mut res: Vec<ModeResult> = ZENZAI_MODES
        .iter()
        .map(|&(code, name)| ModeResult {
            code,
            name,
            pass: 0,
            times: Vec::new(),
            outside: Vec::new(),
            differ: Vec::new(),
            compared: 0,
            missing: 0,
        })
        .collect();
    for (ci, c) in cases.iter().enumerate() {
        for mr in res.iter_mut() {
            m.clear_cancel();
            let n0 = m.native.native_ns;
            let t = Instant::now();
            let top = run_mode(m, &r, conv, mr.code, &c.input, &[], &[])
                .map_err(|e| format!("{} {}: {e}", lossy(&c.input), mr.code))?;
            let total = t.elapsed().as_nanos() as f64;
            mr.times.push(total / 1e6);
            mr.outside
                .push((total - (m.native.native_ns - n0) as f64) / 1e6);
            if c.passes(&top.iter().cloned().collect::<Vec<_>>()) {
                mr.pass += 1;
            }
            match kotlin
                .as_ref()
                .and_then(|k| k.get(&(ci as i64, mr.code.to_string())))
            {
                Some(k) => {
                    mr.compared += 1;
                    if *k != top {
                        mr.differ.push(format!(
                            "文 {ci}（{}）: Kotlin {} / Rust {}",
                            lossy(&c.input),
                            top_str(k),
                            top_str(&top)
                        ));
                    }
                }
                None => mr.missing += 1,
            }
        }
    }
    let dict_only = cases
        .iter()
        .filter(|c| {
            c.passes(
                &conv
                    .convert(&c.input, 1)
                    .iter()
                    .map(|x| x.text())
                    .collect::<Vec<_>>(),
            )
        })
        .count();
    Ok((cases.len(), dict_only, res))
}

/// eval-zenzai の結果が合格か（照らした文の数が文の数と等しく、1位が全部同じ）
pub fn zenzai_ok(n: usize, res: &[ModeResult]) -> bool {
    n > 0 && res.iter().all(|m| m.compared == n && m.missing == 0 && m.differ.is_empty())
}

/// eval-zenzai の表を出す
pub fn print_zenzai(name: &str, n: usize, dict_only: usize, res: &[ModeResult]) {
    println!("{name}: 件数 {n}");
    println!("辞書だけ  {dict_only}");
    for mr in res {
        println!(
            "{}  {}  {}  （Kotlin と照らした文 {}/{}、引けない {}）",
            mr.name,
            mr.pass,
            median_line(&mr.times),
            mr.compared,
            n,
            mr.missing
        );
    }
    for mr in res {
        let mut o = mr.outside.clone();
        o.sort_by(f64::total_cmp);
        println!(
            "ネイティブの外 {}  中央値 {:.3}ms、95% {:.3}ms",
            mr.name,
            o[o.len() / 2],
            o[o.len() * 95 / 100]
        );
    }
    for mr in res {
        for d in &mr.differ {
            println!("  Kotlin と1位が違う {}: {d}", mr.code);
        }
    }
}

/// eval-context の結果
pub struct ContextResult {
    pub n: usize,
    pub dict_hit: usize,
    pub no_ctx: usize,
    pub with_ctx: usize,
    /// Kotlin の記録と1位が違った文
    pub differ: Vec<String>,
    /// Kotlin の記録と照らした（文×方式の）数
    pub compared: usize,
    /// Kotlin の記録で引けなかった数（0 でなければ失敗）
    pub missing: usize,
}

impl ContextResult {
    /// 文×2 方式を全部照らし、1位が全部同じ
    pub fn ok(&self) -> bool {
        self.n > 0 && self.compared == 2 * self.n && self.missing == 0 && self.differ.is_empty()
    }
}

/// 本物の zenz で eval-context（dictool と同じ順に呼ぶ）
pub fn eval_context(
    root: &Path,
    m: &mut ZenzModel,
    conv: &KanaKanjiConverter,
    tsv: &Path,
) -> Result<ContextResult, String> {
    let text =
        std::fs::read_to_string(tsv).map_err(|e| format!("{} を読めない: {e}", tsv.display()))?;
    let name = tsv.file_stem().unwrap().to_string_lossy().to_string();
    let kotlin = kotlin_tops(root, &name);
    let r = Reranker::default();
    let (mut n, mut dict_hit, mut no_ctx, mut with_ctx) = (0, 0, 0, 0);
    let mut differ = Vec::new();
    let (mut compared, mut missing) = (0, 0);
    // Kotlin: readLines().filter { isNotBlank() && !startsWith("#") }.map { split('\t') }
    let lines = read_lines(&text)
        .into_iter()
        .filter(|l| !l.chars().all(kanade_dict::user::is_kotlin_whitespace) && !l.starts_with('#'));
    for (ci, line) in lines.enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        let (context, reading, answer) = (u16s(f[0]), u16s(f[1]), u16s(f[2]));
        let right = f.get(3).map(|s| u16s(s)).unwrap_or_default();
        let answers = split_u16(&answer, b'|' as u16);
        let dict = conv.convert(&reading, 100);
        n += 1;
        let mut run =
            |mode: &str, left: &[u16], right: &[u16]| -> Result<Option<U16String>, String> {
                m.clear_cancel();
                let top = run_mode(m, &r, conv, mode, &reading, left, right)
                    .map_err(|e| format!("{} {mode}: {e}", lossy(&reading)))?;
                match kotlin
                    .as_ref()
                    .and_then(|k| k.get(&(ci as i64, mode.to_string())))
                {
                    Some(k) => {
                        compared += 1;
                        if *k != top {
                            differ.push(format!(
                                "文 {ci}（{}）{mode}: Kotlin {} / Rust {}",
                                lossy(&reading),
                                top_str(k),
                                top_str(&top)
                            ));
                        }
                    }
                    None => missing += 1,
                }
                Ok(top)
            };
        let a = run("ctx-none", &[], &[])?;
        let b = run("ctx", &context, &right)?;
        let hit = |t: Option<&U16String>| t.is_some_and(|t| answers.contains(&&t[..]));
        if hit(dict.first().map(|c| c.text()).as_ref()) {
            dict_hit += 1;
        }
        if hit(a.as_ref()) {
            no_ctx += 1;
        }
        if hit(b.as_ref()) {
            with_ctx += 1;
        }
    }
    Ok(ContextResult {
        n,
        dict_hit,
        no_ctx,
        with_ctx,
        differ,
        compared,
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cases_and_passes() {
        let cs = load_cases("# x\nきょう\t今日|京\nlabel:\tかな\t仮名\tConversion Expected 2\n");
        assert_eq!(cs.len(), 2);
        assert!(cs[0].passes(&[u16s("京")]));
        assert!(!cs[0].passes(&[]));
        assert_eq!(cs[1].label, "label");
        assert_eq!(cs[1].rank, 2);
        assert!(cs[1].passes(&[u16s("a"), u16s("b"), u16s("仮名")]));
        assert!(!cs[1].passes(&[u16s("a"), u16s("b"), u16s("c"), u16s("仮名")]));
    }
}
