#!/bin/bash
# 設定の画面の描画の遅れを、同じ 1 つのプロセスで同じ操作をして測る（REQ-153）。APK=… で測る版を替える
# 1 回目の操作は温めに使い、2 回目からを数える
set -uo pipefail
cd "$(dirname "$0")/.."
. <(sed -n '/^P=/,/^settings_open()/{/^settings_open()/!p}' scripts/m3e-shots.sh)
adb shell am force-stop $P; adb shell am start -W -n $P/.SettingsActivity >/dev/null; sleep 5
xy=$(dump | grep 'text="入力と変換"' | center); [ -n "$xy" ] || { echo "入力と変換が見つからない"; exit 1; }
round() {
  for i in 1 2 3; do adb shell input swipe 540 1900 540 700 300; sleep 1; adb shell input swipe 540 700 540 1900 300; sleep 1; done
  adb shell input swipe 540 700 540 1900 100; sleep 2
  for i in 1 2 3; do adb shell input tap $xy; sleep 2; adb shell input swipe 540 1900 540 700 300; sleep 1; adb shell input keyevent BACK; sleep 2; done
}
round
for n in 1 2 3; do gfx_reset; round; gfx "settings-$n"; done
