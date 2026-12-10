#!/bin/bash
# Rust 版のエンジンを入れた Windows の配布物を作る（KANADE_FLAVOR=rust scripts/win.sh package が呼ぶ。直接でもよい）
#   1. Windows の機械で kanade-engine.exe と kanade_zenz.dll・kanade_whisper.dll を組んで持ってくる
#   2. 今ある Kotlin 版の zip の runtime・lib を外し、exe と sherpa-onnx の DLL・新しいインストーラーを入れる
#      （TSF の DLL・設定の画面・辞書は zip のものを使う。windows/ の tsf・settings を変えたら先に Kotlin 版を作り直す）
# 出力: dist/Kanade-windows-x64-rust.zip
# 環境変数: KANADE_WIN_HOST（組む機械の ssh の名前。既定 tofu。VR 中の to-fu では組まない）
#           KANADE_BASE_ZIP（元にする Kotlin 版の zip。既定 dist/Kanade-windows-x64.zip）
# 注意: zenz・whisper は組む機械の CPU 向けになる。配る版は、使う機械と同じ世代の CPU（to-fu）で組む
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
HOST=${KANADE_WIN_HOST:-tofu}
BASE=${KANADE_BASE_ZIP:-dist/Kanade-windows-x64.zip}
export JAVA_HOME=${JAVA_HOME:-$HOME/.local/opt/jdk-21.0.12.1+1}
test -f "$BASE" || { echo "元にする zip がない: $BASE（scripts/win.sh package で作る）" >&2; exit 1; }
TMP=$(mktemp -d)
trap 'rm -rf "${TMP:?}"' EXIT
ssh_ps() { ssh -o BatchMode=yes "$HOST" "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $1" | tr -d '\r'; }

vr=$(ssh_ps "@(Get-Process vrserver -ErrorAction SilentlyContinue).Count")
if [ "$vr" != 0 ]; then
  echo "$HOST は VR を使っているので組まない" >&2; exit 75
fi

# ネイティブの CMake が JNI のヘッダーを要る（jni_md.h は Windows 用に書く）
mkdir -p "$TMP/src/jni/win32"
cp "$JAVA_HOME/include/jni.h" "$TMP/src/jni/"
cat > "$TMP/src/jni/win32/jni_md.h" <<'JNI'
#ifndef _JAVASOFT_JNI_MD_H_
#define _JAVASOFT_JNI_MD_H_
#define JNIEXPORT __declspec(dllexport)
#define JNIIMPORT __declspec(dllimport)
#define JNICALL __stdcall
typedef int jint;
typedef long long jlong;
typedef signed char jbyte;
#endif
JNI
echo "ソースを $HOST へ送る"
tar -czf "$TMP/src.tgz" --exclude=.git --exclude=rust/target \
  --exclude='third_party/llama.cpp/models' --exclude='third_party/llama.cpp/docs' \
  --exclude='third_party/whisper.cpp/models' --exclude='third_party/whisper.cpp/examples' \
  --exclude='third_party/whisper.cpp/bindings' --exclude='third_party/whisper.cpp/samples' \
  rust resources/strings core/src/main/resources/dev/mooma/kanade/core/dict/emoji-shortcodes.tsv native third_party/llama.cpp third_party/whisper.cpp -C "$TMP/src" jni
# 組み立ての中間物（build-zenz・build-whisper・target）は残して使い回し、送ったソースだけ入れ替える
ssh_ps '$d="$env:USERPROFILE\kanade-rust"; New-Item -ItemType Directory -Force $d | Out-Null; foreach ($n in "rust","resources","core","native","third_party","jni") { if (Test-Path "$d\$n") { Remove-Item -Recurse -Force "$d\$n" } }'
scp -q -o BatchMode=yes "$TMP/src.tgz" "$HOST:kanade-rust/src.tgz"
ssh_ps 'Set-Location "$env:USERPROFILE\kanade-rust"; tar -xzf src.tgz; Remove-Item src.tgz'
for lib in zenz whisper; do
  echo "kanade_$lib.dll を組む"
  ssh_ps '$d="$env:USERPROFILE\kanade-rust"; cmd /c "$d\native\build-windows.cmd $d $d\jni '"$lib"' 2>&1" | Select-Object -Last 3; exit $LASTEXITCODE'
done
echo "kanade-engine.exe を組む"
# CRT を静的に入れる（VC++ の再頒布パッケージが無い機械でも動くように。ネイティブの DLL も静的）
ssh_ps '$d="$env:USERPROFILE\kanade-rust"; $env:RUSTFLAGS="-C target-feature=+crt-static"; $env:CARGO_TARGET_DIR="$d\target"; cmd /c "$env:USERPROFILE\.cargo\bin\cargo.exe build --manifest-path $d\rust\Cargo.toml --release --locked -p kanade-server --features audio 2>&1" | Select-Object -Last 5; exit $LASTEXITCODE'

OUT=.cache/win-rust
mkdir -p "$OUT"
for f in target/release/kanade-engine.exe build-zenz/kanade_zenz.dll build-whisper/kanade_whisper.dll; do
  scp -q -o BatchMode=yes "$HOST:kanade-rust/$f" "$OUT/"
done

echo "配布物を組み立てる（元: $BASE）"
unzip -q "$BASE" -d "$TMP/pkg"
D="$TMP/pkg/Kanade"
test -d "$D/tsf" && test -d "$D/settings" && test -d "$D/data" || { echo "$BASE が Kanade の配布物の形でない" >&2; exit 1; }
rm -rf "${D:?}/runtime" "${D:?}/lib" "${D:?}/bin" "${D:?}/native" "${D:?}/en-US" "${D:?}/ja-JP"
mkdir -p "$D/bin" "$D/native"
cp "$OUT/kanade-engine.exe" "$D/bin/"
cp "$OUT/kanade_zenz.dll" "$OUT/kanade_whisper.dll" "$D/native/"
bash scripts/sherpa-capi.sh win-x64 "$D/native"
cp windows/installer/install.ps1 windows/installer/uninstall.ps1 docs/THIRD-PARTY.md "$D/"
cp -r windows/installer/en-US windows/installer/ja-JP "$D/"
mkdir -p dist
OUTZIP="$ROOT/dist/Kanade-windows-x64-rust.zip"
(cd "$TMP/pkg" && zip -q -r "$TMP/out.zip" Kanade)
mv -f "$TMP/out.zip" "$OUTZIP"
ls -lh "$OUTZIP"
