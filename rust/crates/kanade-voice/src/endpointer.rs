//! 聞き続けるモードの話し始め・話し終わりの判定（Kotlin の `VoiceEndpointer`）。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    End,
}

/// これより小さい音は話し声とみなさない
const MIN_THRESHOLD: f64 = 0.01;

pub struct VoiceEndpointer {
    end_silence_ms: i32,
    start_speech_ms: i32,
    max_speech_ms: i32,
    in_speech: bool,
    noise: f64,
    loud_ms: i32,
    quiet_ms: i32,
    speech_ms: i32,
}

impl Default for VoiceEndpointer {
    fn default() -> Self {
        VoiceEndpointer::new(700, 150, 20_000)
    }
}

impl VoiceEndpointer {
    pub fn new(end_silence_ms: i32, start_speech_ms: i32, max_speech_ms: i32) -> Self {
        VoiceEndpointer { end_silence_ms, start_speech_ms, max_speech_ms, in_speech: false, noise: -1.0, loud_ms: 0, quiet_ms: 0, speech_ms: 0 }
    }

    pub fn in_speech(&self) -> bool {
        self.in_speech
    }

    pub fn reset(&mut self) {
        self.in_speech = false;
        self.loud_ms = 0;
        self.quiet_ms = 0;
        self.speech_ms = 0;
    }

    /// 長さ `ms` の音の RMS（-1〜1 の音で）を渡す。話し始め・話し終わりになったらそれを返す
    pub fn feed(&mut self, rms: f64, ms: i32) -> Option<Event> {
        if self.noise < 0.0 {
            self.noise = rms;
        }
        let threshold = MIN_THRESHOLD.max(self.noise * 3.0);
        let loud = rms > threshold;
        if !self.in_speech {
            // 話していない間だけ雑音の床を追う（下がるのは速く、上がるのはゆっくり）
            self.noise = if rms < self.noise { self.noise * 0.7 + rms * 0.3 } else { self.noise * 0.97 + rms * 0.03 };
            self.loud_ms = if loud { self.loud_ms + ms } else { 0 };
            if self.loud_ms >= self.start_speech_ms {
                self.in_speech = true;
                self.quiet_ms = 0;
                self.speech_ms = self.loud_ms;
                return Some(Event::Start);
            }
            return None;
        }
        self.speech_ms += ms;
        self.quiet_ms = if loud { 0 } else { self.quiet_ms + ms };
        if self.quiet_ms >= self.end_silence_ms || self.speech_ms >= self.max_speech_ms {
            self.reset();
            return Some(Event::End);
        }
        None
    }
}
