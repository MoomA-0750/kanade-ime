#!/usr/bin/env python3
"""podman の中の本物の fcitx5 に、D-Bus の入力の口（fcitx5-gtk などが使うのと同じ org.fcitx.Fcitx.InputContext1）から
キーを打ち、Kanade のアドオン → kanade-engine（Rust）を通った入力中の文字・候補・確定を確かめる。
linux/fcitx5/test/inside.sh が呼ぶ。失敗したら 1 で終わる。"""
import re
import sys
import time

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
ctx = GLib.MainContext.default()

# fcitx5 の CapabilityFlag: Preedit=1<<1, FormattedPreedit=1<<4。入力中の文字はアプリ側に描く。
# 候補の窓は、GNOME の Wayland と同じく kimpanel（org.kde.impanel を名乗る窓の役）で受ける。
# （ClientSideInputPanel=1<<39 は D-Bus の口では落とされる。試したら cap:12 になった）
CAPS = (1 << 1) | (1 << 4)
SENSITIVE = 1 << 36
XK = {" ": 0x20, "Return": 0xFF0D, "BackSpace": 0xFF08, "Escape": 0xFF1B, "Down": 0xFF54}

import os
DEBUG = bool(os.environ.get("KANADE_TEST_DEBUG"))
state = {"preedit": "", "commits": [], "cands": [], "shown": False}


def on_commit(s):
    state["commits"].append(str(s))


def on_preedit(parts, cursor):
    state["preedit"] = "".join(str(p[0]) for p in parts)


def on_lookup(labels, texts, attrs, has_prev, has_next):
    if DEBUG:
        print("  LOOKUP", list(map(str, labels))[:4], list(map(str, texts))[:4], list(map(str, attrs))[:4], flush=True)
    # 頁の印（「1/8」）は札の無い行で頭に来る。札のある行だけが候補（説明は空白のあとに付く）
    state["cands"] = [str(t) for l, t in zip(labels, texts) if str(l)]


def on_show_lookup(shown):
    state["shown"] = bool(shown)


class Panel(dbus.service.Object):
    """kimpanel の窓の役（GNOME の拡張 Input Method Panel と同じ名前）。fcitx5 の kimpanel が候補をここへ送る"""

    @dbus.service.signal("org.kde.impanel", signature="")
    def PanelCreated(self):
        pass

    @dbus.service.signal("org.kde.impanel2", signature="")
    def PanelCreated2(self):
        pass

    # impanel2 を名乗ると、fcitx5 は候補を知らせ（UpdateLookupTable）でなく、この窓の役の関数を呼んで渡す
    @dbus.service.method("org.kde.impanel2", in_signature="asasasbbii", out_signature="")
    def SetLookupTable(self, labels, texts, attrs, has_prev, has_next, cursor, layout):
        on_lookup(labels, texts, attrs, has_prev, has_next)

    @dbus.service.method("org.kde.impanel2", in_signature="iiii", out_signature="")
    def SetSpotRect(self, x, y, w, h):
        pass

    @dbus.service.method("org.kde.impanel2", in_signature="iiiid", out_signature="")
    def SetRelativeSpotRectV2(self, x, y, w, h, scale):
        pass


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
panel_name = dbus.service.BusName("org.kde.impanel", bus)
panel = Panel(bus, "/org/kde/impanel")
bus.add_signal_receiver(on_lookup, signal_name="UpdateLookupTable", dbus_interface="org.kde.kimpanel.inputmethod")
bus.add_signal_receiver(on_show_lookup, signal_name="ShowLookupTable", dbus_interface="org.kde.kimpanel.inputmethod")
if DEBUG:
    bus.add_signal_receiver(lambda *a, **k: print("  KIM", k.get("member"), [str(x)[:60] for x in a], flush=True),
                            dbus_interface="org.kde.kimpanel.inputmethod", member_keyword="member")
time.sleep(0.3)
panel.PanelCreated()
panel.PanelCreated2()
im = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", "/org/freedesktop/portal/inputmethod"),
                    "org.fcitx.Fcitx.InputMethod1")
path, _uuid = im.CreateInputContext([("program", "kanade-dbus-test"), ("display", "x11:")])
ic = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", path), "org.fcitx.Fcitx.InputContext1")
ic.connect_to_signal("CommitString", on_commit)
ic.connect_to_signal("UpdateFormattedPreedit", on_preedit)
if DEBUG:
    bus.add_signal_receiver(lambda *a, **k: print("  SIG", k.get("member"), [str(x)[:80] for x in a], flush=True),
                            path=path, member_keyword="member")
