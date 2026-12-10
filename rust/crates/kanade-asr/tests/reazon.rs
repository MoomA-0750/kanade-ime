//! ReazonSpeech で Kotlin（`kanade-engine voice --reazon`）と同じ文字になる（Linux・mac で確かめた値）。
//! 共有ライブラリとモデルが要るので、環境変数があるときだけ走る（無ければ飛ばす）:
//! `KANADE_SHERPA_LIB`（libsherpa-onnx-c-api）・`KANADE_REAZON_DIR`（モデル）。onnxruntime は LD_LIBRARY_PATH / DYLD_LIBRARY_PATH で。
use kanade_asr::{ModelKind, Sherpa};
use std::path::{Path, PathBuf};

fn wav(p: &Path) -> Vec<f32> {
    let b = std::fs::read(p).unwrap();
    b[44..]
        .as_chunks::<2>().0.iter()
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
        .collect()
}

#[test]
fn reazon_matches_kotlin() {
    let (Ok(lib), Ok(dir)) = (
        std::env::var("KANADE_SHERPA_LIB"),
        std::env::var("KANADE_REAZON_DIR"),
    ) else {
        eprintln!("KANADE_SHERPA_LIB / KANADE_REAZON_DIR が無いので飛ばす");
        return;
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let rec = Sherpa::open(lib)
        .unwrap()
        .recognizer(ModelKind::Transducer, Path::new(&dir), 4)
        .unwrap();
    let cases = [
        (
            ".cache/voice-commands-ja.wav",
            "今日はいい天気ですね明日は雨が降るそ",
        ),
        (
            ".cache/voice-commands2-ja.wav",
            "今日はいい天気ですねそう信じて次へ全部消して",
        ),
        (
            "eval/voice-sample-ja.wav",
            "今日はいい天気ですね明日の会議の資料をメールで送っておきますよろしくお願いします",
        ),
    ];
    for (f, want) in cases {
        assert_eq!(
            rec.recognize(&wav(&root.join(f))).as_deref(),
            Some(want),
            "{f}"
        );
    }
    // 純粋な無音は「いい」と幻聴する（Kotlin も同じ）。無音を除くのは voice の `isSilent`（手順 2）
}
