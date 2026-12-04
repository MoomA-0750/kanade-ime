#!/usr/bin/env python3
# 画面の文言の検査（build-app.sh が組む前に呼ぶ。手元でも `python3 mac/check-strings.py` で走る）
#   1. String Catalog（*.xcstrings）のどの鍵にも en と ja の訳がある（鍵の抜けが無い）
#   2. en と ja で書式の指定（%@・%lld）の数が同じ
#   3. Swift の String(localized: "…") で引く鍵と Localizable.xcstrings の鍵が過不足なく一致する
# 引数: 調べるもの（settings・ime）。無ければ両方
import glob, json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
TARGETS = {
    "settings": ("settings/Resources", "settings/*.swift"),
    "ime": ("ime/Resources", "ime/Sources/*.swift"),
}
LANGS = ("en", "ja")
SPEC = re.compile(r"%(?:\d+\$)?(?:@|lld|ld|d)")
CALL = re.compile(r'String\(localized:\s*"((?:[^"\\]|\\.)*)"')
INTERP = re.compile(r"\\\((?:[^()]|\([^()]*\))*\)")


def values(loc):
    """1つの言語の訳の文（複数形なら各形）"""
    if "stringUnit" in loc:
        return [loc["stringUnit"]["value"]]
    plural = loc.get("variations", {}).get("plural", {})
    if "other" not in plural:
        return []
    return [v["stringUnit"]["value"] for v in plural.values()]


def check_catalog(path, errors):
    strings = json.load(open(path, encoding="utf-8"))["strings"]
    for key, entry in strings.items():
        locs = entry.get("localizations", {})
        counts = {}
        for lang in LANGS:
            vs = values(locs.get(lang, {}))
            if not vs or any(not v for v in vs):
                errors.append("%s: %s に %s の訳が無い" % (os.path.basename(path), key, lang))
                continue
            counts[lang] = {len(SPEC.findall(v)) for v in vs}
        if len(counts) == 2 and counts["en"] != counts["ja"]:
            errors.append("%s: %s の書式の数が en と ja で違う" % (os.path.basename(path), key))
    return set(strings)


def norm(key):
    return SPEC.sub("%", key)


def main():
    names = sys.argv[1:] or list(TARGETS)
    errors = []
    for name in names:
        res, src = TARGETS[name]
        for cat in sorted(glob.glob(os.path.join(HERE, res, "*.xcstrings"))):
            keys = check_catalog(cat, errors)
            if os.path.basename(cat) != "Localizable.xcstrings":
                continue
            used = set()
            for f in glob.glob(os.path.join(HERE, src)):
                for m in CALL.finditer(open(f, encoding="utf-8").read()):
                    used.add(INTERP.sub("%", m.group(1)))
            have = {norm(k) for k in keys}
            for k in sorted(used - have):
                errors.append("%s: コードが引く鍵 %s が Localizable.xcstrings に無い" % (name, k))
            for k in sorted(have - used):
                errors.append("%s: Localizable.xcstrings の鍵 %s をコードが使っていない" % (name, k))
    for e in errors:
        print(e, file=sys.stderr)
    if errors:
        sys.exit(1)
    print("文言の検査: %s は鍵の抜けなし" % "・".join(names))


main()
