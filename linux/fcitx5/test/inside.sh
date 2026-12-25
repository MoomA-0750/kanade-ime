#!/usr/bin/env bash
# podman の中で動く（run.sh が呼ぶ）。アドオンを組んで入れ、Xvfb・D-Bus・fcitx5 を起こし、
# D-Bus の口と GTK3 の入力欄（xdotool で打つ）の 2 つの道で入力 → 変換 → 確定を確かめる。
set -uo pipefail
ROOT=${KANADE_ROOT:?}
OUT=${KANADE_OUT:-/tmp/out}
mkdir -p "$OUT"
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/run XDG_CONFIG_HOME=/tmp/home/.config XDG_DATA_HOME=/tmp/home/.local/share
mkdir -p "$HOME" "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME/fcitx5" && chmod 700 "$XDG_RUNTIME_DIR"
export LANG=ja_JP.UTF-8

echo "== アドオンを組んで入れる"
cp -r "$ROOT/linux/fcitx5" /b && rm -rf /b/build
cmake -S /b -B /b/build -DCMAKE_INSTALL_PREFIX=/usr >/dev/null && cmake --build /b/build >/dev/null && cmake --install /b/build >/dev/null || { echo "組めない"; exit 2; }
ls -l /usr/lib64/fcitx5/kanade.so

cat > "$XDG_CONFIG_HOME/fcitx5/profile" <<'P'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=kanade

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=kanade
Layout=

[GroupOrder]
0=Default
P

# エンジンは fcitx5 のアドオンが起こす（本物と同じ道）。置き場は環境変数で渡す
export KANADE_ENGINE="$ROOT/rust/target/release/kanade-engine"
export KANADE_DATA="$ROOT/app/build/generated/kanadeAssets"
if [ "${KANADE_ZENZ:-0}" = 1 ]; then export KANADE_ZENZ_LIB="$ROOT/.cache/host-zenz/libkanade_zenz.so"; else export KANADE_ZENZ_LIB=/nonexistent; fi
export KANADE_DEBUG=1
if [ "${KANADE_APPS:-0}" = 1 ]; then
  export HYPRLAND_INSTANCE_SIGNATURE=kanade-test
  mkdir -p "$XDG_CONFIG_HOME/kanade"
  echo 'app_rules=app=chat&title=&start=JAPANESE;app=term&title=&start=ENGLISH;app=&title=%40claude-code&start=JAPANESE' > "$XDG_CONFIG_HOME/kanade/settings.properties"
fi
if [ "${KANADE_RECONV:-0}" = 1 ] || [ "${KANADE_APPS:-0}" = 1 ]; then
  # Kotlin のエンジンは lib の隣の data を読む（入れた形と同じ並びを作る）
  mkdir -p /tmp/engine && cp -r "$ROOT/desktop/build/install/kanade-engine/." /tmp/engine/ && ln -s "$KANADE_DATA" /tmp/engine/data
  export KANADE_ENGINE=/tmp/engine/bin/kanade-engine
fi

Xvfb :99 -screen 0 1024x768x24 -nolisten tcp >"$OUT/xvfb.log" 2>&1 &
export DISPLAY=:99
for i in $(seq 50); do [ -e /tmp/.X11-unix/X99 ] && break; sleep 0.1; done

dbus-run-session -- bash -s <<'INNER'
set -uo pipefail
OUT=${KANADE_OUT:-/tmp/out}
T=$KANADE_ROOT/linux/fcitx5/test
# 候補の窓は kimpanel（GNOME の Wayland と同じ道）で受ける。X の classicui が先に取らないように外す
fcitx5 --disable=classicui --verbose='*=3,kanade=5' >"$OUT/fcitx5.log" 2>&1 &
FPID=$!
sock=$XDG_RUNTIME_DIR/kanade-engine.sock
for i in $(seq 100); do [ -S "$sock" ] && break; sleep 0.1; done
if [ -S "$sock" ]; then echo "== fcitx5 のアドオンがエンジンを起こした（$sock）"; else echo "== エンジンのソケットが出ない"; fi
pgrep -a kanade-engine || true

