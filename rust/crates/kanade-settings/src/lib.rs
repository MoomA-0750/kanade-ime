//! デスクトップの設定・ユーザー辞書・スニペット・学習の保存（Kotlin の `DesktopStore`・`DesktopSettings`・`Ui`）。
//! 設定は Java の `Properties` の書式（人が編集する）。Android の書き出し（JSON）を読み書きする

pub mod properties;
pub mod settings;
pub mod store;
pub mod ui;

pub use settings::DesktopSettings;
pub use store::{default_dir, ImportResult, Store};
