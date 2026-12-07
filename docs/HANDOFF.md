# 引き継ぎ（今の状態、2026-12-07 深夜）

前の経過の日誌（各セッションの詳しい結果・仮決定）は git の `25946be` の `docs/HANDOFF.md` にある。

## 目的
Kanade（日本語 IME。Android・Windows・Linux・macOS）。直近の仕事は本人の依頼「英字キーボードにあるキーで再変換」「Mac の公証」。長い仕事は Rust への書き直し（`docs/REWRITE-PLAN.md`。まだ配布していない。配布しているエンジンは Kotlin の `desktop/`）。

## 今どこまでできたか
- **再変換のキー Ctrl+Shift+R**（SPEC 4-9、decisions.md 末尾）: ace5071、レビューの直し ce8375d。4 つの OS、日本語オフからでも。かなか漢字を含む読める選択のときだけ取る
  - 確かめた: claude-lab で `:core:test :desktop:test :app:testDebugUnitTest`、podman の fcitx5＋GTK3（`--reconv` 20 件、Ctrl+Shift+R はオン・オフとも）、Windows の DLL の組み立て、Mac の型チェック
  - 確かめていない: **Windows・Mac・Android の画面での動き**、ブラウザ・VS Code が IME より先にこのキーを取らないか
- **Mac の公証**: 2026.12.07.2348 を公証（Accepted、staple 済み）
- 配布物は `dist/0.3.1-reconv/`（git の外。Android 0.3.1 build 9・Windows・Mac）。**まだどこにも配っていない**（夜間のため。命令は確認一覧にある）
- appshelf に載っているのは前の版（Android 0.3.0、Windows 0.3.0、macOS 2026.12.07.2154。Linux は 2026.12.06.2347 で再変換なし）

## 残っていること
1. 本人の了承後に配る（確認一覧の命令のとおり）
2. Windows の画面での確かめ: claude-lab の試験用 Windows VM（`claude-lab win`。12-07 深夜は installed の段まで）ができたら配布物を入れて行う。Win+/（TSF の ITfFnReconversion）を足すならそのとき
3. Linux の配布物（aarch64、cramgent で組む）: cramgent は本人がほぼ使っていないので起こすよう頼まない。起きていたら `scripts/linux.sh build cramgent` → `fetch` → appshelf
4. Rust: 3b の手順 6（本人の Mac の前での確かめ）→ 手順 7（文書の最新化）。再変換・typo の 24 場面は Rust 未対応（フェーズ 5 の前まで）。再変換を写すときは host の層の場面（Ctrl+Shift+R も）を足す
5. DeX のキー表（`docs/DEX-KEYS.md`。CLAUDE.md の本人の指示。本人の DeX の操作が要る）、日英混在 P0（`docs/MIXED-INPUT.md`）

## 次のセッションが最初にやること
確認一覧（phase-board の check の list）で本人の返事を見る。配ってよければ配り、版を Vault の `Human/Projects/Kanade.md` に書く。

## 本人の判断待ち（確認一覧）
- Ctrl+Shift+R の割り当て（仮決定）と、Win+/ も要るか
- 再変換キー入りの版を配ってよいか
- push（kanade-ime と Vault）。ほかは `check list`

## 触ってはいけないもの・注意
- GitHub への push は事前に本人の確認（CLAUDE.md）。未 push は origin/main..HEAD。push の前に change-reviewer（Android の共有の受け口はほかのアプリから開ける。今回の ace5071 はレビュー済み）。Vault はふだん commit と push を一緒に
- general-console では手元の `./gradlew` を使わず claude-lab で組む
- to-fu・mac は `device-lease` で借りる。**借りたあと長く使わないと次の待ち手へ回る**ので、使う直前に状態を確かめる
- to-fu・本人の Mac・win-vm に入っている Kanade は変えていない。win-vm の `C:\bld\kanade-ime` は別の作業の未 commit があるので触らない
- Mac の `~/kanade-build/dist` はほかのセッションと共有。組む前に他に組んでいないか確かめる
- 自分のプロセスは PID で止める
- `passwordless-sudo on` は使わない。壊れたモデルの再現実験は `ulimit -v` を付ける
- 未 commit のまま: `.claude/`（手元の設定。commit しない）。`.cache/`・`dist/` は git の外。裏で動かしている作業は無い

## 試し方
- Kotlin と Android: claude-lab の job。辞書の要る試験は VM で `:app:assembleDebug` → `scripts/rust-dict-prepare.sh /tmp/kd` → `KANADE_DICT_DIR=/tmp/kd ./gradlew :core:test :desktop:test :app:testDebugUnitTest`（`.cache/ui/lab-retry-long.sh build . --mem 6G … -- bash -lc '…'`）
- 配布物のエンジン: VM で `:desktop:installDist -Pkanade.target=<osx-aarch64|win-x64|linux-x64>` を `desktop/build/pkg/<target>/` へ写して `--pull` し、`KANADE_ENGINE_DIR=desktop/build/pkg/<target>/kanade-engine` で `scripts/mac.sh build mac`・`scripts/win.sh package`。辞書は手元の `app/build/generated/kanadeAssets`
- Mac の公証: `KANADE_NOTARY_PROFILE=kanade` を付ける
- fcitx5: linux-x64 のエンジンを `desktop/build/install/` へ置き、`KANADE_PREBUILT=1 linux/fcitx5/test/run.sh --reconv`（docs/FCITX5-TEST.md）
- Android の端末の試験: docs/BUILD.md と git の `25946be` の引き継ぎ

## 資料
SPEC.md（仕様の正本）、docs/decisions.md（理由・試してやめたこと）、docs/PLAN.md・STATUS.md、docs/WINDOWS-PROTOCOL.md、docs/REWRITE-PLAN.md・RUST-PHASE{1,2,3A,3B}*.md、docs/GOLDEN.md、docs/FCITX5-TEST.md、docs/ui-wording/、Vault の `Human/Projects/Kanade.md`