if [ "${KANADE_APPS:-0}" = 1 ]; then
  echo "== アプリごとの打ち始め"
  python3 "$T/apps_dbus.py"; r4=$?
  pkill -TERM -f /tmp/engine/lib 2>/dev/null
  kill $FPID 2>/dev/null; wait $FPID 2>/dev/null
  find /tmp/home -name 'engine.log' -exec cp {} "$OUT/" \; 2>/dev/null
  exit $r4
fi

if [ "${KANADE_RECONV:-0}" = 1 ]; then
  echo "== 選んだ文字の再変換（GTK3 の入力欄）"
  sleep 3   # 逆引きの辞書を裏で読む
  GTK_IM_MODULE=fcitx python3 "$T/reconv_gtk.py" 2>"$OUT/gtk.err"; r3=$?
  echo "== 同じく Qt の入力欄"
  QT_IM_MODULE=fcitx QT_QPA_PLATFORM=xcb python3 "$T/reconv_qt.py" 2>"$OUT/qt.err" || r3=1
  pkill -TERM -f kanade-engine/lib 2>/dev/null; pkill -TERM -f /tmp/engine/lib 2>/dev/null
  kill $FPID 2>/dev/null; wait $FPID 2>/dev/null
  find /tmp/home -name 'engine.log' -exec cp {} "$OUT/" \; 2>/dev/null
  echo "== 結果: 再変換=$([ $r3 = 0 ] && echo 通過 || echo 失敗)"
  exit $r3
fi

echo "== 道 1: D-Bus の入力の口"
KANADE_TEST_LEARNING=1 python3 "$T/drive_dbus.py" "$OUT/conv.txt"; r1=$?

echo "== 道 2: GTK3 の入力欄（GTK_IM_MODULE=fcitx）に xdotool で打つ"
rm -f /tmp/kanade-gtk-done
GTK_IM_MODULE=fcitx python3 "$T/gtk_entry.py" /tmp/kanade-gtk-done >"$OUT/gtk.out" 2>"$OUT/gtk.err" &
GPID=$!
w=""
for i in $(seq 50); do w=$(xdotool search --name kanade-gtk-test 2>/dev/null | head -1); [ -n "$w" ] && break; sleep 0.2; done
r2=1
if [ -z "$w" ]; then echo "NG  GTK の窓が出ない"; else
  xdotool windowfocus --sync "$w"; sleep 1
  fcitx5-remote -s kanade; sleep 0.5
  echo "入力方式: $(fcitx5-remote -n)"
  xdotool key --delay 80 k y o u h a i i t e n k i d e s u; sleep 0.5
  xdotool key --delay 300 space; sleep 0.8
  xdotool key Return; sleep 0.8
  touch /tmp/kanade-gtk-done; wait $GPID
  got=$(sed -n 's/^ENTRY=//p' "$OUT/gtk.out")
  want=$(cat "$OUT/conv.txt" 2>/dev/null)
  if [ -n "$got" ] && [ "$got" = "$want" ]; then echo "OK  GTK の欄に確定した: $got"; r2=0
  else echo "NG  GTK の欄: '$got'（D-Bus の道の変換 '$want'）"; fi
fi
xdotool search --name kanade-gtk-test >/dev/null 2>&1 && kill $GPID 2>/dev/null
pkill -TERM kanade-engine; sleep 0.5
# 場面 4 で通常の欄の学習は保存され、Sensitive の欄の学習は残らない。
learning="$XDG_CONFIG_HOME/kanade/learning.txt"
if [ -f "$learning" ] && grep -q '^かんじ[[:space:]]' "$learning" && grep -q '^かいぎ[[:space:]]' "$learning" && ! grep -q '^てんき[[:space:]]' "$learning"; then
  echo "OK  通常の欄だけ学習した"
else
  echo "NG  学習の保存: $(cat "$learning" 2>/dev/null)"
  r1=1
fi
kill $FPID 2>/dev/null; wait $FPID 2>/dev/null
find /tmp/home -name 'engine.log' -exec cp {} "$OUT/" \; 2>/dev/null
echo "== 結果: D-Bus=$([ $r1 = 0 ] && echo 通過 || echo 失敗) GTK=$([ $r2 = 0 ] && echo 通過 || echo 失敗)"
exit $(( r1 | r2 ))
INNER
