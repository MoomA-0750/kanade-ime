# DeX のキー表を取る手順（docs/DEX-KEYS.md を埋める前の下ごしらえ）

`docs/DEX-KEYS.md` は本人の環境待ちで保留。このファイルはその取り方の案内と、回収・記入の準備。DEX-KEYS.md には触れていない。

## 準備（済み）
- Fold 7（SC-56F、Android 17）に Kanade 0.2.0（debug）が入っていて、入力方法に有効。キー記録は既定でオン
- 回収は adb だけでできる（`run-as dev.mooma.kanade cat files/keylog.txt` が通ることを 2026-11-28 に確認。端末の記録は 162 行で、2026-11-08 の仮想キーボード分）
- 回収の道具: `scripts/dex-keys.sh mark` / `collect <名前>`（`adb` は `flock /tmp/galaxy-adb.lock` で直列化）

## 本人にやってもらうこと
1. DeX を起動し、物理キーボードをつなぐ（US・JIS の両方で取れるなら、1 台ずつ別々に）
2. Kanade の設定 →「試し打ち」欄に入力の焦点を置く。入力方法が Kanade になっているか確かめる
3. 声をかけてもらえれば `scripts/dex-keys.sh mark`（今までの記録の位置を覚える）を実行する。自分で実行してもよい
4. 下の順に、**1 つずつ、間を 1 秒ほど空けて** 押す。画面に何も出なくてよい（届いたかは記録で見る）
   1. 右 Alt（単押し）
   2. Ctrl+Space
   3. Shift+Space
   4. F13（QMK など。無ければ飛ばす）
   5. 変換 / 無変換 / かな / 半角全角（JIS のみ）
   6. Win（Meta）単押し、Win+A、Win+V
   7. Ctrl+Shift+V
   8. Alt+Tab
   9. F6・F7・F8・F9・F10（Fn が要るキーボードは Fn 併用で）
   10. Esc
   11. 文字を数文字（a・i・u）と Backspace、Enter（比べるための基準）
5. 終わったら、押した順と「画面で何か起きたか（DeX のメニューが出た・言語が切り替わったなど）」を一言で教えてもらう

## こちらでやること（済ませる）
- `scripts/dex-keys.sh collect us`（JIS は `jis`）で回収して、キーごとの下書き表（届いた回数・機器名・Kanade の扱い）を出す
- 「届いた」と判断するのは down が 1 つ以上ある場合。押したのに記録に無いキーは「届かない（DeX か One UI が取る）」
- 画面で起きたことと突き合わせて `docs/DEX-KEYS.md` の表へ転記し、`STATUS.md` の次の手順を更新、**キー記録を既定でオフにする**（CLAUDE.md の本人の指示。`KanadeSettings.keyLogEnabled` の既定を false、SPEC.md も同じ commit で直す）
