#!/usr/bin/env bash
# Rust 版（kanade-tool）を arm64 Android 向けに組み、adb 接続の実機（/data/local/tmp/kanade-rust）で一致と速さを確かめる。
#   scripts/rust-android.sh        （ADB_SERIAL で端末指定可。adb は flock /tmp/galaxy-adb.lock で直列）
# 辞書は scripts/rust-dict-prepare.sh で展開したものを送る。端末の設定・アプリのデータには触れない
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
adb_() { flock /tmp/galaxy-adb.lock adb ${ADB_SERIAL:+-s "$ADB_SERIAL"} "$@"; }
ndk="${ANDROID_NDK_HOME:-$(ls -d "$HOME"/Android/Sdk/ndk/* | tail -1)}"
bin="$(ls -d "$ndk"/toolchains/llvm/prebuilt/*/bin)"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android29-clang" CC_aarch64_linux_android="$bin/aarch64-linux-android29-clang"
(cd "$root/rust" && cargo build --release --target aarch64-linux-android -p kanade-tool)
d="$(mktemp -d)"; trap 'rm -rf "$d"' EXIT
"$root/scripts/rust-dict-prepare.sh" "$d" >/dev/null
R=/data/local/tmp/kanade-rust
adb_ shell "mkdir -p $R"
adb_ push "$root/rust/target/aarch64-linux-android/release/kanade-tool" $R/ >/dev/null
adb_ push "$root/testdata" "$root/eval" $R/ >/dev/null
adb_ push "$d" $R/dict >/dev/null
adb_ shell "cd $R && export KANADE_REPO_ROOT=$R KANADE_DICT_DIR=$R/dict
for c in 'golden check' romaji-check nbest-check check 'bench' 'bench-engine 6'; do echo \"== \$c\"; ./kanade-tool \$c 2>&1 | tail -8; done"
