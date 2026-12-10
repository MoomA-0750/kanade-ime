#!/bin/bash
# パネルを出して戻ると、1 段ずつ閉じてキーボードは残るか（V17、SPEC 7-21）。起きているエミュレーター（clab36、1080x2400）で回す
#   ./gradlew :app:prepareKanadeAssets && ./gradlew :app:assembleDebug -Pkanade.abis=x86_64 && bash scripts/m3e-back.sh
# 戻るは、キー（3 ボタンのナビ・物理キー）と、端からの払い（ジェスチャー）の両方で見る。撮った画面は build/m3eshots/b-*
set -uo pipefail
cd "$(dirname "$0")/.."
P=dev.mooma.kanade; IME=$P/.KanadeInputMethodService
S=${S:-build/m3eshots}; mkdir -p "$S"
adb() { command adb "$@" </dev/null; }
adb install -r "${APK:-app/build/outputs/apk/debug/app-debug.apk}" >/dev/null
adb shell am force-stop $P
printf '<?xml version="1.0" encoding="utf-8" standalone="yes" ?>\n<map><string name="soft_keyboard">ALWAYS</string></map>\n' | command adb shell "run-as $P sh -c 'mkdir -p shared_prefs; cat > shared_prefs/kanade.xml'"
shown() { adb shell dumpsys input_method | grep -q 'mInputShown=true' && echo shown || echo hidden; }
open() {
  adb shell am force-stop com.google.android.contacts; adb shell ime enable $IME >/dev/null; adb shell ime set $IME >/dev/null; sleep 1
  adb shell am start -W -a android.intent.action.INSERT -t vnd.android.cursor.dir/contact >/dev/null; sleep 6
  for i in 1 2 3; do [ "$(shown)" = shown ] && break; adb shell input tap 540 1285; sleep 3; done
}
fail=0
# snap <名前> <期待 shown|hidden>
snap() { adb exec-out screencap -p > "$S/b-$1.png"; local got; got=$(shown); echo "$1: $got（期待 $2）"; [ "$got" = "$2" ] || fail=1; }
back() { if [ $how = key ]; then adb shell input keyevent BACK; else adb shell input swipe 2 1200 700 1200 200; fi; sleep 2; }
echo "navigation_mode=$(adb shell settings get secure navigation_mode)（端からの払いは 2 のときだけ効く）"
for how in key gesture; do
  # 絵文字の検索 → 絵文字 → キーボード → 閉じる
  open; adb shell input swipe 196 2198 196 2050 150; sleep 2; adb shell input tap 540 1840; sleep 2; snap $how-1search shown
  back; snap $how-2emoji shown; back; snap $how-3keyboard shown; back; snap $how-4hidden hidden
  # クリップボード → グループ名の欄 → クリップボード → キーボード → 閉じる
  open; adb shell input swipe 196 2198 196 2340 150; sleep 2; snap $how-5clip shown
  adb shell input tap 364 1781; sleep 2; snap $how-6group shown
  back; snap $how-7clip shown; back; snap $how-8keyboard shown; back; snap $how-9hidden hidden
done
[ $fail = 0 ] && echo BACK-OK || echo BACK-NG
exit $fail
