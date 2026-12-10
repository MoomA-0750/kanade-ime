# 引き継ぎ（今の状態、2026-12-10 午後）

前の経過の日誌（各セッションの詳しい結果・仮決定）は git の `25946be` の `docs/HANDOFF.md` にある。

## 目的
Kanade（日本語 IME。Android・Windows・Linux・macOS）。直近の本人の依頼 REQ-31「アプリごとに打ち始め（英字／日本語）を選びたい。ターミナルは英字、その中の Claude Code は日本語」は作って配布した（12-09）。長い仕事は Rust への書き直し（`docs/REWRITE-PLAN.md`。まだ配布していない。配布しているエンジンは Kotlin の `desktop/`）。

## 今どこまでできたか
- **REQ-141 の学習停止は済み**（8e4c92e）。PC の版でも、秘密の欄と学習しない欄（InPrivate など）で変換を学習しない。試験 304 件すべて通過、Rust の試験と golden も一致（未対応 24 場面は前から）
  - appshelf: Windows 202612101423・macOS 2026.12.10.1425（公証済み）。戻すとき: `appshelf remove -app kanade -os windows -id 20261210-142450-x86_64`・`-os macos -id 20261210-142900-aarch64`。前の版のファイルは `.trash/req141/` にもある
  - Windows は TSF・設定の画面が前の版から変わっていないので、202612091123 の zip の `lib/` だけを差し替えた（to-fu を使っていない）。確かめたのは、差し替えた jar と辞書で手元で変換できることまで。Windows・Mac の実機の InPrivate の欄では見ていない
  - **Linux の配布物はまだ**（下の「残っていること」の 3）
- **REQ-129（アプリごとの打ち始めを画面キーボードにも）は済み**（12-10、18a1002）。Android 0.4.1 build 11 を appshelf に載せた（戻すとき: `appshelf remove -app kanade -os android -id 20261210-110647-11-aarch64`）
  - 既定の設定なら 0.4.0 でも効いていた。効かないのは配列ごとの言語を絞っているときで、使える配列へ移るように直した。パスワード欄で画面キーボードがかな漢字の入力中になるのも直した（理由は decisions の 12-10）
  - claude-lab の Android 16 のエミュレーターで、指で打つ経路を確認: テンキー・グライド・フルキー、日本語と英字の規則、ホームや別のアプリから戻る、同じアプリの手動の切り替えを保つ、配列を絞った設定、設定の画面（日英）。試験 303 件すべて通過
  - 本人の端末の設定は見ていない。本人が見た「効かない」が上の原因かは未確認。直っていなければ、配列の設定と、どのアプリでどうなったかを聞く
- **appshelf に載せた**（12-09）: Android 0.4.0 build 10（efc4f6f。今の最新は上の 0.4.1）、Windows 202612091123・macOS 2026.12.09.1124（公証済み。どちらも 6d22841）。Linux は 2026.12.06.2347 のまま（この機能も再変換も無い）。GitHub の Release と Homebrew の tap には出さない（本人、12-08）
  - 戻すとき: `appshelf remove -app kanade -os android -id 20261209-121830-10-aarch64`・`-os windows -id 20261209-115515-x86_64`・`-os macos -id 20261209-115517-aarch64`
- **アプリごとの打ち始め**（SPEC 2-6、理由は decisions の 12-09）。確かめたこと:
  - Android 16 のエミュレーター: 日本語の規則・英字の規則・戻ったとき・同じアプリの中の手動の切り替えを保つ。設定の画面（日英）
  - Windows 11 の試験 VM: メモ帳は日本語、Windows Terminal は英字、タイトルを「✳ …」にすると日本語、タスクバーで切り替えて戻っても保つ。設定の画面（WinUI）は見ていない
  - Linux: コンテナの本物の fcitx5（Hyprland の口はまね）で 8 項目（`linux/fcitx5/test/run.sh --apps`）。Qt・GTK の設定の画面
  - macOS: 組み立て・公証と設定の画面だけ。**打鍵での切り替えは見ていない**
  - PC の試験 288 件中 287 件（残り 1 件は辞書の場所を指定せずに回したぶん。直前の回は 299 件すべて通過）
