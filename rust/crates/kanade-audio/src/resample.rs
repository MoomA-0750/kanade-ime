//! 標本化周波数の変換（窓つき sinc。流れてくる音を少しずつ変換できる）。機器の周波数（44.1k・48k など）から
//! 認識の 16kHz へ下げる録音と、効果音（48kHz）を機器の周波数へ合わせる再生の両方で使う。
//! 下げるときは変換後の周波数の半分より上を切る（折り返しの雑音を避ける）

use std::f64::consts::PI;

/// 窓の片側の幅（変換後の周波数でのゼロ交差の数）
const HALF_ZC: f64 = 12.0;

pub struct Resampler {
    /// 入力の標本 1 つぶんが出力で何標本か（to / from）の逆数。出力 1 つにつき入力はこれだけ進む
    step: f64,
    /// 低域の切れ目（入力のナイキストに対する比。下げるときだけ 1 より小さい）
    cutoff: f64,
    /// 窓の片側の幅（入力の標本数）
    half: f64,
    /// 次に作る出力の、`buf` の先頭を 0 とした入力の位置
    pos: f64,
    buf: Vec<f32>,
}

impl Resampler {
    pub fn new(from_hz: u32, to_hz: u32) -> Resampler {
        assert!(from_hz > 0 && to_hz > 0);
        let step = from_hz as f64 / to_hz as f64;
        let cutoff = (to_hz as f64 / from_hz as f64).min(1.0);
        let half = HALF_ZC / cutoff;
        // 始めの手前は無音とみなす（頭の窓が欠けないように）
        let mut buf = Vec::new();
        buf.resize(half.ceil() as usize + 1, 0.0);
        Resampler { step, cutoff, half, pos: half.ceil() + 1.0, buf }
    }

    /// 同じ周波数か（変換が要らない）
    pub fn is_identity(&self) -> bool {
        (self.step - 1.0).abs() < 1e-12
    }

    /// 入力を足し、作れた出力を返す（窓の先の入力が足りない分は次に回す）
    pub fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if self.is_identity() {
            return input.to_vec();
        }
        self.buf.extend_from_slice(input);
        let mut out = Vec::with_capacity((input.len() as f64 / self.step) as usize + 2);
        let need = self.half.ceil();
        while self.pos + need < self.buf.len() as f64 {
            let center = self.pos;
            let lo = (center - self.half).ceil().max(0.0) as usize;
            let hi = ((center + self.half).floor() as usize).min(self.buf.len() - 1);
            let mut acc = 0.0f64;
            for i in lo..=hi {
                let t = i as f64 - center;
                acc += self.buf[i] as f64 * self.kernel(t);
            }
            out.push(acc as f32);
            self.pos += self.step;
        }
        // 使い終えた先頭を捨てる（窓の左端より前）
        let keep_from = ((self.pos - self.half).floor().max(0.0)) as usize;
        if keep_from > 0 {
            self.buf.drain(..keep_from);
            self.pos -= keep_from as f64;
        }
        out
    }

    /// 入力の `t`（出力の位置からの距離）での重み（窓つき sinc。入力の標本の間隔を 1 とする）
    fn kernel(&self, t: f64) -> f64 {
        let x = t * self.cutoff;
        let sinc = if x.abs() < 1e-12 { 1.0 } else { (PI * x).sin() / (PI * x) };
        let w = 0.5 * (1.0 + (PI * t / self.half).cos());
        self.cutoff * sinc * w
    }
}

/// 全部を一度に変換する（効果音など短い音用）
pub fn resample_all(input: &[f32], from_hz: u32, to_hz: u32) -> Vec<f32> {
    let mut r = Resampler::new(from_hz, to_hz);
    let mut out = r.process(input);
    // 後ろの窓を埋める無音を足して、最後まで出す
    out.extend(r.process(&vec![0.0; (r.half.ceil() as usize) + 2]));
    let want = (input.len() as f64 / r.step).round() as usize;
    out.truncate(want);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f64, rate: u32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * PI * hz * i as f64 / rate as f64).sin() as f32).collect()
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    #[test]
    fn downsample_keeps_inband_and_cuts_aliases() {
        // 48k→16k。1kHz は通り、12kHz（16k で折り返す）は消える
        let pass = Resampler::new(48_000, 16_000).process(&sine(1000.0, 48_000, 48_000));
        let r = rms(&pass[200..pass.len() - 200]);
        assert!((r - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.02, "{r}");
        let alias = Resampler::new(48_000, 16_000).process(&sine(12_000.0, 48_000, 48_000));
        assert!(rms(&alias[200..alias.len() - 200]) < 0.02);
    }

    #[test]
    fn length_is_proportional() {
        let out = Resampler::new(44_100, 16_000).process(&sine(440.0, 44_100, 44_100));
        assert!((out.len() as i64 - 16_000).abs() < 40, "{}", out.len());
        let up = Resampler::new(16_000, 48_000).process(&sine(440.0, 16_000, 16_000));
        assert!((up.len() as i64 - 48_000).abs() < 60, "{}", up.len());
    }

    #[test]
    fn streaming_equals_whole() {
        let x = sine(700.0, 48_000, 24_000);
        let whole = Resampler::new(48_000, 16_000).process(&x);
        let mut r = Resampler::new(48_000, 16_000);
        let mut parts = Vec::new();
        for c in x.chunks(777) {
            parts.extend(r.process(c));
        }
        assert_eq!(whole.len(), parts.len());
        for (a, b) in whole.iter().zip(&parts) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn identity_passes_through() {
        let x = sine(300.0, 16_000, 100);
        assert_eq!(Resampler::new(16_000, 16_000).process(&x), x);
    }

    #[test]
    fn upsample_keeps_tone() {
        let out = Resampler::new(48_000, 44_100).process(&sine(1000.0, 48_000, 48_000));
        let r = rms(&out[200..out.len() - 200]);
        assert!((r - std::f64::consts::FRAC_1_SQRT_2).abs() < 0.02, "{r}");
    }
}
