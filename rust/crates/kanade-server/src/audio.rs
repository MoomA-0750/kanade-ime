//! マイクの録音と効果音を DesktopVoice・host につなぐ（feature `audio`。部品は kanade-audio）

use crate::desktop_voice::{AudioInput, AudioSource, Read};
use kanade_audio::mic::{MicRead, MicStream};
use kanade_audio::player::{Log, Player};
use kanade_host::EarconSink;
use kanade_voice::earcon::{self, Kind};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

/// 既定のマイク。開くのは録音の回ごと（録音のスレッドの上）、閉じるのは Drop（マイクの表示が消える）
pub struct CpalInput {
    log: Log,
}

impl CpalInput {
    pub fn new(log: Log) -> CpalInput {
        CpalInput { log }
    }
}

struct CpalSource(MicStream);

impl AudioSource for CpalSource {
    fn read(&mut self) -> Read {
        match self.0.read(Duration::from_millis(100)) {
            MicRead::Chunk(c) => Read::Chunk(c),
            MicRead::Idle => Read::Idle,
            MicRead::Gone(e) => Read::Gone(e),
        }
    }
}

impl AudioInput for CpalInput {
    fn open(&mut self) -> Result<Box<dyn AudioSource>, String> {
        let m = MicStream::open()?;
        (self.log)(&format!("マイクを開いた: {}（{}Hz・{}ch）", m.device_name, m.device_rate, m.channels));
        Ok(Box::new(CpalSource(m)))
    }
}

/// 録音の口。試験用の `KANADE_VOICE_STREAM_WAV` があればそちらを使うので `None`（`desktop_parts` が wav を作る）
pub fn default_input(log: Log) -> Option<Box<dyn AudioInput>> {
    match std::env::var_os("KANADE_VOICE_STREAM_WAV").map(PathBuf::from).filter(|p| p.exists()) {
        Some(_) => None,
        None => Some(Box::new(CpalInput::new(log))),
    }
}

/// 効果音の口と、設定の voice_sounds で入り切りする旗（旗は `DesktopApp::set_earcon_switch` へ）。
/// 音は先に合成しておく（host の錠の中で呼ばれるので重い計算をしない）
pub fn earcon_sink(log: Log) -> std::io::Result<(EarconSink, Arc<AtomicBool>)> {
    let player = Arc::new(Player::new(log)?);
    let tables: Vec<(Kind, Vec<i16>)> = Kind::ALL.iter().map(|&k| (k, earcon::pcm(k, 0.0))).collect();
    let enabled = player.enabled.clone();
    let sink: EarconSink = Arc::new(move |kind| {
        if let Some((_, pcm)) = tables.iter().find(|(k, _)| *k == kind) {
            player.play(pcm.clone(), earcon::SAMPLE_RATE);
        }
    });
    Ok((sink, enabled))
}
