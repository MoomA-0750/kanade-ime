#!/bin/bash
# 画面と動きを撮る・描画の遅れ（gfxinfo）を測る。エミュレーターの上で回す（REQ-153、docs/m3e-audit.md）
#   claude-lab job build . --on tofu --wait 3600 --emulator --pull build/m3eshots -- \
#     './gradlew -q :app:assembleDebug -Pkanade.abis=x86_64 && bash scripts/m3e-shots.sh [settings keyboard]'
set -uo pipefail
cd "$(dirname "$0")/.."
P=dev.mooma.kanade; IME=$P/.KanadeInputMethodService
S=${S:-build/m3eshots}; mkdir -p $S
APK=${APK:-app/build/outputs/apk/debug/app-debug.apk}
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

adb install -r "$APK" >/dev/null
adb shell cmd locale set-app-locales $P --locales ja-JP
adb shell wm size; adb shell wm density
prefs
adb shell appops set $P SYSTEM_ALERT_WINDOW allow
adb shell pm grant $P android.permission.RECORD_AUDIO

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
    tapt "$t" || { swipe_up; tapt "$t" || { swipe_up; tapt "$t" || continue; }; }
    i=$((i+1)); shot s1$i-top
    swipe_up; shot s1$i-mid
    swipe_up; swipe_up; swipe_up; shot s1$i-end
  done <<<"$titles"
  gfx settings
}

# 戻るでキーボードが閉じたときに出し直す
reopen() { adb shell dumpsys input_method | grep -q 'mInputShown=true' && return; local xy; xy=$(dump | grep 'class="android.widget.EditText"' | center); [ -n "$xy" ] && adb shell input tap $xy; sleep 3; }

keyboard() {
  adb shell am force-stop $CONTACTS
  prefs
  adb shell am start -W -a android.intent.action.INSERT -t vnd.android.cursor.dir/contact >/dev/null; sleep 5
  local xy; xy=$(dump | grep 'class="android.widget.EditText"' | center)
  for i in 1 2 3; do [ -n "$xy" ] && adb shell input tap $xy; sleep 3; adb shell dumpsys input_method | grep -q 'mInputShown=true' && break; done
  shot k00-keyboard
  # 座標は 1080x2400（AVD clab36）の既定のグライドの配列
  # 押している最中・払っている途中
  adb shell 'input motionevent DOWN 486 1790; sleep 0.5; screencap -p /sdcard/a.png; input motionevent UP 486 1790'; adb pull /sdcard/a.png $S/k01-press.png >/dev/null
  adb shell 'input motionevent DOWN 380 1790; input motionevent MOVE 330 1740; input motionevent MOVE 300 1710; sleep 0.4; screencap -p /sdcard/a.png; input motionevent UP 300 1710'; adb pull /sdcard/a.png $S/k02-swipe.png >/dev/null
  gfx_reset
  for i in $(seq 1 8); do for x in 486 810 108 648 270; do adb shell input tap $x 1790; done; done
  for i in 1 2 3 4 5 6; do adb shell input swipe 108 1925 970 1790 700; sleep 0.3; done
  gfx typing-glide
  # 日本語にして打ち、候補の出るところ
  adb shell input tap 196 2198; sleep 1; shot k03-ja
  for x in 864 648; do adb shell input tap $x 1925; done; adb shell input tap 918 1790; adb shell input tap 700 1790; sleep 1; shot k04-composing
  adb shell input tap 528 2198; shot k05-candidates
  adb shell input tap 978 2198; sleep 1
  gfx_reset
  adb shell input swipe 196 2198 196 2050 150; shot k06-emoji
  adb shell input keyevent BACK; shot k07-emoji-back
  reopen
  adb shell input swipe 196 2198 196 2340 150; shot k08-clipboard
  adb shell input keyevent BACK; shot k09-clipboard-back
  reopen
  gfx panels
  adb shell input swipe 73 2198 73 2340 150; sleep 1; shot k10-float
  adb shell cmd uimode night yes; sleep 3; xy=$(dump | grep 'class="android.widget.EditText"' | center); [ -n "$xy" ] && adb shell input tap $xy; sleep 3; shot k11-dark
  adb shell cmd uimode night no
}

transitions() {
  settings_open
  nav() { tapt 入力と変換; adb shell input keyevent BACK; sleep 2; }
  rec t-settings 14 nav
  # 戻る操作の途中（左の端から指を置いたまま）
  settings_open; tapt 入力と変換
  adb shell 'input motionevent DOWN 3 1200; input motionevent MOVE 120 1200; input motionevent MOVE 400 1200; sleep 0.4; screencap -p /sdcard/a.png; input motionevent CANCEL 400 1200'; adb pull /sdcard/a.png $S/t-predictive.png >/dev/null; echo "shot t-predictive"
}

for part in ${@:-settings keyboard transitions}; do $part; done
