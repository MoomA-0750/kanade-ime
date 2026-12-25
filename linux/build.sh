#!/bin/bash
# Linux 版の配布物を、使う機械（aarch64 / x86_64）の上で組み立てる。scripts/linux.sh bundle で作った束を展開した中で動かす。
# zenz・whisper（llama.cpp / whisper.cpp）は、既定ではこの機械向けにビルドする（x86_64 は -march=native、aarch64 は -mcpu=native。別の CPU の機械では遅いか動かないことがある）。
# 配布向け（KANADE_PORTABLE=1）では -DGGML_NATIVE=OFF で組む（x86_64 は KANADE_CPU_LEVEL=v2|v3、既定 v3［AVX2 等、非 AVX2 CPU では SIGILL］。aarch64 は armv8-a）。
# KANADE_VERSION で版（既定は YYYY.MM.DD.HHMM）を指定でき、tar.gz 作成後に dist/Kanade-linux-<arch>.version へ書き出す。
# 要るもの: cmake・C/C++ のコンパイラ・fcitx5 の開発用のヘッダー（Arch は fcitx5 に入っている）・gettext（msgfmt。画面の日本語の訳）・curl。JDK はなければ落とす
# 設定の画面の QML 版（qt/kanade-settings-qt）は、Qt 6.5 以上（qt6-base・qt6-declarative・訳の道具 lrelease）と libxkbcommon の開発用のファイルがあるときだけ組む
# 出力: dist/Kanade-linux-<arch>/ と dist/Kanade-linux-<arch>.tar.gz と dist/Kanade-linux-<arch>.version
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD
case "$(uname -m)" in
  aarch64|arm64) ARCH=aarch64 ;;
  x86_64) ARCH=x64 ;;
  *) echo "この CPU には対応していません: $(uname -m)"; exit 1 ;;
esac
JOBS=$(nproc)
CACHE=${KANADE_BUILD_CACHE:-$HOME/.cache/kanade-build}
mkdir -p "$CACHE"
# エンジン: kotlin（既定）か rust。rust は cargo と ALSA の開発用のファイル（pkg-config の alsa）も要る
FLAVOR=${KANADE_FLAVOR:-kotlin}
case "$FLAVOR" in kotlin|rust) ;; *) echo "KANADE_FLAVOR は kotlin か rust"; exit 2 ;; esac
PORTABLE=${KANADE_PORTABLE:-0}
case "$PORTABLE" in 0|1) ;; *) echo "KANADE_PORTABLE は 0 か 1"; exit 2 ;; esac
CPU_LEVEL=${KANADE_CPU_LEVEL:-v3}
case "$CPU_LEVEL" in v2|v3) ;; *) echo "KANADE_CPU_LEVEL は v2 か v3"; exit 2 ;; esac
VERSION=${KANADE_VERSION:-$(date +%Y.%m.%d.%H%M)}
# CMake の中間物はソースの場所とフラグを覚える。Rust 版・配布向けは置き場を分ける
BUILD=$CACHE
if [ "$FLAVOR" = rust ] && [ "$PORTABLE" = 1 ]; then BUILD=$CACHE/rust-portable-$CPU_LEVEL
elif [ "$FLAVOR" = rust ]; then BUILD=$CACHE/rust
elif [ "$PORTABLE" = 1 ]; then BUILD=$CACHE/portable-$CPU_LEVEL
fi

GGML_ARGS=()
if [ "$PORTABLE" = 1 ]; then
  GGML_ARGS+=(-DGGML_NATIVE=OFF)
  if [ "$ARCH" = aarch64 ]; then
    GGML_ARGS+=(-DGGML_CPU_ARM_ARCH=armv8-a)
  elif [ "$CPU_LEVEL" = v2 ]; then
    GGML_ARGS+=(-DGGML_SSE42=ON -DGGML_AVX=OFF -DGGML_AVX2=OFF -DGGML_FMA=OFF -DGGML_F16C=OFF -DGGML_BMI2=OFF)
  else
    GGML_ARGS+=(-DGGML_SSE42=ON -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON)
  fi
  echo "配布向けビルドを有効化（ARCH=$ARCH, CPU_LEVEL=$CPU_LEVEL, VERSION=$VERSION）"
