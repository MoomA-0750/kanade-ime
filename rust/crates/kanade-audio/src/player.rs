//! 効果音を鳴らす（cpal）。専用のスレッド 1 本が順に鳴らす。機器の標本化周波数に合わせて変換する。
//! 失敗は `log` に出すだけ（効果音が鳴らなくても入力は止めない）。macOS は「ユーザインターフェイスのサウンドエフェクトを再生」が切ってあれば鳴らさない

use crate::resample::resample_all;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

pub struct Player {
    tx: Sender<(Vec<i16>, u32)>,
    /// 設定の voice_sounds
    pub enabled: Arc<AtomicBool>,
}

impl Player {
    pub fn new(log: Log) -> std::io::Result<Player> {
        let (tx, rx) = channel::<(Vec<i16>, u32)>();
        let enabled = Arc::new(AtomicBool::new(true));
        let en = enabled.clone();
        std::thread::Builder::new().name("earcon".into()).spawn(move || {
            let mut ui_sounds: Option<(Instant, bool)> = None;
            while let Ok((pcm, rate)) = rx.recv() {
                if !en.load(Ordering::SeqCst) || !mac_ui_sounds_on(&mut ui_sounds) {
                    continue;
                }
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play_blocking(&pcm, rate)));
                match r {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => log(&format!("効果音を鳴らせない: {e}")),
                    Err(_) => log("効果音を鳴らせない: 落ちた"),
                }
            }
        })?;
        Ok(Player { tx, enabled })
    }

    /// 鳴らす頼みを積む（待たない）。`rate` は `pcm` の標本化周波数
    pub fn play(&self, pcm: Vec<i16>, rate: u32) {
        if self.enabled.load(Ordering::SeqCst) {
            let _ = self.tx.send((pcm, rate));
        }
    }
}

#[cfg(target_os = "macos")]
fn mac_ui_sounds_on(cache: &mut Option<(Instant, bool)>) -> bool {
    if let Some((at, on)) = cache {
        if at.elapsed() < Duration::from_secs(10) {
            return *on;
        }
    }
    let on = std::process::Command::new("/usr/bin/defaults")
        .args(["read", "-g", "com.apple.sound.uiaudio.enabled"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() != "0")
        .unwrap_or(true);
    *cache = Some((Instant::now(), on));
    on
}

#[cfg(not(target_os = "macos"))]
fn mac_ui_sounds_on(_: &mut Option<(Instant, bool)>) -> bool {
    true
}

fn play_blocking(pcm: &[i16], rate: u32) -> Result<(), String> {
    let host = cpal::default_host();
    let dev = host.default_output_device().ok_or("出力の機器が見つからない")?;
    let supported = dev.default_output_config().map_err(|e| format!("出力の設定を読めない: {e}"))?;
    let cfg = supported.config();
    let src: Vec<f32> = pcm.iter().map(|&s| s as f32 / 32768.0).collect();
    let data = Arc::new(resample_all(&src, rate, cfg.sample_rate));
    let at = Arc::new(Mutex::new(0usize));
    let done = Arc::new(AtomicBool::new(false));
    let stream: Stream = match supported.sample_format() {
        SampleFormat::F32 => out::<f32>(&dev, cfg, &data, &at, &done, |v| v)?,
        SampleFormat::I16 => out::<i16>(&dev, cfg, &data, &at, &done, |v| (v * 32767.0) as i16)?,
        SampleFormat::U16 => out::<u16>(&dev, cfg, &data, &at, &done, |v| ((v * 32767.0) + 32768.0) as u16)?,
        other => return Err(format!("出力の標本の形に対応していない: {other:?}")),
    };
    stream.play().map_err(|e| format!("再生を始められない: {e}"))?;
    let limit = Instant::now() + Duration::from_secs_f64(data.len() as f64 / cfg.sample_rate as f64 + 1.0);
    while !done.load(Ordering::SeqCst) && Instant::now() < limit {
        std::thread::sleep(Duration::from_millis(20));
    }
    // 末尾が途切れないよう、機器の側の溜まりが出るのを少し待つ
    std::thread::sleep(Duration::from_millis(80));
    Ok(())
}

fn out<T: cpal::SizedSample + Send + 'static>(
    dev: &cpal::Device,
    cfg: cpal::StreamConfig,
    data: &Arc<Vec<f32>>,
    at: &Arc<Mutex<usize>>,
    done: &Arc<AtomicBool>,
    conv: fn(f32) -> T,
) -> Result<Stream, String> {
    let ch = cfg.channels.max(1) as usize;
    let (data, at, done) = (data.clone(), at.clone(), done.clone());
    dev.build_output_stream(
        cfg,
        move |buf: &mut [T], _| {
            let mut pos = at.lock().unwrap_or_else(|e| e.into_inner());
            for frame in buf.chunks_mut(ch) {
                let v = data.get(*pos).copied().unwrap_or(0.0);
                if *pos >= data.len() {
                    done.store(true, Ordering::SeqCst);
                }
                *pos += 1;
                for s in frame {
                    *s = conv(v);
                }
            }
        },
        |_| {},
        None,
    )
    .map_err(|e| format!("再生を開けない: {e}"))
}
