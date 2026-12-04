#!/usr/bin/env python3
"""Linux 版の画面の文言の、英語の原文と日本語の訳の抜けを確かめる（組み立ての道具は要らない。python3 だけ）。

- QML 版: qml/*.qml の qsTr("…")、src の tr("…")・QT_TRANSLATE_NOOP("文脈", "…") と、qt/i18n/kanade-settings_ja.ts
- GTK 版: kanade-settings-gtk.py の _("…")・N_("…")・ngettext("…", "…", n) と、settings/po/ja.po
- fcitx5 のアドオン: fcitx5/src/kanade.cpp の N_("…")・_("…") と、fcitx5/po/ja.po

確かめること: コードの文言がすべて訳にあり、訳が空でない／訳に使われていない文言が残っていない／%1・{name} などの差し込みが同じ。
msgfmt があれば .po も msgfmt --check で通す。抜けがあれば 1 で終わる。

  python3 linux/settings/tests/check-i18n.py
"""
import ast
import json
import pathlib
import re
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET

LINUX = pathlib.Path(__file__).resolve().parents[2]
SETTINGS = LINUX / "settings"
QT = SETTINGS / "qt"
STRING = r'"(?:[^"\\]|\\.)*"'
errors = []


def literal(s):
    return json.loads(s)


def placeholders(s):
    return sorted(re.findall(r"%\d+|\{[a-z_]+(?::[^}]*)?\}", s))


def compare(name, used, translations):
    """used: {(文脈, 原文)}、translations: {(文脈, 原文): [訳…]}"""
    for key in sorted(used - translations.keys()):
        errors.append(f"{name}: 訳がない: {key}")
    for key in sorted(translations.keys() - used):
        errors.append(f"{name}: 使われていない訳: {key}")
    for key, forms in translations.items():
        for form in forms:
            if not form.strip():
                errors.append(f"{name}: 訳が空: {key}")
            elif placeholders(form) != placeholders(key[1]):
                errors.append(f"{name}: 差し込みが合わない: {key} → {form}")


# ---- QML 版 ----

def qt_used():
    used = set()
    for f in sorted((QT / "qml").glob("*.qml")):
        for m in re.finditer(r"qsTr\(\s*(" + STRING + r")\s*\)", f.read_text()):
            used.add((f.stem, literal(m.group(1))))
        if re.search(r"qsTr\(\s*[^\"\s]", f.read_text()):
            errors.append(f"QML: 文字列の定数でない qsTr がある: {f.name}")
    contexts = {"engine.cpp": "Engine", "models.cpp": "Models"}
    for f in sorted((QT / "src").glob("*.cpp")):
        text = f.read_text()
        for m in re.finditer(r"(?<![\w.])tr\(\s*(" + STRING + r")", text):
            if f.name not in contexts:
                errors.append(f"QML: 文脈の分からない tr: {f.name}: {m.group(1)}")
                continue
            used.add((contexts[f.name], literal(m.group(1))))
        for m in re.finditer(r"(?:QT_TRANSLATE_NOOP|QCoreApplication::translate)\(\s*\"(\w+)\",\s*(" + STRING + r")\s*\)", text):
            used.add((m.group(1), literal(m.group(2))))
    return used


def qt_translations(path):
    root = ET.parse(path).getroot()
    out = {}
    for context in root.iter("context"):
        name = context.findtext("name")
        for message in context.iter("message"):
            translation = message.find("translation")
            key = (name, message.findtext("source"))
            if key in out:
                errors.append(f"QML: 訳が重なっている: {key}")
            kind = translation.get("type")
            if kind in ("unfinished", "obsolete", "vanished"):
                errors.append(f"QML: 訳が {kind}: {key}")
            forms = [n.text or "" for n in translation.iter("numerusform")] or [translation.text or ""]
            out[key] = forms
    return out


# ---- gettext（GTK 版と fcitx5） ----

def po_entries(path):
    """{(msgctxt, msgid): [msgstr…]}（msgid が空のヘッダーは除く）"""
    entries, current, field = {}, {}, None

    def flush():
        if "msgid" in current and current["msgid"]:
            key = (current.get("msgctxt"), current["msgid"])
            if key in entries:
                errors.append(f"{path.name}: 訳が重なっている: {key}")
            forms = [v for k, v in sorted(current.items()) if k.startswith("msgstr")]
            entries[key] = forms
        if current.get("fuzzy"):
            errors.append(f"{path.name}: fuzzy のまま: {current.get('msgid')}")

    for line in path.read_text().splitlines() + [""]:
        line = line.strip()
        if not line:
            flush()
            current, field = {}, None
        elif line.startswith("#,") and "fuzzy" in line:
            current["fuzzy"] = True
        elif line.startswith("#"):
            continue
        elif line.startswith('"'):
            current[field] += literal(line)
        else:
            m = re.match(r"(msgctxt|msgid_plural|msgid|msgstr(?:\[\d+\])?)\s+(" + STRING + ")$", line)
            if not m:
                errors.append(f"{path.name}: 読めない行: {line}")
                continue
            field = m.group(1)
            current[field] = literal(m.group(2))
    return entries


def check_po(name, used, path):
    if not path.exists():
        errors.append(f"{name}: {path} がない")
        return
    entries = po_entries(path)
    compare(name, {(None, s) for s in used}, entries)
    msgfmt = shutil.which("msgfmt")
    if msgfmt:
        r = subprocess.run([msgfmt, "--check", "-o", "/dev/null", str(path)], capture_output=True, text=True)
        if r.returncode != 0:
            errors.append(f"{name}: msgfmt --check: {r.stderr.strip()}")


def gtk_used():
    path = SETTINGS / "kanade-settings-gtk.py"
    used = set()
    for node in ast.walk(ast.parse(path.read_text())):
        if not (isinstance(node, ast.Call) and isinstance(node.func, ast.Name)):
            continue
        if node.func.id in ("_", "N_", "ngettext"):
            consts = [a for a in node.args if isinstance(a, ast.Constant) and isinstance(a.value, str)]
            if node.func.id == "_" and not consts:
                continue  # _(m.description) などは N_ で印を付けた方で数える
            if node.func.id == "ngettext":
                used.add(consts[0].value)  # 原文の単数形を鍵にする（日本語は形が1つ）
            else:
                used.add(consts[0].value)
        if node.func.id == "T":
            errors.append(f"GTK: 古い T() が残っている（{node.lineno} 行目）")
    return used


def fcitx_used():
    text = (LINUX / "fcitx5" / "src" / "kanade.cpp").read_text()
    return {literal(m.group(1)) for m in re.finditer(r"(?<![\w])N?_\(\s*(" + STRING + r")\s*\)", text)}


compare("QML", qt_used(), qt_translations(QT / "i18n" / "kanade-settings_ja.ts"))
check_po("GTK", gtk_used(), SETTINGS / "po" / "ja.po")
check_po("fcitx5", fcitx_used(), LINUX / "fcitx5" / "po" / "ja.po")

if errors:
    print("\n".join(errors))
    sys.exit(1)
print("ok: QML 版・GTK 版・fcitx5 の訳に抜けはありません")
