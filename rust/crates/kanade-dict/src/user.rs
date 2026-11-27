//! ユーザー辞書の書式（Kotlin の `UserDictionary.parsePairs`）。`キー 値` の行。スニペットと共通

use kanade_text::{u16s, U16String};

/// Kotlin の `Char.isWhitespace()`（Java の `isWhitespace` か `isSpaceChar`）
pub fn is_kotlin_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | '\u{1C}'..='\u{1F}'
            | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}'
            | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// Kotlin の `lineSequence()`（`\r\n`・`\n`・`\r` で分ける）
pub fn line_sequence(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\n' => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            b'\r' => {
                out.push(&text[start..i]);
                if i + 1 < b.len() && b[i + 1] == b'\n' {
                    i += 1;
                }
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&text[start..]);
    out
}

/// `キー 値` の行を読む。値の中の `\n` は改行。`#` で始まる行と、値の無い行は飛ばす
pub fn parse_pairs(text: &str) -> Vec<(U16String, U16String)> {
    let mut out = Vec::new();
    for line in line_sequence(text) {
        let s = line.trim_matches(is_kotlin_whitespace);
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let Some(sep) = s.find([' ', '\t']) else {
            continue;
        };
        if sep == 0 {
            continue;
        }
        let value = s[sep + 1..]
            .trim_start_matches(is_kotlin_whitespace)
            .replace("\\n", "\n");
        if value.is_empty() {
            continue;
        }
        out.push((u16s(&s[..sep]), u16s(&value)));
    }
    out
}

/// ユーザー辞書（読み→語。登録した順）
#[derive(Clone, Debug, Default)]
pub struct UserDictionary {
    pub entries: Vec<(U16String, U16String)>,
}

impl UserDictionary {
    pub fn new(entries: Vec<(U16String, U16String)>) -> Self {
        UserDictionary { entries }
    }

    pub fn parse(text: &str) -> Self {
        UserDictionary::new(parse_pairs(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kanade_text::lossy;

    #[test]
    fn pairs() {
        let p =
            parse_pairs("  @@ \u{3000}me@example.com \r\n# 説明\nonly\n-> →\r\nnl a\\nb\n\tx\ty\n");
        let p: Vec<(String, String)> = p.iter().map(|(a, b)| (lossy(a), lossy(b))).collect();
        assert_eq!(
            p,
            vec![
                ("@@".into(), "me@example.com".into()),
                ("->".into(), "→".into()),
                ("nl".into(), "a\nb".into()),
                ("x".into(), "y".into()),
            ]
        );
    }
}
