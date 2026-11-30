#!/usr/bin/env python3
"""GTK3 の入力欄を 1 つ出し、xdotool が打ち終えたら（/tmp/kanade-gtk-done ができたら）中身を出して終わる。
GTK_IM_MODULE=fcitx で fcitx5-gtk の入力の口を通す（本物のアプリと同じ道）。linux/fcitx5/test/inside.sh が使う。"""
import os
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk  # noqa: E402

done = sys.argv[1]
win = Gtk.Window(title="kanade-gtk-test")
entry = Gtk.Entry()
win.add(entry)
win.set_default_size(400, 40)
win.connect("destroy", Gtk.main_quit)
win.show_all()
win.present()
entry.grab_focus()


def poll():
    if os.path.exists(done):
        print("ENTRY=" + entry.get_text(), flush=True)
        Gtk.main_quit()
        return False
    return True


GLib.timeout_add(200, poll)
GLib.timeout_add(60000, Gtk.main_quit)
Gtk.main()
