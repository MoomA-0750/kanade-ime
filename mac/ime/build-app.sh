#!/bin/bash
# 入力方式のアプリ Kanade.app を組み立てる（mac/build.sh が呼ぶ）: build-app.sh <配布物のフォルダ>
set -euo pipefail
cd "$(dirname "$0")"
D=$1
APP="$D/Kanade.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
echo "入力方式のアプリをビルドする"
python3 ../check-strings.py ime
swiftc -O -swift-version 5 -target "$(uname -m)-apple-macos13.0" \
  -framework AppKit -framework InputMethodKit -framework Carbon -framework ApplicationServices -framework AVFoundation \
  Sources/*.swift -o "$APP/Contents/MacOS/Kanade"
cp Info.plist "$APP/Contents/Info.plist"
swift make-icon.swift "$APP/Contents/Resources/icon.tiff"
# 画面の文言（Localizable）と、入力ソースの一覧・入力メニューに出す名前・マイクの許可の説明（InfoPlist。無いと bundle id がそのまま出る）を、
# String Catalog から en.lproj・ja.lproj の .strings／.stringsdict にしてバンドルへ入れる
for c in Resources/*.xcstrings; do xcrun xcstringstool compile "$c" --output-directory "$APP/Contents/Resources"; done
# 署名は mac/build.sh がまとめてする（中にエンジンを入れてから）
