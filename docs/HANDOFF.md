# 引き継ぎ（今の状態、2026-12-08 未明）

前の経過の日誌（各セッションの詳しい結果・仮決定）は git の `25946be` の `docs/HANDOFF.md` にある。

## 目的
Kanade（日本語 IME。Android・Windows・Linux・macOS）。直近の本人の依頼（英字キーボードにあるキーで再変換・Mac の公証・クリップボードのグループ名を全画面に移らず入れる）は終わった。長い仕事は Rust への書き直し（`docs/REWRITE-PLAN.md`。まだ配布していない。配布しているエンジンは Kotlin の `desktop/`）。

## 今どこまでできたか
- **appshelf に載せた**: Android 0.3.1 build 9（e2a7aa2。再変換キーとグループ名の欄）、Windows 202612072352・macOS 2026.12.07.2348（公証済み。ce8375d）。Linux は 2026.12.06.2347 のまま（再変換なし）。GitHub の Release と Homebrew の tap には出さない（本人、12-08）
- **再変換のキー Ctrl+Shift+R**: 本人の了承済み（Win+/ は足さない）
- **グループ名の欄**（SPEC 7-18）: Android 16 のエミュレーター（x86_64）で、重ねる窓（物理キーボード）と画面キーボードの両方から、かな漢字変換して作れること、項目の長押しから作ると項目が入ることを確かめた
  - 確かめていない: 実機（Fold 7・DeX）、レビューの直し（Enter の押しっぱなし・欄を出している間の Ctrl+Shift+V・共有の二度押し）の画面での動き
- 再変換キーも Windows・Mac・Android の画面では確かめていない。ブラウザ・VS Code が IME より先にこのキーを取らないか

## 残っていること
1. Windows の画面での確かめ: claude-lab の試験用 Windows VM（`claude-lab win`）ができたら配布物を入れて行う
2. Linux の配布物（aarch64、cramgent で組む）: cramgent は本人がほぼ使っていないので起こすよう頼まない。起きていたら `scripts/linux.sh build cramgent` → `fetch` → appshelf
3. Rust: 3b の手順 6（本人の Mac の前での確かめ）→ 手順 7（文書の最新化）。再変換・typo の 24 場面は Rust 未対応（フェーズ 5 の前まで）。再変換を写すときは host の層の場面（Ctrl+Shift+R も）を足す
4. DeX のキー表（`docs/DEX-KEYS.md`。CLAUDE.md の本人の指示。本人の DeX の操作が要る）、日英混在 P0（`docs/MIXED-INPUT.md`）
5. 前からある小さい点（今回は直していない）:
   - 英字入力で、物理キーを一度に流し込むと（`adb shell input text`）連絡先の欄で文字順が崩れることがある（8 回中 2 回。Gboard は 0 回、1 キーずつなら 8 回とも正しい）。手打ちで起きるかは分からない。今回の差分はこの経路に呼び出しを足していない（コードで確認。前の版との比べはしていない）
   - 画面キーボードの左下 ?123 キーで、小さいアイコンが「?」に重なる。明るい背景でナビゲーションバーの v と地球儀が白く見えにくい
   - 欄が空のとき、グループ名の欄にカーソルが出ない
   - SIGILL: x86_64 でないエミュレーターの設定で arm64 版を動かすと zenz が落ちる（エミュレーターは `-Pkanade.abis=x86_64` で組む）

## 次のセッションが最初にやること
本人の試した結果を聞く（Fold 7 でグループ名の欄と再変換）。無ければ「残っていること」から。

## 本人の判断待ち（確認一覧）
決めてもらうことは無い。試してもらうこと: 「Fold 7 に 0.3.1 を入れて、グループ名の欄と Ctrl+Shift+R の再変換を試す」（2026-12-08 の項目）。前の「Fold 7 で 0.3.0 のクリップボードと「再変換」」も 0.3.1 でまとめて試せる。ほかは phase-board の check の list。
画面の小さい点（上の「前からある小さい点」）は本人へ報告済みで、返事はまだ（直すと言われたら着手）。
未 push はこの引き継ぎの commit 1 件だけ（次に push するときに一緒に）。

## 触ってはいけないもの・注意
- GitHub への push は事前に本人の確認（CLAUDE.md。12-08 の了承はそのとき溜まっていた分）。push の前に change-reviewer（Android の共有の受け口はほかのアプリから開ける）。Vault はふだん commit と push を一緒に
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
- claude-lab のエミュレーター: `-Pkanade.abis=x86_64` で組む。gradle とエミュレーターを同時に動かさない（6GB の VM が固まる）。VM の debug 鍵は公開済みの版と同じ（SHA-256 be7acdac…）なので、VM で組んだ release をそのまま載せられる

## 資料
SPEC.md（仕様の正本）、docs/decisions.md（理由・試してやめたこと）、docs/PLAN.md・STATUS.md、docs/WINDOWS-PROTOCOL.md、docs/REWRITE-PLAN.md・RUST-PHASE{1,2,3A,3B}*.md、docs/GOLDEN.md、docs/FCITX5-TEST.md、docs/ui-wording/、Vault の `Human/Projects/Kanade.md`
