//! エンジンが画面に出す文言（Kotlin の `Ui` と同じ資源 `resources/strings/engine/{en,ja}.json`）。
//!
//! - 表示の言語は OS に従う（日本語なら日本語、ほかは英語）。設定の `ui_language` は使わない
//! - 値は文か、数で形を変える `{"one": …, "other": …}`（差し込みの `count` で選ぶ。日本語は `other` だけ）
//! - 差し込みは名前付き（`{path}` など）

use serde_json::{Map, Value};
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

/// 英語の文言（JSON）
pub const EN_JSON: &str = include_str!("../../../../resources/strings/engine/en.json");
/// 日本語の文言（JSON）
pub const JA_JSON: &str = include_str!("../../../../resources/strings/engine/ja.json");

fn table(english: bool) -> &'static Map<String, Value> {
    static EN: OnceLock<Map<String, Value>> = OnceLock::new();
    static JA: OnceLock<Map<String, Value>> = OnceLock::new();
    let (cell, src) = if english { (&EN, EN_JSON) } else { (&JA, JA_JSON) };
    cell.get_or_init(|| serde_json::from_str(src).expect("resources/strings/engine の JSON が壊れている"))
}

/// 差し込み 1 つ（名前と値）
pub type Arg<'a> = (&'a str, &'a dyn Display);

/// 指定の言語の文。鍵が無ければ鍵そのものを返す（試験 `keys_match` で抜けを見る）
pub fn text(english: bool, key: &str, args: &[Arg]) -> String {
    let Some(v) = table(english).get(key) else {
        debug_assert!(false, "文言の鍵が無い: {key}");
        return key.to_string();
    };
    let template = match v {
        Value::String(s) => s.as_str(),
        Value::Object(forms) => {
            let n = args.iter().find(|(k, _)| *k == "count").and_then(|(_, v)| v.to_string().parse::<i64>().ok());
            let form = if english && n == Some(1) { "one" } else { "other" };
            forms.get(form).or_else(|| forms.get("other")).and_then(Value::as_str).unwrap_or(key)
        }
        _ => key,
    };
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

/// 今の表示の言語の文
pub fn t(key: &str, args: &[Arg]) -> String {
    text(english(), key, args)
}

// 0 = まだ決めていない、1 = 日本語、2 = 英語
static ENGLISH: AtomicU8 = AtomicU8::new(0);

/// 表示を英語にするか（初めて聞かれたときに OS の表示言語で決める）
pub fn english() -> bool {
    match ENGLISH.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let e = is_english_for(&display_language());
            set_english(e);
            e
        }
    }
}

/// 表示の言語を決め直す（試験・見本の再生用）
pub fn set_english(on: bool) {
    ENGLISH.store(if on { 2 } else { 1 }, Ordering::Relaxed);
}

/// 表示言語の言語コードから: 日本語なら日本語、ほかは英語
pub fn is_english_for(display_language: &str) -> bool {
    display_language != "ja"
}

/// 環境変数の値（`ja_JP.UTF-8` など）から言語コード 2 文字。`C`・`POSIX` は `en`
pub fn language_of(value: &str) -> String {
    if value == "C" || value == "POSIX" {
        return "en".into();
    }
    value.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_lowercase()
}

/// OS の表示言語（言語コード 2 文字）。`KANADE_LANG`（GUI から起こすと LANG が無い Mac 用）、`LC_ALL`・`LC_MESSAGES`・`LANG` の順に見る。
/// どれも無ければ、Windows は `GetUserDefaultUILanguage`、macOS は表示言語の順の先頭（`defaults read -g AppleLanguages`。1 回だけ聞く）、ほかは `en`
pub fn display_language() -> String {
    for k in ["KANADE_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(v) = std::env::var(k).ok().filter(|v| !v.is_empty()) {
            return language_of(&v);
        }
    }
    os_language().unwrap_or_else(|| "en".into())
}

#[cfg(windows)]
fn os_language() -> Option<String> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: 引数の無い Win32 の関数で、言語の ID を返すだけ
    let id = unsafe { GetUserDefaultUILanguage() };
    // 主な言語の ID（下位 10 ビット）。0x11 = LANG_JAPANESE
    Some(if id & 0x3ff == 0x11 { "ja" } else { "en" }.into())
}

#[cfg(target_os = "macos")]
fn os_language() -> Option<String> {
    static FIRST: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    FIRST
        .get_or_init(|| {
            let out = std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output().ok()?;
            first_apple_language(&String::from_utf8_lossy(&out.stdout))
        })
        .clone()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_language() -> Option<String> {
    None
}

/// `defaults` の出力（`(\n    "ja-JP",\n …\n)`）の先頭の言語コード
#[cfg(any(target_os = "macos", test))]
fn first_apple_language(out: &str) -> Option<String> {
    let first = out.lines().map(|l| l.trim().trim_matches(['(', ')', ',', '"'])).find(|l| !l.is_empty())?;
    Some(language_of(first))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(s: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = s;
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            out.insert(rest[i + 1..i + j].to_string());
            rest = &rest[i + j + 1..];
        }
        out
    }

    fn names(v: &Value) -> BTreeSet<String> {
        match v {
            Value::String(s) => placeholders(s),
            Value::Object(m) => m.values().filter_map(Value::as_str).flat_map(placeholders).collect(),
            _ => panic!("文でも形の組でもない: {v}"),
        }
    }

    #[test]
    fn apple_languages() {
        assert_eq!(first_apple_language("(\n    \"ja-JP\",\n    \"en-JP\"\n)\n").as_deref(), Some("ja"));
        assert_eq!(first_apple_language("(\n    en,\n    ja\n)\n").as_deref(), Some("en"));
        assert_eq!(first_apple_language(""), None);
    }

    /// en.json と ja.json の鍵と差し込みの名前が同じ。数で形を変える値は other を持ち、英語は one も持つ
    #[test]
    fn keys_match() {
        let en = table(true);
        let ja = table(false);
        assert_eq!(en.keys().collect::<Vec<_>>(), ja.keys().collect::<Vec<_>>(), "鍵が違う");
        for (k, e) in en {
            let j = &ja[k];
            assert_eq!(names(e), names(j), "差し込みの名前が違う: {k}");
            assert_eq!(e.is_object(), j.is_object(), "数の形の有無が違う: {k}");
            if let (Value::Object(e), Value::Object(j)) = (e, j) {
                assert!(e.contains_key("one") && e.contains_key("other"), "英語に one・other が無い: {k}");
                assert!(j.contains_key("other"), "日本語に other が無い: {k}");
                assert!(names(&Value::Object(e.clone())).contains("count"), "数の形なのに count が無い: {k}");
            }
        }
    }

    #[test]
    fn plural_and_args() {
        assert_eq!(text(true, "admin.input_log_deleted", &[("count", &1)]), "Deleted the input log (1 day)");
        assert_eq!(text(true, "admin.input_log_deleted", &[("count", &3)]), "Deleted the input log (3 days)");
        assert_eq!(text(false, "admin.input_log_deleted", &[("count", &1)]), "入力の記録を削除しました（1 日分）");
        assert_eq!(text(true, "admin.export_done", &[("path", &"/a b")]), "Exported to /a b");
        assert_eq!(text(false, "voice.listening", &[]), "🎤 聞いています");
    }

    #[test]
    fn language_follows_os() {
        assert!(!is_english_for("ja"));
        assert!(is_english_for("en"));
        assert!(is_english_for("de"));
        assert_eq!(language_of("ja_JP.UTF-8"), "ja");
        assert_eq!(language_of("C"), "en");
        assert_eq!(language_of("en-US"), "en");
    }
}
