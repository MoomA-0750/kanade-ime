//! Java の `Properties.load(Reader)` の写し（読む側だけ）。Kotlin の `DesktopStore.loadSettings` が、人が編集した設定のファイルを
//! 読むのに使う。コメント（`#`・`!`）、`=`・`:`・空白の区切り、行末の `\` での継続、`\uXXXX` と `\t\n\r\f` の逃がしを同じに扱う。
//! 同じキーが複数あれば後のものが勝つ。`\u` の形が壊れていれば `Err`（Java は `IllegalArgumentException`）

use std::collections::HashMap;

fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\x0C')
}

/// 論理行（継続を繋いだもの）を 1 つずつ切り出す（JDK の `LineReader.readLine`）
fn logical_lines(text: &str) -> Vec<Vec<char>> {
    let mut out = Vec::new();
    let mut buf: Vec<char> = Vec::new();
    let mut skip_ws = true;
    let mut appended_line_begin = false;
    let mut preceding_backslash = false;
    let mut skip_lf = false;
    let mut is_comment = false;
    let mut is_new_line = true;
    for c in text.chars() {
        if skip_lf {
            skip_lf = false;
            if c == '\n' {
                continue;
            }
        }
        if skip_ws {
            if is_ws(c) {
                continue;
            }
            if !appended_line_begin && (c == '\r' || c == '\n') {
                continue;
            }
            skip_ws = false;
            appended_line_begin = false;
        }
        if is_new_line {
            is_new_line = false;
            if c == '#' || c == '!' {
                is_comment = true;
                continue;
            }
        }
        if c != '\n' && c != '\r' {
            buf.push(c);
            preceding_backslash = c == '\\' && !preceding_backslash;
        } else if is_comment || buf.is_empty() {
            is_comment = false;
            is_new_line = true;
            skip_ws = true;
            buf.clear();
        } else if preceding_backslash {
            buf.pop();
            skip_ws = true;
            appended_line_begin = true;
            preceding_backslash = false;
            if c == '\r' {
                skip_lf = true;
            }
        } else {
            out.push(std::mem::take(&mut buf));
            skip_ws = true;
            is_new_line = true;
            preceding_backslash = false;
            if c == '\r' {
                skip_lf = true;
            }
        }
    }
    if !(buf.is_empty() || is_comment) {
        if preceding_backslash {
            buf.pop();
        }
        out.push(buf);
    }
    out
}

fn load_convert(s: &[char]) -> Result<String, String> {
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        i += 1;
        if c != '\\' {
            let mut b = [0u16; 2];
            out.extend_from_slice(c.encode_utf16(&mut b));
            continue;
        }
        let Some(&n) = s.get(i) else { break };
        i += 1;
        match n {
            'u' => {
                let mut v: u32 = 0;
                for _ in 0..4 {
                    let d = s.get(i).and_then(|c| c.to_digit(16)).filter(|_| s[i].is_ascii()).ok_or("Malformed \\uxxxx encoding.")?;
                    v = v * 16 + d;
                    i += 1;
                }
                out.push(v as u16);
            }
            't' => out.push(b'\t' as u16),
            'r' => out.push(b'\r' as u16),
            'n' => out.push(b'\n' as u16),
            'f' => out.push(0x0C),
            other => {
                let mut b = [0u16; 2];
                out.extend_from_slice(other.encode_utf16(&mut b));
            }
        }
    }
    Ok(String::from_utf16_lossy(&out))
}

/// 設定のファイルの中身を読む
pub fn load(text: &str) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    for line in logical_lines(text) {
        let limit = line.len();
        let mut key_len = 0;
        let mut value_start = limit;
        let mut has_sep = false;
        let mut preceding_backslash = false;
        while key_len < limit {
            let c = line[key_len];
            if (c == '=' || c == ':') && !preceding_backslash {
                value_start = key_len + 1;
                has_sep = true;
                break;
            } else if is_ws(c) && !preceding_backslash {
                value_start = key_len + 1;
                break;
            }
            preceding_backslash = c == '\\' && !preceding_backslash;
            key_len += 1;
        }
        while value_start < limit {
            let c = line[value_start];
            if !is_ws(c) {
                if !has_sep && (c == '=' || c == ':') {
                    has_sep = true;
                } else {
                    break;
                }
            }
            value_start += 1;
        }
        let key = load_convert(&line[..key_len])?;
        let value = load_convert(&line[value_start..])?;
        map.insert(key, value);
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(text: &str, key: &str) -> Option<String> {
        load(text).unwrap().get(key).cloned()
    }

    #[test]
    fn separators_and_comments() {
        let t = "# c\n! c2\na=1\nb : 2\nc 3\n  d\t=\t4\ne=\nf\n";
        let m = load(t).unwrap();
        assert_eq!(m["a"], "1");
        assert_eq!(m["b"], "2");
        assert_eq!(m["c"], "3");
        assert_eq!(m["d"], "4");
        assert_eq!(m["e"], "");
        assert_eq!(m["f"], "");
        assert_eq!(m.len(), 6);
    }

    #[test]
    fn continuation_and_escapes() {
        assert_eq!(get("a=x\\\n   y\n", "a").unwrap(), "xy");
        assert_eq!(get("a=x\\\r\n  y\r\nb=z", "a").unwrap(), "xy");
        assert_eq!(get("a=x\\\\\nb=1", "a").unwrap(), "x\\");
        assert_eq!(get("a=\\u3042\\t\\n\\x", "a").unwrap(), "あ\t\nx");
        assert_eq!(get("a=\\uD83D\\uDE00", "a").unwrap(), "😀");
        assert_eq!(get("k\\ ey=v", "k ey").unwrap(), "v");
        assert_eq!(get("k\\=ey=v", "k=ey").unwrap(), "v");
        assert!(load("a=\\u12\n").is_err());
        assert!(load("a=\\uZZZZ\n").is_err());
    }

    #[test]
    fn last_wins_and_trailing_comment_is_value() {
        assert_eq!(get("a=1\na=2\n", "a").unwrap(), "2");
        assert_eq!(get("a=1 # not a comment\n", "a").unwrap(), "1 # not a comment");
        assert_eq!(get("a=1  \n", "a").unwrap(), "1  ");
        assert_eq!(get("# c \\\nb=1", "b").unwrap(), "1");
        assert_eq!(get("a=1\rb=2\r", "b").unwrap(), "2");
    }
}
