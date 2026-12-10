#!/bin/bash
# REQ-153 の確認を 1 回の job で通す: 組み立て・単体試験・lint → 直す前（950a3ad）の組み立て → エミュレーターで戻る・撮影・gfxinfo
#   claude-lab job build . --mem 7G --wait 14400 --pull build/m3eshots -- 'bash scripts/m3e-job.sh'
# gradle とエミュレーターを同時に動かすと小さい VM が固まるので、組み終えて daemon を止めてから起こす
set -uo pipefail
cd "$(dirname "$0")/.."
O=$PWD/build/m3eshots; mkdir -p "$O"
BASE=950a3ad
say() { echo "== $* ($(date +%T))"; }

say build
# 部品の取得先（GitHub など）は時々 503 を返すので、数回やり直す
assets() { for t in 1 2 3 4 5; do ./gradlew -q :app:prepareKanadeAssets --rerun && return 0; echo "assets 失敗 $t 回目"; sleep 45; done; return 1; }
assets || exit 1
./gradlew -q :app:assembleDebug -Pkanade.abis=x86_64 || exit 1
# 引数 gfx: 試験や撮影はせず、設定の画面の描画の比較だけをする
MODE=${1:-all}
if [ "$MODE" = all ]; then
say test
scripts/rust-dict-prepare.sh /tmp/kd >"$O/dict.log" 2>&1
KANADE_DICT_DIR=/tmp/kd ./gradlew :core:test :desktop:test :app:testDebugUnitTest >"$O/test.log" 2>&1; echo "test rc=$?"
say lint
./gradlew :app:lintDebug >"$O/lint.log" 2>&1; echo "lint rc=$?"
cp app/build/reports/lint-results-debug.txt "$O/lint-results.txt" 2>/dev/null
fi

say base-build
./gradlew --stop -q
B=$HOME/base   # /tmp はメモリ上なので置かない
rm -rf "$B" && git clone -q . "$B" && git -C "$B" checkout -q $BASE && cp -a .cache "$B/"
(cd "$B" && git submodule update --init -q && assets && ./gradlew -q :app:assembleDebug -Pkanade.abis=x86_64) >"$O/base-build.log" 2>&1
echo "base rc=$?"
cp "$B"/app/build/outputs/apk/debug/app-debug.apk "$HOME/base.apk"
./gradlew --stop -q

say emulator
emulator -avd clab36 -no-window -no-snapshot -no-audio -no-boot-anim -gpu swiftshader_indirect >"$HOME/clab-emulator.log" 2>&1 &
trap 'adb -s emulator-5554 emu kill >/dev/null 2>&1' EXIT
export ANDROID_SERIAL=emulator-5554
timeout 180 adb wait-for-device || { echo "エミュレーターが見えない"; exit 96; }
i=0; until [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; do i=$((i+1)); [ $i -gt 150 ] && exit 96; sleep 2; done
sleep 30

if [ "$MODE" = gfx ]; then
  adb install -r app/build/outputs/apk/debug/app-debug.apk >/dev/null
  for n in 1 2; do
    say "gfx 直す前 $n"; APK="$HOME/base.apk" S=$O/base$n bash scripts/m3e-gfx.sh 2>&1 | tee "$O/gfx2-base$n.log"
    say "gfx 直した後 $n"; S=$O/new$n bash scripts/m3e-gfx.sh 2>&1 | tee "$O/gfx2-new$n.log"
  done
  say "一覧のスクロール"
  adb shell am force-stop dev.mooma.kanade; adb shell am start -W -n dev.mooma.kanade/.SettingsActivity >/dev/null; sleep 5
  adb exec-out screencap -p > "$O/list-0.png"
  for i in 1 2 3; do adb shell input swipe 540 2000 540 500 400; sleep 2; done
  adb exec-out screencap -p > "$O/list-1.png"
  exit 0
fi
say back
bash scripts/m3e-back.sh 2>&1 | tee "$O/back.log"
say shots
bash scripts/m3e-shots.sh settings keyboard transitions 2>&1 | tee "$O/shots.log"
# 同じ順で 直す前 → 直した後 をもう 2 回ずつ測る（ばらつきを見る）
for n in 1 2; do
  say gfx-$n
  [ -f "$HOME/base.apk" ] && APK="$HOME/base.apk" S=$O/base$n bash scripts/m3e-shots.sh settings keyboard >"$O/gfx-base$n.log" 2>&1
  S=$O/new$n bash scripts/m3e-shots.sh settings keyboard >"$O/gfx-new$n.log" 2>&1
done
for f in "$O"/gfx-*.log; do echo "# $f"; grep -A3 '^== gfx' "$f"; done
say done
