#!/usr/bin/env python3
"""podman の中の本物の fcitx5 に、D-Bus の入力の口（fcitx5-gtk などが使うのと同じ org.fcitx.Fcitx.InputContext1）から
キーを打ち、Kanade のアドオン → kanade-engine（Rust）を通った入力中の文字・候補・確定を確かめる。
linux/fcitx5/test/inside.sh が呼ぶ。失敗したら 1 で終わる。"""
import sys
import time

import dbus
import dbus.mainloop.glib
from gi.repository import GLib

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
ctx = GLib.MainContext.default()

# fcitx5 の CapabilityFlag: Preedit=1<<1, FormattedPreedit=1<<4, ClientSideInputPanel=1<<39
CAPS = (1 << 1) | (1 << 4) | (1 << 39)
XK = {" ": 0x20, "Return": 0xFF0D, "BackSpace": 0xFF08, "Escape": 0xFF1B, "Down": 0xFF54}

state = {"preedit": "", "commits": [], "cands": [], "aux": ""}


def on_commit(s):
    state["commits"].append(str(s))


def on_preedit(parts, cursor):
    state["preedit"] = "".join(str(p[0]) for p in parts)


def on_ui(preedit, cursor, aux_up, aux_down, cands, index, hint, has_prev, has_next):
    # 入力中の文字はアプリ側に描く（Preedit を名乗る）ので UpdateFormattedPreedit で届く。ここは候補の窓だけ
    state["cands"] = [str(c[1]) for c in cands]
    state["aux"] = "".join(str(p[0]) for p in aux_up)


def pump(sec=0.15):
    end = time.time() + sec
    while time.time() < end:
        while ctx.pending():
            ctx.iteration(False)
        time.sleep(0.01)


def wait_name(name, sec=20):
    end = time.time() + sec
    while time.time() < end:
        if bus.name_has_owner(name):
            return
        time.sleep(0.2)
    sys.exit(f"{name} が D-Bus に出ない")


wait_name("org.fcitx.Fcitx5")
im = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", "/org/freedesktop/portal/inputmethod"),
                    "org.fcitx.Fcitx.InputMethod1")
path, _uuid = im.CreateInputContext([("program", "kanade-dbus-test"), ("display", "x11:")])
ic = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", path), "org.fcitx.Fcitx.InputContext1")
ic.connect_to_signal("CommitString", on_commit)
ic.connect_to_signal("UpdateFormattedPreedit", on_preedit)
ic.connect_to_signal("UpdateClientSideUI", on_ui)
ic.SetCapability(dbus.UInt64(CAPS))
ic.FocusIn()
ctl = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", "/controller"), "org.fcitx.Fcitx.Controller1")
ctl.SetCurrentIM("kanade")
pump(1.0)
cur = str(ctl.CurrentInputMethod())
print("入力方式:", cur)
if cur != "kanade":
    sys.exit("Kanade に切り替わらない")

t0 = [0]


def key(name):
    sym = XK.get(name, ord(name) if len(name) == 1 else None)
    t0[0] += 10
    a = ic.ProcessKeyEvent(dbus.UInt32(sym), dbus.UInt32(0), dbus.UInt32(0), False, dbus.UInt32(t0[0]))
    ic.ProcessKeyEvent(dbus.UInt32(sym), dbus.UInt32(0), dbus.UInt32(0), True, dbus.UInt32(t0[0] + 5))
    pump(0.06)
    return bool(a)


def typed(text):
    return [key(c) for c in text]


fails = []
CONV_OUT = sys.argv[1] if len(sys.argv) > 1 else None


def check(label, ok, detail):
    print(("OK  " if ok else "NG  ") + label + ": " + detail)
    if not ok:
        fails.append(label)


# 1 回目のキーでアドオンがエンジンへつなぐ（エンジンは先に起きている）。少し待つ
pump(0.5)

# 場面 1: ローマ字 → 入力中の文字 → Space で変換 → Enter で確定
eaten = typed("kyouhaiitenkidesu")
pump(0.3)
check("キーを食べた", all(eaten), f"{sum(eaten)}/{len(eaten)}")
check("入力中の文字（かな）", state["preedit"] == "きょうはいいてんきです", repr(state["preedit"]))
key(" ")
pump(0.5)
conv = state["preedit"]
check("Space で変換した", conv != "" and conv != "きょうはいいてんきです", repr(conv))
if CONV_OUT:
    open(CONV_OUT, "w").write(conv)
key("Return")
pump(0.4)
check("Enter で確定（変換の結果が入った）", state["commits"] == [conv], repr(state["commits"]))
check("確定の後は入力中の文字が空", state["preedit"] == "", repr(state["preedit"]))

# 場面 2: 1 語を変換して候補の窓を開き、2 番目を数字で選ぶ
state["commits"].clear()
typed("henkan")
pump(0.2)
key(" ")
pump(0.3)
key(" ")
pump(0.5)
cands = list(state["cands"])
check("2 回目の Space で候補の窓", len(cands) >= 2, repr(cands[:5]))
if len(cands) >= 2:
    key("2")
    pump(0.4)
    # 数字で選ぶと選んだ候補が入力中に入る（確定はまだ）か、確定する。どちらでも最後に Enter で確定
    if not state["commits"]:
        key("Return")
        pump(0.4)
    check("2 番目の候補で確定", state["commits"] == [cands[1]], f"{state['commits']!r} 期待 {cands[1]!r}")

# 場面 3: BackSpace で 1 文字消す・Escape で取り消す（何も確定しない）
state["commits"].clear()
typed("aiu")
key("BackSpace")
pump(0.3)
check("BackSpace で 1 文字消えた", state["preedit"] == "あい", repr(state["preedit"]))
key("Escape")
pump(0.3)
check("Escape で取り消し（確定なし）", state["preedit"] == "" and not state["commits"],
      f"preedit={state['preedit']!r} commits={state['commits']!r}")

ic.DestroyIC()
print("結果:", "すべて通った" if not fails else f"落ちた {len(fails)}: {fails}")
sys.exit(1 if fails else 0)