- 以前の分（再変換 Ctrl+Shift+R・クリップボードのグループ名の欄・Windows の欄の種類の直し）はこの版に含まれる

## 残っていること
1. アプリごとの打ち始めの残り:
   - 本人の実機で試してもらう（下の判断待ち）。macOS の切り替えと、Windows の設定の画面は未確認
   - Claude Code の本物のタイトルの記号が `AppRules.CLAUDE_MARK` から漏れると、動いている間にモードが行き来する。出たら記号を足す
   - herdr の中の Claude Code は、`~/.config/herdr/config.toml` の `window_title` に `{terminal_title}` を入れないと見分けられない（本人の設定は変えていない）
   - Rust のエンジンは `app_rules` を読み書きするだけ（切り替えは未対応）
   - 画面の小さい点（直していない）: Mac の追加の小窓の下の余白と、アプリもタイトルも未指定だと「追加」が押せない理由が出ない。Linux の「Kanade に切り替えると、いつも日本語から始まります」は新しい項目と食い違って読める
2. Windows の小さい点（前回から）:
   - 学習しない欄（`nolearn`）を知らせるのは Windows だけ。Linux・macOS は秘密の欄だけで学習が止まる
   - 再起動の直後に install.ps1 を走らせると、起動し直したエンジンが jvm.dll をつかんで失敗することがある（もう一度で通る）。jar の差し替え中にエンジンが起きると、壊れたまま動き続ける
   - デスクトップ（入力欄の無い所）で打つと、左上に小さい変換の窓が出る
3. **REQ-141 の残り: Linux の配布物**（aarch64、cramgent で組む）。2026-12-10 は cramgent が offline（最後に見えたのは 3 日前）。本人がほぼ使っていないので起こすよう頼まない。起きていたら: claude-lab の job で `:desktop:installDist -Pkanade.target=linux-aarch64` → `desktop/build/pkg/linux-aarch64/` へ写して `--pull` → `KANADE_ENGINE_DIR=… scripts/linux.sh build cramgent` → `fetch` → `appshelf publish -app kanade -os linux -arch aarch64` → `relay.py done REQ-141`。載せれば、アプリごとの打ち始め・再変換・学習停止がまとめて Linux に入る
4. **REQ-269（Rust コアへの移行の続き）**: 下の「REQ-269」の節（フェーズ 3 まで済、次はフェーズ 4）。3b の手順 6（本人の Mac の前での確かめ）は確認一覧
5. DeX のキー表（`docs/DEX-KEYS.md`。CLAUDE.md の本人の指示。本人の DeX の操作が要る）、日英混在 P0（`docs/MIXED-INPUT.md`）
6. 前からある小さい点: 英字入力で物理キーを一度に流し込むと連絡先の欄で文字順が崩れることがある／画面キーボードの ?123 キーのアイコンの重なり／グループ名の欄が空だとカーソルが出ない／arm64 版を x86_64 でないエミュレーターの設定で動かすと zenz が落ちる

## 次のセッションが最初にやること
1. `git status` と下の REQ-153 の節を見る（別のセッションが `app/`・`SPEC.md`・`docs/decisions.md`・`scripts/m3e-shots.sh` を作業中のことがある。動いていれば触らない）
2. `tailscale status` で cramgent が起きていれば、REQ-141 の Linux の版（「残っていること」の 3）
3. 本人が試した結果（アプリごとの打ち始め。Android は 0.4.1）があれば聞く

## 本人の判断待ち（確認一覧）
決めてもらうことは無い。試してもらうこと: アプリごとの打ち始め（2026-12-09 の項目と、画面キーボードの 12-10 の項目）。前からの Fold 7 の項目（グループ名の欄・再変換）は 0.4.1 でまとめて試せる。
未 push の commit がある（Windows の直し dcf8eaf 以降すべて。push は本人の確認のあと。アプリごとの打ち始めは change-reviewer を 12-09 に通して指摘を直した。TSF の DLL は全アプリに読み込まれる）。

