//! sherpa-onnx 1.13.8 の C API を kanade-asr 経由で開き、wav を文字にする部分コマンド（宿題 (5) の probe を置き換えた）。
//!
//! ```text
//! kanade-tool sherpa-probe <libsherpa-onnx-c-api> <モデルのフォルダ> <wav>… [--kind transducer|nemo-transducer|nemo-ctc|sense-voice]
//! ```
//! 既定の種類は ReazonSpeech（transducer）。4 スレッド。

use kanade_asr::{ModelKind, Sherpa};
use std::path::Path;
use std::time::Instant;

fn read_wav(path: &str) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if b.len() < 44 || &b[0..4] != b"RIFF" {
        return Err(format!("{path}: wav ではない"));
    }
    Ok(b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect())
}

pub fn run(args: &[String]) -> Result<bool, String> {
    let mut kind = ModelKind::Transducer;
    let mut pos: Vec<&String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--kind" {
            kind = match it.next().map(|s| s.as_str()) {
                Some("transducer") => ModelKind::Transducer,
                Some("nemo-transducer") => ModelKind::NemoTransducer,
                Some("nemo-ctc") => ModelKind::NemoCtc,
                Some("sense-voice") => ModelKind::SenseVoice,
                other => return Err(format!("--kind が分からない: {other:?}")),
            };
        } else {
            pos.push(a);
        }
    }
    let (lib, dir, wavs) = match pos.as_slice() {
        [lib, dir, wavs @ ..] if !wavs.is_empty() => (lib, dir, wavs),
        _ => return Err("使い方: kanade-tool sherpa-probe <libsherpa-onnx-c-api> <モデルのフォルダ> <wav>… [--kind …]".into()),
    };
    let t0 = Instant::now();
    let sherpa = Sherpa::open(lib).map_err(|e| e.to_string())?;
    let rec = sherpa.recognizer(kind, Path::new(dir.as_str()), 4).map_err(|e| e.to_string())?;
    println!("読み込み {}ms", t0.elapsed().as_millis());
    for w in wavs {
        let pcm = read_wav(w)?;
        let started = Instant::now();
        let text = rec.recognize(&pcm).unwrap_or_default();
        println!("{w}: {text} ({}ms)", started.elapsed().as_millis());
    }
    Ok(true)
}
