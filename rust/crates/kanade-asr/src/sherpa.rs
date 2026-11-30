//! sherpa-onnx のオフライン認識器の安全な包み。Kotlin の `ReazonPartial`・`SherpaFinal`（desktop）と同じ設定:
//! 前後 0.5 秒の無音・greedy_search・特徴 16kHz/80 次元。
//!
//! 版は 1.13.8 に固定（`SherpaOnnxOfflineRecognizerConfig` の並びが `sherpa_sys` と一致すること）。

use crate::sherpa_sys as sys;
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 使う版（`SherpaOnnxGetVersionStr` がこれでなければ開かない。構造体の並びは版で変わる）
pub const VERSION: &str = "1.13.8";

pub const SAMPLE_RATE: i32 = 16000;
/// 音声がいきなり始まると前を落とすことがあるので、前後に足す無音（0.5 秒）
pub const PAD: usize = 8000;

#[derive(Debug)]
pub enum SherpaError {
    Load(String),
    Missing(String),
    Create,
}
impl std::fmt::Display for SherpaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SherpaError::Load(e) => write!(f, "sherpa-onnx の共有ライブラリを開けない: {e}"),
            SherpaError::Missing(p) => write!(f, "モデルのファイルが無い: {p}"),
            SherpaError::Create => write!(f, "認識器を作れなかった（モデルの中身か版を確かめる）"),
        }
    }
}
impl std::error::Error for SherpaError {}

/// モデルの種類（desktop の `VoiceFinal.Kind` のうち sherpa のもの。ファイル名も Kotlin と同じ）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelKind {
    /// ReazonSpeech（k2 zipformer の transducer。`*-epoch-35-avg-1.int8.onnx`）
    Transducer,
    /// parakeet-v3（nemo_transducer。`encoder|decoder|joiner.int8.onnx`）
    NemoTransducer,
    /// parakeet-ja（nemo の CTC。`model.int8.onnx`）
    NemoCtc,
    /// SenseVoice（`model.int8.onnx`、language=ja、ITN あり）
    SenseVoice,
}

/// 開いた共有ライブラリ（認識器どうしで共有する）。一度開いたら閉じない（zenz・whisper と同じ。onnxruntime を外すと落ちうる）
#[derive(Clone, Copy)]
pub struct Sherpa {
    lib: &'static sys::SherpaOnnxLib,
}

static LOADED: Mutex<Option<(&'static Path, &'static sys::SherpaOnnxLib)>> = Mutex::new(None);

/// 共有ライブラリを開く。Windows は依存する onnxruntime.dll を同じフォルダから探す（System32 の別の版を拾わない）
fn load_library(path: &Path) -> Result<libloading::Library, libloading::Error> {
    #[cfg(windows)]
    {
        use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR};
        // SAFETY: 初期化は sherpa-onnx の全体の状態を作るだけ
        unsafe { Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }.map(Into::into)
    }
    #[cfg(not(windows))]
    {
        // SAFETY: 同上
        unsafe { libloading::Library::new(path) }
    }
}

impl Sherpa {
    /// `libsherpa-onnx-c-api.{so,dylib}`（onnxruntime は同じフォルダ。RPATH か `LD_LIBRARY_PATH` で見つかること）を開く。
    /// 2 回目からは開いたものを返す（別のパスなら誤り）。使う関数が欠けている・版が [`VERSION`] でなければ誤り
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SherpaError> {
        let path = path.as_ref();
        let mut slot = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((p, lib)) = *slot {
            if p != path {
                return Err(SherpaError::Load(format!("{} を開いている（{} は開けない）", p.display(), path.display())));
            }
            return Ok(Sherpa { lib });
        }
        let library = load_library(path).map_err(|e| SherpaError::Load(e.to_string()))?;
        // SAFETY: 使う関数が全部あることを from_library が確かめる（--dynamic-link-require-all）。型は c-api.h から作った
        let lib = unsafe { sys::SherpaOnnxLib::from_library(library) }.map_err(|e| SherpaError::Load(e.to_string()))?;
        // SAFETY: 引数のない関数。返る文字列は静的
        let v = unsafe {
            let p = lib.SherpaOnnxGetVersionStr();
            if p.is_null() {
                String::new()
            } else {
                cstr_lossy(p)
            }
        };
        if v != VERSION {
            // 並びの違う構造体を渡さないよう、使わずに閉じる（まだ何も作っていない）
            return Err(SherpaError::Load(format!("版が違う: {v}（期待は {VERSION}）")));
        }
        let lib: &'static sys::SherpaOnnxLib = Box::leak(Box::new(lib));
        let p: &'static Path = Box::leak(PathBuf::from(path).into_boxed_path());
        *slot = Some((p, lib));
        Ok(Sherpa { lib })
    }

