#!/usr/bin/env python3
"""Qt の複数行の入力欄（QTextEdit）と一行の欄（QLineEdit）で、欄を離れた・押したときに二重にも欠けもしないことを確かめる
（linux/fcitx5/test/run.sh --reconv）。fcitx5-qt は選択の位置は渡すが SurroundingText の印が立たないので、再変換はしない。"""
import subprocess
import sys
import time

from PyQt6.QtCore import QTimer
from PyQt6.QtGui import QTextCursor
from PyQt6.QtWidgets import QApplication, QLineEdit, QTextEdit, QVBoxLayout, QWidget

app = QApplication(sys.argv)
win = QWidget()
win.setWindowTitle("kanade-qt-test")
layout = QVBoxLayout(win)
failed = []


class Edit(QTextEdit):
    preedit = ""

    def inputMethodEvent(self, e):
        self.preedit = e.preeditString()
        super().inputMethodEvent(e)


class Line(QLineEdit):
    preedit = ""

    def inputMethodEvent(self, e):
        self.preedit = e.preeditString()
        super().inputMethodEvent(e)


edit, line, other = Edit(), Line(), QLineEdit()
for w in (edit, line, other):
    layout.addWidget(w)
win.resize(400, 200)
win.show()
win.activateWindow()


def pump(seconds):
    end = time.time() + seconds
    while time.time() < end:
        app.processEvents()
        time.sleep(0.01)


def key(*keys, wait=0.8):
    p = subprocess.Popen(["xdotool", "key", "--delay", "80", *keys])
    while p.poll() is None:
        pump(0.05)
    pump(wait)


def check(name, ok, detail=""):
    print(("OK  " if ok else "NG  ") + "Qt " + name + (f": {detail}" if detail else ""), flush=True)
    if not ok:
        failed.append(name)


def field(w):
    return w.toPlainText() if isinstance(w, QTextEdit) else w.text()


def prepare(w, value):
    other.setFocus()
    pump(0.5)
    w.setPlainText(value) if isinstance(w, QTextEdit) else w.setText(value)
    w.setFocus()
    if isinstance(w, QTextEdit):
        w.moveCursor(QTextCursor.MoveOperation.End)
    pump(0.8)


def scenario():
    wid = subprocess.run(["xdotool", "search", "--name", "kanade-qt-test"], capture_output=True, text=True).stdout.split()[0]
    subprocess.run(["xdotool", "windowactivate", wid])
    subprocess.run(["xdotool", "windowfocus", wid], check=True)
    edit.setFocus()
    pump(1)
    subprocess.run(["fcitx5-remote", "-s", "kanade"], check=True)
    pump(1)
    for name, w in (("複数行", edit), ("一行", line)):
        # 周りの文の印が立たないので再変換しない（Space はふだんどおり、選んだ文字を空白に置き換える）。
        # 印が立つようになったら、ここを再変換の確かめに変える
        prepare(w, "日本語")
        key("shift+Home")
        key("space", wait=1.5)
        check(f"{name}: 印の無い欄の Space はふだんどおり", field(w) == " " and w.preedit == "", f"欄='{field(w)}' 入力中='{w.preedit}'")

        prepare(w, "")
        key(*"nihongo")
        before = w.preedit
        other.setFocus()
        pump(1.5)
        check(f"{name}: ふつうの入力中に欄を移ると 1 回だけ確定", field(w) == before != "", f"欄='{field(w)}' 入力中だった='{before}'")

        prepare(w, "")
        key(*"nihongo")
        before = w.preedit
        subprocess.run(["xdotool", "mousemove", "--window", wid, "300", str(w.y() + w.height() // 2), "click", "1"], check=True)
        pump(1.5)
        check(f"{name}: ふつうの入力中に欄を押すと 1 回だけ", field(w) == before and w.preedit in ("", before), f"欄='{field(w)}' 入力中='{w.preedit}' 前='{before}'")
    app.exit(1 if failed else 0)


QTimer.singleShot(1000, scenario)
QTimer.singleShot(120000, lambda: app.exit(2))
sys.exit(app.exec())
