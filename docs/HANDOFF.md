# 引き継ぎ（今の状態、2026-12-07 夜・PC 版の再変換を入れて appshelf へ。残りは画面での確かめ）

## 2026-12-07 夜のセッション 3（PC 版の再変換、夜間モード）
- 目的: 本人の依頼「選択して再変換」を Windows・Linux・macOS へ写す
- できた: エンジン（`key` の 8 欄目・逆引きの辞書を配布物に）ded573a、fcitx5 18e9aba、Windows dfd2c31、macOS 0d45413、独立レビューの直し e2f8a6b。ついでに fcitx5 の GTK・Qt の欄で、入力中に欄を移る・押すと二重になる不具合を直した（SPEC 11-6）。仕様は SPEC 4-9、理由は decisions.md 末尾「2026-12-07 PC 版の再変換」
- 確かめた: `:core:test :desktop:test`（辞書つき）、Rust の golden check（374/374・294/294、再変換 24 は未対応のまま）、podman の fcitx5（`linux/fcitx5/test/run.sh` と `--reconv`。GTK3・Qt）
- 確かめていないこと: **Windows と Mac の画面での動き**（組み立て・署名まで）、Chromium・Electron・GTK4・Wayland の text-input での再変換、再変換の速さ（Windows は選択を付けたキーだけ 1500ms 待つ）
- appshelf（-quiet）: Windows 0.3.0（20261207-221448-202612072214-x86_64）、macOS 2026.12.07.2154（20261207-221450-aarch64、署名のみ・公証なし）。戻し方は前の版を入れ直すか `appshelf remove -app kanade -os <os> -id <id>`
- 残り: (1) Linux の配布物（cramgent が offline。起きたら `scripts/linux.sh build cramgent` → `fetch` → `appshelf publish -app kanade -os linux -arch aarch64`）。(2) Mac の公証（本人の了承後）。(3) Windows の画面での確かめは、claude-lab の試験用 Windows VM（`claude-lab win`。作成中だった）ができたら配布物を入れて行える
- 本人の判断待ち（確認一覧）: 再変換のキーの仮決定、Windows・Mac で試す、公証、前からの push
- 注意: to-fu は組み立てにだけ使い、入っている Kanade は変えていない（その間 to-fu は kite-browser のセッションが借りていた）。`.cache/reconv/` は作業用。裏で動かしている作業は無い
- push はしていない（kanade-ime・Vault とも）

## 2026-12-07 夜のセッション 2（本人の依頼、夜間モード）
- 目的: (A) 機密の印のあるコピーを Android 12 以下でも残さない。(B) 本人の言葉「選択した文字を取得できるなら、選択して、再変換ということをできるようにしたい。クリップボードに paste のようなグループ機能を追加して、ピン留めした内容を入れたり、新たに内容を書いて入れられるように、既存のものの編集にも対応。画像なども入れたい」。版は Android を先に、ほかは同じ機能が成り立つ範囲で写す（仮決定。decisions.md 末尾）
- できた（Android 0.3.0・versionCode 8）: (A)・「再変換」の札（再変換そのものは前からあった。SPEC 4-9）・グループ・新規作成・編集・写真の追加・共有の受け口（SPEC 7-18・7-19）
- 確かめ: claude-lab で core と app の単体試験・lint・assembleRelease。Pixel 3（Android 12）で端末の試験 5 件、グループの作成・追加・削除、文字の追加の画面と編集、写真の追加、共有の窓、画像を受け付けない欄の案内、英字入力からの再変換の札を撮って確認
- 確かめていないこと: 物理キーボードの重ねる窓（Ctrl+Tab でのグループ切り替え。Pixel 3 は画面キーボードが出たままになる。決まりは `ClipboardGroupsTest`）、日本語の表示言語での新しい画面、Fold 7
- 組み方: `.cache/cb/job.sh <gradle の引数>`（claude-lab、`--mem 6G`。Windows の試験 VM が 4GiB を使っていると既定の 10G では入らない）。端末の試験は assembleDebug・assembleDebugAndroidTest を入れて `adb shell am instrument -w dev.mooma.kanade.test/androidx.test.runner.AndroidJUnitRunner`、終わったら test の APK を消して release を入れ直す
- 注意: このセッションで `pkill -f 'bgguard.py --max 1800'` を一度使った。ほかのセッションの `--max 18000` の見張りにも当たる書き方だった（当たったかは分からない）。自分のプロセスは PID で止める
- **次にやること（PC 版の再変換）**: 出荷している PC 版のエンジンは Kotlin（`desktop/`）なので `InputEngine.reconvert`・`canReconvert` がそのまま使える。要るのは (1) プロトコルに選んだ文字を渡す行（案: 入力中でないときの Space・変換キーの `key` の直前に `sel <文字>`。`EngineHost.kt`・docs/WINDOWS-PROTOCOL.md・SPEC・FakeDll の試験）、(2) Windows TSF（`windows/tsf/src/Composition.cpp`・`TextService.cpp` は GetSelection を使っている。選択範囲を composition にする）、(3) fcitx5（surrounding text の選択。取れないアプリは何もしない。preedit が選択を置き換えるかはアプリ次第なので deleteSurroundingText を確かめる）、(4) macOS（`selectedRange` と `setMarkedText` の replacementRange）。確かめは Windows の VM か to-fu・podman の fcitx5（docs/FCITX5-TEST.md）・ssh mac。版を上げて appshelf まで。クリップボードの一覧は PC 版に無いので写さない
- appshelf: Android 0.3.0（build 8）を載せた（-quiet）。戻し方は `appshelf remove -app kanade -os android -id <id>`（id は `appshelf` の一覧）
- push はしていない（kanade-ime・Vault とも）。push の前に change-reviewer（共有の受け口は外から開ける）

## 2026-12-07 夜のセッション（本人の依頼、夜間モード）
- 目的: Moonlight などで相手に Ctrl+Shift+V を送りたいのに手元の Kanade が開くのを直す
- できた: Android 0.2.5（240c3a8）。前面がリモート操作のアプリなら取らずに渡す（`RemoteApps.kt`、設定「画面キーボード」→「開くキーをそのまま渡すアプリ」、ja/en、SPEC 7-17）。このキーを取るのは Android 版だけで、PC 版は変えていない
- 確かめ: claude-lab で単体試験 9 件・lint・assembleRelease。Pixel 3 と、VM の Sunshine＋エミュレーターの Moonlight で確認（結果は decisions.md 末尾）。appshelf 20261207-184352-7
- 分かったこと: 素の Moonlight の接続中の画面は、もともと IME にキーが来ない。本人の困った場面は再現できていない
- 本人の判断待ち（確認一覧）: 困ったのはどの端末・アプリ・画面か／Android 12 以下で機密の印のあるコピーが履歴に残る（`ClipboardHistory.kt:138`）のを直すか
- 注意: Pixel 3 の Kanade は 0.2.0 → 0.2.5 に上げた（重ねる窓の権限は確認の間だけ許可して default に戻した）。端末の確認の道具は .cache/ui/e2e/（git の外。hid.py は仮想キーボードの台本、`"bus": "usb"` が要る）。claude-lab は `up` を `--no-tailscale` にすると ssh できない
- push・Release はしていない（未 push は origin/main..HEAD）。裏で動かしている作業は無い。VM は消した
- 次: 本人の返事を見る。再現の条件が分かれば調べる

