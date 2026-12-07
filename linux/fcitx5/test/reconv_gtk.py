#!/usr/bin/env python3
"""GTK3 の複数行の入力欄（GtkTextView）で、選んだ文字の再変換を確かめる（linux/fcitx5/test/run.sh --reconv）。
エンジンは配布するのと同じ Kotlin のもの。打つのは xdotool、欄の中身と入力中の文字はこの窓の中から読む。
一行の欄（GtkEntry）は、fcitx5-gtk3 が選択の位置を渡さない（cursor と anchor が同じ）ので、再変換できない。"""
import subprocess
import sys
import threading
import time

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk  # noqa: E402

win = Gtk.Window(title="kanade-gtk-test")
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
entry, other = Gtk.TextView(), Gtk.Entry()
box.add(entry)
box.add(other)
win.add(box)
win.set_default_size(400, 80)
preedit = [""]
entry.connect("preedit-changed", lambda _e, text: preedit.__setitem__(0, text))
win.show_all()
win.present()
entry.grab_focus()
failed = []


def ui(fn):
    """GTK のスレッドで fn を動かして結果を返す"""
    done, out = threading.Event(), []

    def call():
        out.append(fn())
        done.set()
        return False

    GLib.idle_add(call)
    done.wait(10)
    return out[0] if out else None


def key(*keys, wait=0.6):
    subprocess.run(["xdotool", "key", "--delay", "80", *keys], check=True)
    time.sleep(wait)


def text():
    return ui(lambda: entry.get_buffer().props.text)


def set_text(value):
    ui(lambda: entry.get_buffer().set_text(value))


def check(name, ok, detail=""):
    print(("OK  " if ok else "NG  ") + name + (f": {detail}" if detail else ""), flush=True)
    if not ok:
        failed.append(name)


def select_all():
    key("End", wait=0.2)
    key("shift+Home")


def scenario():
    time.sleep(1)
    wid = subprocess.run(["xdotool", "search", "--name", "kanade-gtk-test"], capture_output=True, text=True).stdout.split()[0]
    subprocess.run(["xdotool", "windowfocus", "--sync", wid], check=True)
    time.sleep(1)
    subprocess.run(["fcitx5-remote", "-s", "kanade"], check=True)
    time.sleep(1)

    key(*"kyouhaiitenkidesu")
    key("space", wait=1)
    key("Return")
    committed = text()
    check("打って確定", bool(committed) and preedit[0] == "", committed)

    select_all()
    key("space", wait=1.5)
    check("選んで Space で入力中になる", preedit[0] != "", f"欄='{text()}' 入力中='{preedit[0]}'")
    key("Escape", wait=1)
    check("Esc で元の文字に戻る", text() == committed and preedit[0] == "", f"欄='{text()}' 入力中='{preedit[0]}'")

    # ほかのキーボードで入った文（覚えていない漢字）を、逆引きの辞書で
    set_text("漢字変換")
    time.sleep(0.3)
    select_all()
    key("space", wait=1.5)
    check("覚えていない漢字も入力中になる", preedit[0] != "", f"欄='{text()}' 入力中='{preedit[0]}'")
    key("space", wait=0.8)
    chosen = preedit[0]
    key("Return", wait=1)
    check("次の候補で置き換わる（二重にならない）", text() == chosen and chosen != "漢字変換", f"欄='{text()}' 選んだ='{chosen}'")

    # 対照: ふつうの入力中に欄を移る
    set_text("")
    time.sleep(0.3)
    key(*"nihongo")
    before = preedit[0]
    ui(other.grab_focus)
    time.sleep(1.5)
    check("（対照）ふつうの入力中に欄を移ると 1 回だけ確定", text() == before, f"欄='{text()}' 入力中だった='{before}' 別の欄='{ui(other.get_text)}'")
    ui(entry.grab_focus)
    time.sleep(1)

    # 対照: ふつうの入力中に、同じ欄をマウスで押す
    set_text("")
    time.sleep(0.3)
    key(*"nihongo")
    before = preedit[0]
    subprocess.run(["xdotool", "mousemove", "--window", wid, "300", "8", "click", "1"], check=True)
    time.sleep(1.5)
    check("（対照）ふつうの入力中に欄を押すと 1 回だけ確定", text() == before, f"欄='{text()}' 入力中だった='{before}' 入力中='{preedit[0]}'")

    # 変換キー
    set_text("日本語")
    time.sleep(0.3)
    select_all()
    key("Henkan_Mode", wait=1.5)
    check("変換キーでも始まる", preedit[0] != "", f"欄='{text()}' 入力中='{preedit[0]}'")
    # 再変換の途中で、ほかの欄へ移る
    ui(other.grab_focus)
    time.sleep(1.5)
    check("欄を移っても元の文字が残り、二重にならない", text() == "日本語" and ui(other.get_text) == "", f"欄='{text()}' 別の欄='{ui(other.get_text)}'")

    # US 配列にもあるキー（Ctrl+Shift+R）。Kanade の中の日本語オフからでも始まる
    ui(entry.grab_focus)
    time.sleep(1)
    for label, off in (("日本語オン", False), ("日本語オフ", True)):
        set_text("日本語")
        time.sleep(0.3)
        if off:
            key("Muhenkan")
        select_all()
        key("ctrl+shift+r", wait=1.5)
        check(f"Ctrl+Shift+R で始まる（{label}）", preedit[0] != "", f"欄='{text()}' 入力中='{preedit[0]}'")
        key("Escape", wait=1)
        check(f"Esc で元に戻る（{label}）", text() == "日本語" and preedit[0] == "", f"欄='{text()}' 入力中='{preedit[0]}'")

    set_text("hello")
    time.sleep(0.3)
    select_all()
    key("space", wait=1.5)
    check("英字だけの選択の Space はふだんどおり", "hello" not in text() and preedit[0] == "", f"欄='{text()}' 入力中='{preedit[0]}'")

    ui(Gtk.main_quit)


threading.Thread(target=lambda: (scenario(), None), daemon=True).start()
GLib.timeout_add(90000, Gtk.main_quit)
Gtk.main()
sys.exit(1 if failed else 0)
