# 引き継ぎ（今の状態、2026-12-07 夜）

前の経過の日誌（各セッションの詳しい結果・仮決定）は git の `25946be` の `docs/HANDOFF.md` にある。

## 目的
Kanade（日本語 IME。Android・Windows・Linux・macOS）。直近の仕事は本人の依頼「選択して再変換」「クリップボードのグループ」。長い仕事は Rust への書き直し（`docs/REWRITE-PLAN.md`。まだ配布していない。配布しているエンジンは Kotlin の `desktop/`）。

## 今どこまでできたか
- **PC 版の再変換**（SPEC 4-9・11-6、decisions.md 末尾「2026-12-07 PC 版の再変換」）: エンジン ded573a、fcitx5 18e9aba、Windows dfd2c31、macOS 0d45413、レビューの直し e2f8a6b。`key` の行の 8 欄目に選んでいる文字を付ける形（docs/WINDOWS-PROTOCOL.md）。ついでに GTK・Qt の欄の二重の確定を直した
  - 確かめた: `:core:test :desktop:test`、Rust の golden check（374/374・294/294、再変換 24 は未対応のまま）、podman の fcitx5（`linux/fcitx5/test/run.sh` と `--reconv`）
  - 確かめていない: **Windows と Mac の画面での動き**、Chromium・Electron・GTK4・Wayland の text-input での再変換、再変換の速さ（Windows は選択を付けたキーだけ 1500ms 待つ）
- **Android 0.3.0**: クリップボードのグループ・追加・編集・写真・共有の受け口（SPEC 7-18・7-19）と「再変換」の札。確かめていないのは物理キーボードの重ねる窓・日本語表示の新しい画面・Fold 7
- appshelf: Android 0.3.0（build 8）、Windows 0.3.0（20261207-221448-202612072214-x86_64）、macOS 2026.12.07.2154（20261207-221450-aarch64。署名のみ・公証なし）、Linux は 2026.12.06.2347（**再変換が入っていない**）。戻し方は前の版を入れ直すか `appshelf remove -app kanade -os <os> -id <id>`

## 残っていること
1. Linux の配布物: cramgent が tailscale で offline。起きたら `scripts/linux.sh build cramgent` → `fetch` → `appshelf publish -app kanade -os linux -arch aarch64`
2. Mac の公証: 本人の了承後に `KANADE_NOTARY_PROFILE=kanade scripts/mac.sh build mac` → appshelf（Release・tap も出すかは前回 12-05 の手順を参照）
3. Windows の画面での確かめ: claude-lab の試験用 Windows VM（`claude-lab win`。別の作業で作成中だった）ができたら配布物を入れて行う
4. Rust: 3b の手順 6（本人の Mac の前での確かめ）→ 手順 7（文書の最新化）。再変換・typo の 24 場面は Rust 未対応（フェーズ 5 の前まで）。再変換を写すときは host の層の場面も足す
5. DeX のキー表（`docs/DEX-KEYS.md`。CLAUDE.md の本人の指示。本人の DeX の操作が要る）、日英混在 P0（`docs/MIXED-INPUT.md`）

## 次のセッションが最初にやること
確認一覧（phase-board の check の list）で本人の返事を見る。cramgent と試験用 Windows VM が使えるようになっていれば、残り 1・3 を進める。

## 本人の判断待ち（確認一覧）
- 再変換のキーの仮決定（日本語オフの変換キーでも再変換する、Space はかなか漢字の選択だけ、Qt と GTK3 の一行の欄は対象外）
- Windows・Mac に新しい版を入れて試す。Mac の公証。cramgent を起こす
- Android 0.3.0 のクリップボードの仮決定と Fold 7 での確認。ほかは `check list`

## 触ってはいけないもの・注意
- GitHub への push は事前に本人の確認（CLAUDE.md）。未 push は origin/main..HEAD。push の前に change-reviewer（Android の共有の受け口はほかのアプリから開ける）。Vault は commit と push を一緒に
- to-fu・本人の Mac・win-vm に入っている Kanade は変えていない（to-fu は組み立てにだけ使う。使う前に `device-lease`）。win-vm の `C:\bld\kanade-ime` は別の作業の未 commit があるので触らない
- Mac の `~/kanade-build/dist` はほかのセッションと共有。組む前に他に組んでいないか確かめる
- 自分のプロセスは PID で止める（`pkill -f bgguard.py…` はほかのセッションに当たる）
- `passwordless-sudo on` は使わない。壊れたモデルの再現実験は `ulimit -v` を付ける
- 未 commit のまま: `.claude/`（手元の設定。commit しない）。`.cache/reconv/`・`dist/` は git の外の作業物。裏で動かしている作業は無い

## 試し方
- Kotlin: 辞書を `scripts/rust-dict-prepare.sh <dir>` で展開し、`KANADE_DICT_DIR=<dir> JAVA_HOME=$HOME/.local/opt/jdk-21.0.12.1+1 ./gradlew :core:test :desktop:test`（指定しないと辞書の場面 78 で失敗する）
- fcitx5: `linux/fcitx5/test/run.sh`（先に `cd rust && cargo build --release -p kanade-server`）、再変換は `run.sh --reconv`（docs/FCITX5-TEST.md）
- Android: claude-lab の job（`.cache/cb/job.sh <gradle の引数>`、`--mem 6G`）。端末の試験は docs/BUILD.md と git の `25946be` の引き継ぎ
- Windows: `scripts/win.sh tsf Release`・`package`（to-fu）。macOS: `scripts/mac.sh build mac`

## 資料
SPEC.md（仕様の正本）、docs/decisions.md（理由・試してやめたこと）、docs/PLAN.md・STATUS.md、docs/WINDOWS-PROTOCOL.md、docs/REWRITE-PLAN.md・RUST-PHASE{1,2,3A,3B}*.md、docs/GOLDEN.md、docs/FCITX5-TEST.md、docs/ui-wording/、Vault の `Human/Projects/Kanade.md`