    pub fn recognizer(
        &self,
        kind: ModelKind,
        dir: &Path,
        threads: i32,
    ) -> Result<SherpaRecognizer, SherpaError> {
        let file = |n: &str| -> Result<CString, SherpaError> {
            let p = dir.join(n);
            if !p.is_file() {
                return Err(SherpaError::Missing(p.display().to_string()));
            }
            CString::new(p.to_string_lossy().as_bytes()).map_err(|_| SherpaError::Missing(n.into()))
        };
        let lit = |s: &str| CString::new(s).unwrap();
        let tokens = file("tokens.txt")?;
        let greedy = lit("greedy_search");
        let mut keep: Vec<CString> = Vec::new();
        // SAFETY: 全部 0 / null で始め、要る欄だけ入れる（C の `memset(&c, 0, sizeof c)` と同じ。C 側は null を未設定とみなす）。
        // ポインタの指す CString は `rec` を作り終えるまで生きている（`keep` と束縛）
        let mut c: sys::SherpaOnnxOfflineRecognizerConfig = unsafe { std::mem::zeroed() };
        c.feat_config.sample_rate = SAMPLE_RATE;
        c.feat_config.feature_dim = 80;
        c.model_config.tokens = tokens.as_ptr();
        c.model_config.num_threads = threads;
        c.decoding_method = greedy.as_ptr();
        let model_type;
        match kind {
            ModelKind::Transducer | ModelKind::NemoTransducer => {
                let (e, d, j, t) = if kind == ModelKind::Transducer {
                    (
                        "encoder-epoch-35-avg-1.int8.onnx",
                        "decoder-epoch-35-avg-1.int8.onnx",
                        "joiner-epoch-35-avg-1.int8.onnx",
                        "transducer",
                    )
                } else {
                    (
                        "encoder.int8.onnx",
                        "decoder.int8.onnx",
                        "joiner.int8.onnx",
                        "nemo_transducer",
                    )
                };
                keep.push(file(e)?);
                keep.push(file(d)?);
                keep.push(file(j)?);
                c.model_config.transducer.encoder = keep[0].as_ptr();
                c.model_config.transducer.decoder = keep[1].as_ptr();
                c.model_config.transducer.joiner = keep[2].as_ptr();
                model_type = lit(t);
                c.model_config.model_type = model_type.as_ptr();
            }
            ModelKind::NemoCtc => {
                keep.push(file("model.int8.onnx")?);
                c.model_config.nemo_ctc.model = keep[0].as_ptr();
            }
            ModelKind::SenseVoice => {
                keep.push(file("model.int8.onnx")?);
                keep.push(lit("ja"));
                c.model_config.sense_voice.model = keep[0].as_ptr();
                c.model_config.sense_voice.language = keep[1].as_ptr();
                c.model_config.sense_voice.use_itn = 1;
            }
        }
        // SAFETY: c の指す文字列はここまで生きている
        let rec = unsafe { self.lib.SherpaOnnxCreateOfflineRecognizer(&c) };
        if rec.is_null() {
            return Err(SherpaError::Create);
        }
        Ok(SherpaRecognizer {
            lib: self.lib,
            rec: Mutex::new(RecPtr(rec)),
        })
    }
}

struct RecPtr(*const sys::SherpaOnnxOfflineRecognizer);
// SAFETY: 認識器は `Mutex` の中でしか触らない（Kotlin の `@Synchronized` と同じ）
unsafe impl Send for RecPtr {}

/// 認識器。`recognize` は錠で 1 つずつ（Kotlin の `@Synchronized`）。Drop で解放する
pub struct SherpaRecognizer {
    lib: &'static sys::SherpaOnnxLib,
    rec: Mutex<RecPtr>,
}

