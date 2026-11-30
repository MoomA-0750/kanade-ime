//! デスクトップの入力のホスト（Kotlin の `EngineHost`・`Protocol`・`WinKeyMapper` の写し）。docs/RUST-PHASE3A-DESIGN.md
//!
//! - [`protocol`]: つなぎの行の形（タブ区切り・逃がし）と、ソケットから行を切り出す決まり（Java の `readLine`）
//! - [`winkey`]: Windows の仮想キーから [`kanade_engine::KeyInput`] への写し
//! - [`host`]: つなぎから届く行を処理して返事の行を作る。エンジンは 1 つの錠の中
//! - [`jobs`]: 並べ替えの依頼の受け箱と作業のスレッド（中断の決まり R1〜R7）

pub mod host;
pub mod jobs;
pub mod protocol;
pub mod state;
pub mod voice;
pub mod winkey;

pub use host::{Client, Host};
pub use state::{Core, EarconSink, HostState};
pub use winkey::{KeyStyle, WinKey, WinKeyMapper, WinToggle};
