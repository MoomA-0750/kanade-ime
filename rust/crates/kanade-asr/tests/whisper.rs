//! whisper.cpp（C の口 `kw_*`）で Kotlin（`dictool whisper`、同じ libkanade_whisper の JNI）と同じ文字になる。
//! 共有ライブラリとモデルが要るので、環境変数があるときだけ走る（無ければ飛ばす）:
//! `KANADE_WHISPER_LIB`（libkanade_whisper。`scripts/build-host-whisper.sh`）・`KANADE_WHISPER_MODELS`（ggml の置き場。`.cache/models`）。
//! 置き場に無いモデル・wav は飛ばす（数を出す）
use kanade_asr::whisper::DEFAULT_PROMPT;
use kanade_asr::WhisperModel;
use std::path::{Path, PathBuf};

fn wav(p: &Path) -> Vec<f32> {
    let b = std::fs::read(p).unwrap();
    b[44..].as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect()
}

/// (モデル, wav, Kotlin の文字)
const CASES: &[(&str, &str, &str)] = &[
    ("ggml-small-q5_1.bin", "eval/voice-sample-ja.wav", "今日はいい天気ですね。明日の会議の資料を、メールで送っておきます。よろしくお願いします。"),
    ("ggml-small-q5_1.bin", ".cache/voice-commands-ja.wav", "今日は、いい天気ですね。明日は雨が降るそうです。取り消して、送って、止めて、"),
    ("ggml-small-q5_1.bin", ".cache/voice-commands2-ja.wav", "今日は、いい天気ですね。 送信して。次へ。全部消して。"),
    // kotoba は遅い（この PC で 1 本 1〜3 分）。文の繰り返し・欠けも Kotlin と同じに出る
    ("ggml-kotoba-whisper-v2.0-q5_0.bin", "eval/voice-sample-ja.wav", "今日はいい天気ですね。明日の会議の資料をメールで送っておきます。よろしくお願いします。よろしくお願いします。"),
    ("ggml-kotoba-whisper-v2.0-q5_0.bin", ".cache/voice-commands-ja.wav", "今日はいい天気ですね。明日は雨が降るそうです。取り消して、送って、止めて。"),
    ("ggml-kotoba-whisper-v2.0-q5_0.bin", ".cache/voice-commands2-ja.wav", "今日はいい天気ですねですね。"),
];

#[test]
fn whisper_matches_kotlin() {
    let (Ok(lib), Ok(dir)) = (std::env::var("KANADE_WHISPER_LIB"), std::env::var("KANADE_WHISPER_MODELS")) else {
        eprintln!("KANADE_WHISPER_LIB / KANADE_WHISPER_MODELS が無いので飛ばす");
        return;
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let (mut ran, mut skipped) = (0, 0);
    let mut models: Vec<&str> = CASES.iter().map(|c| c.0).collect();
    models.dedup();
    for m in models {
        let path = Path::new(&dir).join(m);
        if !path.exists() {
            skipped += CASES.iter().filter(|c| c.0 == m).count();
            continue;
        }
        let mut w = WhisperModel::open(Path::new(&lib), &path, 4).unwrap();
        for (_, f, want) in CASES.iter().filter(|c| c.0 == m) {
            let p = root.join(f);
            if !p.exists() {
                skipped += 1;
                continue;
            }
            let got = w.transcribe(&wav(&p), "ja", DEFAULT_PROMPT);
            eprintln!("{m} {f}: {got:?}");
            assert_eq!(got.as_deref(), Some(*want), "{m} {f}");
            ran += 1;
        }
        // ほぼ無音は認識に回さず None（Kotlin の isSilent）
        assert_eq!(w.transcribe(&vec![0.0; 16000], "ja", DEFAULT_PROMPT), None);
    }
    eprintln!("照らした {ran}、飛ばした {skipped}");
}
