# 引き継ぎ（今の状態、2026-11-30・フェーズ 3a の手順 1（Rust: kanade-host の土台と golden の host 層）が済んだ。次は Fable 審査 → 手順 2）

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

## 次にやること
フェーズ 3a の設計は **docs/RUST-PHASE3A-DESIGN.md**（design-planner、8 章が手順）。仮決定: 10 章 (a) 受け箱＋予測も止める・(b) 脇 B（再変換・typo）は 3a の出口に入れない・(c) cpal の試しは本人が Mac の前にいる時（3b の頭）。
1. （済）手順 0（Kotlin）
2. （済）手順 1 → **Fable 審査（次。下の依頼）** → 手順 2（worker・中断の試験・zenz-stress）→ 3（kanade-log）→ 4（kanade-server）→ 5（settings）→ 6（比較の数）。脇 A は宿題 (5) の sherpa-probe
   - 手順 2（worker・中断の試験・zenz-stress。Opus 推し）→ 3（kanade-log。`Host::set_log_sink`・`HostState::set_recording` が書き手の口。いまは golden が使う）→ 4（kanade-server。`Client` の実装・読み書きのスレッド・`LineReader` の使い）→ 5（settings。`Host::locked`・`set_voice_keys` などの口は用意済み）→ 6
3. 日英混在 P0（Kotlin）・DeX のキー表は従来どおり（3a と別セッション／本人の環境待ち）

## Fable 審査の依頼（fable-reviewer へ。計画 docs/RUST-PHASE3A-DESIGN.md で了承済みの 1 回）
読み取り専用。渡すもの: docs/RUST-PHASE3A-DESIGN.md の 3・4・5 章、`rust/crates/kanade-host/src/`（`jobs.rs`・`state.rs`・`host.rs`）、`desktop/src/main/kotlin/dev/mooma/kanade/desktop/EngineHost.kt`・`Golden.kt`、`docs/GOLDEN.md` の「答えのステップ」。本体の結論は渡さず、次を独立に見てもらう。
1. 4 章の R1〜R7 は、手順 2 で作る前に穴が無いか（R2 の「世代を上げてから cancel」と R3 の「clear_cancel してから世代を読む」の順で取りこぼし・空振りが本当に無いか。止める対象の決め方。R4 の `Interrupted`／`Failed` を答えなしにする扱い。R6 のモデルを最初の仕事で開く・開けなければ以後答えなし。R7 の終わり方。`Drop` と作業のスレッドの競り合い）
2. 錠の順（host の錠 → 受け箱の錠 → CancelHandle の錠。作業は受け箱の錠を放してから host の錠を取る。辞書の錠は host の錠なしで取る）で輪ができないか。`Host::deliver_*` が host の錠を取るので、`Client::send`（錠の中で呼ぶ。待ち行列に積むだけの約束）が実際の実装（手順 4）で待たないか。`Host::on_line` の `admin`・`menu` のスレッドが錠を持たずに `client.send` するのは順を壊さないか
3. 5 章の答えのステップ（`deliver_*` を直に呼ぶ・世代の確かめを通らない）で、作業のスレッドの実際の経路（世代の確かめ → `deliver_*`）との差が、golden の合格を「作業側の不具合を隠す」ものにしていないか。`Jobs` の受け箱（種類ごとに最新だけ・並べ替えを先に取る）が Kotlin の FIFO（予測は切符なし）と違うことによる、届く行の違い
4. 手順 1 の実装が Kotlin の `onLine` と食い違う所（golden が踏まない経路）: 下の「仮決定」の 2 つ、`hello` の fcitx のつなぎの重複登録、`field` の kind が無いとき、`ctx` の UTF-16 での切り詰め、`select` の条件、`test` の分岐。voice 行を何もしないことで、3b で `VoiceSession` を足すとき錠・`esc_taken` の作りが破綻しないか
返してほしい形: 重い順の不具合と危うい所、各項目に「直す／直さない」の推し。直しは設計文書の本文（4・5 章）に反映してから手順 2 へ。

