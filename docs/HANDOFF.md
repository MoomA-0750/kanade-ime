# 引き継ぎ（今の状態、2026-12-25 REQ-507 Linux Release 公開準備完了・push 判断待ち）

## 2026-12-25 REQ-507（Linux x86_64 GitHub Releases 公開準備）— push/Release だけ本人判断待ち

- **済み（commit `8838e63`, `0ba643b`）**:
  - REQ-430/468/482 の未コミット 6 ファイルを検証（Rust `private_fields_do_not_save_learning`・`linux/fcitx5/test/run.sh` 通過）し `8838e63` で commit。REQ-501（to-fu Arch Linux 移行）を反映・`relay.py done REQ-501` 済み。
  - 最新 Kotlin `linux-x64` エンジンを `claude-lab job build --mem 2G` でビルド（REQ-141・263・357 を含む）。
  - `linux/build.sh` に `KANADE_PORTABLE=1`（既定 `v3` = AVX2/FMA/F16C/BMI2、AVX-512 不使用、`aarch64` は `armv8-a`）・キャッシュ分離・`LICENSE` 同梱・tar 原子更新後の `.version` 出力を追加。`v2`（SSE4.2、中央値 628.1 ms）と `v3`（中央値 238.1 ms、`host-zenz` 297.4 ms）を比較し `v3` を採用。
  - `linux/settings/qt/CMakeLists.txt` に `NO_CACHEGEN` を追加し、`qmlcachegen` による `Qt_6_PRIVATE_API` 依存を除去（`Qt_6` / `Qt_6.8` のみ）。
  - `linux/Containerfile.build`（Debian 13 / `sha256:44d30903...` ピン留め）で `dist/Kanade-linux-x64.tar.gz`（91MB、版 `2026.12.25.1616`、SHA-256 `58d2c92a7e65866a0d45a20d077f511b4ed43476a94d4d76028526fa834d2c0f`）を組み立て。
  - `README.md`・`docs/LINUX-USAGE.md` にインストール手順・依存（Fedora は `fcitx5-qt6`）・要件（AVX2 / glibc 2.38+ / `GLIBCXX_3.4.32` / Qt 6.8+ for `--qt` / `aarch64` はソースビルド）を明記し、`cramgent` 言及を除去。`scripts/linux-release.sh`（`--dry-run`・引数検証・`gzip -t`・未コミット/未 push チェック・同版 `aarch64` 判定）と `scripts/linux.sh` の `.version` fetch・`KANADE_PORTABLE` 受け渡し・`mozc-dictionary-license.txt`/`LICENSE` 同梱を整備。
  - 検証済み: `linux/fcitx5/test/run.sh`（`--reconv`・`--apps` 含む）、Fedora 44（Qt 6.11.2）で展開後 `install.sh`（`--add-im`・`--qt`・`--voice` スキップ・`profile` 不在時案内）・Xvfb 上の `kanade-settings-qt` 起動・実 `fcitx5` + 同梱 JRE + `v3` `libkanade_zenz.so`（84ms ロード）・`uninstall.sh`（`--qt`/通常/`--all`）、Arch Linux（`tofu`・Qt 6.12.1）での `kanade-settings-qt` の `ldd`（一時ファイル即削除）、音声モデル HF URL 10 件 HTTP 200、`change-reviewer` 独立レビュー指摘の解消。
  - 配布物混入検査: 0 件（OpenJDK `runtime/conf/sdp/sdp.conf.template` の例示コメント `192.168.1.0/1` のみ）。
  - **appshelf 掲載済み**: `kanade linux x86_64 2026.12.25.1616`（ID: `20261225-161647-x86_64`、commit `0ba643b`）。戻すとき: `appshelf remove -app kanade -os linux -id 20261225-161647-x86_64`。
- **残り（REQ-507）**:
  - `origin/main..HEAD`（66 commits）のうち未 push コミット **`151a898`**（`docs/HANDOFF.md`）に Tailscale IP が残っている（現 HEAD のツリーからは `8838e63` で除去済み。`to-fu`/`tofu`/`cramgent`/`lpve` も `docs/HANDOFF.md`・`docs/decisions.md`・`scripts/m3e-shots.sh`・`scripts/win-rust-package.sh` にあり）。
  - 依頼条件 4(a) に従い **`git push origin main` と `gh release create` は実行せず本人判断待ち**（`~/.local/state/agent-mode/queue/2026-12-25/kanade-ime-59e3f3df.md`）。方針確定後に push → `scripts/linux-release.sh` → 公開 URL ダウンロード・展開確認 → `relay.py done REQ-507`。
  - `aarch64` は `cramgent` オフラインのため未ビルド・未同梱（`README.md`・Release notes に明記済み）。REQ-141 は `aarch64` が未配布のため未完了のまま。

