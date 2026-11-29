# 引き継ぎ（今の状態、2026-11-30・Rust フェーズ 3 の入口の宿題 (1) の前半まで）

## 目的
Kanade（日本語 IME、Android・Windows・Linux・macOS）。今の仕事は Rust 書き直し（`docs/REWRITE-PLAN.md`）のフェーズ 3 の入口の宿題を済ませ、フェーズ 3a（入力。kanade-host）に入ること。宿題は decisions.md「2026-11-27 関門A の判断」の (1)〜(6)。

## 本人の指示（2026-11-30）
- フェーズ 3 には進める時に進む。push は止まる理由にしない（commit を温める）。確認待ちは夜間モードの仮決定で進む。セッションの交代は自律で行う
- 戻せる範囲の端末設定の変更・自分が作ったデータの削除は確認なしでよい（変えた／戻したを記録）
- 順番: 宿題 (1) DictionaryCandidateSource と dict: system の engine 場面と入力の記録 → (2) 段②の拡張と試験の件数を等号に → (3) 未移植領域（再変換・日付・typo・host）の Kotlin の記録を、Kotlin を固定する前に作る → (4) 速さの本来の物差し → フェーズ 3a
- Windows の「固まり」はワイヤレスキーボードの切断が原因。調査は閉じた（docs/WINDOWS-FREEZE.md 末尾）
- 日英混在の14点は決まった（decisions.md 2026-11-30、MIXED-INPUT.md 10）。P0 は Kotlin で、**宿題が済んだら**始めてよい。11 の整理（コード＝英字を主に）は仮決定

## できたこと（このセッション）
- 宿題 (1) の前半: Rust の `DictSource`（`rust/crates/kanade-engine/src/dict_source.rs`。日付は時刻を外から渡す `DateCandidates`、`EnglishSpelling` も）。共通試験 `testdata/golden/engine-system.jsonl`（`desktop/GoldenSystem.kt`。手書き 24＋でたらめ 30）。**Rust で 54/54 一致、engine 層の計 296/296、許した違い 0**。Kotlin の `:core:test :desktop:test` は辞書あり・なしとも通る。詳細は docs/RUST-PHASE2.md「フェーズ 3 の入口の宿題 (1) の前半」、形は docs/GOLDEN.md
- 宿題 (3) の「日付」は、この中で Rust に写して場面（sys-dates、時刻は固定）で一致を確かめた。(3) で残るのは再変換・typo・host

## 次にやること
1. **宿題 (1) の後半: 入力の記録**。Kotlin の `InputEngine` の記録（`recorder`・`logField`・`logSource`・`logBy`・`clock`・`flushLog`、出来事 commit・cancel・switch・direct・fix・voice・voice_cmd。InputEngine.kt の 585〜830 行あたり）を、engine 層の場面に `t`（正の時刻）と `log`（出た出来事。時刻と seq を除く）を入れて記録し、Rust に写す（types.rs の `InputEvent` は受け箱だけ。設計は RUST-PHASE2-DESIGN.md の「now_ms 引数・drain_events()」）。op に `field`（LogField）・`flush` が要る。GOLDEN.md の「予約」の `t`・`log` を本文へ
2. 宿題 (2): 段②（`testdata/lm`）に並び全体・予測の並べ替え・プロフィール・記録の頭に辞書・gguf・llama.cpp の版。engine 層の未対応 0（今は host の 126 が未対応）は host の層を流せるようになってから、zenz の比較は比べた件数を出し引けなければ失敗
3. 宿題 (3)・(4)、その後フェーズ 3a
4. DeX のキー表（docs/DEX-KEYS.md）は本人の環境待ち（ファイルには触れない）

## 本人の判断待ち
- 関門A の仮決定の追認（条件つきで越えた）、push（未 push の commit が多数。bd2fd0f の後すべて）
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
- 裏で動かしている作業は無い。辞書の展開先はセッションの一時フォルダ（消えてよい）。新しいセッションは `scripts/rust-dict-prepare.sh "$(mktemp -d)"` で作り直す

## 資料
- docs/RUST-PHASE2.md（Rust フェーズ 2 の今の状態・一致の数・流し方・次）、docs/RUST-PHASE2-DESIGN.md（設計と Fable 審査の修正）
- docs/RUST-PHASE1.md（Rust フェーズ 1 の今の状態・流し方・不確かな点）
- docs/REWRITE-PLAN.md（Rust 書き直しの計画案。要件・資産と負債・仕様の見直し提案・クレート構成・移行の関門・フェーズ）
- docs/MIXED-INPUT.md（日英混在の設計メモ。実装なし。Meltype の調査・方式比較・フェーズ・評価・決めてほしい14点）
- docs/INPUT-LOG.md（設計）、docs/INPUT-LOG-REQUEST.md（要望）、SPEC.md、docs/WINDOWS-PROTOCOL.md、docs/decisions.md、STATUS.md、Vault の Human/Projects/Kanade.md
