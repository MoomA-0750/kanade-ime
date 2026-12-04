#!/usr/bin/env python3
"""Windows 版の画面の文字の鍵の抜けを確かめる（英語と日本語）。scripts/win.sh の settings・tsf・package が組み立ての前に走らせる。

- 設定の画面: Strings/en-US と ja-JP の Resources.resw の鍵と差し込み（{0} など）が同じ。XAML の x:Uid とコードの Res.Get/Format の鍵が resw にある
- TSF の DLL: kanade_tsf.rc の英語と日本語の STRINGTABLE に、src/resource.h の IDS_ がすべてある
- インストーラー: en-US と ja-JP の Installer.psd1 の鍵が同じ。install.ps1・uninstall.ps1 の $S.<鍵> が psd1 にある
抜けがあれば理由を出して 1 で終わる
"""
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
errors = []


def check_same(what, a_name, a, b_name, b):
    for k in sorted(a - b):
        errors.append(f"{what}: {b_name} にない: {k}")
    for k in sorted(b - a):
        errors.append(f"{what}: {a_name} にない: {k}")


# 設定の画面（WinUI 3）
settings = ROOT / "settings"
resw = {lang: {d.get("name") for d in ET.parse(settings / "Strings" / lang / "Resources.resw").getroot().iter("data")}
        for lang in ("en-US", "ja-JP")}
check_same("Resources.resw", "en-US", resw["en-US"], "ja-JP", resw["ja-JP"])
# 差し込み（{0} など）が en-US と ja-JP で同じか
PH = re.compile(r"\{\d+\}")
resw_text = {lang: {d.get("name"): (d.findtext("value") or "") for d in ET.parse(settings / "Strings" / lang / "Resources.resw").getroot().iter("data")}
             for lang in ("en-US", "ja-JP")}
for key, en_text in resw_text["en-US"].items():
    ja_text = resw_text["ja-JP"].get(key)
    if ja_text is not None and sorted(set(PH.findall(en_text))) != sorted(set(PH.findall(ja_text))):
        errors.append(f"Resources.resw: {key} の差し込みが違う（en-US {sorted(set(PH.findall(en_text)))}・ja-JP {sorted(set(PH.findall(ja_text)))}）")
uids = {k.split(".")[0] for k in resw["en-US"] if "." in k}
for xaml in sorted(settings.rglob("*.xaml")):
    if "bin" in xaml.parts or "obj" in xaml.parts:
        continue
    text = xaml.read_text(encoding="utf-8")
    for uid in re.findall(r'x:Uid="([^"]+)"', text):
        if uid not in uids:
            errors.append(f"{xaml.name}: x:Uid {uid} の文字が resw にない")
    if "{local:L " in text:
        errors.append(f"{xaml.name}: 文字を XAML に直接書いている（{{local:L}}）")
for cs in sorted(settings.rglob("*.cs")):
    if "bin" in cs.parts or "obj" in cs.parts:
        continue
    text = cs.read_text(encoding="utf-8")
    for key in re.findall(r'Res\.(?:Get|Format)\("([^"]+)"', text):
        if key not in resw["en-US"]:
            errors.append(f"{cs.name}: 鍵 {key} が resw にない")
    for key in re.findall(r'^\s*(?:Dir|File)\("[^"]+", "[^"]+", "([^"]+)"', text, re.M):
        if key not in resw["en-US"]:
            errors.append(f"{cs.name}: 鍵 {key} が resw にない")
    if "Lang.T(" in text:
        errors.append(f"{cs.name}: 文字をコードに直接書いている（Lang.T）")

# TSF の DLL（.rc の STRINGTABLE）
tsf = ROOT / "tsf"
ids = set(re.findall(r"#define (IDS_\w+)", (tsf / "src" / "resource.h").read_text(encoding="utf-8")))
rc = (tsf / "kanade_tsf.rc").read_text(encoding="utf-8")
tables = {}
for lang, body in re.findall(r"LANGUAGE (LANG_\w+), \w+\s*STRINGTABLE\s*BEGIN(.*?)END", rc, re.S):
    tables[lang] = set(re.findall(r"^\s*(IDS_\w+)\s", body, re.M))
for lang in ("LANG_ENGLISH", "LANG_JAPANESE"):
    if lang not in tables:
        errors.append(f"kanade_tsf.rc: {lang} の STRINGTABLE がない")
    else:
        check_same(f"kanade_tsf.rc {lang}", "resource.h", ids, lang, tables[lang])
for src in sorted((tsf / "src").glob("*.cpp")):
    for name in re.findall(r"UiString\((IDS_\w+)\)", src.read_text(encoding="utf-8")):
        if name not in ids:
            errors.append(f"{src.name}: {name} が resource.h にない")

# インストーラー（Import-LocalizedData の psd1）
installer = ROOT / "installer"
psd1 = {lang: set(re.findall(r"^\s*(\w+)\s*=", (installer / lang / "Installer.psd1").read_text(encoding="utf-8-sig"), re.M))
        for lang in ("en-US", "ja-JP")}
check_same("Installer.psd1", "en-US", psd1["en-US"], "ja-JP", psd1["ja-JP"])
psd1_text = {lang: dict(re.findall(r"^\s*(\w+)\s*=\s*(.*)$", (installer / lang / "Installer.psd1").read_text(encoding="utf-8-sig"), re.M))
             for lang in ("en-US", "ja-JP")}
for key, en_text in psd1_text["en-US"].items():
    ja_text = psd1_text["ja-JP"].get(key)
    if ja_text is not None and sorted(set(PH.findall(en_text))) != sorted(set(PH.findall(ja_text))):
        errors.append(f"Installer.psd1: {key} の差し込みが違う")
for ps1 in ("install.ps1", "uninstall.ps1"):
    for key in re.findall(r"\$S\.(\w+)", (installer / ps1).read_text(encoding="utf-8-sig")):
        if key not in psd1["en-US"]:
            errors.append(f"{ps1}: 鍵 {key} が Installer.psd1 にない")

if errors:
    print("\n".join(errors), file=sys.stderr)
    sys.exit(1)
print(f"strings ok: resw {len(resw['en-US'])}・rc {len(ids)}・psd1 {len(psd1['en-US'])}")
