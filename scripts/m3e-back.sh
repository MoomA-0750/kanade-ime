#!/bin/bash
# パネルを出して戻ると、パネルだけ閉じてキーボードは残るか（V17、SPEC 9-6）。エミュレーターの上で回す
#   claude-lab job build . --emulator --pull build/m3eshots -- \
#     './gradlew -q :app:assembleDebug -Pkanade.abis=x86_64 && bash scripts/m3e-back.sh'
set -uo pipefail
cd "$(dirname "$0")/.."
. <(sed -n '/^P=/,/^settings_open()/{/^settings_open()/!p}' scripts/m3e-shots.sh)
fail=0
# 戻るでキーボードが閉じたときに出し直す
reopen() { shown | grep -q shown && return; local xy; for t in 1 2 3; do xy=$(dump | grep 'class="android.widget.EditText"' | center); [ -n "$xy" ] && adb shell input tap $xy; sleep 3; shown | grep -q shown && return; done; }
echo "navigation_mode=$(adb shell settings get secure navigation_mode)"
shown() { adb shell dumpsys input_method | grep -q 'mInputShown=true' && echo shown || echo hidden; }
check() { local got; got=$(shown); echo "$1: $got（期待 $2）"; [ "$got" = "$2" ] || fail=1; }

adb shell am force-stop $CONTACTS
adb logcat -c
adb shell am start -W -a android.intent.action.INSERT -t vnd.android.cursor.dir/contact >/dev/null; sleep 5
reopen; check open shown
edge() { adb shell input swipe 2 1200 700 1200 200; }
for how in key gesture; do
  for panel in emoji:2050 clipboard:2340; do
    reopen
    adb shell input swipe 196 2198 196 ${panel#*:} 150; sleep 1; shot b-$how-${panel%:*}
    if [ $how = key ]; then adb shell input keyevent BACK; else edge; fi
    sleep 2; shot b-$how-${panel%:*}-back; check "$how ${panel%:*} 1回目" shown
    if [ $how = key ]; then adb shell input keyevent BACK; else edge; fi
    sleep 2; check "$how ${panel%:*} 2回目" hidden
  done
done
adb logcat -d | grep -E 'KanadeBack|OnBackInvoked|OnBackDispatcher|ImeBack|BackNavigation' | tail -80
[ $fail = 0 ] && echo BACK-OK || echo BACK-NG