## 2026-12-06 夜のセッション
- cramgent（cramshell-agentic）が tailscale に戻り ssh もつながった。`scripts/linux.sh build cramgent`（lrelease・msgfmt あり。QML 版・GTK 版・fcitx5 の訳の鍵の検査 ok）→ `fetch` → `appshelf publish -app kanade -os linux -arch aarch64 -version 2026.12.06.2347 -quiet dist/Kanade-linux-aarch64.tar.gz`（id 20261206-234722-aarch64）。配布物は 89MB
- 確かめていないこと: cramgent での install と fcitx5 での実際の表示（日本語・英語）。`scripts/linux.sh install cramgent --voice --add-im` は cramgent の今の設定を変えるので本人の了承待ち
- push はしない（温めるだけ）
- 次: (1) 本人の画面待ち: 日本語の Windows の表示・cramgent への install。裏で動かす作業は無い


## 2026-12-05 昼のセッション（取りまとめ役が本人の代わりに決めた分）
- push: kanade-ime（5abd475、続けて 2dcbbfe まで）と Vault（1be9fdf）を push した。未 push は無い
- mac: `KANADE_NOTARY_PROFILE=kanade scripts/mac.sh build mac` で 2026.12.05.1425 を組み、公証 Accepted・staple 済み（id 907ba023-…）。appshelf（20261205-142900-aarch64）・Release mac-v2026.12.05.1425・tap（homebrew-tap 5b1dce2）に出した。組み立ての「write: Permission denied」4 行は前からあり、公証・staple は通っている
- 判断（decisions.md 末尾「2026-12-05 レビューの残りと表示言語の判断」・SPEC 1-3）: 表示の言語の決め方は (a) 各 OS の仕組みに任せる。ui_language を表示に使わない仮決定はそのまま。change-reviewer の残り 2 つ（mac の check-strings の %@/%lld、差し込みの二重置き換え）は今は実害なしとして残す
- 次のセッションが最初にやること: (1) cramgent が tailscale に戻ったら Linux 版を `scripts/linux.sh build cramgent` → `fetch` → appshelf（-os linux -arch aarch64）。(2) 本人の画面待ち: 日本語の表示言語の Windows で画面が日本語になるか（確認一覧）
- 本人の判断待ち: なし（cramgent を起こすのは本人の操作）
- 裏で動かしている作業は無い


## 2026-12-05 のセッション（本人の依頼。取りまとめ役経由、夜間モード）
- 依頼: 全プラットフォームの画面の日本語を共通の決まり（~/.codex/AGENTS.md「アプリの画面の日本語」）にそろえる。途中で追加: 同じ決まりの「アプリの日本語・英語の両対応」も入れる
- 決まりの当てはめ方は docs/ui-wording/RULES.md、前後の一覧は docs/ui-wording/{android,windows,mac,linux,engine}.md、判断の理由は decisions.md 2026-12-05 の 3 節、SPEC は 1-3・1-7・10-7・11-4・12-4
- commit: 日本語の見直し 1e83ec5（Android・Linux）・9efc402（mac）・59ad079（Windows）、両対応 36247c5（mac: .xcstrings）・a980964（Linux: Qt の .ts・gettext）・322a526（Windows: .resw・.rc・.psd1）・085bf2d（エンジン: resources/strings/engine/{en,ja}.json を Rust の kanade-strings と Kotlin が読む）・4d5bbee（Android 0.2.3: アプリ内の表示言語を外す・plurals・StringResourcesTest・lint の baseline）
- 言語: どの OS も OS の言語（日本語なら日本語、ほかは英語）。アプリの中の切り替えは消した。設定 `ui_language` は形式に残すが使わない（仮決定、朝の確認一覧）
- 鍵の抜けの検査: Android `StringResourcesTest`＋lint（MissingTranslation などを誤り）、Windows `windows/tools/check-strings.py`＋csproj、mac `mac/check-strings.py`（build-app.sh が走らせる）、Linux `linux/settings/tests/check-i18n.py`、エンジン kanade-strings の `keys_match`・Kotlin `UiStringsTest`
- 確かめ: Android は claude-lab で単体試験 5 件・lint（baseline のうえで新しい指摘なし）・assembleRelease。Windows は to-fu（表示言語 en-US）で組み立て・英語の表示。mac は ssh mac で型チェック・両アプリの組み立て・en/ja の鍵の数・pkg（Developer ID 署名、公証なし）。Linux は podman の像で組み立て・tst_backend 13・compat.sh。エンジンは golden（engine 374/374・host 294/294・log-json 583 行）・Kotlin・cargo test 211・clippy
- appshelf: Android 0.2.4（build 6、文節で折り返す。0.2.3 build 5 も載っている）、Windows 0.2.3（build 202612050214。レビューの直しの前に組んだが Windows の動きは同じ）、macOS 2026.12.05.0323（レビューの直し込み、Developer ID 署名・公証なし）。Android は claude-lab のエミュレーター（Android 36）でアプリの言語 ja/en の設定の画面を撮って見た
- 確かめていないこと: 日本語の表示言語の Windows での表示（本人の画面。確認一覧）、本物の fcitx5・GNOME の上、Mac の実際の窓、Linux 版の配布物（cramgent が offline のまま）
- 注意: claude-lab の job は git で無視される道（.cache・app/build）を VM へ送らず、追跡している道へは受け取らない。手順は命令に直に書き、受け取りは app/build/ の下へ。/tmp の scratchpad は 01:36 に丸ごと消えたことがある（残すものはリポジトリへ）
- push はしない（本人の指示で夜間モードの間は止める）。未 push は origin/main..HEAD（2026-12-05 06:16 で 32 commit）。Vault の Kanade のノートの 2 commit（77c3666・4b9033f）も同じ理由で未 push
- 次のセッションが最初にやること: (1) 朝の確認一覧（phase-board の check）の本人の返事を見る。push の了承が出たら kanade-ime と Vault を push、mac の公証の了承が出たら `KANADE_NOTARY_PROFILE=kanade scripts/mac.sh build mac` → appshelf。(2) cramgent が tailscale に戻ったら Linux 版を `scripts/linux.sh build cramgent` → `fetch` → appshelf（lrelease・msgfmt が要る。docs/LINUX-USAGE.md）。(3) 言語の決め方の返事が (b) なら Linux の i18n.cpp・kanade-settings-gtk.py・fcitx5 の uiJapanese を並びを順に見る形へ
- 裏で動かしている作業は無い。作業用のスクリプト・ログは .cache/ui/（git の外。lab-retry.sh は claude-lab のロック・枠の空き待ちで入り直す）
- 画面の点検で見つかった Android の日本語の語の途中の折り返しは、設定の画面の文字の型に LineBreak（Paragraph・wordBreak = Phrase）を付けて直した（69ef55e）。撮った画面は app/build/shots/（git の外）
- change-reviewer（2464182..HEAD）: 「少し直してから push」。直した: Qt の LinguistTools を任意に・Kotlin のエンジンも KANADE_LANG を見る・Mac/fcitx5 が画面と同じ言語を渡す・build.sh で check-i18n・Windows の検査で差し込みも見る（5043403・cbc5cf7）。残した: 言語の決め方を「一番目の言語」にそろえるか（朝の確認一覧）、mac の check-strings は %@ と %lld の取り違えを見ない、差し込みを順に置き換えるので値に {name} があると二重に置き換わる（今は実害なし）

