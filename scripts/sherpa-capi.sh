#!/usr/bin/env bash
# Rust 版のエンジンが使う sherpa-onnx の C API の共有ライブラリ（onnxruntime を含む）を取り、<出力先> に置く。
# 版とハッシュは固定（版は kanade-asr の VERSION と同じ 1.13.8。上げるときは scripts/gen-sherpa-sys.sh も）
# 使い方: scripts/sherpa-capi.sh <osx-aarch64|osx-x64|win-x64|linux-x64|linux-aarch64> <出力先>
# 取ったものは KANADE_SHERPA_CACHE（既定 ~/.cache/kanade-build/sherpa-capi）に残して使い回す
set -euo pipefail
VER=1.13.8
TARGET=${1:?target を指定してください}
OUT=${2:?出力先を指定してください}
case "$TARGET" in
  linux-x64) N=linux-x64-shared-no-tts-lib; SUM=bf2d998c8b07012cd5098f3b92673bc1333fd9b927767d7cb664be8190d8bc0b ;;
  linux-aarch64) N=linux-aarch64-shared-cpu-lib; SUM=fb98b80628a383909bf83626daca2e0d0ffc93bf1f7d222eaaa4282b388f072f ;;
  osx-aarch64) N=osx-arm64-shared-no-tts-lib; SUM=f3e0cbd86cc3f38dad30c97921b40e9a8bcc6f2c943777eb76ad77176993e417 ;;
  osx-x64) N=osx-x64-shared-no-tts-lib; SUM=c4d94cce92b6e04df1f17d247c3ac4e61b21359be80e940a0408e039e36a4d7e ;;
  # CRT を静的に含む版（MT）。VC++ の再頒布パッケージが無くても読める
  win-x64) N=win-x64-shared-MT-Release-no-tts-lib; SUM=a1253e665c4f236119c443c8932a8acfca32a546c78c05962d483c9a0eae21b7 ;;
  *) echo "対応していない target: $TARGET" >&2; exit 1 ;;
esac
FILE=sherpa-onnx-v$VER-$N.tar.bz2
CACHE=${KANADE_SHERPA_CACHE:-$HOME/.cache/kanade-build/sherpa-capi}
mkdir -p "$CACHE" "$OUT"
sum() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
if [ ! -f "$CACHE/$FILE" ] || [ "$(sum "$CACHE/$FILE")" != "$SUM" ]; then
  curl -fL --retry 3 -o "$CACHE/$FILE.part" "https://github.com/k2-fsa/sherpa-onnx/releases/download/v$VER/$FILE"
  mv "$CACHE/$FILE.part" "$CACHE/$FILE"
fi
[ "$(sum "$CACHE/$FILE")" = "$SUM" ] || { echo "$FILE のハッシュが合わない" >&2; exit 1; }
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
tar -xjf "$CACHE/$FILE" -C "$T"
LIB=$(echo "$T"/*/lib)
case "$TARGET" in
  win-x64) cp "$LIB/sherpa-onnx-c-api.dll" "$LIB"/onnxruntime*.dll "$OUT/" ;;
  # 版の付いた名前（libonnxruntime.1.x.dylib）で読むので、シンボリックリンクは中身で置かずリンクのまま写す
  osx-*) cp -R "$LIB/libsherpa-onnx-c-api.dylib" "$LIB"/libonnxruntime*.dylib "$OUT/" ;;
  linux-*) cp -P "$LIB/libsherpa-onnx-c-api.so" "$LIB"/libonnxruntime*.so* "$OUT/" ;;
esac
