//! 聞き続けるモードの区切り（Kotlin の `ContinuousSegmenter`）。時刻は渡した音の長さで数える。
//! 音は 100ms ずつに切り直して [`VoiceEndpointer`] に大きさを渡すので、渡す塊の大きさで結果は変わらない

use crate::endpointer::{Event, VoiceEndpointer};

#[derive(Clone, Debug, PartialEq)]
pub enum SegEvent {
    /// 話し始めた
    Start,
    /// ひと区切り話し終えた。音は話し始めの少し前から
    Segment(Vec<f32>),
    /// `idle_ms` のあいだ話さなかった（1 回だけ。次に話すまでは返さない）
    Idle,
}

/// 音の大きさを見る間隔
pub const FRAME_MS: i32 = 100;

pub struct ContinuousSegmenter {
    idle_ms: i64,
    endpointer: VoiceEndpointer,
    frame: usize,
    pre_roll: usize,
    /// ためている音（話し始めの前の少しと、話している途中）
    buffer: Vec<f32>,
    /// まだ大きさを見ていない端数の始まり
    pending: usize,
    quiet_ms: i64,
    idle_sent: bool,
}

impl ContinuousSegmenter {
    /// `idle_ms` が 0 なら時間切れを返さない
    pub fn new(sample_rate: u32, idle_ms: i64) -> Self {
        Self::with(sample_rate, idle_ms, VoiceEndpointer::default(), 500)
    }

    pub fn with(sample_rate: u32, idle_ms: i64, endpointer: VoiceEndpointer, pre_roll_ms: u32) -> Self {
        ContinuousSegmenter {
            idle_ms,
            endpointer,
            frame: (sample_rate * FRAME_MS as u32 / 1000) as usize,
            pre_roll: (sample_rate * pre_roll_ms / 1000) as usize,
            buffer: Vec::new(),
            pending: 0,
            quiet_ms: 0,
            idle_sent: false,
        }
    }

    pub fn in_speech(&self) -> bool {
        self.endpointer.in_speech()
    }

    /// ためている音の標本数
    pub fn buffered_samples(&self) -> usize {
        self.buffer.len()
    }

    pub fn feed(&mut self, chunk: &[f32]) -> Vec<SegEvent> {
        let mut events = Vec::new();
        self.buffer.extend_from_slice(chunk);
        while self.buffer.len() - self.pending >= self.frame {
            let from = self.pending;
            self.pending += self.frame;
            match self.endpointer.feed(self.rms(from, self.pending), FRAME_MS) {
                Some(Event::Start) => {
                    self.quiet_ms = 0;
                    self.idle_sent = false;
                    events.push(SegEvent::Start);
                }
                Some(Event::End) => {
                    self.quiet_ms = 0;
                    self.idle_sent = false;
                    events.push(SegEvent::Segment(self.buffer[..self.pending].to_vec()));
                    self.drop_front(self.pending);
                }
                None => {
                    if !self.endpointer.in_speech() {
                        self.quiet_ms += FRAME_MS as i64;
                        // 話していない間の音は溜めない（話し始めの直前だけ残す）
                        if self.pending > self.pre_roll * 2 {
                            self.drop_front(self.pending - self.pre_roll);
                        }
                        if self.idle_ms > 0 && !self.idle_sent && self.quiet_ms > self.idle_ms {
                            self.idle_sent = true;
                            events.push(SegEvent::Idle);
                        }
                    }
                }
            }
        }
        events
    }

    /// 終えるとき: 話している途中なら、そこまでの音（なければ `None`）。区切りの状態は始めに戻す
    pub fn flush(&mut self) -> Option<Vec<f32>> {
        let speaking = self.endpointer.in_speech();
        let pcm = if speaking && !self.buffer.is_empty() { Some(std::mem::take(&mut self.buffer)) } else { None };
        self.endpointer.reset();
        self.buffer.clear();
        self.pending = 0;
        self.quiet_ms = 0;
        self.idle_sent = false;
        pcm
    }

    fn drop_front(&mut self, n: usize) {
        self.buffer.drain(..n);
        self.pending -= n;
    }

    fn rms(&self, from: usize, to: usize) -> f64 {
        let mut sum = 0.0f64;
        for &v in &self.buffer[from..to] {
            // Kotlin は `buffer[i] * buffer[i].toDouble()`（Double で掛ける）
            sum += v as f64 * v as f64;
        }
        (sum / (to - from) as f64).sqrt()
    }
}
