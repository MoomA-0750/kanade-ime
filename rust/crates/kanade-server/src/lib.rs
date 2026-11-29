//! デスクトップのエンジンの常駐プロセス（Kotlin の `SocketServer`・`Main`・`DesktopResources`）。docs/RUST-PHASE3A-DESIGN.md 2・3 章
//!
//! - [`socket`]: AF_UNIX のソケットで待ち、つなぎごとに読みのスレッドと書きのスレッドを持つ
//! - [`resources`]: 辞書・zenz の場所と読み込み

pub mod resources;
pub mod socket;