## 触ってはいけないもの・注意
- GitHub への push は事前に本人の確認（CLAUDE.md。12-08 の了承はそのとき溜まっていた分）。push の前に change-reviewer（Android の共有の受け口はほかのアプリから開ける）。Vault はふだん commit と push を一緒に
- general-console では手元の `./gradlew` を使わず claude-lab で組む
- to-fu・mac は `device-lease` で借りる。**借りたあと長く使わないと次の待ち手へ回る**ので、使う直前に状態を確かめる
- to-fu・本人の Mac・win-vm に入っている Kanade は変えていない。win-vm の `C:\bld\kanade-ime` は別の作業の未 commit があるので触らない
- Mac の `~/kanade-build/dist` はほかのセッションと共有。組む前に他に組んでいないか確かめる
- 自分のプロセスは PID で止める
- `passwordless-sudo on` は使わない。壊れたモデルの再現実験は `ulimit -v` を付ける
- 未 commit のまま: `.claude/`（手元の設定。commit しない）と、REQ-153 の `app/`・`.m3e-ignore`（下の節。PC の版を組むときは混ざらない写しから。claude-lab は作業ツリーを丸ごと送る）。`.cache/`・`dist/`・`.trash/` は git の外。裏で動かしている作業は無い

## 試し方
- Kotlin と Android: claude-lab の job。辞書の要る試験は VM で `:app:assembleDebug` → `scripts/rust-dict-prepare.sh /tmp/kd` → `KANADE_DICT_DIR=/tmp/kd ./gradlew :core:test :desktop:test :app:testDebugUnitTest`（`claude-lab job build <最上位> --mem 8G … -- '…'`。VM の枠が無ければ `--on tofu --wait 3600`。`.cache/ui/lab-retry-long.sh` は終わるまで出力を抱え込み、上限で打ち切られると記録が残らないので使わない）。作業ツリーに他の人の書きかけがあるときは、`rsync` で写し（`build/`・`.cache/`・`dist/`・`.claude/` を除く）を作り、そこの該当箇所を `git checkout HEAD --` で戻してから送る
- 配布物のエンジン: VM で `:desktop:installDist -Pkanade.target=<osx-aarch64|win-x64|linux-x64>` を `desktop/build/pkg/<target>/` へ写して `--pull` し、`KANADE_ENGINE_DIR=desktop/build/pkg/<target>/kanade-engine` で `scripts/mac.sh build mac`・`scripts/win.sh package`。辞書は手元の `app/build/generated/kanadeAssets`
- Windows で変わるのがエンジンの jar だけ（`windows/` に差分が無い）なら、to-fu で組まずに前の `Kanade-windows-x64.zip` の `Kanade/lib/` を差し替えて載せられる。差し替えた jar は手元の JDK の `java -cp 'lib/*' dev.mooma.kanade.desktop.MainKt --data <data> type '{Ctrl+Space}…{Space}{Enter}'` で動くか確かめる
- Mac の公証: `KANADE_NOTARY_PROFILE=kanade` を付ける
- 画面キーボードは指で打つ経路で確かめる（`input keyevent` は物理キーの経路）。台本は `.cache/ui/req129-*.sh`（`soft_keyboard=ALWAYS` にして `input tap`）。`adb shell` は台本の標準入力を食うので、ファイルに置いて `</dev/null` で走らせる。パスワードの画面は撮ると黒い
- claude-lab のエミュレーターで IME を試すとき: `am force-stop` のあとは `ime enable` と `ime set` をやり直し、`settings get secure default_input_method` が Kanade かを確かめてから打つ（外れると Gboard で打ったまま通ったように見える）
- Windows の画面: `device-lease acquire clab-win` → `claude-lab win reset --start` → `windows/tools/clab-cu.py`（撮る・キー・クリック）。配布物は ssh（鍵 `~/.ssh/id_ed25519_clab`、`-F none`・`HostKeyAlias=clab-7600`・`UserKnownHostsFile=~/.config/claude-lab/known_hosts`、既定のシェルは cmd）で送って `install.ps1`、入力方式は `Set-WinDefaultInputMethodOverride` と再起動で Kanade にする。キーは `computer_press_key` で 1 つずつ（`computer_type` は IME を通らないおそれ。key_down は無い）。メモリの枠（10GiB）を job と分け合うので、使い終わったら `claude-lab win stop`
- TSF の DLL だけ組み直すとき（to-fu が使えないとき）: win-vm の自分用のフォルダーへ `windows/tsf` を送り `build.cmd Release`・`build.cmd Release x86`
- fcitx5: linux-x64 のエンジンを `desktop/build/install/` へ置き、`KANADE_PREBUILT=1 linux/fcitx5/test/run.sh --reconv`／`--apps`（docs/FCITX5-TEST.md）。辞書は今の版の `app/build/generated/kanadeAssets`（APK の `assets/` を取り出してもよい）
- Android の端末の試験: docs/BUILD.md と git の `25946be` の引き継ぎ
- claude-lab のエミュレーター: `-Pkanade.abis=x86_64` で組む。gradle とエミュレーターを同時に動かさない（6GB の VM が固まる）。VM の debug 鍵は公開済みの版と同じ（SHA-256 be7acdac…）なので、VM で組んだ release をそのまま載せられる

