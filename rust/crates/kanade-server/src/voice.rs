//! デスクトップの音声入力（Kotlin の `DesktopVoice`・`VoiceModels`）。設計 docs/RUST-PHASE3B-DESIGN.md 6・7 章。
//!
//! この部分: 確定の文を作るモデル（whisper・sherpa）の読み込みと持ち方（言語ごとに 1 つ。選んだものが無ければ既定、それも無ければ `None`）

use kanade_asr::whisper::DEFAULT_PROMPT;
use kanade_asr::{ModelKind, Sherpa, SherpaRecognizer, WhisperModel};
use crate::modelguard::{ModelGuard, ModelJob};
use kanade_voice::catalog::{self, Kind, VoiceFinal};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub use crate::desktop_voice::*;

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
    /// 開く前の形の検査と子での試し読み（serve。`None` なら確かめずに開く＝CLI・試験）
    pub guard: Option<Arc<ModelGuard>>,
}

impl ModelPlaces {
    /// 開いてよいか（`guard` が無ければいつでもよい）
    fn check(&self, job: ModelJob) -> Result<(), String> {
        self.guard.as_ref().map_or(Ok(()), |g| g.check(&job))
    }
}

/// 読んだモデル（言語ごとに 1 つ）。作業のスレッドだけが持つ（別のスレッドから放さない）
pub struct Models {
    places: ModelPlaces,
    log: Log,
    loaded: HashMap<bool, (VoiceFinal, Box<dyn FinalRecognizer>)>,
    sherpa: Option<Sherpa>,
    /// 開けなかったモデルと、そのときのファイルの更新時刻。入れ替わるまで試さない
    /// （壊れたモデルを選んでいると、認識のたびに既定のモデルを放して読み直すことになる）
    failed: HashMap<&'static str, Option<std::time::SystemTime>>,
    /// 記録に出す、最後に読んだモデル
    pub last_model: Option<VoiceFinal>,
}

impl Models {
    pub fn new(places: ModelPlaces, log: Log) -> Models {
        Models { places, log, loaded: HashMap::new(), sherpa: None, failed: HashMap::new(), last_model: None }
    }

    /// 確定の文を作るモデルを読む（Kotlin の `DesktopVoice.model`）。選んだものが入っていなければ既定のもの、それもなければ `None`。
    /// 英語と日本語を行き来しても読み直さないよう、読んだものは言語ごとに 1 つずつ持つ
    pub fn get(&mut self, english: bool, chosen: VoiceFinal) -> Option<&mut dyn FinalRecognizer> {
        let data = self.places.data.clone();
        let fallback = if english { VoiceFinal::default_english() } else { VoiceFinal::default_model() };
        let mut tried = None;
        // 選んだものが無い・壊れていれば既定のもの、それも無い・壊れていれば None（音声なしで動き続ける）
        for wanted in [chosen, fallback].into_iter().filter(|m| m.is_ready(&data)) {
            if tried == Some(wanted) {
                continue;
            }
            tried = Some(wanted);
            let stamp = std::fs::metadata(data.join(wanted.path)).and_then(|m| m.modified()).ok();
            if self.failed.get(wanted.id) == Some(&stamp) {
                continue;
            }
            if self.loaded.get(&english).is_some_and(|(m, _)| *m == wanted) {
                return self.loaded.get_mut(&english).map(|(_, r)| &mut **r as &mut dyn FinalRecognizer);
            }
            // 同じ言語で別のモデルに替えるなら、前のものは開く前に放す（メモリを 2 つ分使わない）
            self.loaded.remove(&english);
            let started = std::time::Instant::now();
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8) as i32;
            let r = match self.open(wanted, english, threads) {
                Ok(r) => r,
                Err(e) => {
                    (self.log)(&format!("{} を読めない: {e}", wanted.id));
                    self.failed.insert(wanted.id, stamp);
                    continue;
                }
            };
            (self.log)(&format!("{} を読んだ {}ms", wanted.id, started.elapsed().as_millis()));
            self.last_model = Some(wanted);
            self.loaded.insert(english, (wanted, r));
            return self.loaded.get_mut(&english).map(|(_, r)| &mut **r as &mut dyn FinalRecognizer);
        }
        None
    }

    fn open(&mut self, m: VoiceFinal, english: bool, threads: i32) -> Result<Box<dyn FinalRecognizer>, String> {
        let p = self.places.data.join(m.path);
        let kind = match m.kind {
            Kind::Whisper => {
                self.places.check(ModelJob::Whisper { library: self.places.whisper_library.clone(), model: p.clone() })?;
                let model = WhisperModel::open(&self.places.whisper_library, &p, threads)?;
                return Ok(Box::new(WhisperFinal { model, english }));
            }
            Kind::Transducer => ModelKind::Transducer,
            Kind::NemoTransducer => ModelKind::NemoTransducer,
            Kind::Nemo => ModelKind::NemoCtc,
            Kind::SenseVoice => ModelKind::SenseVoice,
        };
        let files = m.files.iter().map(|f| f.to_string()).collect();
        self.places.check(ModelJob::Sherpa { library: self.places.sherpa_library.clone(), kind, dir: p.clone(), files })?;
        if self.sherpa.is_none() {
            self.sherpa = Some(Sherpa::open(&self.places.sherpa_library).map_err(|e| e.to_string())?);
        }
        let rec = self.sherpa.as_ref().unwrap().recognizer(kind, &p, threads).map_err(|e| e.to_string())?;
        Ok(Box::new(SherpaFinal { rec }))
    }

    /// 使わなくなったので全部放す（使わない時間が続いたとき。作業のスレッドから呼ぶ）
    pub fn unload(&mut self) {
        self.loaded.clear();
    }

    pub fn is_loaded(&self) -> bool {
        !self.loaded.is_empty()
    }

    /// 読んであれば使う（読まない。途中の文字のスレッド用。V7）。読んだモデルも返す
    pub fn loaded_mut(&mut self, english: bool) -> Option<(VoiceFinal, &mut dyn FinalRecognizer)> {
        self.loaded.get_mut(&english).map(|(m, r)| (*m, &mut **r as &mut dyn FinalRecognizer))
    }
}