fi

# JNI のヘッダーと jlink に使う JDK（Temurin 21）。JAVA_HOME に jlink があればそれを使う
if [ -z "${JAVA_HOME:-}" ] || [ ! -x "$JAVA_HOME/bin/jlink" ]; then
  JDK_TAG="jdk-21.0.12.1+1"
  JDK_DIR="$CACHE/$JDK_TAG"
  if [ ! -x "$JDK_DIR/bin/jlink" ]; then
    # 置いてあればそれを使う（scripts/linux.sh build が手元で gh から落として送る。curl では GitHub が 504 を返すことがある）
    if [ ! -f "$CACHE/jdk.tar.gz" ]; then
      echo "JDK を落とす（$JDK_TAG、$ARCH）"
      curl -fL --retry 3 -o "$CACHE/jdk.tar.gz" \
        "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.12.1%2B1/OpenJDK21U-jdk_${ARCH}_linux_hotspot_21.0.12.1_1.tar.gz"
    fi
    tar -C "$CACHE" -xzf "$CACHE/jdk.tar.gz"
    rm "$CACHE/jdk.tar.gz"
  fi
  export JAVA_HOME="$JDK_DIR"
fi

echo "zenz・whisper のネイティブをビルドする"
for lib in zenz whisper; do
  src=native; [ "$lib" = whisper ] && src=native/whisper
  cmake -S "$src" -B "$BUILD/build-$lib" -DCMAKE_BUILD_TYPE=Release -DJAVA_HOME="$JAVA_HOME" "${GGML_ARGS[@]}" >/dev/null
  cmake --build "$BUILD/build-$lib" --target "kanade_$lib" -j"$JOBS" 2>&1 | grep -E "error|Built target kanade" || true
  test -f "$BUILD/build-$lib/libkanade_$lib.so"
done

if [ "$FLAVOR" = rust ]; then
  echo "Rust 版のエンジンをビルドする"
  PATH="$PATH:$HOME/.cargo/bin" CARGO_TARGET_DIR="$CACHE/rust-target" \
    cargo build --manifest-path rust/Cargo.toml --release --locked -p kanade-server --features audio
fi

echo "fcitx5 のアドオンをビルドする"
cmake -S linux/fcitx5 -B "$BUILD/build-fcitx5" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr >/dev/null
cmake --build "$BUILD/build-fcitx5" -j"$JOBS" 2>&1 | grep -E "error|Built target" || true
test -f "$BUILD/build-fcitx5/kanade.so"

python3 linux/settings/tests/check-i18n.py

QT_BUILT=0
if cmake -S linux/settings/qt -B "$BUILD/build-settings-qt" -DCMAKE_BUILD_TYPE=Release -DKANADE_TESTS=OFF >/dev/null 2>&1; then
  echo "設定の画面の QML 版をビルドする"
  cmake --build "$BUILD/build-settings-qt" -j"$JOBS" 2>&1 | grep -E "error|Built target kanade-settings-qt" || true
  [ -x "$BUILD/build-settings-qt/kanade-settings-qt" ] && QT_BUILT=1
else
  echo "Qt 6 の開発用のファイルがないので、設定の画面の QML 版は組まない（GTK 版だけ）"
fi

NAME="Kanade-linux-$ARCH"
D="$ROOT/dist/$NAME"
rm -rf "$D"
mkdir -p "$D/bin" "$D/native" "$D/fcitx5" "$D/data" "$D/settings"
if [ "$FLAVOR" = kotlin ]; then
  echo "実行環境を作る（jlink）"
  "$JAVA_HOME/bin/jlink" --add-modules java.base,java.desktop --strip-debug --no-header-files --no-man-pages \
    --compress zip-6 --output "$D/runtime"
  cp -r engine/lib "$D/lib"