## 資料
SPEC.md（仕様の正本）、docs/decisions.md（理由・試してやめたこと）、docs/PLAN.md・STATUS.md、docs/WINDOWS-PROTOCOL.md、docs/REWRITE-PLAN.md・RUST-PHASE{1,2,3A,3B}*.md、docs/GOLDEN.md、docs/FCITX5-TEST.md、docs/ui-wording/、Vault の `Human/Projects/Kanade.md`

## REQ-153（Android の M3E 監査。2026-12-10、使用量の上限で中断・2回目）
- 済み: 監査 `docs/m3e-audit.md`、直し（commit 済み）。to-fu で組み立て・単体試験・lint が通り、設定と画面キーボードを撮って screen-auditor の指摘も直した。SPEC 7-20・9-6、decisions
  - 最後の小さい直し（音声の札の色・画面の切り替えの fadeOut・一時ログの除去）は組み立てていない
- **直っていない**: パネル（絵文字・クリップボード）で戻ると、キーボードごと閉じる（V17）。`updateBackCallback`（OnBackInvokedCallback、PRIORITY_OVERLAY）を入れたが Android 16 のエミュレーターで効かない。次は一時ログ（登録の有無・呼ばれるか・onKeyDown に届くか）を取る
- 12-11 夜: Android 10 に無い画面の大きさの API（`CursorAnchor`・`OverlayBar` も `screenBounds()` に）と使い方の「左の一番上」を直し、`docs/m3e-audit.md` の「直したもの」を書いた。**この直しも未組み立て**。VM の空きが無く（lpve は他の job で埋まり、to-fu は VR 中）、戻るの調べは始められていない
  - 戻るの調べ方の当て: 登録先を `window.window?.onBackInvokedDispatcher` から AOSP の InputMethodService と同じ `window.onBackInvokedDispatcher`（Dialog の方）に替えてみる。ログは `updateBackCallback`・受け口・`onKeyDown` に入れ、絵文字（☺ を上へ払う: `input swipe 196 2198 196 2050 150`）→ `input keyevent BACK` と左端からの払いの両方で見る
