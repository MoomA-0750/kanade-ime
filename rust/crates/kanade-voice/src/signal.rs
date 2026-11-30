//! 共通試験用の決まった音（Kotlin の `TestSignal`）。整数の式だけで作るのでビットまで同じ。16kHz・モノラル。
//! 形は docs/GOLDEN.md「音の作り方（gen）」

pub const RATE: u32 = 16_000;

fn samples(ms: i32) -> usize {
    (RATE as i64 * ms as i64 / 1000) as usize
}

/// 雑音: xorshift32（13・17・5）。各標本は (x を符号なしで 133 で割った余り) − 66
pub fn noise(ms: i32, seed: i32) -> Vec<f32> {
    let mut x: u32 = if seed == 0 { 1 } else { seed as u32 };
    (0..samples(ms))
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            ((x % 133) as i32 - 66) as f32 / 32768.0
        })
        .collect()
}

/// 音: 周期 73 標本の三角波。ピークは `peak16`（0〜32767）
pub fn tone(ms: i32, peak16: i32) -> Vec<f32> {
    (0..samples(ms))
        .map(|i| {
            let q = (i % 73) as i32;
            let tri = if q <= 36 { q } else { 73 - q };
            ((((tri * 2 - 36) * peak16) / 36) as f32) / 32768.0
        })
        .collect()
}

/// 音の部品
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Noise { ms: i32, seed: i32 },
    Tone { ms: i32, peak16: i32 },
}

/// 部品の列をつなぐ
pub fn gen(parts: &[Part]) -> Vec<f32> {
    let mut out = Vec::new();
    for p in parts {
        match *p {
            Part::Noise { ms, seed } => out.extend(noise(ms, seed)),
            Part::Tone { ms, peak16 } => out.extend(tone(ms, peak16)),
        }
    }
    out
}

/// 標本のビット（float の生のビット）の FNV-1a 32bit
pub fn fnv(pcm: &[f32]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for v in pcm {
        let b = v.to_bits();
        for s in [0, 8, 16, 24] {
            h ^= (b >> s) & 0xff;
            h = h.wrapping_mul(16_777_619);
        }
    }
    h
}