ic.SetCapability(dbus.UInt64(CAPS))
ic.FocusIn()
ctl = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", "/controller"), "org.fcitx.Fcitx.Controller1")
ctl.SetCurrentIM("kanade")
pump(1.0)
cur = str(ctl.CurrentInputMethod())
print("入力方式:", cur)
if DEBUG:
    print("  DEBUGINFO", [l for l in str(ctl.DebugInfo()).splitlines() if "kanade-dbus-test" in l or "cap" in l.lower()][:6])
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

# 場面 1: ローマ字 → 入力中の文字（ライブ変換が既定でオン）→ Space で変換と候補 → Enter で確定
eaten = typed("kyouhaiitenkidesu")
pump(0.3)
check("キーを食べた", all(eaten), f"{sum(eaten)}/{len(eaten)}")
live = state["preedit"]
check("入力中の文字（ライブ変換。英字が残らない）", live != "" and not re.search(r"[a-z]", live), repr(live))
key(" ")
pump(0.5)
conv = state["preedit"]
check("Space で変換した", conv != "", repr(conv))
check("Space で候補の窓（最初の文節）", len(state["cands"]) >= 2, repr(state["cands"][:4]))
if CONV_OUT:
    open(CONV_OUT, "w").write(conv)
key("Return")
pump(0.4)
check("Enter で確定（変換の結果が入った）", state["commits"] == [conv], repr(state["commits"]))
check("確定の後は入力中の文字が空", state["preedit"] == "", repr(state["preedit"]))

# 場面 2: 1 語を変換して候補の窓を開き、Space で次へ・数字の 2 で選ぶ
state["commits"].clear()
typed("henkan")
pump(0.2)
key(" ")
pump(0.4)
cands = list(state["cands"])
check("Space で候補の窓", len(cands) >= 2, repr(cands[:5]))
key(" ")
pump(0.4)
check("2 回目の Space で 2 番目の候補へ", state["preedit"] == (cands[1] if len(cands) >= 2 else None), repr(state["preedit"]))
# zenz の結果で候補が更新されることがあるので、押す直前に表示されている順を使う。
cands = list(state["cands"])
if len(cands) >= 3:
    want = cands[2].split(" ")[0]
    key("3")
    pump(0.4)
    if not state["commits"]:
        key("Return")
        pump(0.4)
    check("数字の 3 で 3 番目の候補を確定", state["commits"] == [want], f"{state['commits']!r} 期待 {want!r}")

# 場面 3: BackSpace で 1 文字消す（「ai」と打ったときと同じ入力中の文字になる）・Escape で取り消す（何も確定しない）
state["commits"].clear()
typed("ai")
pump(0.3)
want = state["preedit"]
key("Escape")
pump(0.3)
check("Escape で取り消し（確定なし）", state["preedit"] == "" and not state["commits"],
      f"preedit={state['preedit']!r} commits={state['commits']!r}")
typed("aiu")
pump(0.3)
before = state["preedit"]
key("BackSpace")
pump(0.3)
check("BackSpace で 1 文字消えた", state["preedit"] == want and before != want, f"{before!r} → {state['preedit']!r}（期待 {want!r}）")
key("Escape")
pump(0.3)
check("最後も確定なし", not state["commits"], repr(state["commits"]))

# 場面 4: 同じ入力欄で Sensitive の印が変わったとき、候補は選べても学習されない。
# fcitx5 は Wayland の sensitive_data などをこの印で伝える。
if os.environ.get("KANADE_TEST_LEARNING") == "1":
    for flags, reading, label in [(CAPS, "kanji", "通常"), (CAPS | SENSITIVE, "tenki", "機微"), (CAPS, "kaigi", "通常に戻る")]:
        ic.SetCapability(dbus.UInt64(flags))
        pump(0.2)
        state["commits"].clear()
        typed(reading)
        key(" ")
        pump(0.2)
        first = state["preedit"]
        key(" ")
        pump(0.2)
        second = state["preedit"]
        key("Return")
        pump(0.2)
        check(f"{label}の欄で別の候補を確定", first != second and state["commits"] == [second], repr(state["commits"]))

ic.DestroyIC()
print("結果:", "すべて通った" if not fails else f"落ちた {len(fails)}: {fails}")
sys.exit(1 if fails else 0)
