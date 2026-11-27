#!/bin/bash
# 手元（Linux x86_64）向けに libkanade_zenz.so をビルドする。dictool の eval-zenz（JNI）と、Rust の kanade-tool eval-zenzai（C の口 kz_*）で使う
set -euo pipefail
cd "$(dirname "$0")/.."
SDK=${ANDROID_SDK:-$HOME/Android/Sdk}
CMAKE=$SDK/cmake/3.31.6/bin
export JAVA_HOME=${JAVA_HOME:-$HOME/.local/opt/jdk-21.0.12.1+1}
"$CMAKE/cmake" -S native -B .cache/host-zenz -G Ninja -DCMAKE_MAKE_PROGRAM="$CMAKE/ninja" -DCMAKE_BUILD_TYPE=Release
"$CMAKE/cmake" --build .cache/host-zenz --target kanade_zenz -j"$(nproc)"
ls -la .cache/host-zenz/libkanade_zenz.so
# C の口が外に出ているか（Rust の kanade-lm が libloading で引く）
nm -D --defined-only .cache/host-zenz/libkanade_zenz.so | grep -c " T kz_" | xargs echo "kz_* の数:"
