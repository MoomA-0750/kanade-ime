#!/bin/bash
# Linux 版の配布物（tar.gz）を GitHub の Release に載せる。
#   scripts/linux-release.sh            dist/Kanade-linux-x64.tar.gz と .version を使う（同版の aarch64 があれば一緒に載せる）
#   scripts/linux-release.sh --dry-run  実行せずに Release の内容と SHA-256 を表示する
# 外に出す操作（Release の作成）なので、本人の了承を得てから動かす
set -euo pipefail
cd "$(dirname "$0")/.."

DRY=0
case "$#" in
  0) ;;
  1)
    case "$1" in
      --dry-run) DRY=1 ;;
      *) echo "使い方: scripts/linux-release.sh [--dry-run]" >&2; exit 2 ;;
    esac ;;
  *) echo "使い方: scripts/linux-release.sh [--dry-run]" >&2; exit 2 ;;
esac

X64=dist/Kanade-linux-x64.tar.gz
VERFILE=dist/Kanade-linux-x64.version
ARM64=dist/Kanade-linux-aarch64.tar.gz
ARM64_VERFILE=dist/Kanade-linux-aarch64.version

test -f "$X64"
test -f "$VERFILE"
VERSION=$(cat "$VERFILE")
if ! printf '%s' "$VERSION" | grep -Eq '^[0-9A-Za-z._-]+$'; then
  echo "不正な VERSION: '$VERSION'" >&2
  exit 1
fi
TAG=linux-v$VERSION
TARGET=$(git rev-parse HEAD)

ASSETS=("$X64")
gzip -t "$X64"
SHA_LINES="- \`Kanade-linux-x64.tar.gz\`: \`$(sha256sum "$X64" | cut -d' ' -f1)\`"
ARCH_NOTE="x86_64（AVX2 / FMA / F16C / BMI2 対応 CPU、x86-64-v3 相当、AVX-512 不使用）"
INSTALL_ARCHIVE="Kanade-linux-x64.tar.gz"
INSTALL_DIR="Kanade-linux-x64"
if [ -f "$ARM64" ] && [ -f "$ARM64_VERFILE" ] && [ "$(cat "$ARM64_VERFILE")" = "$VERSION" ]; then
  gzip -t "$ARM64"
  ASSETS+=("$ARM64")
  SHA_LINES="$SHA_LINES
- \`Kanade-linux-aarch64.tar.gz\`: \`$(sha256sum "$ARM64" | cut -d' ' -f1)\`"
  ARCH_NOTE="$ARCH_NOTE / aarch64（armv8-a）"
  INSTALL_ARCHIVE="Kanade-linux-<x64|aarch64>.tar.gz"
  INSTALL_DIR="Kanade-linux-<x64|aarch64>"
else
  ARCH_NOTE="$ARCH_NOTE。\`aarch64\` は未同梱（ソースからビルドしてください）"
fi

if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
  if [ "$DRY" = 1 ]; then
    echo "警告: 作業ツリーに未コミット変更があります" >&2
  else
    echo "エラー: 作業ツリーに未コミット変更があるため中断します" >&2
    exit 1
  fi
fi

if ! git branch -r --contains "$TARGET" | grep -q 'origin/main'; then
  if [ "$DRY" = 1 ]; then
    echo "警告: TARGET ($TARGET) はまだ origin/main に push されていません" >&2
  else
    echo "エラー: TARGET ($TARGET) は origin/main に push されていません" >&2
    exit 1
  fi
fi

NOTES=$(cat <<EOF
Kanade for Linux（fcitx5 版）$VERSION

### 対応アーキテクチャ・要件
- アーキテクチャ: $ARCH_NOTE
- システム: glibc 2.38 以上・\`libstdc++\`（GCC 13 以上 / \`GLIBCXX_3.4.32\`）、fcitx5（GTK 版設定画面は GTK4 / libadwaita、QML 版 \`--qt\` は Qt 6.8 以上）。Java の事前導入・sudo は不要
- 目安: Debian 13 以降、Ubuntu 25.04 以降、Fedora 39 以降、Arch Linux（Ubuntu 24.04 LTS は Qt 6.4 のため \`--qt\` 配布バイナリ非対応。Debian 12 以前・Ubuntu 22.04 は本体非対応）

### インストール
\`\`\`sh
tar -xzf $INSTALL_ARCHIVE
cd $INSTALL_DIR
./install.sh --voice --add-im
# Hyprland / Omarchy / KDE 等で QML 版の設定画面を使う場合（追加）
./install.sh --qt
\`\`\`

事前依存パッケージ（Arch Linux / Fedora / Ubuntu・Debian）と fcitx5 有効化・アンインストール手順は [README](https://github.com/MoomA-0750/kanade-ime#linux-版のインストール) および同梱の \`LINUX-USAGE.md\` を参照してください。

### SHA-256
$SHA_LINES
EOF
)

echo "版 $VERSION / $TAG / target $TARGET"
if [ "$DRY" = 1 ]; then
  echo "--- DRY RUN NOTES ---"
  printf '%s\n' "$NOTES"
  exit 0
fi

gh release create "$TAG" "${ASSETS[@]}" --title "Kanade for Linux $VERSION" --target "$TARGET" --notes "$NOTES"
