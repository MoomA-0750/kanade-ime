#!/usr/bin/env python3
"""アプリごとの打ち始め（SPEC 2-6）を、podman の中の本物の fcitx5 で確かめる。inside.sh（run.sh --apps）が呼ぶ。
手前のウィンドウの class と title は、Hyprland の口のまねをするこの台本が返す。失敗したら 1 で終わる。"""
import os
import socket
import sys
import threading
import time

import dbus
import dbus.mainloop.glib
from gi.repository import GLib

window = {"class": "memo", "title": ""}


def hyprland():
    """`activewindow` に答える（本物の Hyprland の .socket.sock と同じ形の行）"""
    d = os.path.join(os.environ["XDG_RUNTIME_DIR"], "hypr", os.environ["HYPRLAND_INSTANCE_SIGNATURE"])
    os.makedirs(d, exist_ok=True)
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.bind(os.path.join(d, ".socket.sock"))
    s.listen(8)

    def serve():
        while True:
            c, _ = s.accept()
            with c:
                c.recv(100)
                c.sendall(f"Window 1 -> {window['title']}:\n\tmapped: 1\n\tclass: {window['class']}\n\ttitle: {window['title']}\n\tinitialClass: x\n".encode())

    threading.Thread(target=serve, daemon=True).start()


hyprland()
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
ctx = GLib.MainContext.default()


def pump(sec=1.2):
    end = time.time() + sec
    while time.time() < end:
        while ctx.pending():
            ctx.iteration(False)
        time.sleep(0.01)


end = time.time() + 20
while not bus.name_has_owner("org.fcitx.Fcitx5"):
    if time.time() > end:
        sys.exit("fcitx5 が D-Bus に出ない")
    time.sleep(0.2)
im = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", "/org/freedesktop/portal/inputmethod"), "org.fcitx.Fcitx.InputMethod1")
ctl = dbus.Interface(bus.get_object("org.fcitx.Fcitx5", "/controller"), "org.fcitx.Fcitx.Controller1")


def context(program):
    path, _ = im.CreateInputContext([("program", program), ("display", "x11:")])
    return dbus.Interface(bus.get_object("org.fcitx.Fcitx5", path), "org.fcitx.Fcitx.InputContext1")


fields = {name: context(name) for name in ("memo", "term", "chat")}
focused = [None]
fails = []


def enter(app, title=""):
    if focused[0]:
        focused[0].FocusOut()
    window["class"], window["title"] = app, title
    focused[0] = fields[app]
    focused[0].FocusIn()
    pump()


def check(label, want):
    got = str(ctl.CurrentInputMethod())
    print(("OK  " if got == want else "NG  ") + f"{label}: {got}")
    if got != want:
        fails.append(label)


pump(2.0)
enter("chat")
check("日本語の規則のアプリは Kanade", "kanade")
enter("term", "zsh")
check("英字の規則のアプリは keyboard-us", "keyboard-us")
ctl.SetCurrentIM("kanade")
pump()
enter("term", "zsh")
check("同じアプリの中では、本人の切り替えを戻さない", "kanade")
enter("memo")
enter("term", "zsh")
check("別のアプリから戻ると英字から", "keyboard-us")
window["title"] = "✳ kanade-ime"
pump()
check("端末の中で Claude Code を開くと Kanade", "kanade")
window["title"] = "◐ kanade-ime"
ctl.SetCurrentIM("keyboard-us")
pump()
window["title"] = "◑ kanade-ime"
pump()
check("記号が回るだけでは戻さない", "keyboard-us")
window["title"] = "zsh"
pump()
window["title"] = "✳ kanade-ime"
pump()
check("もう一度開くと Kanade", "kanade")
window["title"] = "zsh"
pump()
check("Claude Code を閉じると英字", "keyboard-us")
print("== 結果: " + ("通過" if not fails else "失敗 " + ", ".join(fails)))
sys.exit(1 if fails else 0)
