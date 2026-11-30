//! マイクの録音（cpal）。`MicStream` は作った録音のスレッドの上だけで使う（cpal の Stream は他のスレッドへ渡せない）。
//! 機器の呼び返しは輪のバッファに書くだけで、16kHz・モノラルへの変換と塊への切り出しは `read` を呼ぶ側のスレッドで行う

use crate::resample::Resampler;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SizedSample, Stream, StreamConfig};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// 認識に渡す標本化周波数
pub const TARGET_RATE: u32 = 16_000;
/// 呼び返しが積んだまま読まれない音の上限（秒）。超えたら古いほうを捨てる（読む側が固まったときに増え続けない）
const MAX_BACKLOG_SECONDS: usize = 5;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Ring {
    /// 機器の周波数・モノラルの標本
    samples: VecDeque<f32>,
    /// 機器が消えた・読めない（理由）
    gone: Option<String>,
}

type Shared = Arc<(Mutex<Ring>, Condvar)>;

pub enum MicRead {
    /// 16kHz・モノラル
    Chunk(Vec<f32>),
    /// 待った間に音が来なかった
    Idle,
    Gone(String),
}

pub struct MicStream {
    _stream: Stream,
    shared: Shared,
    resampler: Resampler,
    /// 機器の周波数・チャンネル数（記録用）
    pub device_rate: u32,
    pub channels: u16,
    pub device_name: String,
}

/// 16kHz に近いものを選び、無ければ機器の既定の設定を使う
fn choose_config(dev: &cpal::Device) -> Result<(StreamConfig, SampleFormat), String> {
    if let Ok(ranges) = dev.supported_input_configs() {
        let mut best: Option<cpal::SupportedStreamConfig> = None;
        for r in ranges {
            if r.min_sample_rate() <= TARGET_RATE && TARGET_RATE <= r.max_sample_rate() && matches!(r.sample_format(), SampleFormat::I16 | SampleFormat::F32) {
                let c = r.with_sample_rate(TARGET_RATE);
                // モノラルを優先
                if best.as_ref().map_or(true, |b| c.channels() < b.channels()) {
                    best = Some(c);
                }
            }
        }
        if let Some(b) = best {
            return Ok((b.config(), b.sample_format()));
        }
    }
    let d = dev.default_input_config().map_err(|e| format!("マイクの設定を読めない: {e}"))?;
    Ok((d.config(), d.sample_format()))
}

fn build<T: SizedSample + Send + 'static>(dev: &cpal::Device, cfg: StreamConfig, shared: &Shared, to_f32: fn(T) -> f32) -> Result<Stream, String> {
    let ch = cfg.channels.max(1) as usize;
    let cap = cfg.sample_rate as usize * MAX_BACKLOG_SECONDS;
    let data = shared.clone();
    let err = shared.clone();
    dev.build_input_stream(
        cfg,
        move |buf: &[T], _| {
            let mut g = lock(&data.0);
            for frame in buf.chunks(ch) {
                let sum: f32 = frame.iter().map(|s| to_f32(*s)).sum();
                g.samples.push_back(sum / frame.len() as f32);
            }
            while g.samples.len() > cap {
                g.samples.pop_front();
            }
            drop(g);
            data.1.notify_one();
        },
        move |e| {
            // 溢れ・経路の自動切り替え・優先度の拒否は続けて使える。それ以外は機器が消えたものとして閉じる
            if matches!(e.kind(), cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied) {
                return;
            }
            lock(&err.0).gone = Some(format!("{e}"));
            err.1.notify_one();
        },
        None,
    )
    .map_err(|e| format!("マイクを開けない: {e}"))
}

impl MicStream {
    /// 既定の入力機器を開いて録音を始める（開けなければ理由。許可が無い・機器が無い・使用中など）
    pub fn open() -> Result<MicStream, String> {
        let host = cpal::default_host();
        let dev = host.default_input_device().ok_or_else(|| "マイクが見つからない".to_string())?;
        let device_name = dev.to_string();
        let (cfg, fmt) = choose_config(&dev)?;
        let shared: Shared = Arc::new((Mutex::new(Ring::default()), Condvar::new()));
        let stream = match fmt {
            SampleFormat::F32 => build::<f32>(&dev, cfg, &shared, |s| s)?,
            SampleFormat::I16 => build::<i16>(&dev, cfg, &shared, |s| s as f32 / 32768.0)?,
            SampleFormat::U16 => build::<u16>(&dev, cfg, &shared, |s| (s as f32 - 32768.0) / 32768.0)?,
            SampleFormat::I32 => build::<i32>(&dev, cfg, &shared, |s| s as f32 / 2_147_483_648.0)?,
            other => return Err(format!("マイクの標本の形に対応していない: {other:?}")),
        };
        stream.play().map_err(|e| format!("録音を始められない: {e}"))?;
        Ok(MicStream { _stream: stream, shared, resampler: Resampler::new(cfg.sample_rate, TARGET_RATE), device_rate: cfg.sample_rate, channels: cfg.channels, device_name })
    }

    /// 来ている音を 16kHz にして返す。`wait` まで待って無ければ `Idle`
    pub fn read(&mut self, wait: Duration) -> MicRead {
        let raw: Vec<f32> = {
            let (m, cv) = &*self.shared;
            let mut g = lock(m);
            if g.samples.is_empty() && g.gone.is_none() {
                g = cv.wait_timeout(g, wait).unwrap_or_else(|e| e.into_inner()).0;
            }
            if g.samples.is_empty() {
                return match g.gone.clone() {
                    Some(e) => MicRead::Gone(e),
                    None => MicRead::Idle,
                };
            }
            g.samples.drain(..).collect()
        };
        let out = self.resampler.process(&raw);
        if out.is_empty() {
            MicRead::Idle
        } else {
            MicRead::Chunk(out)
        }
    }
}