---

## 2026-12-24 REQ-430・468・482 再開（REQ-141・269 確認途中、Codex 上限で中断→agy へ引き継ぎ）

- **経過（前 Codex セッション `t1c`）**:
  - Rust 版で候補選択・確定時に非学習欄では学習ファイルが増えないことを確認。
  - Linux の fcitx5 試験で入力欄を「通常 → 機微 → 通常」と切り替え、どの欄でも変換でき、通常の欄のみ学習が保存されることを確認（ログは `.cache/req430-fcitx.log`・`.cache/req430-fcitx-final.log`・`.cache/req430-mac-build.log`）。
  - Linux 配布先の cramgent（aarch64）はオフラインだった。
  - 上記 6 ファイルは 2026-12-25 に `8838e63` で検証・commit 済み（`.claude/` と `__pycache__` は未追跡のまま保持）。
- **残り**: cramgent オンライン時の REQ-141 Linux aarch64 配布（x86_64 は appshelf 掲載済み）、REQ-269・REQ-430・468・482 の整理と完了印。

---

# 引き継ぎ（2026-12-11 昼。REQ-357 の Android 0.4.3 まで）

前の経過の日誌（各セッションの詳しい結果・仮決定）は git の `25946be` の `docs/HANDOFF.md` にある。

## 目的
Kanade（日本語 IME。Android・Windows・Linux・macOS）。直近の本人の依頼 REQ-31「アプリごとに打ち始め（英字／日本語）を選びたい。ターミナルは英字、その中の Claude Code は日本語」は作って配布した（12-09）。長い仕事は Rust への書き直し（`docs/REWRITE-PLAN.md`。まだ配布していない。配布しているエンジンは Kotlin の `desktop/`）。

## 今どこまでできたか
- **REQ-357・REQ-358（同音異義の打ち間違い、Android）は済み**（48c449c）。Android 0.4.3 build 13 を appshelf に載せた（戻すとき: `appshelf remove -app kanade -os android -id 20261211-115655-13-aarch64` で 0.4.2 に戻る）
  - 直したこと: zenz の「確かめて直す」が辞書の1位を僅差で覆すのを防ぐ守り（Kotlin・Rust）、Android の zenz を small に（10-03 の本人の「xsmall に決める」を覆した仮決定）。理由と数は decisions の 12-11
  - 数: 399 件の誤り 37→22。試験は Kotlin（`:core` `:desktop` `:app`・lintRelease、to-fu）と Rust 237 件、clippy 無警告
  - 確かめていないこと: Fold 7 での速さと使い心地。「主要→腫瘍」は直す前のコードでも再現せず、zenz の結果が届く前の確定が疑い（未確認）。続くなら、前の直しを次の打鍵に持ち越す仕組みを考える
  - PC の版は守りだけで、まだ配布していない（次に PC の版を組むときに入る）
  - Pixel 3 の Kanade は 0.3.0→0.4.3 に入れ替えた（試験の端末）
  - VM（lpve）の枠が 0 台だったので to-fu で組んだ。to-fu の作業場で `.cache` が空だと sherpa の AAR が無く失敗する。先に `:app:prepareKanadeAssets --rerun`
- **REQ-141 の学習停止は済み**（8e4c92e）。PC の版でも、秘密の欄と学習しない欄（InPrivate など）で変換を学習しない。試験 304 件すべて通過、Rust の試験と golden も一致（未対応 24 場面は前から）
  - appshelf: Windows 202612101423・macOS 2026.12.10.1425（公証済み）。戻すとき: `appshelf remove -app kanade -os windows -id 20261210-142450-x86_64`・`-os macos -id 20261210-142900-aarch64`。前の版のファイルは `.trash/req141/` にもある
  - Windows は TSF・設定の画面が前の版から変わっていないので、202612091123 の zip の `lib/` だけを差し替えた（to-fu を使っていない）。確かめたのは、差し替えた jar と辞書で手元で変換できることまで。Windows・Mac の実機の InPrivate の欄では見ていない
  - **Linux の配布物はまだ**（下の「残っていること」の 3）
