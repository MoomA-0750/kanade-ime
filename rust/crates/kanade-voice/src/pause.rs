//! 録った音声を、間（無音）で区切った話の区切りに分ける（Kotlin の `PauseSplitter`）。
//! 音の大きさを 20ms ごとに見て、雑音の床より十分大きいところを話とし、`min_pause_ms` より短い無音はつなぐ

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn length(&self) -> usize {
        self.end - self.start
    }
}

const MIN_THRESHOLD: f64 = 0.01;

pub struct PauseSplitter;

impl PauseSplitter {
    pub fn split(pcm: &[f32], sample_rate: u32, min_pause_ms: i32, min_speech_ms: i32) -> Vec<Span> {
        let frame = (sample_rate / 50) as usize;
        let n = pcm.len() / frame;
        if n == 0 {
            return Vec::new();
        }
        let rms: Vec<f64> = (0..n)
            .map(|f| {
                let mut sum = 0.0f64;
                for &v in &pcm[f * frame..(f + 1) * frame] {
                    sum += v as f64 * v as f64;
                }
                (sum / frame as f64).sqrt()
            })
            .collect();
        // 雑音の床は小さいほうから 20% の大きさ
        let mut sorted = rms.clone();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let noise = sorted[n / 5];
        let threshold = MIN_THRESHOLD.max(noise * 3.0);
        let pause_frames = (min_pause_ms / 20) as i64;
        let mut spans = Vec::new();
        let mut start: i64 = -1;
        let mut last_loud: i64 = -1;
        for f in 0..n as i64 {
            if rms[f as usize] <= threshold {
                continue;
            }
            if start >= 0 && f - last_loud > pause_frames {
                spans.push(Span { start: start as usize * frame, end: (last_loud + 1) as usize * frame });
                start = -1;
            }
            if start < 0 {
                start = f;
            }
            last_loud = f;
        }
        if start >= 0 {
            spans.push(Span { start: start as usize * frame, end: (last_loud + 1) as usize * frame });
        }
        // 短すぎる音（咳・キーの音）は話としない
        spans.into_iter().filter(|s| s.length() as i64 * 1000 / sample_rate as i64 >= min_speech_ms as i64).collect()
    }
}
