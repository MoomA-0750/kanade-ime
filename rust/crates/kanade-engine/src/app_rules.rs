//! アプリごとの打ち始めの規則（Kotlin の `AppRules`。SPEC 2-6）。保存の形は、規則を `;` で区切り、
//! 中を `app=…&title=…&start=…`、値は UTF-8 の %XX。Rust のエンジンは読むだけ（書くのは設定の画面）

use std::collections::HashMap;

/// 打ち始めの言語。`None`（指定なし）は全体の設定に従う
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppStart {
    English,
    Japanese,
    None,
}

/// 規則 1 件。`app` はアプリの名前（空はどのアプリでも）、`title` はウィンドウのタイトルの条件
/// （空は条件なし、[`CLAUDE_CODE`] はターミナルの中の Claude Code、ほかはその文字を含む）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRule {
    pub app: String,
    pub title: String,
    pub start: AppStart,
}

/// タイトルの条件「Claude Code」
pub const CLAUDE_CODE: &str = "@claude-code";

// Claude Code が端末のタイトルの頭に付ける記号（待ちは ✳、作業中は回る記号）
const CLAUDE_MARKS: &str = "✳✻✽✶✢◐◓◑◒⠂⠐";

/// Java の正規表現の `\s`（ASCII の空白だけ）
fn java_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r')
}

/// Java の大文字小文字を無視した比較と同じ形（大文字にしてから小文字。1 文字にならない変換はしない）
fn fold(s: &str) -> String {
    fn single(mut it: impl Iterator<Item = char>, or: char) -> char {
        match (it.next(), it.next()) {
            (Some(c), None) => c,
            _ => or,
        }
    }
    s.chars()
        .map(|c| {
            let u = single(c.to_uppercase(), c);
            single(u.to_lowercase(), u)
        })
        .collect()
}

pub fn is_claude_code_title(title: &str) -> bool {
    if fold(title).contains("claude code") {
        return true;
    }
    // 記号の前は先頭か区切り、後ろは（異体字の指定があってもよい）空白
    let chars: Vec<char> = title.chars().collect();
    chars.iter().enumerate().any(|(i, &c)| {
        let head = i == 0 || java_space(chars[i - 1]) || matches!(chars[i - 1], ':' | '|' | '[' | '(');
        let tail = i + 1 + usize::from(chars.get(i + 1) == Some(&'\u{FE0F}'));
        head && CLAUDE_MARKS.contains(c) && chars.get(tail).is_some_and(|&n| java_space(n))
    })
}

/// 名前を比べる形（大文字小文字と、Windows の .exe を無視する）
pub fn app_key(app: &str) -> String {
    let lower = app.trim().to_lowercase();
    lower.strip_suffix(".exe").map_or_else(|| lower.clone(), str::to_string)
}

/// 当たる規則。詳しい方が勝つ（アプリとタイトルの両方 → タイトルだけ → アプリだけ。同じ段では先に書いた方）
pub fn match_rule<'a>(rules: &'a [AppRule], app: &str, title: &str) -> Option<&'a AppRule> {
    let key = app_key(app);
    let mut best = None;
    let mut best_rank = 0;
    for r in rules {
        let want = app_key(&r.app);
        if !want.is_empty() && want != key {
            continue;
        }
        let titled = !r.title.is_empty();
        if titled && !title_matches(&r.title, title) {
            continue;
        }
        let rank = match (!want.is_empty(), titled) {
            (true, true) => 3,
            (false, true) => 2,
            (true, false) => 1,
            (false, false) => 0,
        };
        if rank > best_rank {
            best = Some(r);
            best_rank = rank;
        }
    }
    best
}

fn title_matches(want: &str, title: &str) -> bool {
    if want == CLAUDE_CODE {
        is_claude_code_title(title)
    } else {
        fold(title).contains(&fold(want))
    }
}

/// 読めない規則（アプリもタイトルも無い・start が分からない）は捨てる
pub fn parse_app_rules(text: &str) -> Vec<AppRule> {
    text.split(';')
        .filter_map(|item| {
            let fields: HashMap<&str, String> =
                item.trim().split('&').filter_map(|pair| pair.split_once('=').map(|(k, v)| (k, decode(v)))).collect();
            let start = match fields.get("start")?.as_str() {
                "ENGLISH" => AppStart::English,
                "JAPANESE" => AppStart::Japanese,
                "NONE" => AppStart::None,
                _ => return None,
            };
            let app = fields.get("app").map_or("", |s| s.trim()).to_string();
            let title = fields.get("title").cloned().unwrap_or_default();
            (!app.is_empty() || !title.is_empty()).then_some(AppRule { app, title, start })
        })
        .collect()
}

fn decode(value: &str) -> String {
    let b = value.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len())
            .then(|| value.get(i + 1..i + 3).and_then(|h| i32::from_str_radix(h, 16).ok()))
            .flatten();
        match hex {
            Some(h) => {
                out.push(h as u8);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(app: &str, title: &str, start: AppStart) -> AppRule {
        AppRule { app: app.into(), title: title.into(), start }
    }

    fn terminal() -> AppRule {
        rule("WindowsTerminal.exe", "", AppStart::English)
    }

    fn claude() -> AppRule {
        rule("", CLAUDE_CODE, AppStart::Japanese)
    }

    #[test]
    fn title_rule_beats_app_rule_in_any_order() {
        for rules in [[terminal(), claude()], [claude(), terminal()]] {
            assert_eq!(match_rule(&rules, "windowsterminal.exe", "✳ kanade-ime"), Some(&claude()));
            assert_eq!(match_rule(&rules, "WindowsTerminal.exe", "PowerShell"), Some(&terminal()));
        }
    }

    #[test]
    fn app_and_title_beats_title_only() {
        let both = rule("ghostty", CLAUDE_CODE, AppStart::English);
        let rules = [claude(), both.clone()];
        assert_eq!(match_rule(&rules, "ghostty", "✳ x"), Some(&both));
        assert_eq!(match_rule(&rules, "foot", "✳ x"), Some(&claude()));
    }

    #[test]
    fn claude_code_titles() {
        for t in ["✳ Claude Code", "◐ kanade-ime", "◑ kanade-ime", "⠂ fix tests", "host: ✳ wave", "Claude Code", "✳\u{FE0F} x"] {
            assert!(is_claude_code_title(t), "{t}");
        }
        for t in ["zsh", "vim a.txt", "general-console: 1", "a✳ b", "✳", "✳\u{3000}x", ""] {
            assert!(!is_claude_code_title(t), "{t}");
        }
    }

    #[test]
    fn contains_and_no_match() {
        let ssh = rule("", "general-console", AppStart::English);
        assert_eq!(match_rule(std::slice::from_ref(&ssh), "x", "General-Console: 1"), Some(&ssh));
        assert_eq!(match_rule(&[ssh, terminal()], "notepad.exe", "memo"), None);
    }

    /// 入力は Kotlin の `AppRules.format` の形
    #[test]
    fn parse_what_the_settings_screens_write() {
        let text = "app=WindowsTerminal.exe&title=&start=ENGLISH;app=&title=%40claude-code&start=JAPANESE;\
                    app=com.example.app&title=%E6%97%A5%20%26%20%3B%20%3D%20%25%20%5C&start=NONE";
        assert_eq!(parse_app_rules(text), [terminal(), claude(), rule("com.example.app", "日 & ; = % \\", AppStart::None)]);
        assert_eq!(parse_app_rules(""), []);
        assert_eq!(parse_app_rules("app=&title=&start=ENGLISH;app=a&start=WHAT;garbage"), []);
    }
}