else
  install -m755 "$CACHE/rust-target/release/kanade-engine" "$D/bin/kanade-engine"
  strip -S "$D/bin/kanade-engine"
  bash scripts/sherpa-capi.sh "linux-$ARCH" "$D/native"
fi
cp "$BUILD/build-zenz/libkanade_zenz.so" "$BUILD/build-whisper/libkanade_whisper.so" "$D/native/"
cp "$BUILD/build-fcitx5/kanade.so" linux/fcitx5/kanade.conf "$D/fcitx5/"
# アドオンの日本語の訳（.so の隣の locale/ から読む）
cp -r "$BUILD/build-fcitx5/locale" "$D/fcitx5/"
cp linux/fcitx5/kanade-addon.conf "$D/fcitx5/"
cp linux/settings/kanade-settings-gtk.py linux/settings/dev.mooma.kanade.Settings.desktop "$D/settings/"
# GTK 版の日本語の訳（kanade-settings-gtk.py の隣の locale/ から読む）
mkdir -p "$D/settings/locale/ja/LC_MESSAGES"
msgfmt --check -o "$D/settings/locale/ja/LC_MESSAGES/kanade-settings.mo" linux/settings/po/ja.po
cp linux/settings/kanade-settings "$D/bin/kanade-settings"
if [ "$QT_BUILT" = 1 ]; then
  mkdir -p "$D/qt"
  install -m755 "$BUILD/build-settings-qt/kanade-settings-qt" "$D/qt/kanade-settings-qt"
fi
cp data/* "$D/data/"
cp linux/install.sh linux/uninstall.sh docs/THIRD-PARTY.md "$D/"
[ -f LICENSE ] && cp LICENSE "$D/"
[ -f docs/LINUX-USAGE.md ] && cp docs/LINUX-USAGE.md "$D/"
# Rust 版は実行ファイルそのものが bin/kanade-engine（ネイティブ・設定の画面は自分の場所から見つける）
[ "$FLAVOR" = rust ] || cat > "$D/bin/kanade-engine" <<'SH'
#!/bin/sh
# Kanade のエンジン（fcitx5 のアドオンが、最初のキーで「serve」で起こす）。KANADE_JAVA_OPTS で JVM に設定を足せる（試験用）
ROOT=$(cd "$(dirname "$0")/.." && pwd)
exec "$ROOT/runtime/bin/java" $KANADE_JAVA_OPTS -Xmx512m -Dfile.encoding=UTF-8 -Dstdout.encoding=UTF-8 -Dstderr.encoding=UTF-8 \
  -Dkanade.settings="$ROOT/bin/kanade-settings" -cp "$ROOT/lib/*" dev.mooma.kanade.desktop.MainKt "$@"
SH
# 設定の画面の入口は bin/kanade-settings（選び役。GTK 版と QML 版のどちらかに置き換わる）
cat > "$D/bin/kanade-settings-gtk" <<'SH'
#!/bin/sh
# 設定の画面の GTK 版（GTK4・libadwaita。python-gobject と libadwaita が要る）。引数は開くページ（input・voice・dictionary・snippets・backup・usage）
ROOT=$(cd "$(dirname "$0")/.." && pwd)
exec python3 "$ROOT/settings/kanade-settings-gtk.py" "$@"
SH
chmod +x "$D/bin/kanade-engine" "$D/bin/kanade-settings" "$D/bin/kanade-settings-gtk" "$D/install.sh" "$D/uninstall.sh"
TAR_TMP="$ROOT/dist/.$NAME.tar.gz.tmp"
rm -f "$TAR_TMP"
tar -C "$ROOT/dist" -czf "$TAR_TMP" "$NAME"
mv -f "$TAR_TMP" "$ROOT/dist/$NAME.tar.gz"
printf '%s\n' "$VERSION" > "$ROOT/dist/$NAME.version"
du -sh "$D" "$ROOT/dist/$NAME.tar.gz"
echo "版: $VERSION"