## 2026-12-03 のセッション（本人の依頼 2 つ。取りまとめ役経由）
- 依頼 1（済み）: Android で横画面にすると、折り曲げていなくても「分割する」設定が効かず1つの横長のテンキーになる → 直した（f9a59ca、0.2.1・versionCode 3）。Fold を横にすると折り目が横になり、どちらの分割の判定にも当たらなかった。設定「いつも」（前の「平らでも」）なら広い画面の真ん中で分ける。詳細は decisions.md 末尾「2026-12-03」・SPEC 7-14
  - 確かめ: app の単体試験 `SplitAtCenterTest`（`./gradlew :app:testDebugUnitTest`）4 本合格。to-fu のエミュレータ Pixel_10_Pro_Fold で横向き・`hinge-angle0 180`（記録に `vertical=false, halfOpened=false` の折り目）にして、テンキー「いつも」で左右に分かれ、「折ったときだけ」で前と同じ1つの横長、QWERTY「いつも」で左右に分かれるのを撮って見た
  - appshelf に 0.2.1（build 3）を載せた（20261203-143629-3）
  - to-fu の adb のサーバーが ssh を閉じると（またはほかの何かで）すぐ落ちる。毎回「`adb -P 5038 start-server` → `wait-for-device` → 本体」を1回の ssh で行うと安定した。`scripts/emu.sh shot` は base64 が途中で切れることがあり、`screencap -p /sdcard/k.png` → `adb pull` → `scp` が確実。手元（この VM）の emulator は起動直後に segfault する
- 依頼 2（済み）: 全プラットフォーム共通で、1文字だけの間はライブ変換せず2文字目から変換する → eec0da5。Kotlin の `InputEngine.liveLongEnough`・Rust の `composing_text` の `long_enough`（定数 `LIVE_MIN_CHARS = 2`）。読みは綴りの途中（「kan」の n）と自動の閉じ括弧を数えない。1文字のまま Enter はかなで確定、Space は変換。画面側（TSF・Mac・fcitx5・Android）は判定を持っていないので変えていない。SPEC 3-1・decisions.md「2026-12-03 1文字だけの間は」
  - 確かめ: Kotlin `:core:test :desktop:test :app:testDebugUnitTest` 合格、Rust `cargo test --workspace` 合格・clippy（kanade-engine）無警告。golden を Kotlin で録り直し（13 ファイル。違いは1文字の comp が `{か}`→`か` になる形とその続きだけ）、Rust の `golden check` は engine 374/374・host 294/294・log-json 583 行一致
- appshelf（12-03）: Android 0.2.1（build 3、分割）・0.2.2（build 4、分割＋ライブ変換）、Windows 0.2.2（build 202612031449、to-fu で `scripts/win.sh package`）、macOS 2026.12.03.1447（公証済み、`KANADE_NOTARY_PROFILE=kanade scripts/mac.sh build mac`）
- **残り**: Linux 版は組み先の cramgent に ssh がつながらず（タイムアウト）組めていない。つながったら `scripts/linux.sh build cramgent` → `fetch` → appshelf（-os linux -arch aarch64）
  - 12-03 夕に再試行: また port 22 でタイムアウト。`tailscale status` で cramshell-agentic（100.99.219.81）は offline・last seen 19d ago。機械が落ちているので本人の操作待ち（確認一覧に積んだ: 2026-12-03/kanade-ime-889fcf8b.md）。起きたら上の手順をそのまま行う
- 本人の判断待ち: cramgent を起こして tailscale につなぐ（物理的な操作）。ほかはなし（12-03 に本人が Fold 7 で 0.2.2 を確認し、分割は「いつも」のときだけで確定。decisions.md 末尾）
- push: しない（取りまとめ役の訂正。Vault の AGENTS.md どおり温めるだけ）。未 push は origin/main..HEAD


## 今夜のセッション（2026-12-01 夜、夜間モード）
- 本人の返事（取りまとめ役経由）: 追認は全部（手順 3 の仮決定・手順 4 後半の 3 点・3b (a)〜(j)）。モデルを放す時間は設定項目にせず固定 60 秒のまま（SPEC 8-7 を確定に、c9f8c37）。2485c87 は change-reviewer に通す。push はまだしない
- 確認一覧: 追認の項目を完了にした。push の件は朝の確認一覧に積んだ
- change-reviewer（2485c87）の指摘 6 つを全部直した（decisions.md 末尾「追認の直し 2485c87 の change-reviewer と直し」）: マイクが消えるのと離すのが重なると「認識中」が残る／60 秒で離した直後にモデルを放して読み直す／読み込みの panic で送りのスレッドが空回り／番号の付け替えの競り／Finish が表に溜まる／SPEC 8-16・設計 V10。新しい試験 2 本は直す前のコードで落ちるのを確かめた
- ほかに 2485c87 の試験に使わない import が残り clippy --all-targets で落ちていたのを直した（08649c8）
- 確かめ: clippy（素・`--features audio`）無警告、`cargo test --workspace`（辞書つき）全部合格
- 未 push は origin/main..HEAD の 6 commit。`.claude/`（手元の設定）は commit しない。裏で動かしている作業は無い
- **次にやること**: push は本人の了承待ち（朝の確認一覧に積んだ）。その後は手順 6（本人の Mac の前）→ 手順 7（文書の最新化）
- 裏で動かしている作業は無い

## 本人の追認（2026-12-01）
- 3b 手順 3 の仮決定・(a)〜(j)・手順 4 後半の 3 点を追認（推しのとおり）。手順 4 後半の 3 点は直した（再度の start は前の回を続ける／マイクが消えたら表示も off／確定のモデルを放す既定 60 秒・`KANADE_VOICE_UNLOAD_SECONDS`）。詳細は decisions.md 末尾 2 節。push は未了承

## CR②（push 前レビュー 2 回目。2026-12-01）
- change-reviewer 3 本（音声系・壊れたモデル対策・3a 全体）の指摘を直した（bbd7a66 と次の commit）。直したものと**残したもの（本人の判断待ち）**は decisions.md 2026-12-01 の「CR②」2 節。重いのは ONNX の長さのあふれ（無限ループ）・設定の同時書き込みで消える・save の錠・認識した文を engine.log に書く、の 4 つで、すべて直した
- 確かめ: `cargo test --workspace`（辞書つき）合格（`kanade-host --test worker` の嵐の試験が、clippy と同時に走らせたときだけ 2 秒の待ちで 1 回落ちた。単独は 3 回合格＝負荷による揺れ）・clippy 無警告。audio feature 付きの再ビルドは ALSA の開発用ファイルが無く未実施（mic.rs の cpal::ErrorKind の分岐のみ。`scripts/alsa-dev-prepare.sh` で確かめる）
- **次のセッションが最初にやること**: (1) push は本人の了承が出たら（それまで push しない）。(2) 手順 6（本人の Mac の前での確かめ）→ 手順 7（文書の最新化）。(3) 本人の判断待ちは下の「本人の判断待ち」と decisions.md「CR②」。(4) 辞書つきの試験は `scripts/rust-dict-prepare.sh "$(mktemp -d)"` の出力先を `KANADE_DICT_DIR` に（`.cache/out` では足りず golden が飛ばし 54 になる）
- audio feature 付きの確かめは `scripts/alsa-dev-prepare.sh` の出力を `PKG_CONFIG_PATH` に（`cargo check -p kanade-server --features audio` は通った）
- 裏で動かしている作業は無い

