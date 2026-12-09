#!/usr/bin/env bash
# fcitx5 のアドオン → Rust の kanade-engine を、root の要らない podman の中の本物の fcitx5 で試す。
#   linux/fcitx5/test/run.sh [--zenz]      記録は linux/fcitx5/test/out/（git に入れない）
#   linux/fcitx5/test/run.sh --reconv      選んだ文字の再変換（Rust は未対応なので、配布するのと同じ Kotlin のエンジンで）
#   linux/fcitx5/test/run.sh --apps        アプリごとの打ち始め（同じく Kotlin のエンジン。Hyprland の口は試験がまねる）
# 先に rust/target/release/kanade-engine（cd rust && cargo build --release）と app の辞書（app/build/generated/kanadeAssets）が要る。
set -euo pipefail
root="$(cd "$(dirname "$0")/../../.." && pwd)"
here="$root/linux/fcitx5/test"
zenz=0; [ "${1:-}" = --zenz ] && zenz=1
reconv=0
apps=0; [ "${1:-}" = --apps ] && apps=1
if [ "${1:-}" = --reconv ] || [ "$apps" = 1 ]; then
  [ "$apps" = 1 ] || reconv=1
  [ -n "${KANADE_PREBUILT:-}" ] || JAVA_HOME=${JAVA_HOME:-$HOME/.local/opt/jdk-21.0.12.1+1} "$root/gradlew" -p "$root" -q :desktop:installDist
fi
image=localhost/kanade-fcitx5-test
podman image exists "$image" || podman build -t "$image" -f "$here/Containerfile" "$here"
out="$here/out"; rm -rf "$out"; mkdir -p "$out"
# SELinux の札は貼り替えない（label=disable）。リポジトリは読むだけ、記録の置き場だけ書く
podman run --rm --security-opt label=disable -v "$root:$root:ro" -v "$out:/tmp/out" \
  -e KANADE_ROOT="$root" -e KANADE_OUT=/tmp/out -e KANADE_ZENZ=$zenz -e KANADE_RECONV=$reconv -e KANADE_APPS=$apps -e KANADE_TEST_DEBUG=${KANADE_TEST_DEBUG:-} "$image" bash "$here/inside.sh"
