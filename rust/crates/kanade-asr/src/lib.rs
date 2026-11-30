//! 音声認識の口（フェーズ 3b 手順 1）。
//!
//! `sherpa_sys` は sherpa-onnx 1.13.8 の `c-api.h` から bindgen で作った生の口（`scripts/gen-sherpa-sys.sh`）。
//! 共有ライブラリは実行時に開く（リンクしない）ので、このクレートは配布物が無くても組める。
//! `sherpa` はその安全な包み（Kotlin の `ReazonPartial`・`SherpaFinal` と同じ設定）。
//! `whisper` は native/whisper の C の口（`kw_*`）の包み（Kotlin の `WhisperModel`）。
pub mod sherpa;
#[allow(clippy::all)]
pub mod sherpa_sys;

pub use sherpa::{ModelKind, Sherpa, SherpaError, SherpaRecognizer};
pub mod whisper;
pub use whisper::{WhisperCancel, WhisperModel};