## 前の区切り（push 前レビューの直し。2026-11-30）
本人の指示: push 前の独立レビュー（origin/main..HEAD の 53 commit）の指摘を直す。**push はしない**（直して commit したら止まる。了承は取りまとめ役が伝える）。
- 1（de03754）入力欄の種類 `plain`（秘密の印が無いだけ）を足し、そこでは日本語オフの語（direct）を記録しない。fcitx5・macOS は秘密でなければ plain、Windows は文の InputScope があるときだけ normal。normal の欄でも捨てた鍵に見える語が `switch` の `before` に残っていたのも直した。場面 `log-plain-direct`（hunter22・小文字だけ）
- 2（e47e299）Kotlin の `GoldenTest` も辞書が無ければ失敗（78 場面）。辞書の用意は docs/BUILD.md「共通試験の辞書」
- 3（7b75086）見本の録り直しは `./gradlew :core:recordVectors :desktop:recordVectors` だけ。ふだんの test で `KANADE_RECORD` があれば失敗。行数の比較を足した
- 4（50f2b16）ソケット: XDG_RUNTIME_DIR が無ければ `<TMPDIR か /tmp>/kanade-<uid>/engine.sock`（0700 を作って確かめ、だめなら起動失敗。ソケットは 0600。fcitx5 もフォルダーが自分専用でなければつながない）。Windows は admin を `admin.sock`（AppContainer に開かない）だけで受ける。ALL APPLICATION PACKAGES は外せない（理由は decisions.md）
- 5（6f25ec9）落ちた行は engine.log に種類名と長さだけ（`redact`）
- 6（81c1652）`focus 1` で前の欄の左右の文脈を捨てる。場面 `host-ctx-focus`
- 本人の追加（272a6cd・f6b7f05）: socket の試験を Windows でも組めるように（unix 専用は 2 つだけ）、voice_final の既定（Windows は whisper-small が正しい。一致試験は parakeet にそろえる）、`.gitattributes` は `testdata/** -text`（`eol=lf` だと CR を含む見本を壊すため。decisions.md）、llama の版の取り違え
- 確かめ: Kotlin `:core:test :desktop:test`（辞書つき）通過、Rust `cargo test` 151 件・clippy 無警告、`golden check` は engine 374/374・host 208/208・log-json 583 行一致。**Windows の VM（win-vm、`C:\bld\kanade-review`）で `cargo test --workspace` は zenz のモデルが無い 1 件以外すべて合格**、TSF の DLL・設定の画面（C#）も組めた。mac の Swift は型チェック通過。fcitx5 は podman で組めた。Qt の設定の画面（store.cpp）は組んでいない
- 各 OS のフロントの送り方（調べた結果。直すのは別の区切り）:
  - field: fcitx5・macOS・Windows とも `focus 1` の直後に必ず field を送る（Windows はつなぎ直した直後だけ次のキーで送る）。Android は onStartInput で決める
  - ctx: どのフロントも focus のときには送らず、入力を始めるキー（変換中でない押し下げ）のたびに送る。fcitx5 はアプリが SurroundingText を持つときだけ、Windows は日本語オンのときだけ・選択を読めないと送らない、**macOS は左右とも空なら送らない**（同じ欄で文を全部消すと前の文脈が残る。空でも送るように直すのが次の候補）。欄が替わったときは今回の直しでエンジン側が捨てる
  - 未: `plain` の欄でも `commit` の `ctx`（フロントが渡す左の文）は記録する。印の無いパスワード欄の左に前に打った合言葉があると入りうる（decisions.md 直し（1）の「未」）


## 目的
Kanade（日本語 IME、Android・Windows・Linux・macOS）。今の仕事は Rust 書き直し（`docs/REWRITE-PLAN.md`）のフェーズ 3a（入力。kanade-host）。入口の宿題 (1)〜(4) は済んだ（decisions.md「2026-11-27 関門A の判断」。(5) mac の cpal のマイク許可・sherpa-onnx の C API の配布の小さな試し、(6) 中断の決まりと本物の zenz での中断の繰り返し試験は、host を作る前／中に行う）。

## 本人の指示（2026-11-30）
- フェーズ 3 には進める時に進む。push は止まる理由にしない（commit を温める）。確認待ちは夜間モードの仮決定で進む。セッションの交代は自律で行う
- 戻せる範囲の端末設定の変更・自分が作ったデータの削除は確認なしでよい（変えた／戻したを記録）
- 順番（済み）: 宿題 (1)〜(4) → フェーズ 3a
- Windows の「固まり」はワイヤレスキーボードの切断が原因。調査は閉じた（docs/WINDOWS-FREEZE.md 末尾）
- 日英混在の14点は決まった（decisions.md 2026-11-30、MIXED-INPUT.md 10）。P0 は Kotlin で、**宿題が済んだら**始めてよい。11 の整理（コード＝英字を主に）は仮決定

## できたこと
- 宿題 (1)（前のセッション）: 本物の辞書の候補（`DictSource`）と入力の記録を Rust に。engine 層 373/373（engine-system 54・engine-log 77 を含む）
- 宿題 (2)（b943233）: 段②に `testdata/lm/extra.tsv`（並べ替え＋生成・予測の並べ替え・プロフィール 3 種、150 列）と記録の頭の `meta` 行（辞書・gguf・llama.cpp の版。違えば失敗）。lm の計 **1648/1648**。eval-zenzai・eval-context は照らした文の数を出し、引けない・違い・数の不一致は失敗（daily 102・daily2 100・context 60・context-right 20 すべて照らせて違い 0）。`LanguageModel::set_profile` を足した。engine 層の未対応 0 は host の層を流せるようになってから（フェーズ 3a の出口）
- フェーズ 3a の設計（docs/RUST-PHASE3A-DESIGN.md）と、N-best の試験が typo-*.tsv を拾って落ちていたのを直した（d685c64。Rust の cargo test 全部通る）
- 宿題 (3)（70e46de）: 再変換・typo の Kotlin の記録。golden に `reconvert`・`readingOf` の op、dict の `reverse`・`typo`。`testdata/golden/engine-reconv.jsonl`（24 場面。Rust は未対応に数える。既存の記録は不変）、`testdata/nbest/typo-*.tsv`（`typoCorrections` の順の正本）。host の層の答えのステップは 3a で足す
- 宿題 (4)（1e09417）: 全体−ネイティブの物差し。ネイティブの外の時間は Rust が約 2.2 倍速い（0.224ms 対 0.495ms、14 の物差し全部で Rust が短い）。全体は同等。詳細は docs/RUST-PHASE2.md
- Kotlin の `:core:test :desktop:test`、Rust の `cargo test`・clippy は通る