- **REQ-129（アプリごとの打ち始めを画面キーボードにも）は済み**（12-10、18a1002）。Android 0.4.1 build 11 を appshelf に載せた（戻すとき: `appshelf remove -app kanade -os android -id 20261210-110647-11-aarch64`）
  - 既定の設定なら 0.4.0 でも効いていた。効かないのは配列ごとの言語を絞っているときで、使える配列へ移るように直した。パスワード欄で画面キーボードがかな漢字の入力中になるのも直した（理由は decisions の 12-10）
  - claude-lab の Android 16 のエミュレーターで、指で打つ経路を確認: テンキー・グライド・フルキー、日本語と英字の規則、ホームや別のアプリから戻る、同じアプリの手動の切り替えを保つ、配列を絞った設定、設定の画面（日英）。試験 303 件すべて通過
  - 本人の端末の設定は見ていない。本人が見た「効かない」が上の原因かは未確認。直っていなければ、配列の設定と、どのアプリでどうなったかを聞く
- **appshelf に載せた**（12-09）: Android 0.4.0 build 10（efc4f6f。今の最新は下の REQ-153 の 0.4.2）、Windows 202612091123・macOS 2026.12.09.1124（公証済み。どちらも 6d22841）。Linux は 2026.12.06.2347 のまま（この機能も再変換も無い）。GitHub の Release と Homebrew の tap には出さない（本人、12-08）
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
   - 画面の小さい点（直していない）: Mac の追加の小窓の下の余白と、アプリもタイトルも未指定だと「追加」が押せない理由が出ない。Linux の「Kanade に切り替えると、いつも日本語から始まります」は新しい項目と食い違って読める
2. Windows の小さい点（前回から）:
   - 学習しない欄（`nolearn`）を知らせるのは Windows だけ。Linux・macOS は秘密の欄だけで学習が止まる
   - 再起動の直後に install.ps1 を走らせると、起動し直したエンジンが jvm.dll をつかんで失敗することがある（もう一度で通る）。jar の差し替え中にエンジンが起きると、壊れたまま動き続ける
   - デスクトップ（入力欄の無い所）で打つと、左上に小さい変換の窓が出る
3. **REQ-141 の残り: Linux の配布物**（aarch64、cramgent で組む）。2026-12-10 は cramgent が offline（最後に見えたのは 3 日前）。本人がほぼ使っていないので起こすよう頼まない。起きていたら: claude-lab の job で `:desktop:installDist -Pkanade.target=linux-aarch64` → `desktop/build/pkg/linux-aarch64/` へ写して `--pull` → `KANADE_ENGINE_DIR=… scripts/linux.sh build cramgent` → `fetch` → `appshelf publish -app kanade -os linux -arch aarch64` → `relay.py done REQ-141`。載せれば、アプリごとの打ち始め・再変換・学習停止がまとめて Linux に入る
4. **REQ-269（Rust コアへの移行の続き）**: 下の「REQ-269」の節（フェーズ 5 の準備まで済。残りは本人が Mac・Windows で使うことと切り替え）。3b の手順 6（本人の Mac の前での確かめ）は確認一覧。**REQ-153・REQ-240** の残り（描画の比較）は下の節
5. DeX のキー表（`docs/DEX-KEYS.md`。CLAUDE.md の本人の指示。本人の DeX の操作が要る）、日英混在 P0（`docs/MIXED-INPUT.md`）
6. 前からある小さい点: 英字入力で物理キーを一度に流し込むと連絡先の欄で文字順が崩れることがある／画面キーボードの ?123 キーのアイコンの重なり／グループ名の欄が空だとカーソルが出ない／arm64 版を x86_64 でないエミュレーターの設定で動かすと zenz が落ちる

## 次のセッションが最初にやること
1. `git status` と下の REQ ごとの節を見る（別のセッションが同じ作業ツリーや worktree で動いていることがある。動いていれば触らない）
2. `tailscale status` で cramgent が起きていれば、REQ-141 の Linux の版（aarch64。「残っていること」の 3）
3. 本人が試した結果（Android 0.4.3 の変換の精度と速さ・アプリごとの打ち始め・画面の直し）があれば聞く

