//! 画面に出す文言と表示の言語（`kanade-strings` の再輸出。Kotlin の `Ui`）。
//! 表示の言語は OS に従う。設定の `ui_language` は互換のため読み書きするが、表示には使わない
pub use kanade_strings::{display_language, english, is_english_for, set_english, t, text, Arg};
