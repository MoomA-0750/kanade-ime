#!/usr/bin/env bash
# kanade-server の feature `audio`（cpal）を、ALSA の開発用ファイルを入れずに組むための道具。
# alsa-lib-devel の rpm を .cache/alsa-dev に展開し、pkg-config の置き場を出力する（Fedora。sudo 不要）。
# 使い方: export PKG_CONFIG_PATH=$(scripts/alsa-dev-prepare.sh) && (cd rust && cargo build --release -p kanade-server --features audio)
set -euo pipefail
cd "$(dirname "$0")/.."
d=.cache/alsa-dev
if [ ! -f "$d/usr/lib64/pkgconfig/alsa.pc" ]; then
  mkdir -p "$d"
  (cd "$d" && dnf download -q alsa-lib-devel.x86_64 >&2 && rpm2cpio alsa-lib-devel-*.x86_64.rpm | cpio -idm >&2)
  r=$PWD/$d/usr
  ln -sf /usr/lib64/libasound.so.2 "$d/usr/lib64/libasound.so"
  sed -i "s|^prefix=.*|prefix=$r|;s|^libdir=.*|libdir=$r/lib64|;s|^includedir=.*|includedir=$r/include|" "$d/usr/lib64/pkgconfig/alsa.pc"
fi
echo "$PWD/$d/usr/lib64/pkgconfig"