- 12-11 未明（REQ-240 のセッション）: V17 の直しを入れた（マニフェストの `enableOnBackInvokedCallback="true"` と、入力の接続が替わったときの登録し直し。**まだ確かめていない**。一時ログ `KanadeBack` が `KanadeInputMethodService.kt` に残っているので、確かめたら消す）。確認は `scripts/m3e-job.sh`（組み立て・試験・lint・直す前の組み立て・`scripts/m3e-back.sh`・撮影・gfxinfo を 1 回の job で）。記録は `.cache/ui/req153-job.log`、撮ったものは `build/m3eshots/`
- 残り（REQ-153・REQ-240）:
  1. V17 の確認、組み立て・試験
  2. 直す前（950a3ad の clone。サブモジュールを `submodule update --init` する）との gfxinfo の比較。直す前の job はエミュレーターが起動せず撮れていない。直した版（to-fu の swiftshader、参考値）: 設定 Janky 64%・打鍵とグライド 48〜63%・パネル 37%
  3. `docs/m3e-audit.md` の「撮影と計測」「直したもの」を埋める
  4. 版を上げて appshelf、`relay.py done REQ-153`
- 撮影: `claude-lab job build . --on tofu --wait 7200 --mem 7G --emulator --pull build/m3eshots -- '<:app:prepareKanadeAssets --rerun → :app:assembleDebug -Pkanade.abis=x86_64 → bash scripts/m3e-shots.sh [settings|keyboard|transitions]>'`（「エミュレーターが見えない」はもう一度）
- appshelf への配布は夜間モードの間は積むだけ（朝の確認一覧）。昼に引き継いだら、試験が通れば確認なしで載せて戻し方を記録する

## REQ-263（音声入力で未確定の文字が消える。2026-12-11 済み）
- 本人は Windows の visor 経由で使っていた。原因と直しは `docs/decisions.md` の 12-11、仕様は SPEC 8-19。commit b7e0ae1（Kotlin・Rust・共通の見本の録り直し）
- 確かめた: Kotlin の試験 308 件すべて通過（`:core` `:desktop` `:app`）、Rust の `golden check` は engine 320・host 294 すべて一致。配布物の jar で手元のエンジンを起動し、つなぎ 2 本（アプリ役・visor 役）で、直る前は打った文字が未確定のまま残り、直した後は録音の開始で確定することを確認。**Windows の実機と VR では見ていない**
- appshelf: Windows 202612110155（202612101423 の zip の `lib/` を差し替え）。戻すとき: `appshelf remove -app kanade -os windows -id 20261211-015515-x86_64`。前の zip は `.trash/req263/`
- Android の直し（取り消し・失敗で打った文字が消える道）は、次の Android の版（REQ-153 の 0.4.2）に含まれる。macOS・Linux はつなぎが 1 本でこの症状は出ないので、版は出していない
- to-fu には本人が入れる（入っているのは 11/18 の版）。visor の貼り付けの版は 12-11 01:27 に to-fu へ入った（visor の担当より）
- この作業で to-fu の `%LOCALAPPDATA%\visor\companion.1.log` を誤って消した（PowerShell の `rd` は `Remove-Item` の別名。戻せない）

## REQ-269（Rust コアへの移行の続き。2026-12-11 未明に再開）
- 作業は worktree `~/Documents/git-cloned/kanade-ime-rust`（ブランチ `rust-catchup`）。main の作業ツリーには REQ-263 の未 commit の Rust があるので、Rust のコードはそちらで触らない。区切りで main へ merge する
  - worktree の準備: `app/build` は main の `app/build` への symlink（`.git/info/exclude` で外した）、辞書は `scripts/rust-dict-prepare.sh $PWD/.cache/kd`、サブモジュールは init 済み
- フェーズ（phase-board）: 1 洗い出しと測り直し → 2 再変換・typo の 24 場面 → 3 PC の再変換の host・アプリごとの打ち始め・REQ-263 の見本 → 4 関門B の数（M1 の CPU 時間・メモリ・起動）と change-reviewer → 5 配布の切り替えの準備と本人の判断
- **フェーズ 1（済）**: 11/30 以降の Kotlin の commit を照らし、Rust に無いものを `docs/REWRITE-PLAN.md` の付録「移植待ち」に 4 件書いた（再変換と typo／PC の再変換の host／アプリごとの打ち始め／REQ-263）。言語の資源（085bf2d）・1 文字のライブ変換（eec0da5）・REQ-141（8e4c92e）・plain の欄（de03754）・focus で文脈を捨てる（81c1652）は Rust にも入っていた
  - 測り直し（HEAD ba51292）: `golden check` は engine 374/374・host 294/294・log-json 583 行一致、未対応は engine-reconv の 24 だけ。`cargo test --workspace --release` 53 組すべて通過、clippy（`-D warnings`）無警告
