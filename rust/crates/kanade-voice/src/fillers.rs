//! 言いよどみ（「えー」「えーと」「あのー」など）を消す（Kotlin の `Fillers`）。決まった言葉だけを規則で消す。
//! 「ええ」（はい）や「あの人」の「あの」は消さない。デスクトップでは今は取り付けていない。
//! Kotlin は正規表現。Rust は同じ動きを手で書く（`\s` は ASCII の空白だけ。先読み・後読みの正規表現の crate を足さない）

use crate::jchar;

/// `[、，,\s]`
fn is_trail(c: u16) -> bool {
    matches!(c, 0x3001 | 0xFF0C | 0x2C | 0x20 | 0x09..=0x0D)
}

/// `[、。，．,.！？!?\s]`
fn is_before(c: u16) -> bool {
    matches!(c, 0x3001 | 0x3002 | 0xFF0C | 0xFF0E | 0x2C | 0x2E | 0xFF01 | 0xFF1F | 0x21 | 0x3F | 0x20 | 0x09..=0x0D)
}

fn u(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn skip_trail(t: &[u16], mut i: usize) -> usize {
    while i < t.len() && is_trail(t[i]) {
        i += 1;
    }
    i
}

/// `word` の後ろに `rep` が 1 つ以上続くなら、その終わり（`あのー+` のような形）
fn word_then_repeat(t: &[u16], at: usize, word: &str, rep: char) -> Option<usize> {
    let w = u(word);
    if !t[at..].starts_with(&w) {
        return None;
    }
    let mut i = at + w.len();
    let from = i;
    while i < t.len() && t[i] == rep as u16 {
        i += 1;
    }
    (i > from).then_some(i)
}

fn word(t: &[u16], at: usize, w: &str) -> Option<usize> {
    let w = u(w);
    t[at..].starts_with(&w).then_some(at + w.len())
}

/// どこにあっても消す言葉が `at` から始まるなら、後ろの `[、，,\s]*` までの終わり。
/// 並びは Kotlin の `えーっと|えーと|ええと|えっと|あのー+|あのぉ+|うーんと|うーん|エーット|エート|アノー+|ウーン`
fn anywhere_at(t: &[u16], at: usize) -> Option<usize> {
    let end = word(t, at, "えーっと")
        .or_else(|| word(t, at, "えーと"))
        .or_else(|| word(t, at, "ええと"))
        .or_else(|| word(t, at, "えっと"))
        .or_else(|| word_then_repeat(t, at, "あの", 'ー'))
        .or_else(|| word_then_repeat(t, at, "あの", 'ぉ'))
        .or_else(|| word(t, at, "うーんと"))
        .or_else(|| word(t, at, "うーん"))
        .or_else(|| word(t, at, "エーット"))
        .or_else(|| word(t, at, "エート"))
        .or_else(|| word_then_repeat(t, at, "アノ", 'ー'))
        .or_else(|| word(t, at, "ウーン"))?;
    Some(skip_trail(t, end))
}

/// 文の始めか句読点・空白の後ろだけ消す言葉（`えー+|エー+|んー+|えと|エト`）が `at` から始まるなら、終わり
fn at_start_at(t: &[u16], at: usize) -> Option<usize> {
    if !(at == 0 || is_before(t[at - 1])) {
        return None;
    }
    let end = word_then_repeat(t, at, "え", 'ー')
        .or_else(|| word_then_repeat(t, at, "エ", 'ー'))
        .or_else(|| word_then_repeat(t, at, "ん", 'ー'))
        .or_else(|| word(t, at, "えと"))
        .or_else(|| word(t, at, "エト"))?;
    Some(skip_trail(t, end))
}

fn replace_all(t: &[u16], hit: fn(&[u16], usize) -> Option<usize>) -> Vec<u16> {
    let mut out = Vec::with_capacity(t.len());
    let mut i = 0;
    while i < t.len() {
        match hit(t, i) {
            Some(end) => i = end,
            None => {
                out.push(t[i]);
                i += 1;
            }
        }
    }
    out
}

/// 言いよどみを消す
pub fn remove(text: &str) -> String {
    let a = replace_all(&u(text), anywhere_at);
    let b = replace_all(&a, at_start_at);
    String::from_utf16_lossy(jchar::trim_start(&b))
}