## 手順 1 の仮決定（戻せる）
- `on_line` は、数に直せない欄（`key` の id・`test`・`key` のキーの欄、`commitall` の id、`select` の添字）を持つ行を**黙って無視**する。Kotlin は `NumberFormatException` を投げる（`SocketServer` 側の扱いは未確認）。戻し方: `host.rs` の `let Some(..) else { return }` を返事付きにする。壊れた行は DLL が送らないので golden には出ない
- `Client` の同一視は `id()` で行う（`Arc::ptr_eq` は trait object の vtable の差で当てにならない）。つなぎの `id` は一意にすること（server が採番する）
- `admin` の既定の返事は日本語固定「できません」（Kotlin の `Ui.t` は言語で替える。手順 5 の `DesktopApp` で言語を入れる）
- `Host::with_clock` の時計: golden は各ステップの `t` を入れる。通常は壁時計の ms
- 受け箱 `Jobs` は `enable()` するまで積まない（Kotlin の `reranker == null`）。作業のスレッド・`CancelHandle` は手順 2

## 本人の判断待ち
- 関門A の仮決定の追認（条件つきで越えた）、push（未 push の commit が多数。bd2fd0f の後すべて。db1a454 の入力の記録のコードを含むので、push の前に change-reviewer で見る）
- 前からのもの: 聞き続けるモードの仮決定5つ・レビューの判断4つ・cramshell で pkg を試した結果・Release・tap（前の引き継ぎの全文は git の 8fb2b4b の docs/HANDOFF.md）。入力の記録は個人の内容を扱うので、push の前に change-reviewer で見る

## 注意
- 型チェック: Swift はこの PC に無い。`ssh mac` へ Sources を送って `swiftc -typecheck -swift-version 5 -target arm64-apple-macos13.0 *.swift`（settings は macos14.0）。Kotlin は `JAVA_HOME=$HOME/.local/opt/jdk-21.0.12.1+1 ./gradlew :core:test :desktop:test`
- fcitx5 のアドオンを組む: `podman run --rm -v $PWD/linux/fcitx5:/src:ro,Z registry.fedoraproject.org/fedora:44 bash -c 'dnf -q -y install cmake gcc-c++ fcitx5-devel extra-cmake-modules >/dev/null; cp -r /src /b && cd /b && cmake -S . -B build && cmake --build build'`
- pkg を組む: `KANADE_NOTARY_PROFILE=kanade scripts/mac.sh build mac`。**Mac の ~/kanade-build/dist は他のセッションと共有なので、組む前に他に組んでいるものが無いか（ps・dist の時刻）確かめる**
- Windows の DLL: `scripts/win.sh tsf` → `win.sh reg`。終わったら `win.sh start` で普段の起動に戻す
- `passwordless-sudo on` は使わない。push は本人の直接の確認のあと
- 未 commit のまま: linux/settings/__pycache__ の .pyc と .claude/（このセッションの作業ではない）
- push 済み（2026-11-22、本人の了承。bd2fd0f まで）。それ以降の commit（MIXED-INPUT・REWRITE-PLAN・決定の記録）は未 push。push は本人の確認のあと
- Rust の試験は辞書が要る: `scripts/rust-dict-prepare.sh "$(mktemp -d)"` で展開し、`KANADE_DICT_DIR` に指定して `cd rust && cargo test`（無いと件数つきで失敗する）
- 裏で動かしている作業は無い。辞書の展開先は `/tmp/tmp.AWZAlesaU8`（このセッションの一時フォルダ。消えてよい）。新しいセッションは `scripts/rust-dict-prepare.sh "$(mktemp -d)"` で作り直す。zenz の手元の組み立ては `bash scripts/build-host-zenz.sh`（.cache/host-zenz は残っている）

## 資料
- docs/RUST-PHASE2.md（Rust フェーズ 2 の今の状態・一致の数・流し方・次）、docs/RUST-PHASE2-DESIGN.md（設計と Fable 審査の修正）
- docs/RUST-PHASE1.md（Rust フェーズ 1 の今の状態・流し方・不確かな点）
- docs/REWRITE-PLAN.md（Rust 書き直しの計画案。要件・資産と負債・仕様の見直し提案・クレート構成・移行の関門・フェーズ）
- docs/MIXED-INPUT.md（日英混在の設計メモ。実装なし。Meltype の調査・方式比較・フェーズ・評価・決めてほしい14点）
- docs/INPUT-LOG.md（設計）、docs/INPUT-LOG-REQUEST.md（要望）、SPEC.md、docs/WINDOWS-PROTOCOL.md、docs/decisions.md、STATUS.md、Vault の Human/Projects/Kanade.md
