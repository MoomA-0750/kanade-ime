//! 手元の本物のモデル（リポジトリの .cache/models・app/build/generated/kanadeAssets）が通ること。無いものは飛ばす
use kanade_modelcheck::*;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

#[test]
fn real_models_pass() {
    let m = root().join(".cache/models");
    let mut n = 0;
    for (p, f) in [
        (m.join("zenz-v3.2-xsmall-Q5_K_M.gguf"), check_gguf as fn(&std::path::Path) -> Result<()>),
        (m.join("zenz-v3.2-small-Q5_K_M.gguf"), check_gguf),
        (root().join("app/build/generated/kanadeAssets/zenz.gguf"), check_gguf),
        (m.join("ggml-small-q5_1.bin"), check_whisper),
        (m.join("ggml-kotoba-whisper-v2.0-q5_0.bin"), check_whisper),
        (m.join("reazonspeech/encoder-epoch-35-avg-1.int8.onnx"), check_onnx),
        (m.join("reazonspeech/decoder-epoch-35-avg-1.int8.onnx"), check_onnx),
        (m.join("reazonspeech/joiner-epoch-35-avg-1.int8.onnx"), check_onnx),
        (m.join("reazonspeech/tokens.txt"), check_tokens),
    ] {
        if !p.exists() {
            eprintln!("無いので飛ばす: {}", p.display());
            continue;
        }
        let t = std::time::Instant::now();
        f(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        eprintln!("{} ok {}ms", p.display(), t.elapsed().as_millis());
        n += 1;
    }
    eprintln!("{n} 個を確かめた");
}
