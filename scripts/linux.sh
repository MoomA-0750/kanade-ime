#!/bin/bash
# Linux 版（fcitx5）を別の Linux の機械で組み立てて入れる（開発用）。ネイティブは相手の機械の上でビルドする。
#   scripts/linux.sh bundle            エンジンの jar・辞書・ネイティブのソースを .cache/linux-bundle.tgz にまとめる
#   scripts/linux.sh build <host>      束を送って、相手で linux/build.sh を動かす（配布物は ~/kanade-build/dist）
#   scripts/linux.sh install <host> [--voice] [--add-im]   相手で組み立てた配布物を入れる
#   scripts/linux.sh fetch <host>      相手で作った配布物の tar.gz を dist/ へ持ってくる
#   scripts/linux.sh log <host>        エンジンの記録の末尾
# KANADE_FLAVOR=rust を付けると Rust 版のエンジンを組む（置き場は相手の ~/kanade-build-rust、fetch 先は dist/rust）
set -euo pipefail
cd "$(dirname "$0")/.."
export JAVA_HOME=${JAVA_HOME:-$HOME/.local/opt/jdk-21.0.12.1+1}
# エンジン: kotlin（既定）か rust。rust は相手の置き場も分ける（Kotlin 版の配布物を上書きしない）
FLAVOR=${KANADE_FLAVOR:-kotlin}
case "$FLAVOR" in
  kotlin) REMOTE=kanade-build; DIST=dist ;;
  rust) REMOTE=kanade-build-rust; DIST=dist/rust ;;
  *) echo "KANADE_FLAVOR は kotlin か rust" >&2; exit 2 ;;
esac

target_of() { # ssh の相手の CPU から、sherpa-onnx の native の jar の名前を決める
  case "$(ssh -o BatchMode=yes "$1" uname -m)" in
    aarch64|arm64) echo linux-aarch64 ;;
    x86_64) echo linux-x64 ;;
    *) echo "対応していない CPU" >&2; exit 1 ;;
  esac
}

bundle() { # <kanade.target>
  local target=$1 tmp
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' RETURN
  # KANADE_ENGINE_DIR: 別の所（claude-lab の job）で作って受け取ったエンジン（kanade.target は $target と合わせる）
  local engine=${KANADE_ENGINE_DIR:-desktop/build/install/kanade-engine}
  # KANADE_FLAVOR=rust: エンジンは相手の機械で cargo で組むので、jar の代わりに Rust のソースを送る
  local parts=(engine) extra=()
  A=app/build/generated/kanadeAssets
  mkdir -p "$tmp/b/data" "$tmp/b/docs" .cache
  if [ "$FLAVOR" = rust ]; then
    parts=(); extra=(--exclude=rust/target rust resources/strings core/src/main/resources/dev/mooma/kanade/core/dict/emoji-shortcodes.tsv scripts/sherpa-capi.sh)
  else
    [ -n "${KANADE_ENGINE_DIR:-}" ] || ./gradlew -q :desktop:installDist -Pkanade.target="$target"
    mkdir -p "$tmp/b/engine"
    cp -r "$engine/lib" "$tmp/b/engine/lib"
  fi
  cp $A/system.kdic.kgz $A/reverse.kdic.kgz $A/connection.kcon.kgz $A/pos.kpos $A/symbol.ksym $A/emoji.ksym $A/english.ksym $A/zenz.gguf $A/mozc-dictionary-license.txt "$tmp/b/data/"
  cp docs/THIRD-PARTY.md "$tmp/b/docs/"
  [ -f LICENSE ] && cp LICENSE "$tmp/b/"
  [ -f docs/LINUX-USAGE.md ] && cp docs/LINUX-USAGE.md "$tmp/b/docs/"
  tar -czf .cache/linux-bundle.tgz --exclude=.git \
    --exclude='third_party/llama.cpp/models' --exclude='third_party/llama.cpp/docs' \
    --exclude='third_party/whisper.cpp/models' --exclude='third_party/whisper.cpp/examples' \
    --exclude='third_party/whisper.cpp/bindings' --exclude='third_party/whisper.cpp/samples' \
    native third_party/llama.cpp third_party/whisper.cpp linux ${extra[@]+"${extra[@]}"} -C "$tmp/b" ${parts[@]+"${parts[@]}"} data docs $([ -f LICENSE ] && echo LICENSE)
  ls -la .cache/linux-bundle.tgz
}

case "${1:-}" in
  bundle)
    bundle "${2:-linux-aarch64}" ;;
  build)
    HOST=$2
    TARGET=$(target_of "$HOST")
    bundle "$TARGET"
    # JDK（JNI のヘッダーと jlink）を手元で gh から落として送る（相手の curl では GitHub が 504 を返すことがある）
    if ! ssh -o BatchMode=yes "$HOST" "test -x ~/.cache/kanade-build/jdk-21.0.12.1+1/bin/jlink"; then
      ARCH=${TARGET#linux-}
      mkdir -p .cache/jdk
      JDK=OpenJDK21U-jdk_${ARCH}_linux_hotspot_21.0.12.1_1.tar.gz
      [ -f ".cache/jdk/$JDK" ] || gh release download jdk-21.0.12.1+1 -R adoptium/temurin21-binaries -p "$JDK" -D .cache/jdk
      ssh -o BatchMode=yes "$HOST" "mkdir -p ~/.cache/kanade-build"
      scp -q -o BatchMode=yes ".cache/jdk/$JDK" "$HOST:.cache/kanade-build/jdk.tar.gz"
    fi
    ssh -o BatchMode=yes "$HOST" "mkdir -p ~/$REMOTE && cd ~/$REMOTE && rm -rf native third_party linux engine data docs rust resources core scripts"
    scp -q -o BatchMode=yes .cache/linux-bundle.tgz "$HOST:$REMOTE/bundle.tgz"
    ssh -o BatchMode=yes "$HOST" "cd ~/$REMOTE && tar -xzf bundle.tgz && rm bundle.tgz && KANADE_FLAVOR=$FLAVOR KANADE_PORTABLE=${KANADE_PORTABLE:-0} KANADE_CPU_LEVEL=${KANADE_CPU_LEVEL:-v3} KANADE_VERSION='${KANADE_VERSION:-}' bash linux/build.sh" ;;
  install)
    HOST=$2; shift 2
    ssh -o BatchMode=yes "$HOST" "bash -c 'cd ~/$REMOTE/dist/Kanade-linux-*/ && ./install.sh $*'" ;;
  fetch)
    mkdir -p $DIST
    scp -o BatchMode=yes "$2:$REMOTE/dist/Kanade-linux-*.tar.gz" "$2:$REMOTE/dist/Kanade-linux-*.version" $DIST/ ;;
  log)
    ssh -o BatchMode=yes "$2" "tail -n ${3:-40} \${XDG_STATE_HOME:-\$HOME/.local/state}/kanade/engine.log" ;;
  *)
    sed -n 2,8p "$0"; exit 2 ;;
esac
