//! Kanade の辞書の読み書き。形式は Kotlin の dictool が作るもの（kdic・kcon・ksym・kpos・reverse.kdic）をそのまま読む。
//! 大きいファイル（kdic・kcon）は mmap で読み、起動のときに展開しない。

pub mod bytes;
pub mod connection;
pub mod emoji;
pub mod learning;
pub mod ordered;
pub mod pos;
pub mod reverse;
pub mod snippets;
pub mod symbol;
pub mod system;
pub mod user;

pub use bytes::{Bytes, FormatError};
pub use connection::ConnectionMatrix;
pub use emoji::EmojiShortcodes;
pub use learning::LearningHistory;
pub use ordered::AccessOrderMap;
pub use pos::{Kind, PosTable};
pub use reverse::{Piece, ReverseDictionary};
pub use snippets::Snippets;
pub use symbol::SymbolTable;
pub use system::{write_kdic, SystemDictionary, WordEntry};
pub use user::{parse_pairs, UserDictionary};
