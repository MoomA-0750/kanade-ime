//! 音声入力の効果音（Kotlin の `VoiceEarcon`）。ファイルを持たず合成する。Web Audio の式のとおり。
//! 各音: 立ち上がり 1ms、減衰（−60dB までの ms）、帯域 120Hz〜lowpass、大きさ −16dB。48kHz のとき Kotlin と同じ（`sin`・`exp` の最後の桁の差で標本が 1 ずれうる）

use std::f64::consts::PI;

pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 一回押しで認識を始めた
    StartTap,
    /// 長押しで認識を始めた
    StartHold,
    /// 認識が終わり、文字が入った
    DoneText,
    /// 認識が終わったが、文字がなかった
    DoneEmpty,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::StartTap, Kind::StartHold, Kind::DoneText, Kind::DoneEmpty];

    /// 見本の名前（`earcon-{name}.s16`）
    pub fn name(self) -> &'static str {
        match self {
            Kind::StartTap => "start_tap",
            Kind::StartHold => "start_hold",
            Kind::DoneText => "done_text",
            Kind::DoneEmpty => "done_empty",
        }
    }
}

struct Voice {
    f: f64,
    notes: &'static [f64],
    gap: f64,
    decay_ms: f64,
    lowpass: f64,
}

const ATTACK_MS: f64 = 1.0;
const HIGHPASS: f64 = 120.0;
const VOL_DB: f64 = -16.0;
/// マリンバ
const PARTIALS: [(f64, f64); 3] = [(1.0, 1.0), (3.93, 0.28), (9.2, 0.06)];

fn voice(kind: Kind) -> Voice {
    match kind {
        Kind::StartTap => Voice { f: 523.0, notes: &[0.0], gap: 0.101, decay_ms: 304.0, lowpass: 5720.0 },
        Kind::StartHold => Voice { f: 523.0, notes: &[0.0], gap: 0.101, decay_ms: 513.0, lowpass: 5720.0 },
        Kind::DoneText => Voice { f: 523.0, notes: &[6.8], gap: 0.083, decay_ms: 602.0, lowpass: 5743.0 },
        Kind::DoneEmpty => Voice { f: 523.0, notes: &[0.0, -6.8], gap: 0.083, decay_ms: 304.0, lowpass: 5743.0 },
    }
}

/// 16bit・モノラル・[`SAMPLE_RATE`] の PCM。`cents` は音程のずらし（試験用。0 ならそのまま）
pub fn pcm(kind: Kind, cents: f64) -> Vec<i16> {
    let sr = SAMPLE_RATE as f64;
    let v = voice(kind);
    let attack = ATTACK_MS / 1000.0;
    let decay = v.decay_ms / 1000.0;
    // 立ち上がり＋減衰（−60dB）で切る。最後の 8ms で 0 へ
    let note_seconds = attack + decay + 0.008;
    let total = (((v.notes.len() - 1) as f64 * v.gap + note_seconds) * sr) as usize + 1;
    let mut mix = vec![0.0f64; total];
    let sum: f64 = PARTIALS.iter().map(|p| p.1).sum();
    for (i, semi) in v.notes.iter().enumerate() {
        let start = (i as f64 * v.gap * sr) as usize;
        let f = v.f * 2.0f64.powf((semi * 100.0 + cents) / 1200.0);
        let n = (note_seconds * sr) as usize;
        for (k, (ratio, amp)) in PARTIALS.iter().enumerate() {
            let tau = (if k == 0 { decay } else { decay / (1.0 + 0.7 * k as f64) }) / 6.9;
            for j in 0..n {
                let t = j as f64 / sr;
                // 立ち上がり attack 秒で 1 へ、そのあと指数で減る
                let env = if t < attack { t / attack } else { (-(t - attack) / tau).exp() };
                let fade = ((n - j) as f64 / (0.008 * sr)).min(1.0);
                mix[start + j] += amp / sum * env * fade * (2.0 * PI * f * ratio * t).sin();
            }
        }
    }
    let mut hp = Biquad::highpass(HIGHPASS);
    let mut lp = Biquad::lowpass(v.lowpass);
    let gain = 10.0f64.powf(VOL_DB / 20.0);
    mix.iter().map(|&x| (lp.run(hp.run(x)) * gain * 32767.0) as i32 as i64).map(|x| x.clamp(-32768, 32767) as i16).collect()
}

/// Web Audio の BiquadFilterNode（Q は 0.7 dB）と同じ 2 次フィルター
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn new(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Biquad { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }

    fn parts(hz: f64) -> (f64, f64) {
        let w = 2.0 * PI * hz / SAMPLE_RATE as f64;
        (w.cos(), w.sin() / (2.0 * 10.0f64.powf(0.7 / 20.0)))
    }

    fn lowpass(hz: f64) -> Self {
        let (c, alpha) = Self::parts(hz);
        Biquad::new((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    fn highpass(hz: f64) -> Self {
        let (c, alpha) = Self::parts(hz);
        Biquad::new((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }
}

/// WAV（試験と、音を確かめるため）
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let data = samples.len() * 2;
    let mut b = Vec::with_capacity(44 + data);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&((36 + data) as u32).to_le_bytes());
    b.extend_from_slice(b"WAVE");
    b.extend_from_slice(b"fmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    b.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data as u32).to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}
