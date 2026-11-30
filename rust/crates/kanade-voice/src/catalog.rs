//! 確定の文を作る音声認識のモデルの一覧と、結果の整え方（Kotlin の `VoiceFinal`・`SherpaFinal.tidy`・`WhisperModel.isSilent`・幻聴の表）。
//! Android 版の VoiceCatalog と同じ id・同じファイル

use crate::jchar;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Whisper,
    Transducer,
    Nemo,
    NemoTransducer,
    SenseVoice,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Whisper => "WHISPER",
            Kind::Transducer => "TRANSDUCER",
            Kind::Nemo => "NEMO",
            Kind::NemoTransducer => "NEMO_TRANSDUCER",
            Kind::SenseVoice => "SENSEVOICE",
        }
    }
}

/// ReazonSpeech のファイル（encoder・decoder・joiner・tokens）
pub const REAZON_FILES: [&str; 4] = ["encoder-epoch-35-avg-1.int8.onnx", "decoder-epoch-35-avg-1.int8.onnx", "joiner-epoch-35-avg-1.int8.onnx", "tokens.txt"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceFinal {
    pub id: &'static str,
    pub path: &'static str,
    pub files: &'static [&'static str],
    pub kind: Kind,
    pub english: bool,
    pub japanese: bool,
}

const fn m(id: &'static str, path: &'static str, files: &'static [&'static str], kind: Kind, english: bool, japanese: bool) -> VoiceFinal {
    VoiceFinal { id, path, files, kind, english, japanese }
}

pub const PARAKEET: VoiceFinal = m("parakeet", "parakeet-ja", &["model.int8.onnx", "tokens.txt"], Kind::Nemo, false, true);
pub const REAZON: VoiceFinal = m("reazon", "reazonspeech", &REAZON_FILES, Kind::Transducer, false, true);
pub const SENSEVOICE: VoiceFinal = m("sensevoice", "sensevoice-2024-07-17", &["model.int8.onnx", "tokens.txt"], Kind::SenseVoice, false, true);
pub const WHISPER_SMALL: VoiceFinal = m("whisper-small", "ggml-small-q5_1.bin", &[], Kind::Whisper, true, true);
pub const WHISPER_KOTOBA: VoiceFinal = m("whisper-kotoba", "ggml-kotoba-whisper-v2.0-q5_0.bin", &[], Kind::Whisper, false, true);
pub const WHISPER_TURBO: VoiceFinal = m("whisper-turbo", "ggml-large-v3-turbo-q5_0.bin", &[], Kind::Whisper, true, true);
/// 英語（とヨーロッパの 25 の言語）の parakeet-tdt v3。句読点と大文字を付ける
pub const PARAKEET_EN: VoiceFinal = m(
    "parakeet-en",
    "parakeet-v3",
    &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"],
    Kind::NemoTransducer,
    true,
    false,
);

/// 一覧（Kotlin の `entries` の順）
pub const ALL: [VoiceFinal; 7] = [PARAKEET, REAZON, SENSEVOICE, WHISPER_SMALL, WHISPER_KOTOBA, WHISPER_TURBO, PARAKEET_EN];

impl VoiceFinal {
    /// モデルのファイルが全部あるか（`data` は置き場所）
    pub fn is_ready(&self, data: &Path) -> bool {
        if self.kind == Kind::Whisper {
            data.join(self.path).exists()
        } else {
            self.files.iter().all(|f| data.join(self.path).join(f).exists())
        }
    }

    /// 既定: Windows 版は配布物に入っている whisper small。ほかは parakeet-ja
    pub fn default_model() -> VoiceFinal {
        if cfg!(windows) {
            WHISPER_SMALL
        } else {
            PARAKEET
        }
    }

    /// 英語の口述の既定
    pub fn default_english() -> VoiceFinal {
        PARAKEET_EN
    }

    pub fn of(id: Option<&str>) -> VoiceFinal {
        ALL.into_iter().find(|m| Some(m.id) == id && m.japanese).unwrap_or_else(Self::default_model)
    }

    pub fn english_of(id: Option<&str>) -> VoiceFinal {
        ALL.into_iter().find(|m| Some(m.id) == id && m.english).unwrap_or_else(Self::default_english)
    }
}

/// 幻聴の表（無音や雑音で whisper が出しがちな定型句）
pub const HALLUCINATIONS: [&str; 9] = [
    "ご視聴ありがとうございました",
    "ご視聴ありがとうございます",
    "ありがとうございました",
    "チャンネル登録よろしくお願いします",
    "チャンネル登録お願いします",
    "おやすみなさい",
    "字幕は視聴者によって作成されました",
    "Thank you for watching",
    "Thanks for watching",
];

/// 認識した文を捨てるか（trim した文が空、または末尾の `。 . ! ！` を外した文が幻聴の表にある）
pub fn should_drop(text: &str) -> bool {
    let u: Vec<u16> = text.encode_utf16().collect();
    let t = jchar::trim(&u);
    if t.is_empty() {
        return true;
    }
    let n = t.iter().rev().take_while(|&&c| matches!(c, 0x3002 | 0x2E | 0x21 | 0xFF01)).count();
    let core = String::from_utf16_lossy(&t[..t.len() - n]);
    HALLUCINATIONS.contains(&core.as_str())
}

/// ほぼ無音か（一番大きい音が小さく、平均の音量も小さい）。`v * v` は f32 で掛けてから f64 に足す（Kotlin の `sum += v * v`）
pub fn is_silent(pcm: &[f32]) -> bool {
    if pcm.is_empty() {
        return true;
    }
    let mut peak = 0.0f32;
    let mut sum = 0.0f64;
    for &v in pcm {
        let a = v.abs();
        if a > peak {
            peak = a;
        }
        sum += (v * v) as f64;
    }
    let rms = (sum / pcm.len() as f64).sqrt();
    peak < 0.02 && rms < 0.003
}

/// 書き方をそろえる（Android 版の SherpaRecognizer.tidy と同じ）。SenseVoice は語の間に空白を入れるので、
/// 日本語の文字に挟まれた空白は消す（英単語の間の空白は残す）。半角の ? ! は全角にする
pub fn tidy(text: &str) -> String {
    let u: Vec<u16> = text.encode_utf16().collect();
    let t = jchar::trim(&u);
    let mut out: Vec<u16> = Vec::with_capacity(t.len());
    for (i, &ch) in t.iter().enumerate() {
        if ch == 0x20 || ch == 0x3000 {
            let prev = out.last().copied();
            let next = t.get(i + 1).copied();
            let skip = match (prev, next) {
                (Some(p), Some(n)) => p == 0x20 || !(p < 0x80 && n < 0x80),
                _ => true,
            };
            if skip {
                continue;
            }
        }
        let after_wide = out.last().is_some_and(|&p| p >= 0x80);
        out.push(match ch {
            0x3F if after_wide => 0xFF1F,
            0x21 if after_wide => 0xFF01,
            _ => ch,
        });
    }
    String::from_utf16_lossy(&out)
}