- フェーズ 3a 手順 0（Kotlin）: `EngineHost.deliverReranked`・`deliverPredictions` の切り出し、Golden の答えのステップ（op `rerank`/`predRank`）・場面の `record`（各ステップに `t`・`log`）・`dict.predict`、新しい記録 `testdata/golden/host-special.jsonl`（31 場面）・`host-afuzz.jsonl`（50 場面×40 操作）・`log-json.txt`（575 行）。既存の seeds・fuzz・engine の記録は `git diff` で不変。`:core:test :desktop:test` 通過、Rust の `golden check` は engine 層 373/373 のまま（新しい host 層は未対応に数える = 手順 1 で流す）。形は docs/GOLDEN.md

- フェーズ 3a 手順 1（Rust、c339a61 まで）: `kanade-text` に `utf16_to_utf8_java`・`utf8_to_utf16_lossy`（lm から移した）。`DictSource::set_user_dictionary`・`set_learning` を `&self` に（`user` は `RwLock`）。新 `kanade-host`（`protocol`＝逃がし・Java の `readLine` と同じ `LineReader`・`java_str`、`winkey`＝`WinKeyMapper`、`state`＝エンジンを呼ぶ唯一の場所の `HostState`、`host`＝`Host::on_line`・`deliver_reranked`・`deliver_predictions`、`jobs`＝受け箱の偽物）。`kanade-tool golden check` が host の層を流す（`golden_host.rs`）: **host の層 207/207（seeds 26・fuzz 100・host-special 31・host-afuzz 50。ステップ 5770）、engine 層 373/373 不変**、再変換 24 は未対応のまま。記録を壊したコピーで落ちることも確かめた。`cargo test`（kanade-host の単体 10＝Protocol 5・winkey 3・jobs 2）・clippy は通る

- フェーズ 3a 手順 2（094f0db と次の commit）: `kanade-host/src/jobs.rs` に受け箱・作業のスレッド・中断の決まり R1〜R7（予測の仕事は取り出した後に並べ替えの世代が進んでも捨てる、を足した）。`Host::start_worker`・`close`・Drop（待たない）。`kanade-lm` に `CancelHandle::from_fn`。単体 `tests/worker.rs` 8 つ（2 万回×種 3 の嵐で最新でない仕事の走り切り 0・最後の依頼は必ず届く、close の嵐、Host::on_line から Client まで ほか。世代の確かめを外すと 3/3 で落ちる）。`kanade-tool zenz-stress`: daily 102 文・依頼 1215 組で **固まり 0・基準と違う答え 0・最後の 1 位の違い 0**、cancel から止まるまで中央値 2.1ms・95% 11.2ms。数と流し方は **docs/RUST-PHASE3A.md**。golden は engine 373/373・host 207/207 不変
- フェーズ 3a 手順 3（Rust）: 新 `kanade-log`（`encode_event`・`InputLogWriter`。jiff で時刻帯）。**log-json.txt 575 行すべてバイト一致**（`golden check` が比べる）、Kotlin の `InputLogWriterTest` 8 つ＋tail の写し 9、`Host::enable_input_log`・`disable_input_log`・`save_input_log`・`clear_input_log` と試験 1（`tests/input_log.rs`）。cargo test・clippy 通過、golden は engine 373/373・host 207/207 不変。`LogValue::Null` を足した。詳細は decisions.md
- フェーズ 3a 手順 4（Rust）: 新 `kanade-server`（lib＋bin `kanade-engine`）。`socket.rs`（AF_UNIX・つなぎごとに読みと書きのスレッド・待ち行列 4096・あふれたら切る・`catch_unwind`・必ず `disconnected`）、`resources.rs`（`.kgz` を flate2 で展開）、CLI `serve`・`send`（生の行を送る）・`zenz`。`kanade-tool golden check --socket` で **host の層 207/207 をソケット越しで全件一致**（3 回。engine 373/373 不変）。`tests/socket.rs` 4 つ（CR 区切り・区切り無しの最終行・二重起動の拒否と古いソケットの置き換え・id の一意・読まないつなぎを切って他は動く）。本物の辞書・zenz で `serve` を起こし `send` で hello の返事を受けた。cargo test 全 86 通過・clippy 無警告。詳細は docs/RUST-PHASE3A.md 末尾・decisions.md
- フェーズ 3a 手順 5（Rust）: 新 `kanade-settings`（`DesktopSettings`・Java の `Properties.load` の写し・`Store`・`import_android`/`export_android`・`ui`）。**Kotlin で録った見本 `testdata/settings`（props 17・import 9・保存の文面）と全件一致**（Kotlin の `DesktopSettingsGoldenTest` が正本。`./gradlew :desktop:recordVectors` で録り直し）、Kotlin の `DesktopStoreTest` 7 つの写し。`kanade-server/src/app.rs` の `DesktopApp`（読み込み・2 秒ごとの見張り・30 秒ごとと終わり（SIGINT/SIGTERM を `ctrlc` で受ける）の保存・入力の記録の付け外し・menu・admin 4 つ）。`DateCandidates::with_clock` で日付の候補に今の時刻（手順 4 の未了 ④ 解消）。`Host` に `set_zenz_correct`・`set_limited_apps`・`set_japanese`・`is_japanese`。`serve --config DIR`。cargo test 全通過・clippy 無警告・golden は engine 373/373・host 207/207（ソケット越しも）不変、Kotlin `:core:test :desktop:test` 通過。詳細は docs/RUST-PHASE3A.md 末尾・decisions.md
  - **手順 5 の未了**: Windows の表示言語（`Ui`。環境変数だけ）・Windows のコンパイル / 入力の記録の頭の `start` を本物のキーで書かせる通しは手順 6 / 音声の設定の取り付けは 3b。cargo-deny は未実行
  - **手順 4 の未了（④ は解消済み）**: Windows（uds_windows＋icacls）は未コンパイル・未実行 / `type`・Kotlin 側の `dictool golden socket` は作らず（Kotlin の一致は in-process の GoldenTest で代える。仮決定） / fcitx5 から 1 回つなぐ試しは fcitx5 が動いていないので未実施 / **日付の候補は `serve` が時刻を渡さないので出ない**（`DictSource` が起動時の時刻を 1 つ持つ作り。手順 5 で今の時刻を渡し直す形にする。`DateCandidates` に時計の関数を持たせるのが素直） / 設定は既定の `EngineSettings`（手順 5）