## 本人の判断待ち（確認一覧）
決めてもらうことは無い。試してもらうこと: Rust 版を Mac で使う（12-11 の項目）、アプリごとの打ち始め（2026-12-09 の項目と、画面キーボードの 12-10 の項目）。Android 0.4.3 の変換の精度と速さ（12-11）。前からの Fold 7 の項目（グループ名の欄・再変換）も 0.4.3 でまとめて試せる。
未 push の commit がある（Windows の直し dcf8eaf 以降すべて。push は本人の確認のあと。アプリごとの打ち始めは change-reviewer を 12-09 に通して指摘を直した。TSF の DLL は全アプリに読み込まれる）。

## 触ってはいけないもの・注意
- **to-fu ホスト環境への書き込み全面禁止（REQ-509、2026-12-25）**: to-fu（`tofu`）のホスト環境本体は開発・ビルド用途に使わず、本人の明示依頼がない限り書き込み（ビルド作業場・`/tmp` 等への一時ファイル配置・スクリプト生成）を一切行わない（読み取り確認のみ可）。ビルド・検証は general-console / コンテナ側で行う
- **to-fu の OS 移行（REQ-501、2026-12-24 夜）**: to-fu は Windows 11 Pro から **Arch Linux（x86_64, Hyprland）** へ完全移行済み。旧 Windows 環境（PowerShell・WSL・`claude-lab --on tofu` の旧 WSL ビルド前提・Windows ビルド環境・Windows 画面操作）はもう存在せず使えない。以下の過去記述にある to-fu の Windows ビルド手順は履歴として読むこと
- GitHub への push は事前に本人の確認（CLAUDE.md。12-08 の了承はそのとき溜まっていた分）。push の前に change-reviewer（Android の共有の受け口はほかのアプリから開ける）。Vault はふだん commit と push を一緒に
- general-console では手元の `./gradlew` を使わず claude-lab で組む
- to-fu・mac は `device-lease` で借りる。**借りたあと長く使わないと次の待ち手へ回る**ので、使う直前に状態を確かめる
- to-fu・本人の Mac・win-vm に入っている Kanade は変えていない。win-vm の `C:\bld\kanade-ime` は別の作業の未 commit があるので触らない
- Mac の `~/kanade-build/dist` はほかのセッションと共有。組む前に他に組んでいないか確かめる
- 自分のプロセスは PID で止める
- `passwordless-sudo on` は使わない。壊れたモデルの再現実験は `ulimit -v` を付ける
- Rust 版を試す順は Mac → Windows（本人、12-11。decisions）
- 未 commit のまま: `.claude/`（手元の設定。commit しない）。claude-lab は作業ツリーを丸ごと送る。`.cache/`・`dist/`・`.trash/` は git の外。裏で動かしている作業は無い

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

## REQ-153・REQ-240（Android の M3E の直し。2026-12-11 朝）
- **配布済み**: Android 0.4.2 build 12（7a455a0）。戻すとき: `appshelf remove -app kanade -os android -id 20261211-050403-12-aarch64`。試験 308 件・lint 通過。REQ-263 の直しも入っている
- V17（パネルで戻るとキーボードごと閉じる）は直した。SPEC 7-21、理由は decisions の 12-11、確認は `scripts/m3e-back.sh`（起きているエミュレーターで BACK-OK）
- 監査と直した番号は `docs/m3e-audit.md`。直していない小さい点もそこの「撮影と計測」
- **REQ-153・REQ-240 は完了**。描画の比較は後退なし（`docs/m3e-audit.md`）。本人に実機（Fold 7）で見てもらうのは確認一覧
- VM の注意: エミュレーターを起こしたまま gradle を回すと固まる。配布版（arm64 の C++）を組むときは `--max-workers=2`。`claude-lab sync push` は VM の `.cache` を消すので、組み直す前に `:app:prepareKanadeAssets --rerun`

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
  - typo の同じコストの並びは Java の HashMap の箱の順を写した（理由は decisions の 12-11）
- **フェーズ 3（済、REQ-276、12-11）**: PC の再変換の host（選んでいる文字で始める・Ctrl+Shift+R・始められないときはアプリへ渡す）とアプリごとの打ち始め（`kanade-engine/src/app_rules.rs`、`title`・`enter`・`field` の行、最近のアプリの保存）を写した。`kanade-server` が逆引きの辞書 `reverse.kdic` を読む。REQ-263 の見本は main の merge で入り、host-voice 86/86 一致
  - Kotlin 側に足したのは記録の道具だけ（`Golden.kt`・`GoldenHost.kt`）。`testdata/golden/host-front.jsonl` 13 場面を録った。claude-lab で `:core:test :desktop:test` 通過
  - 結果: `golden check` engine 398/398・host 307/307・log-json 583 行一致・未対応 0。`cargo test --workspace --release` 234 件通過、clippy（`-D warnings`）無警告。決定は docs/decisions.md の 2026-12-11。移植待ち（docs/REWRITE-PLAN.md 付録）は無し