impl SherpaRecognizer {
    /// 16kHz・[-1,1] の PCM を文字にする。前後 0.5 秒の無音を足し、結果を trim する。空なら `None`（Kotlin の `takeIf { isNotEmpty }`）
    pub fn recognize(&self, pcm: &[f32]) -> Option<String> {
        let mut padded = vec![0f32; pcm.len() + 2 * PAD];
        padded[PAD..PAD + pcm.len()].copy_from_slice(pcm);
        let g = self.rec.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: g.0 は Drop まで有効。stream・結果は使い終えて解放する
        let text = unsafe {
            let s = self.lib.SherpaOnnxCreateOfflineStream(g.0);
            if s.is_null() {
                return None;
            }
            self.lib.SherpaOnnxAcceptWaveformOffline(
                s,
                SAMPLE_RATE,
                padded.as_ptr(),
                padded.len() as i32,
            );
            self.lib.SherpaOnnxDecodeOfflineStream(g.0, s);
            let r = self.lib.SherpaOnnxGetOfflineStreamResult(s);
            let text = if r.is_null() || (*r).text.is_null() {
                String::new()
            } else {
                cstr_lossy((*r).text)
            };
            if !r.is_null() {
                self.lib.SherpaOnnxDestroyOfflineRecognizerResult(r);
            }
            self.lib.SherpaOnnxDestroyOfflineStream(s);
            text
        };
        let t = text.trim();
        (!t.is_empty()).then(|| t.to_string())
    }
}

unsafe fn cstr_lossy(p: *const c_char) -> String {
    CStr::from_ptr(p).to_string_lossy().into_owned()
}

impl Drop for SherpaRecognizer {
    fn drop(&mut self) {
        let g = self.rec.get_mut().unwrap_or_else(|e| e.into_inner());
        // SAFETY: 最後の 1 回
        unsafe { self.lib.SherpaOnnxDestroyOfflineRecognizer(g.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1.13.8 の c-api.h を gcc の offsetof/sizeof で測った値（宿題 (5)）。bindgen の作り直しで版が変わると落ちる
    #[test]
    fn config_layout_matches_1_13_8() {
        assert_eq!(
            std::mem::size_of::<sys::SherpaOnnxOfflineRecognizerConfig>(),
            608
        );
        assert_eq!(
            std::mem::offset_of!(sys::SherpaOnnxOfflineRecognizerConfig, model_config),
            8
        );
        assert_eq!(
            std::mem::offset_of!(sys::SherpaOnnxOfflineRecognizerConfig, decoding_method),
            528
        );
        assert_eq!(
            std::mem::offset_of!(sys::SherpaOnnxOfflineModelConfig, tokens),
            96
        );
        assert_eq!(
            std::mem::offset_of!(sys::SherpaOnnxOfflineModelConfig, num_threads),
            104
        );
        assert_eq!(
            std::mem::offset_of!(sys::SherpaOnnxOfflineModelConfig, model_type),
            120
        );
        // 使う欄（gcc の offsetof で測った値。CR①）
        assert_eq!(std::mem::offset_of!(sys::SherpaOnnxOfflineModelConfig, transducer), 0);
        assert_eq!(std::mem::offset_of!(sys::SherpaOnnxOfflineModelConfig, nemo_ctc), 32);
        assert_eq!(std::mem::offset_of!(sys::SherpaOnnxOfflineModelConfig, sense_voice), 152);
        assert_eq!(std::mem::size_of::<sys::SherpaOnnxOfflineModelConfig>(), 504);
    }

    /// sherpa でない共有ライブラリは、使う関数が欠けているので開く時点で誤り（呼んだときに panic しない。CR①）
    #[cfg(target_os = "linux")]
    #[test]
    fn other_library_is_an_error() {
        let libc = ["/lib64/libc.so.6", "/lib/x86_64-linux-gnu/libc.so.6", "/usr/lib/libc.so.6"].into_iter().find(|p| Path::new(p).exists());
        let Some(libc) = libc else { return };
        assert!(matches!(Sherpa::open(libc), Err(SherpaError::Load(_))));
    }

    #[test]
    fn missing_library_is_an_error() {
        assert!(matches!(
            Sherpa::open("/nonexistent/libsherpa.so"),
            Err(SherpaError::Load(_))
        ));
    }
}