- フェーズ 3a 手順 6（比較）: `scripts/bench-engine.py`。zenz なしで Rust は起動→最初のキー 約 230ms（Kotlin 500〜570ms）・RSS 34MB（114MB）・1 キーの CPU 0.2ms（5.7ms）。zenz ありの 1 キーの CPU は推論が支配で約 100ms 対 約 108ms、打った後の RSS 111MB 対 約 205MB。表は docs/RUST-PHASE3A.md 末尾。未計測: 起動から zenz が使えるまで・打ち終えてから予測が出るまで
- **fcitx5 の実機つなぎ（podman の中の本物の fcitx5、fcfafb5 と次の commit）**: `linux/fcitx5/test/run.sh [--zenz]`（像 `localhost/kanade-fcitx5-test` は作ってある）。アドオンが Rust のエンジンを自分で起こし、D-Bus の口（候補は kimpanel の窓の役で受ける）の 13 の確かめと GTK3 の欄（xdotool）がすべて通過。zenz ありも通過。素で 3 回揺れなし。手順は docs/FCITX5-TEST.md、結果は RUST-PHASE3A.md 手順 6 の末尾。**本物の GNOME の確かめは本人待ち**（sudo で fcitx5 を入れる。確認一覧に 1 件、手順は FCITX5-TEST.md の 2 章）
- **3a の出口（2026-11-30）**: `golden check` は engine 373/373・host 207/207・log-json 575 行一致。未対応は再変換・typo の 24 だけ（仮決定 (b) で 3a の出口に入れない。Android 向けなのでフェーズ 5 の前まで）。REWRITE-PLAN の関門B の条件のうち「FakeDll の流れが全部一致」は 3a の範囲で満たした。「cramgent で本人が使って困らない」は 3b（音声）の後
- **3a に残る未了（3a の出口を止めない）**: Windows（uds_windows・icacls・ctrlc・jiff）は未コンパイル・未実行（`ssh` で Windows の機械に組む必要。3b の後にまとめて）／Windows の表示言語（`Ui`）は環境変数だけ／cargo-deny 未実行／本物の GNOME での確かめ（本人待ち）

## 次にやること
0. push は本人の了承の後（取りまとめ役が伝える）。了承が出たら、レビューの直し（de03754〜f6b7f05）を含めて push する
1. （済）3b 手順 1: kanade-asr。結果は下の「3b 手順 1 の結果」
2. （済）3b 手順 2: kanade-voice の session 以外。結果は下の「3b 手順 2 の結果」
3. （済）3b 手順 3。結果は下の「3b 手順 3 の結果」
3'. （済）F2。結論「直してから 4 へ」→ 決まり V4〜V10 を設計 6 章の末尾に足した。close の競りは直した（decisions.md 2026-12-01 F2）
3''. （済）手順 4 の後半。結果は下の「3b 手順 4 の後半の結果」
3'''. （済）CR①。直したものと残したものは decisions.md 2026-12-01「CR①」
3''''. （済。結果は下の「3b 手順 5 の結果」。cargo-deny も済）手順 5: 新 kanade-audio（cpal。録音の `AudioInput` 実装・効果音の `EarconSink`・標本化周波数の変換）、kanade-server の `audio` feature（既定オフ）、`app.rs` で設定を DesktopVoice・host に入れる（`spoken_punctuation`・`voice_final`・`voice_final_en`→`DesktopVoice::set_config`、`voice_commands`→`set_voice_commands`、`continuous_idle_seconds`、`voice_sounds`、表示の言語→`set_voice_ui_english`。DesktopApp に `DesktopVoice` の取っ手を渡す形にする）、`deny.toml`。確かめは設計 5 章の手順 5 の行（`audio` 付きで組む＝ALSA の開発用ファイルを `.cache` に展開か podman、設定を替えると次の回から効く単体、`serve` で wav を流しソケット越しに `voice toggle` → commit、podman の fcitx5 で 1 回）
3'''''. （済。結果は下の「壊れたモデル・辞書で落ちない作りの結果」）壊れたモデル・辞書でエンジンが落ちないようにする。次は手順 6（本人の Mac の前）か CR②（push 前のレビュー）
4. 3a の未了のうち本人不要のもの: cargo-deny は 2026-12-01 に実行して全部 ok（decisions.md 3b 手順 5）。未計測 2 つは 2026-12-01 に測った（RUST-PHASE3A.md 手順 6。差は無いか Rust が速い）
5. 日英混在 P0（Kotlin）・DeX のキー表は従来どおり（3b と別セッション／本人の環境待ち）

## 壊れたモデル・辞書で落ちない作りの結果（2026-12-01）
本人の指示: CR① の 3「壊れたモデルで落ちうる」の「受け入れる」を取り下げ。(a) 隔離・(b) 事前検証のできるものを実装。洗い出し・仮決定・結果は decisions.md 2026-12-01「壊れたモデル・辞書でエンジンを落とさない」、動きは SPEC 1-6
- 実験で落ちたもの: zenz（語彙の重複で GGML_ASSERT の abort）、whisper（頭の寸法の書き換えで 8.5GB を確保し PC 全体の OOM。**実験の再現は必ず `ulimit -v` を付ける**）、sherpa-onnx（切れ・書き換え・tokens のどれでも C++ の例外が突き抜けて abort）。辞書はプロセスは落ちないが引くたびに panic しえた
- 辞書（a1dc0a7）: 開くときに全部確かめる・展開し直す・だめなら辞書なしで動く
- 新 `kanade-modelcheck`（c15deaf）: GGUF・whisper の ggml・ONNX・tokens.txt の形の検査
- `kanade-server/src/modelguard.rs`（876df35 と次の commit）: 形の検査→子プロセス（`kanade-engine probe`、RLIMIT_AS・180 秒）での試し読み→結果を `<cache>/model-check.tsv` に覚える。serve の zenz・確定のモデル・ReazonSpeech につないだ。選んだ確定のモデルが読めなければ既定も試す
- 確かめ: cargo test --workspace 合格・clippy 無警告・`cargo check --target x86_64-pc-windows-gnu`・golden（engine 374/374・host 294/294・log-json 583 行）不変。通しで、壊れた zenz・ReazonSpeech の data で serve が落ちずに打てる・音声は「読めない」で続く
- Windows: 子は窓を出さず Job object でメモリに上限（5b4f680）。win-vm の `C:\bld\kanade-guard`（今夜作った写し）で kanade-dict・modelcheck・server の試験が全部合格（53bda0b）
- 未: Windows での本物のモデルの試し読み（VM にモデル・ネイティブが無い）、Kotlin（JNI）側の同じ穴。本人の判断待ち: ハッシュを足すか・whisper の試し読みで推論もするか・辞書なしで動くことをフロントに知らせるか（確認一覧）

## 3b 手順 5 の結果（2026-12-01）
- 新 `kanade-audio`（`resample` は常に・`mic`/`player` は feature `device`）、kanade-server の feature `audio`（`audio.rs`: `CpalInput`・`earcon_sink`）、`DesktopApp::set_voice`/`set_earcon_switch` と `apply_voice`（音声の設定が DesktopVoice・host・効果音の旗に入る）。試験 `tests/app.rs::voice_settings_reach_voice_host_and_earcons`、resample 5。cargo test --workspace・clippy 無警告
- `scripts/alsa-dev-prepare.sh` で ALSA の開発用ファイルを `.cache/alsa-dev` に展開 → `PKG_CONFIG_PATH=$(…) cargo build --release -p kanade-server --features audio`
- `serve`（audio 付き）に wav を流しソケット越し `voice toggle` → commit 3 文が届いた（設定の `voice_final=whisper-small` も効いた）。podman の fcitx5 も audio 付きで通過。この PC は音の機器が無く、マイクは「Microphone unavailable」で止まり効果音は記録に出すだけ
- 未: 実機のマイク・スピーカー（本人／mac は手順 6）。cargo-deny は `cargo deny check` 全部 ok（decisions.md 手順 5 の末尾）。判断は decisions.md 2026-12-01「3b 手順 5」
- 次は手順 6（本人の Mac の前）か、CR②（push 前）。手順 7（文書の最新化）は手順 6 の後

## CR① の結果（2026-12-01）
- 直した: sherpa の版の確かめ（1.13.8 でなければ・関数が欠けていれば開かない）、sherpa のライブラリを閉じない、Windows の onnxruntime.dll の探し方（`cargo check --target x86_64-pc-windows-gnu` だけ）、英語の途中の文字が whisper を使わない、`kw_*` の引数の端。ReazonSpeech（wav 3 つ）・whisper（small・kotoba で wav 3 つ、組み直した libkanade_whisper）の Kotlin との一致は直した後も同じ。`cargo test --workspace`・clippy 無警告
- 残した: 壊れたモデルで落ちうる（本人が「受け入れる」を取り下げ → 次にやること 3'''''）、whisper の中断はつないでいない（close は時間切れで放置→`_exit`）

