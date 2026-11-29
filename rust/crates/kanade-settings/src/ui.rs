//! 画面に出す文字の言語（設定の `ui_language`: auto・ja・en。Kotlin の `Ui`）。auto は表示言語が日本語なら日本語、ほかは英語

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn is_english(setting: &str, display_language: &str) -> bool {
    match setting {
        "ja" => false,
        "en" => true,
        _ => display_language != "ja",
    }
}

/// 表示言語（言語コード 2 文字）。`KANADE_LANG`、`LC_ALL`・`LC_MESSAGES`・`LANG` の順に見る。分からなければ `en`（Java の既定と同じ）。
/// Windows の表示言語の取得は未実装（環境変数が無ければ `en`）
pub fn display_language() -> String {
    for k in ["KANADE_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(v) = std::env::var(k).ok().filter(|v| !v.is_empty()) {
            if v == "C" || v == "POSIX" {
                return "en".into();
            }
            return v.chars().take_while(|c| c.is_ascii_alphabetic()).collect::<String>().to_lowercase();
        }
    }
    "en".into()
}

pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// 設定に合わせて言語を決める（`apply` から）
pub fn apply(setting: &str) {
    set_english(is_english(setting, &display_language()));
}

/// 今の言語の文を返す
pub fn t<'a>(ja: &'a str, en: &'a str) -> &'a str {
    if english() {
        en
    } else {
        ja
    }
}
