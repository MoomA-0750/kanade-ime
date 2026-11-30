//! デスクトップのエンジンの常駐プロセス（Kotlin の `SocketServer`・`Main`・`DesktopResources`）。docs/RUST-PHASE3A-DESIGN.md 2・3 章
//!
//! - `app`: 設定・辞書の読み直し・学習の保存・入力の記録の付け外し・設定の画面の頼みごと（`DesktopApp`）
//! - [`socket`]: AF_UNIX のソケットで待ち、つなぎごとに読みのスレッドと書きのスレッドを持つ
//! - [`resources`]: 辞書・zenz の場所と読み込み
//! - [`voice`] は音声入力（DesktopVoice。モデルの持ち方・作業のスレッド）
//! - [`modelguard`] は、ネイティブのモデルを開く前の形の検査と子プロセスでの試し読み（壊れたモデルで落ちない）

pub mod app;
pub mod modelguard;
pub mod resources;
pub mod socket;
pub mod voice;
mod desktop_voice;
#[cfg(feature = "audio")]
pub mod audio;
