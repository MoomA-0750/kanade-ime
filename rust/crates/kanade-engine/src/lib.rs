//! Kanade の入力エンジン（Kotlin の `InputEngine` の写し）。docs/RUST-PHASE2-DESIGN.md
//!
//! - キーの入力（[`KeyInput`]）から IME の命令（[`ImeCommand`]）を作る。言語モデルは持たず、
//!   並べ替えの依頼を命令で出して、答えを [`Engine::on_reranked`]・[`Engine::on_predictions_ranked`] で受ける
//! - 時計は持たない。状態を変える呼び出しに `now_ms`（エポックからの壁時計のミリ秒）を渡す（入力の記録の欄だけで使う）
//! - 文字列は UTF-16 の単位

pub mod app_rules;
mod convert;
pub mod dict_source;
mod emoji;
pub mod engine;
pub mod fake;
pub mod log;
mod predict;
mod reconvert;
pub mod types;

pub use app_rules::{parse_app_rules, AppRule, AppStart};
pub use engine::{Engine, Source, MAX_CONTEXT};
pub use reconvert::has_japanese_text;
pub use dict_source::{DateCandidates, DateTime, DictSource, EnglishSpelling};
pub use fake::FakeSource;
pub use log::{looks_like_secret, FieldKind, InputEvent, LogField, LogValue};
pub use types::*;
