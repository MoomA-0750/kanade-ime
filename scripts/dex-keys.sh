#!/usr/bin/env bash
# DeX のキー記録（files/keylog.txt）を adb で回収して、キーごとに「届いたか」の下書きを出す。
# docs/DEX-KEYS.md には書かない（本人が見て転記する）。手順は docs/DEX-KEYS-PROCEDURE.md
#   scripts/dex-keys.sh mark            今の行数を覚える（記録は消さない）。キーを押し始める前に1回
#   scripts/dex-keys.sh collect [名前]   mark 以降を取り出して、下書きの表を出す（生の記録は .cache/dex-keys/<名前>.txt）
# 端末が複数セッションで共有なので adb は flock で直列にする。端末は ADB_SERIAL で指定できる
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
state="$root/.cache/dex-keys"; mkdir -p "$state"
adb_() { flock /tmp/galaxy-adb.lock adb ${ADB_SERIAL:+-s "$ADB_SERIAL"} "$@"; }
pull() { adb_ exec-out run-as dev.mooma.kanade cat files/keylog.txt; }
case "${1:-}" in
  mark)
    n=$(pull | wc -l); echo "$n" > "$state/mark"; echo "覚えた: 記録 $n 行まで（以降が今回の分）" ;;
  collect)
    name="${2:-run}"; from=$(cat "$state/mark" 2>/dev/null || echo 0)
    pull | tail -n +"$((from + 1))" > "$state/$name.txt"
    echo "回収: $(wc -l < "$state/$name.txt") 行 → $state/$name.txt（dev= の名前で、どのキーボードか分かる）"
    python3 - "$state/$name.txt" <<'P'
import re, sys, collections
rows = collections.OrderedDict()
for l in open(sys.argv[1], encoding="utf-8"):
    m = re.match(r"\S+ down (\S+) scan=(\d+) meta=0x(\w+)(?: repeat=\d+)? dev=(.*?) -> (.*)$", l)
    if not m: continue
    k, scan, meta, dev, note = m.groups()
    r = rows.setdefault((k, meta), {"n": 0, "dev": set(), "note": collections.Counter(), "scan": set()})
    r["n"] += 1; r["dev"].add(dev); r["note"][note.split()[0]] += 1; r["scan"].add(scan)
print("| キー（KEYCODE） | meta | 届いた回数 | 機器 | scan | Kanade の扱い |\n|---|---|---|---|---|---|")
for (k, meta), r in rows.items():
    print(f"| {k} | 0x{meta} | {r['n']} | {', '.join(sorted(r['dev']))} | {','.join(sorted(r['scan']))} | {', '.join(f'{a}×{b}' for a, b in r['note'].most_common())} |")
print("\n※ 押したのに表に出ないキーは「届かない」（DeX か One UI が先に取っている）。meta は KeyEvent.META_* の和（Shift 0x1・Alt 0x2・Ctrl 0x1000・Meta/Win 0x10000。左右の別は 0x40/0x10/0x20/0x2000 などが加わる）")
P
    ;;
  *) sed -n 2,8p "$0"; exit 2 ;;
esac
