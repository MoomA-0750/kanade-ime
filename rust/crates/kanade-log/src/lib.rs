//! 入力の記録の書き手（Kotlin の `core/log`。docs/INPUT-LOG.md）。JSON は [`json`]、日ごとのファイルへの追記は [`InputLogWriter`]

pub mod json;
mod writer;

pub use json::encode_event;
pub use writer::{InputLogWriter, DAY_LIMIT, BATCH, QUEUE_SIZE};
pub use jiff::tz::TimeZone;