impl Slots for Models {
    fn get(&mut self, english: bool, chosen: VoiceFinal) -> Option<&mut dyn FinalRecognizer> {
        Models::get(self, english, chosen)
    }
    fn loaded(&mut self, english: bool) -> Option<(VoiceFinal, &mut dyn FinalRecognizer)> {
        self.loaded_mut(english)
    }
    fn unload(&mut self) {
        Models::unload(self)
    }
    fn is_loaded(&self) -> bool {
        Models::is_loaded(self)
    }
    fn last_model(&self) -> Option<VoiceFinal> {
        self.last_model
    }
}

/// 途中の文字の ReazonSpeech（Kotlin の `ReazonPartial`）。最初に使うときに読み、読めなければ以後は試さない
pub struct ReazonPartial {
    dir: PathBuf,
    library: PathBuf,
    guard: Option<Arc<ModelGuard>>,
    log: Log,
    rec: Option<SherpaRecognizer>,
    failed: bool,
}

impl ReazonPartial {
    pub fn new(dir: PathBuf, library: PathBuf, log: Log) -> ReazonPartial {
        ReazonPartial { dir, library, guard: None, log, rec: None, failed: false }
    }

    /// 開く前に形の検査と子での試し読みをする
    pub fn with_guard(mut self, guard: Option<Arc<ModelGuard>>) -> ReazonPartial {
        self.guard = guard;
        self
    }
}

impl PartialRecognizer for ReazonPartial {
    fn is_ready(&self) -> bool {
        catalog::REAZON_FILES.iter().all(|f| self.dir.join(f).exists())
    }

    fn recognize(&mut self, pcm: &[f32]) -> Option<String> {
        if self.rec.is_none() {
            if self.failed || !self.is_ready() {
                return None;
            }
            let started = std::time::Instant::now();
            let job = ModelJob::Sherpa {
                library: self.library.clone(),
                kind: ModelKind::Transducer,
                dir: self.dir.clone(),
                files: catalog::REAZON_FILES.iter().map(|f| f.to_string()).collect(),
            };
            let opened = self
                .guard
                .as_ref()
                .map_or(Ok(()), |g| g.check(&job))
                .and_then(|()| Sherpa::open(&self.library).map_err(|e| e.to_string()))
                .and_then(|s| s.recognizer(ModelKind::Transducer, &self.dir, 4).map_err(|e| e.to_string()));
            match opened {
                Ok(r) => {
                    (self.log)(&format!("ReazonSpeech を読んだ {}ms", started.elapsed().as_millis()));
                    self.rec = Some(r);
                }
                Err(e) => {
                    (self.log)(&format!("ReazonSpeech を読めない: {e}"));
                    self.failed = true;
                    return None;
                }
            }
        }
        self.rec.as_ref()?.recognize(pcm)
    }
}


/// 本物の部品で DesktopVoice を作るときの材料（モデルの場所・ReazonSpeech・マイクの代わり）。
/// マイクは `KANADE_VOICE_STREAM_WAV` があればその wav を実時間で流し、無ければ「開けない口」（cpal の録音は手順 5 の `audio`）
pub fn desktop_parts(places: ModelPlaces, log: Log, input: Option<Box<dyn AudioInput>>) -> VoiceParts {
    let input = input.unwrap_or_else(|| match std::env::var_os("KANADE_VOICE_STREAM_WAV").map(PathBuf::from).filter(|p| p.exists()) {
        Some(p) => Box::new(WavInput::new(p, false)),
        None => Box::new(NoMic),
    });
    let partial = ReazonPartial::new(places.data.join("reazonspeech"), places.sherpa_library.clone(), log.clone()).with_guard(places.guard.clone());
    VoiceParts {
        input,
        data: places.data.clone(),
        slots: Box::new(Models::new(places, log.clone())),
        partial: Box::new(partial),
        log,
        config: VoiceConfig::default(),
        hold_wav: std::env::var_os("KANADE_VOICE_WAV").map(PathBuf::from),
    }
}

/// host に DesktopVoice を付ける（Kotlin は必ず付ける。V9: 起動時に 1 回だけ）。取っ手は終わりに `close` する
pub fn attach(host: &Arc<kanade_host::Host>, parts: VoiceParts) -> std::io::Result<DesktopVoice> {
    let sink: Arc<dyn VoiceSink> = host.clone();
    let weak = Arc::downgrade(&sink);
    drop(sink);
    let (voice, service, scheduler) = DesktopVoice::start(weak, parts)?;
    host.set_voice(service, scheduler);
    Ok(voice)
}
