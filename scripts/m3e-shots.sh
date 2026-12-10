#!/bin/bash
# 画面と動きを撮る・描画の遅れ（gfxinfo）を測る。エミュレーターの上で回す（REQ-153、docs/m3e-audit.md）
#   claude-lab job build . --on tofu --wait 3600 --emulator --pull build/m3eshots -- \
#     './gradlew -q :app:assembleDebug -Pkanade.abis=x86_64 && bash scripts/m3e-shots.sh [settings keyboard]'
set -uo pipefail
cd "$(dirname "$0")/.."
P=dev.mooma.kanade; IME=$P/.KanadeInputMethodService
S=build/m3eshots; mkdir -p $S
CONTACTS=com.google.android.contacts

adb() { command adb "$@" </dev/null; }
dump() { adb shell uiautomator dump /sdcard/u.xml >/dev/null 2>&1; adb shell cat /sdcard/u.xml | tr '>' '\n'; }
center() { grep -o 'bounds="\[[0-9]*,[0-9]*\]\[[0-9]*,[0-9]*\]' | head -1 | grep -o '[0-9]\+' | tr '\n' ' ' | awk '{if(NF==4) print int(($1+$3)/2), int(($2+$4)/2)}'; }
# tapt <文字>: text か content-desc が一致する部品を押す
tapt() { local xy; xy=$(dump | grep -E "(text|content-desc)=\"$1\"" | center); if [ -n "$xy" ]; then adb shell input tap $xy; sleep 2; else echo "見つからない: $1"; return 1; fi; }
shot() { sleep 1; adb exec-out screencap -p > $S/$1.png; echo "shot $1"; }
swipe_up() { adb shell input swipe 540 1900 540 600 250; sleep 2; }
gfx_reset() { adb shell dumpsys gfxinfo $P reset >/dev/null; }
gfx() { echo "== gfx $1"; adb shell dumpsys gfxinfo $P | grep -E 'Total frames rendered|Janky frames:|percentile|Number Missed Vsync|Number Slow UI thread' | head -9; }
# rec <名前> <秒> <命令…>: 実時間で録りながら命令を走らせる
rec() { local n=$1 t=$2; shift 2; adb shell screenrecord --time-limit $t --bit-rate 8000000 /sdcard/$n.mp4 & local r=$!; sleep 1; "$@"; wait $r; adb pull /sdcard/$n.mp4 $S/$n.mp4 >/dev/null; echo "rec $n"; }
prefs() { adb shell am force-stop $P; printf '<?xml version="1.0" encoding="utf-8" standalone="yes" ?>\n<map><string name="soft_keyboard">ALWAYS</string>%s</map>\n' "${1:-}" | command adb shell "run-as $P sh -c 'mkdir -p shared_prefs; cat > shared_prefs/kanade.xml'"; adb shell ime enable $IME >/dev/null; adb shell ime set $IME >/dev/null; sleep 2; }

adb install -r app/build/outputs/apk/debug/app-debug.apk >/dev/null
adb shell cmd locale set-app-locales $P --locales ja-JP
adb shell wm size; adb shell wm density
prefs

settings_open() { adb shell am force-stop $P; adb shell ime enable $IME >/dev/null; adb shell ime set $IME >/dev/null; adb shell am start -W -n $P/.SettingsActivity >/dev/null; sleep 4; }

settings() {
  gfx_reset
  settings_open; shot s00-list
  swipe_up; shot s01-list-bottom
  # 区分の名前は画面の文言から拾う
  local titles; titles=$(grep -o 'name="app_category_[a-z_]*_title">[^<]*' app/src/main/res/values-ja/strings*.xml | sed 's/.*>//')
  [ -n "$titles" ] || echo "区分の名前が拾えない"
  local i=0
  while IFS= read -r t; do
    settings_open
    tapt "$t" || { swipe_up; tapt "$t" || continue; }
    i=$((i+1)); shot s1$i-top
    swipe_up; shot s1$i-mid
    swipe_up; swipe_up; swipe_up; shot s1$i-end
  done <<<"$titles"
  gfx settings
}

keyboard() {
  adb shell am force-stop $CONTACTS
  prefs
  adb shell am start -W -a android.intent.action.INSERT -t vnd.android.cursor.dir/contact >/dev/null; sleep 5
  local xy; xy=$(dump | grep 'class="android.widget.EditText"' | center)
  for i in 1 2 3; do [ -n "$xy" ] && adb shell input tap $xy; sleep 3; adb shell dumpsys input_method | grep -q 'mInputShown=true' && break; done
  shot k00-keyboard
}

for part in ${@:-settings keyboard}; do $part; done
