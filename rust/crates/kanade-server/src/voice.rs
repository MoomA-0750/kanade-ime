//! デスクトップの音声入力（Kotlin の `DesktopVoice`・`VoiceModels`）。設計 docs/RUST-PHASE3B-DESIGN.md 6・7 章。
//!
//! この部分: 確定の文を作るモデル（whisper・sherpa）の読み込みと持ち方（言語ごとに 1 つ。選んだものが無ければ既定、それも無ければ `None`）

use kanade_asr::whisper::DEFAULT_PROMPT;
use kanade_asr::{ModelKind, Sherpa, SherpaRecognizer, WhisperModel};
use kanade_voice::catalog::{self, Kind, VoiceFinal};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// 確定の文を作るもの（読んだモデル 1 つ。Kotlin の `FinalRecognizer`）
pub trait FinalRecognizer: Send {
    fn transcribe(&mut self, pcm: &[f32]) -> Option<String>;
}

/// whisper（英語のときは、日本語の書き方を誘う既定の前置きを渡さない）
pub struct WhisperFinal {
    model: WhisperModel,
    english: bool,
}

impl FinalRecognizer for WhisperFinal {
    fn transcribe(&mut self, pcm: &[f32]) -> Option<String> {
        if self.english {
            self.model.transcribe(pcm, "en", "")
        } else {
            self.model.transcribe(pcm, "ja", DEFAULT_PROMPT)
        }
    }
}

/// sherpa-onnx のモデル（parakeet・ReazonSpeech・SenseVoice）。Kotlin の `SherpaFinal`
pub struct SherpaFinal {
    rec: SherpaRecognizer,
}

impl FinalRecognizer for SherpaFinal {
    fn transcribe(&mut self, pcm: &[f32]) -> Option<String> {
        if catalog::is_silent(pcm) {
            return None;
        }
        let text = catalog::tidy(&self.rec.recognize(pcm)?);
        (!text.is_empty()).then_some(text)
    }
}

/// どこからモデルとライブラリを読むか
#[derive(Clone)]
pub struct ModelPlaces {
    /// モデルの置き場所（%LOCALAPPDATA%\Kanade\data など）
    pub data: PathBuf,
    pub whisper_library: PathBuf,
    pub sherpa_library: PathBuf,
}

/// 読んだモデル（言語ごとに 1 つ）。作業のスレッドだけが持つ（別のスレッドから放さない）
pub struct Models {
    places: ModelPlaces,
    log: Log,
    loaded: HashMap<bool, (VoiceFinal, Box<dyn FinalRecognizer>)>,
    sherpa: Option<Sherpa>,
    /// 記録に出す、最後に読んだモデル
    pub last_model: Option<VoiceFinal>,
}

impl Models {
    pub fn new(places: ModelPlaces, log: Log) -> Models {
        Models { places, log, loaded: HashMap::new(), sherpa: None, last_model: None }
    }

    /// 確定の文を作るモデルを読む（Kotlin の `DesktopVoice.model`）。選んだものが入っていなければ既定のもの、それもなければ `None`。
    /// 英語と日本語を行き来しても読み直さないよう、読んだものは言語ごとに 1 つずつ持つ
    pub fn get(&mut self, english: bool, chosen: VoiceFinal) -> Option<&mut dyn FinalRecognizer> {
        let data = &self.places.data;
        let fallback = if english { VoiceFinal::default_english() } else { VoiceFinal::default_model() };
        let wanted = [chosen, fallback].into_iter().find(|m| m.is_ready(data))?;
        if self.loaded.get(&english).is_some_and(|(m, _)| *m == wanted) {
            return self.loaded.get_mut(&english).map(|(_, r)| &mut **r as &mut dyn FinalRecognizer);
        }
        // 同じ言語で別のモデルに替えたなら、前のものは放す
        self.loaded.remove(&english);
        let started = std::time::Instant::now();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8) as i32;
        let r = match self.open(wanted, english, threads) {
            Ok(r) => r,
            Err(e) => {
                (self.log)(&format!("{} を読めない: {e}", wanted.id));
                return None;
            }
        };
        (self.log)(&format!("{} を読んだ {}ms", wanted.id, started.elapsed().as_millis()));
        self.last_model = Some(wanted);
        self.loaded.insert(english, (wanted, r));
        self.loaded.get_mut(&english).map(|(_, r)| &mut **r as &mut dyn FinalRecognizer)
    }

    fn open(&mut self, m: VoiceFinal, english: bool, threads: i32) -> Result<Box<dyn FinalRecognizer>, String> {
        let p = self.places.data.join(m.path);
        let kind = match m.kind {
            Kind::Whisper => {
                let model = WhisperModel::open(&self.places.whisper_library, &p, threads)?;
                return Ok(Box::new(WhisperFinal { model, english }));
            }
            Kind::Transducer => ModelKind::Transducer,
            Kind::NemoTransducer => ModelKind::NemoTransducer,
            Kind::Nemo => ModelKind::NemoCtc,
            Kind::SenseVoice => ModelKind::SenseVoice,
        };
        if self.sherpa.is_none() {
            self.sherpa = Some(Sherpa::open(&self.places.sherpa_library).map_err(|e| e.to_string())?);
        }
        let rec = self.sherpa.as_ref().unwrap().recognizer(kind, &p, threads).map_err(|e| e.to_string())?;
        Ok(Box::new(SherpaFinal { rec }))
    }

    /// 使わなくなったので全部放す（5 分使わなかったとき。作業のスレッドから呼ぶ）
    pub fn unload(&mut self) {
        self.loaded.clear();
    }

    pub fn is_loaded(&self) -> bool {
        !self.loaded.is_empty()
    }
}