- **フェーズ 2（済、REQ-272、12-11）**: 再変換（`kanade-engine/src/reconvert.rs`: `reconvert`・`reading_of`・`can_reconvert`）と打ち間違いの直し（`kanade-convert/src/typo.rs`: `typo_corrections`・フリックの表。`DictSource.typo_correction` で N-best と文節の候補に混ぜる）を写した。golden の `reconvert`・`readingOf` の op と `dict.reverse`・`dict.typo` を流せる
  - 結果: `golden check` engine 398/398（engine-reconv 24 を含む）・host 294/294・log-json 583 行一致・**未対応 0**。`kanade-tool check` で `typo-*.tsv` 5 本 661 読み・`reverse-*.tsv` 234 文が全件一致。`cargo test --workspace --release` 214 件通過、clippy（`-D warnings`）無警告。`golden_match` は未対応 0 を求める形に替えた
  - typo の同じコストの並びは Java の HashMap の箱の順を写した（理由は docs/RUST-PHASE2.md「再変換と打ち間違いの直しを Rust へ」）。**この決定は docs/decisions.md にまだ写していない**: main の作業ツリーで REQ-263 が decisions.md を編集中だったため。REQ-263 の commit の後に同じ文を decisions.md へ足す
  - 移植待ち（docs/REWRITE-PLAN.md 付録）の 1 を消した。残りは 2〜4
- **フェーズ 3（済、REQ-276、12-11）**: PC の再変換の host（選んでいる文字で始める・Ctrl+Shift+R・始められないときはアプリへ渡す）とアプリごとの打ち始め（`kanade-engine/src/app_rules.rs`、`title`・`enter`・`field` の行、最近のアプリの保存）を写した。`kanade-server` が逆引きの辞書 `reverse.kdic` を読む。REQ-263 の見本は main の merge で入り、host-voice 86/86 一致
  - Kotlin 側に足したのは記録の道具だけ（`Golden.kt`・`GoldenHost.kt`）。`testdata/golden/host-front.jsonl` 13 場面を録った。claude-lab で `:core:test :desktop:test` 通過
  - 結果: `golden check` engine 398/398・host 307/307・log-json 583 行一致・未対応 0。`cargo test --workspace --release` 234 件通過、clippy（`-D warnings`）無警告。決定は docs/decisions.md の 2026-12-11。移植待ち（docs/REWRITE-PLAN.md 付録）は無し
- 次（フェーズ 4）: 関門B の数（docs/REWRITE-PLAN.md の関門B。M1 の CPU 時間・メモリ・起動を Kotlin と比べる）と change-reviewer（Rust への移植の差分 11/30 以降を、目的と受け入れ条件だけ渡して見てもらう）。そのあとフェーズ 5（配布の切り替えの準備と本人の判断）。利用中の Kotlin の版はまだ替えない
- 関門B の基準のうち「cramgent で本人が使って困らない」は、本人が今 cramgent をほぼ使っていないので、使う機械（Windows・Mac）に置き換えるかを本人に聞く（フェーズ 5 で確認一覧へ）

## REQ-277（取りまとめ役: Android 0.4.2 を appshelf へ。2026-12-11 02 時台）
- 済み: REQ-153 の担当が Android 0.4.2 build 12 を 05:04 に載せた（commit 7a455a0、REQ-263 の直しを含む）。戻すとき: `appshelf remove -app kanade -os android -id 20261211-050403-12-aarch64`