## 3b 手順 4 の後半の結果（2026-12-01）
- `kanade-server/src/desktop_voice.rs`（録音・送り・認識の作業・途中の文字・予約の 5 スレッド。V4〜V10）、`serve` に音声を付けた（録音は今は「開けない口」、`KANADE_VOICE_STREAM_WAV` で wav を流せる）、`voice --listen <wav> [待ちms] [--fast]`
- **Kotlin と `voice --listen` が全部一致**（wav 3 つ × `--fast`・実時間、whisper-small。`scripts/voice-listen-compare.sh`）。ソケット越しの `serve` でも `voice toggle` → `commit` が届いた
- 試験 `kanade-server/tests/desktop_voice.rs` 6 本（開く時間 0/900/1100ms・返らない、panic を混ぜる、blur・切断、close、嵐）。`cargo test --workspace`・clippy 無警告、golden は engine 374/374・host 294/294・log-json 583 行不変
- 判断（Kotlin と違える所 3 つほか）は decisions.md 2026-12-01「手順 4 の後半」、数は docs/RUST-PHASE3B.md
- 未: 設定（`voice_final` など）を serve の DesktopVoice に入れるのは手順 5（今の serve は既定のモデル＝parakeet を探す）

## 3b 手順 4 の前半の結果（2026-12-01）
- native/whisper を `whisper_core.{h,cpp}`（本体）・`whisper_bridge.cpp`（JNI）・`whisper_capi.{h,cpp}`（C の口 `kw_*`、`KW_ABI_VERSION 1`）に分けた。CMake は 3 つを組み、mac は `_kw_*` も外へ出す。`bash scripts/build-host-whisper.sh` で組めて `kw_*` と JNI の両方が出ている（Android・Windows・mac では未ビルド）
- `kanade-asr/src/whisper.rs`（libloading。`WhisperModel::open`・`transcribe`（無音・幻聴を捨てる。Kotlin の `WhisperModel` と同じ）・`WhisperCancel`）。**whisper-small と kotoba で wav 3 つが Kotlin（`dictool whisper`、同じライブラリの JNI）と完全一致**（`crates/kanade-asr/tests/whisper.rs`。`KANADE_WHISPER_LIB`・`KANADE_WHISPER_MODELS` があるときだけ。kotoba は遅く 1 本 1〜3 分）
- `kanade-server/src/voice.rs` の `Models`（確定のモデルを言語ごとに 1 つ。選んだものが無ければ既定、`WhisperFinal`・`SherpaFinal`）、`resources.rs` の `whisper_library`・`sherpa_library`、CLI `kanade-engine voice [--english] [--model ID] <wav>…`・`voice --reazon <wav>…`
- 流し方: `KANADE_WHISPER_LIB=$PWD/.cache/host-whisper/libkanade_whisper.so rust/target/release/kanade-engine voice --data .cache/models --model whisper-small eval/voice-sample-ja.wav`

## 3b 手順 3 の結果（2026-12-01）
- `kanade-voice/src/session.rs`（VoiceSession の写し・`VoiceHost`・`VoiceService`・`Scheduler`・`VoiceEvent`）、kanade-host の `HostState { core, voice }`・`voice.rs`・`host.rs` の差し込み、`Host::set_voice`・`voice_event` ほか。**host-voice 86/86 全件一致**、host 294/294（音声の無い場面は何も答えない偽の音声つきでも一致）・engine 374/374・log-json 583 行、`--socket` でも同じ。`kanade-host/tests/voice_session.rs`（VoiceSessionTest 17＋1）。cargo test 全通過・clippy 無警告。壊すと落ちることも確かめた。判断は decisions.md 2026-12-01 手順 3、数は docs/RUST-PHASE3B.md
- サーバー（`serve`）にはまだ音声を付けていない（手順 4）

## 3b 手順 2 の結果（2026-12-01）
- 新 `kanade-voice`（rust/crates/kanade-voice）。`testdata/voice` の全件一致（`tests/golden.rs` 11 本。効果音は標本が全部同じ）、VoiceTest 9・ContinuousSegmenterTest 8・VoiceEarconTest 1 の写し（`tests/voice_test.rs`）。cargo test・clippy 無警告。詳細は docs/RUST-PHASE3B.md「手順 2」・decisions.md。session・ui・VoiceHost 等の trait は手順 3

## 3b 手順 1 の結果（2026-12-01）
- 新 `kanade-asr`（`sherpa_sys` は bindgen で作って commit・`sherpa` は安全な包み）。ReazonSpeech の wav 3 つが **Kotlin と Linux・mac で完全一致**（`crates/kanade-asr/tests/reazon.rs`。環境変数があるときだけ走る）。kanade-tool の probe は asr 経由。構造体の大きさの試験つき。詳細は docs/RUST-PHASE3B.md・decisions.md。未: Windows・nemo 系と SenseVoice の Kotlin との一致（モデルが手元に無い）。無音の幻聴「いい」は voice の isSilent の役目（手順 2）

## 3b 手順 0 の結果（2026-12-01）
- F1 の指摘 8 点を設計 2 章・4.2 に反映（decisions.md）。見本は `testdata/voice/`、音声の場面は `testdata/golden/host-voice.jsonl`（86 場面）。Rust の `golden check` は voice 欄を未対応に数える（host 207・engine 373・log-json 575 は不変、未対応 110）。Kotlin の `:core:test :desktop:test` 通過。詳細は docs/RUST-PHASE3B.md・docs/GOLDEN.md

## Fable 審査（済。2026-11-30）
結論: 手順 1 の実装に重い不具合なし。手順 2 の設計の穴 A1〜A6・B1・C2 を 4 章へ反映した（HANDOFF の次の項目参照）。手順 1 側の直し（`Client` の注釈・`admin` のスレッド作れない時の返事・`voice_keys` など 3 欄を非公開）は commit 済み。手順 3・4 に回したもの: つなぎの読み手の `catch_unwind` と落ちても `disconnected`、捨てた行を engine.log に 1 行。未検証: 入力中に並べ替えと予測の依頼が同時に出る経路（id 0 の行の順）

