//! DLL・アドオンとエンジンのあいだの、1 行 1 メッセージの形（Kotlin の `Protocol`。docs/WINDOWS-PROTOCOL.md）。
//! 欄はタブで区切り、欄の中の `\`・タブ・改行・CR は `\\`・`\t`・`\n`・`\r` にする。
//! 行の区切りと UTF-8 の扱いは Java の `BufferedReader.readLine`（`SocketServer`）と同じにする

use kanade_text::utf16_to_utf8_java;

/// 修飾キーの状態（DLL が GetKeyState で取って送る）
pub struct Mods;

impl Mods {
    pub const SHIFT: i32 = 1;
    pub const CTRL: i32 = 2;
    pub const ALT: i32 = 4;
    pub const WIN: i32 = 8;
}

/// 欄を逃がしてタブでつなぐ
pub fn encode<S: AsRef<str>>(fields: &[S]) -> String {
    let mut out = String::new();
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push('\t');
        }
        out.push_str(&escape(f.as_ref()));
    }
    out
}

/// 行を欄に分ける。末尾の `\`（あとに何も無い）はそのまま `\` 1 文字、知らない逃がし `\x` は `x`
pub fn decode(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\t' => fields.push(std::mem::take(&mut cur)),
            '\\' if it.peek().is_some() => {
                cur.push(match it.next().unwrap() {
                    't' => '\t',
                    'n' => '\n',
                    'r' => '\r',
                    other => other,
                });
            }
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

/// engine.log に書くための行の要約。キー・文字・パスを含みうるので中身は書かず、先頭の種類名（英数字 16 字まで。
/// それ以外は `?`）と長さ（文字の数）だけにする（Kotlin の `Protocol.redact`）
pub fn redact(line: &str) -> String {
    let head = line.split('\t').next().unwrap_or("");
    let kind = if !head.is_empty() && head.len() <= 16 && head.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        head
    } else {
        "?"
    };
    format!("{kind}（{} 文字）", line.chars().count())
}

pub fn escape(s: &str) -> String {
    if !s.contains(['\\', '\t', '\n', '\r']) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

/// UTF-16 の単位の欄を、Java の `toByteArray(UTF_8)` と同じ文字列にする（片割れの代用対は `?`）
pub fn java_str(s: &[u16]) -> String {
    // utf16_to_utf8_java は常に正しい UTF-8 を返す
    String::from_utf8(utf16_to_utf8_java(s)).expect("utf16_to_utf8_java は UTF-8 を返す")
}

/// ソケットから来たバイト列を行に切る（Java の `BufferedReader(InputStreamReader(…, UTF_8)).readLine()` と同じ）。
/// 区切りは `\n`・`\r`・`\r\n`。壊れた UTF-8 は U+FFFD にする（個数は Java と違いうる）。
/// 終わりに区切りの無い最後の行は [`LineReader::finish`] で取る（空なら無し）
#[derive(Default)]
pub struct LineReader {
    pending: Vec<u8>,
    /// 直前が `\r` だったので、次の `\n` は区切りに数えない
    skip_lf: bool,
}

impl LineReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// バイトを足して、完成した行を返す
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for &b in bytes {
            if self.skip_lf {
                self.skip_lf = false;
                if b == b'\n' {
                    continue;
                }
            }
            match b {
                b'\n' | b'\r' => {
                    lines.push(String::from_utf8_lossy(&self.pending).into_owned());
                    self.pending.clear();
                    self.skip_lf = b == b'\r';
                }
                _ => self.pending.push(b),
            }
        }
        lines
    }

    /// 終わりまで来た。区切りの無い最後の行があれば返す（空なら無し。Java は null を返す）
    pub fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let s = String::from_utf8_lossy(&self.pending).into_owned();
        self.pending.clear();
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_keeps_only_the_kind_and_length() {
        assert_eq!(redact("key\t1\t65\t0\t0"), "key（12 文字）");
        assert_eq!(redact("admin\t1\texport-android\t/home/a/秘密.json"), "admin（38 文字）");
        assert_eq!(redact("あいう\tx"), "?（5 文字）");
        assert_eq!(redact(""), "?（0 文字）");
    }

    #[test]
    fn roundtrip_and_no_newline() {
        let fields = ["a\tb", "c\\d", "e\nf\rg", "", "日本語😀"];
        let line = encode(&fields);
        assert!(!line.contains('\n') && !line.contains('\r'));
        assert_eq!(decode(&line), fields);
    }

    #[test]
    fn trailing_backslash_is_kept_and_unknown_escape_drops_slash() {
        assert_eq!(decode("a\\"), ["a\\"]);
        assert_eq!(decode("a\tb\\"), ["a", "b\\"]);
        assert_eq!(decode("\\x\\q"), ["xq"]);
        assert_eq!(decode("\\\\"), ["\\"]);
        assert_eq!(decode(""), [""]);
        assert_eq!(decode("\t"), ["", ""]);
    }

    #[test]
    fn line_reader_splits_like_java() {
        let mut r = LineReader::new();
        assert_eq!(r.push(b"a\nb\r\nc\rd"), ["a", "b", "c"]);
        assert_eq!(r.finish(), Some("d".to_string()));
        // \r と \n が別々のかたまりで来ても 1 つの区切り
        let mut r = LineReader::new();
        assert_eq!(r.push(b"x\r"), ["x"]);
        assert_eq!(r.push(b"\ny\n\n"), ["y", ""]);
        assert_eq!(r.finish(), None);
        // 日本語の途中でかたまりが切れても壊れない
        let bytes = "あ\n".as_bytes();
        let mut r = LineReader::new();
        assert!(r.push(&bytes[..2]).is_empty());
        assert_eq!(r.push(&bytes[2..]), ["あ"]);
    }

    #[test]
    fn broken_utf8_becomes_replacement_char() {
        let mut r = LineReader::new();
        let lines = r.push(b"a\xE3\x81b\xFF\n");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with('a') && lines[0].contains('\u{FFFD}') && lines[0].contains('b'));
    }

    #[test]
    fn java_str_turns_lone_surrogates_into_question_marks() {
        assert_eq!(java_str(&[0x3042, 0xD83D, 0x41]), "あ?A");
    }
}
