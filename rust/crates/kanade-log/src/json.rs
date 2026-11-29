//! 入力の記録の 1 行の JSON（Kotlin の `JsonLine`・`InputEvent.toJson`）。手書きで、バイトまで Kotlin と一致させる。
//! 文字は UTF-16 のまま見て逃がし、最後に片割れの代用対を `?` にして UTF-8 にする（Kotlin の `toByteArray(UTF_8)`）

use kanade_engine::{InputEvent, LogValue};
use kanade_text::U16String;

/// 出来事を 1 行の JSON（末尾の改行なし）にする。`t`・`ev` を先頭に、欄は出来事の順
pub fn encode_event(e: &InputEvent) -> String {
    let mut out = String::with_capacity(128);
    out.push_str("{\"t\":");
    out.push_str(&e.t.to_string());
    out.push_str(",\"ev\":");
    quote(&mut out, e.ev.encode_utf16().collect::<Vec<_>>().as_slice());
    for (k, v) in &e.fields {
        out.push(',');
        quote_str(&mut out, k);
        out.push(':');
        write(&mut out, v);
    }
    out.push('}');
    out
}

fn write(out: &mut String, v: &LogValue) {
    match v {
        LogValue::Str(s) => quote(out, s),
        LogValue::Int(n) => out.push_str(&n.to_string()),
        LogValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        LogValue::Null => out.push_str("null"),
        LogValue::List(l) => {
            out.push('[');
            for (i, x) in l.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(out, x);
            }
            out.push(']');
        }
        LogValue::Map(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                quote_str(out, k);
                out.push(':');
                write(out, x);
            }
            out.push('}');
        }
    }
}

fn quote_str(out: &mut String, s: &str) {
    let u: U16String = s.encode_utf16().collect();
    quote(out, &u);
}

fn quote(out: &mut String, s: &[u16]) {
    out.push('"');
    for r in char::decode_utf16(s.iter().copied()) {
        let c = match r {
            Ok(c) => c,
            Err(_) => {
                out.push('?');
                continue;
            }
        };
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