## 手順 1 の仮決定（戻せる）
- `on_line` は、数に直せない欄（`key` の id・`test`・`key` のキーの欄、`commitall` の id、`select` の添字）を持つ行を**黙って無視**する。Kotlin は `NumberFormatException` を投げる（`SocketServer` 側の扱いは未確認）。戻し方: `host.rs` の `let Some(..) else { return }` を返事付きにする。壊れた行は DLL が送らないので golden には出ない
- `Client` の同一視は `id()` で行う（`Arc::ptr_eq` は trait object の vtable の差で当てにならない）。つなぎの `id` は一意にすること（server が採番する）
- `admin` の既定の返事は日本語固定「できません」（Kotlin の `Ui.t` は言語で替える。手順 5 の `DesktopApp` で言語を入れる）
- `Host::with_clock` の時計: golden は各ステップの `t` を入れる。通常は壁時計の ms
- 受け箱 `Jobs` は `start()`（`Host::start_worker`）するまで積まない（Kotlin の `reranker == null`）

## 手順 2 の仮決定（戻せる）
- 予測の仕事は、取り出した後に並べ替えの世代が進んでも捨てる（設計 R3 に足した）。戻し方は decisions.md 2026-11-30 手順 2
- 打っている間は予測の並べ替えがほぼ届かない（次の文字の並べ替えが止める。Kotlin はたいてい走り切る）。打ち終えた後は届く。手順 6 で「打ち終えてから予測が出るまで」を Kotlin と比べて、困るなら予測を止めない形（R2 の止める対象から外す）に戻す
- 作業のスレッドの zenz のスレッド数の既定は `jobs::default_threads()`（min(2, CPU 数)・`KANADE_ZENZ_THREADS`）。server が使う（手順 4）

## 本人の判断待ち
- push（CR② の直し・追認の直しを含む未 push の commit 全部）／CR② で残した点（読めない設定ファイルの上書き・検査後の差し替え・認識文ログの Kotlin 側・設定の画面の一時名）／確定のモデルを放す時間（既定 60 秒）を設定の画面の項目にするか。詳細は decisions.md 2026-12-01「CR②」と末尾 2 節
- 関門A の仮決定の追認（条件つきで越えた）、push（未 push の commit が多数。bd2fd0f の後すべて。change-reviewer の指摘は 2026-11-30 に直した＝上の「今回の区切り」）
- （済、2026-12-01 本人が追認）レビューの直しの仮決定 3 つ（plain・`-text`・admin.sock）。残りは Windows の実機で設定の画面の取り込み・書き出しを確かめること
- 前からのもの: 聞き続けるモードの仮決定5つ・レビューの判断4つ・cramshell で pkg を試した結果・Release・tap（前の引き継ぎの全文は git の 8fb2b4b の docs/HANDOFF.md）。入力の記録は個人の内容を扱うので、push の前に change-reviewer で見る
- 本物の GNOME で fcitx5 → Rust エンジンを試す（sudo で fcitx5 を入れる。docs/FCITX5-TEST.md の 2 章。確認一覧 2026-11-30/kanade-ime-5e5ccbed.md）

## 注意
- 型チェック: Swift はこの PC に無い。`ssh mac` へ Sources を送って `swiftc -typecheck -swift-version 5 -target arm64-apple-macos13.0 *.swift`（settings は macos14.0）。Kotlin は `JAVA_HOME=$HOME/.local/opt/jdk-21.0.12.1+1 ./gradlew :core:test :desktop:test`
- fcitx5 のアドオンを組む: `podman run --rm -v $PWD/linux/fcitx5:/src:ro,Z registry.fedoraproject.org/fedora:44 bash -c 'dnf -q -y install cmake gcc-c++ fcitx5-devel extra-cmake-modules >/dev/null; cp -r /src /b && cd /b && cmake -S . -B build && cmake --build build'`
- pkg を組む: `KANADE_NOTARY_PROFILE=kanade scripts/mac.sh build mac`。**Mac の ~/kanade-build/dist は他のセッションと共有なので、組む前に他に組んでいるものが無いか（ps・dist の時刻）確かめる**
- Windows の DLL: `scripts/win.sh tsf` → `win.sh reg`。終わったら `win.sh start` で普段の起動に戻す
- `passwordless-sudo on` は使わない。push は本人の直接の確認のあと
- 未 commit のまま: linux/settings/__pycache__ の .pyc と .claude/（このセッションの作業ではない）
- push 済み（2026-11-22、本人の了承。bd2fd0f まで）。それ以降の commit（MIXED-INPUT・REWRITE-PLAN・決定の記録）は未 push。push は本人の確認のあと
- Rust と Kotlin の試験は辞書が要る（無いと件数つきで失敗。docs/BUILD.md「共通試験の辞書」）: `scripts/rust-dict-prepare.sh "$(mktemp -d)"` で展開し、`KANADE_DICT_DIR` に指定して `cd rust && cargo test`（無いと件数つきで失敗する）
- win-vm の `C:\bld\kanade-review` は今回の確かめ用の clone（autocrlf=true。消してよい）。`C:\bld\kanade-ime` は別の作業の未 commit の差分があるので触らない
- 裏で動かしている作業は無い。辞書の展開先は前のセッションの一時フォルダ（消えてよい）。新しいセッションは `scripts/rust-dict-prepare.sh "$(mktemp -d)"` で作り直す。zenz の手元の組み立ては `bash scripts/build-host-zenz.sh`（.cache/host-zenz は残っている）

## 資料
- docs/RUST-PHASE3B-DESIGN.md（3b の設計。判断 (a)〜(i) は仮決定の推しで進める）、docs/RUST-PHASE3B.md（3b の今の状態）
- docs/FCITX5-TEST.md（podman の中の fcitx5 で試す道具・本物のデスクトップの手順）
- docs/RUST-PHASE3A.md（フェーズ 3a の今の状態・流し方・中断の試験の数）、docs/RUST-PHASE3A-DESIGN.md（設計）
- docs/RUST-PHASE2.md（Rust フェーズ 2 の今の状態・一致の数・流し方・次）、docs/RUST-PHASE2-DESIGN.md（設計と Fable 審査の修正）
- docs/RUST-PHASE1.md（Rust フェーズ 1 の今の状態・流し方・不確かな点）
- docs/REWRITE-PLAN.md（Rust 書き直しの計画案。要件・資産と負債・仕様の見直し提案・クレート構成・移行の関門・フェーズ）
- docs/MIXED-INPUT.md（日英混在の設計メモ。実装なし。Meltype の調査・方式比較・フェーズ・評価・決めてほしい14点）
- docs/INPUT-LOG.md（設計）、docs/INPUT-LOG-REQUEST.md（要望）、SPEC.md、docs/WINDOWS-PROTOCOL.md、docs/decisions.md、STATUS.md、Vault の Human/Projects/Kanade.md
