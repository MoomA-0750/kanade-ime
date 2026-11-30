//! デスクトップの音声入力の部品（Kotlin の `core/voice`・`desktop/VoiceModels.kt` の写し）。入出力を持たない。
//! 正しい答えは Kotlin の記録（`testdata/voice`）。設計は docs/RUST-PHASE3B-DESIGN.md 5・7 章。
//! 文字は Java の `String` と同じ UTF-16 の単位で扱う（長さ・空白・数字の判定が Java と同じになるように）。

pub mod catalog;
pub mod commands;
pub mod earcon;
pub mod endpointer;
pub mod fillers;
pub mod jchar;
pub mod pause;
pub mod segmenter;
pub mod session;
pub mod signal;
pub mod spoken;

pub use commands::VoiceCommand;
pub use endpointer::{Event as EndpointEvent, VoiceEndpointer};
pub use pause::{PauseSplitter, Span};
pub use segmenter::{ContinuousSegmenter, SegEvent};
pub use session::{Scheduler, State as VoiceState, VoiceEvent, VoiceHost, VoiceService, VoiceSession};
