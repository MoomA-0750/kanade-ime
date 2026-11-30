# Rust フェーズ 3b（音声）の今の状態

設計は docs/RUST-PHASE3B-DESIGN.md。ここは進んだ分の記録（今の状態に書き換える）。

## 宿題 (5) sherpa-probe（済。2026-12-01）
- sherpa-onnx 1.13.8 の C API を libloading で開き、ReazonSpeech の wav 2 つを Kotlin と同じ文字にできた（Linux・mac M1）。詳細と配布物の大きさは decisions.md 2026-12-01
- 流し方: `.cache/sherpa-capi` に配布物を展開し（取り方は decisions.md の版・sha256）、
  `cargo build --release -p kanade-tool --features sherpa-probe` のあと
  `LD_LIBRARY_PATH=<lib のフォルダ> kanade-tool sherpa-probe <libsherpa-onnx-c-api.so> <reazon のフォルダ> <wav>…`
- 残り: Windows（to-fu）、cpal のマイクの mac の試し（本人が Mac の前にいる時）

## 手順 0（Kotlin の見本。済。2026-12-01）
- F1（Fable 審査）の直しを設計に入れた（decisions.md 2026-12-01）
- `testdata/voice/`: `endpointer`・`segmenter`・`pauses`・`commands`・`spoken`・`fillers`・`tidy`・`silent`・`catalog`・`signal`（jsonl）と `earcon-*.s16`。録り直しは `KANADE_RECORD=1 ./gradlew :core:test :desktop:test`（`VoiceVectorsTest`・`VoiceCatalogVectorsTest`）。形は docs/GOLDEN.md
- `testdata/golden/host-voice.jsonl`: 86 場面（個別 36＋でたらめな列 50×40）。録り直しは `./gradlew :dictool:run --args="golden record <絶対パス>/testdata/golden"`。Rust の `golden check` は `voice` 欄の場面を未対応に数える（今: host 207・engine 373・log-json 575 一致、未対応 110＝再変換 24＋音声 86）。手順 3 で流す
- Kotlin の `:core:test :desktop:test` 通過