- **フェーズ 4（済、REQ-303、12-11 朝）**: 数と指摘の扱いは `docs/RUST-GATE-B.md`
  - M1（本人の MacBook Air、`ssh mac`）で CPU 時間・メモリ・起動はすべて Kotlin 以下。中断の繰り返しも合格
  - **macOS で Rust 版が zenz と音声のモデルを一度も読めなかった**のを直した（`modelguard.rs`）。change-reviewer 2 本の指摘も直した
  - 結果: Linux で 234 件通過・clippy（`-D warnings`）無警告・golden engine 398/398・host 307/307。Mac は 232 件通過・失敗 1（`lm_replay_matches_kotlin`。持ち込んだ写しに llama.cpp の版の情報が無いため）。Windows は `cargo check --target x86_64-pc-windows-gnu` だけ
  - Mac の作業フォルダー `~/kanade-rust-bench` は消した。本人の Kanade と設定には触れていない
- **フェーズ 5 の準備（済、REQ-308 → REQ-326、12-11 朝）**: 本人の使っている Kotlin 版は替えていない。`KANADE_FLAVOR=rust` を付けたときだけ Rust 版を組む（`scripts/mac.sh build <host>`・`scripts/linux.sh build <host>`・`scripts/win.sh package`）
  - 配布物（git の外。どこにも載せていない）: worktree の `dist/Kanade-windows-x64-rust.zip`、`dist/rust/Kanade-mac-aarch64.{pkg,tar.gz,version}`（2026.12.11.0739、Developer ID で署名、**公証していない**）。Mac の `~/kanade-build-rust/dist/` にも展開した形がある
  - Mac: 配布物のエンジンを入れずに `scripts/smoke-rust-engine.py` で確認（変換・zenz・2 つ目は起きない・強制終了の後の再起動・終了）。`cargo test --workspace --release --no-fail-fast` 234 件通過・失敗 1（`lm_replay_matches_kotlin`。写しに llama.cpp の版の情報が無い）
  - Windows（claude-lab の win VM。組んだのは to-fu で、to-fu には入れていない）: install.ps1 で入る・ログオンでエンジンが起きる・コンソールの窓が出ない・メモ帳で変換・zenz を読む・強制終了のあと打つと起き直す・タスクバーのメニューと設定の画面（アプリごとの打ち始めの欄を含む）。画面の操作の詳細: 設定の画面は初回の表示に十数秒かかった
  - Linux: 236 件通過・clippy（`-D warnings`、audio も）無警告・golden engine 398/398・host 307/307。**Linux の配布物は Rust 版も組んでいない**（cramgent が offline）
  - 見えた点（未調査）: Windows で入れて再起動した直後の最初の打鍵で、頭の 3 文字（kyo）が英字のまま入った（2 回目からは起きない。Kotlin 版でも同じかは見ていない）／Mac の pkg を作る段で `write: Permission denied` が 4 行出る（出力はできる）
  - 未確認: 音声（両 OS とも）、Mac の入力方式からの打鍵、Windows の外し（uninstall.ps1）
- **次**: 本人が Mac の前にいるときに Rust 版を入れて使ってもらう（確認一覧）。次に Windows（to-fu）。使って困らなければ切り替え（REWRITE-PLAN の 4）。push の前に change-reviewer（6fbcaed 以降の台本とインストーラー）
  - Mac に入れる（本人がいるときだけ）: 先に `ditto` で `~/Library/Input Methods/Kanade.app` と `~/Library/Application Support/Kanade` を退避 → `KANADE_FLAVOR=rust scripts/mac.sh install mac`。戻すとき: 退避した 2 つを戻し、`pkill -f 'bin/kanade-engine serve'; pkill -x Kanade`。入っているのは 11/18 の版なので、その後の機能もまとめて入る

## REQ-277（取りまとめ役: Android 0.4.2 を appshelf へ。2026-12-11 02 時台）
- 済み: REQ-153 の担当が Android 0.4.2 build 12 を 05:04 に載せた（commit 7a455a0、REQ-263 の直しを含む）。戻すとき: `appshelf remove -app kanade -os android -id 20261211-050403-12-aarch64`
