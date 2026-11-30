#!/usr/bin/env bash
# fcitx5 のアドオン → Rust の kanade-engine を、root の要らない podman の中の本物の fcitx5 で試す。
#   linux/fcitx5/test/run.sh [--zenz]      記録は linux/fcitx5/test/out/（git に入れない）
# 先に rust/target/release/kanade-engine（cd rust && cargo build --release）と app の辞書（app/build/generated/kanadeAssets）が要る。
set -euo pipefail
root="$(cd "$(dirname "$0")/../../.." && pwd)"
here="$root/linux/fcitx5/test"
zenz=0; [ "${1:-}" = --zenz ] && zenz=1
image=localhost/kanade-fcitx5-test
podman image exists "$image" || podman build -t "$image" -f "$here/Containerfile" "$here"
out="$here/out"; rm -rf "$out"; mkdir -p "$out"
# SELinux の札は貼り替えない（label=disable）。リポジトリは読むだけ、記録の置き場だけ書く
podman run --rm --security-opt label=disable -v "$root:$root:ro" -v "$out:/tmp/out" \
  -e KANADE_ROOT="$root" -e KANADE_OUT=/tmp/out -e KANADE_ZENZ=$zenz -e KANADE_TEST_DEBUG=${KANADE_TEST_DEBUG:-} "$image" bash "$here/inside.sh"
