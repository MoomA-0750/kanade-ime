#!/usr/bin/env bash
# sherpa-onnx 1.13.8 の c-api.h から kanade-asr/src/sherpa_sys.rs を作り直す（bindgen-cli 0.73.2。`cargo install bindgen-cli --locked`）。
# ヘッダは .cache/sherpa-capi/include/c-api.h（取り方・sha256 は docs/decisions.md 2026-12-01）。版を上げたら kanade-asr の layout の試験の数も直す
set -euo pipefail
cd "$(dirname "$0")/../rust"
H=${1:-../.cache/sherpa-capi/include/c-api.h}
bindgen "$H" --dynamic-loading SherpaOnnxLib \
  --allowlist-function 'SherpaOnnx(Create|Destroy)Offline(Recognizer|Stream)' --allowlist-function SherpaOnnxGetVersionStr --dynamic-link-require-all \
  --allowlist-function 'SherpaOnnx(AcceptWaveformOffline|DecodeOfflineStream|GetOfflineStreamResultAsJson|DestroyOfflineStreamResultJson|DecodeMultipleOfflineStreams|GetOfflineStreamResult|DestroyOfflineRecognizerResult)' \
  --allowlist-type SherpaOnnxOfflineRecognizerConfig --no-layout-tests --no-doc-comments \
  --raw-line '#![allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, clippy::all)]' \
  --raw-line '// sherpa-onnx 1.13.8 の c-api.h から bindgen 0.73.2 で作った（scripts/gen-sherpa-sys.sh）。手で直さない' \
  -o crates/kanade-asr/src/sherpa_sys.rs
