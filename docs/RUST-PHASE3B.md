# Rust フェーズ 3b（音声）の今の状態

設計は docs/RUST-PHASE3B-DESIGN.md。ここは進んだ分の記録（今の状態に書き換える）。

## 宿題 (5) sherpa-probe（済。2026-12-01）
- sherpa-onnx 1.13.8 の C API を libloading で開き、ReazonSpeech の wav 2 つを Kotlin と同じ文字にできた（Linux・mac M1）。詳細と配布物の大きさは decisions.md 2026-12-01
- 流し方: `.cache/sherpa-capi` に配布物を展開し（取り方は decisions.md の版・sha256）、
  `cargo build --release -p kanade-tool --features sherpa-probe` のあと
  `LD_LIBRARY_PATH=<lib のフォルダ> kanade-tool sherpa-probe <libsherpa-onnx-c-api.so> <reazon のフォルダ> <wav>…`
- 残り: Windows（to-fu）、cpal のマイクの mac の試し（本人が Mac の前にいる時）

## 手順 2 kanade-voice の session 以外（済。2026-12-01）
- 新 `kanade-voice`（依存は kanade-text・kanade-dict だけ。入出力なし）: `endpointer`・`segmenter`・`pause`（PauseSplitter）・`commands`（VoiceCommand・`is_candidate`）・`spoken`（SpokenPunctuation。UTF-16 で扱う）・`fillers`・`earcon`（`pcm(kind, cents)`。48k）・`catalog`（モデル一覧・`tidy`・`is_silent`・`should_drop`・幻聴の表）・`signal`（試験用の音 gen・fnv）・`jchar`（Java の `isWhitespace`・`isDigit`・`trim`）
- **`testdata/voice` の全件一致**（`tests/golden.rs` 11 本）: endpointer 47 件・segmenter（音 12 種×塊×idle ほか）・pauses・commands・spoken（既定 150 件＋固定＋カスタム表 40 件）・fillers・tidy・silent（音の作りまで fnv で照合）・catalog・signal・効果音 4 種。**効果音は 4 種とも標本が 1 つも違わない**（最大の差 0）。見本が無ければ失敗
- 写し: `tests/voice_test.rs` に VoiceTest 9・ContinuousSegmenterTest 8（`java.util.Random` を写して同じ雑音）・VoiceEarconTest 1。endpointer の係数を 1 つ変えると見本の照合が落ちることを確かめた
- 仕様の置き方: Kotlin の `Regex`（Fillers）は手で書いた（`\s` は ASCII の空白だけ・後読みは直前の元の文字を見る）。`Char.isDigit` は BMP の Nd の表（JDK 21）。ほかは decisions.md 2026-12-01 手順 2
- 次: 手順 3（session・host の差し込み・`host-voice.jsonl`。Opus 向き）

## 手順 1 kanade-asr（済。2026-12-01）
- 新 `kanade-asr`: `sherpa_sys`（c-api.h 1.13.8 から bindgen 0.73.2 で生成して commit。`scripts/gen-sherpa-sys.sh`。オフライン認識の関数と `SherpaOnnxOfflineRecognizerConfig` だけ。`--dynamic-loading` なので共有ライブラリは実行時に `libloading` で開き、配布物が無くても組める）と `sherpa`（安全な包み。`Sherpa::open` → `recognizer(ModelKind, dir, threads)` → `recognize(&[f32])`。前後 0.5 秒の無音・greedy_search・特徴 80 次元・結果の trim・空は `None`。錠で 1 つずつ。種類は Transducer（ReazonSpeech）・NemoTransducer・NemoCtc・SenseVoice。Kotlin の `VoiceModels.kt` と同じ設定）
- 構造体の大きさ・位置の試験（608 バイトなど、gcc の offsetof の値）で、bindgen を別の版から作り直すと落ちる
- `kanade-tool sherpa-probe`（feature。asr 経由に置き換えた。`--kind` で種類）。
- **一致**: ReazonSpeech の wav 3 つ（`.cache/voice-commands-ja.wav`・`voice-commands2-ja.wav`・`eval/voice-sample-ja.wav`）の文字が Kotlin（`desktop voice --reazon`）と **Linux でも mac（M1）でも完全一致**（mac は kanade-asr と probe だけの小さな作業フォルダを送って組み、消した）。この一致は `crates/kanade-asr/tests/reazon.rs`（`KANADE_SHERPA_LIB`・`KANADE_REAZON_DIR` があるときだけ走る）
- 流し方: `L=<.cache/sherpa-capi/linux-x64/…/lib>; KANADE_SHERPA_LIB=$L/libsherpa-onnx-c-api.so KANADE_REAZON_DIR=.cache/models/reazonspeech LD_LIBRARY_PATH=$L cargo test -p kanade-asr`
- 見つけたこと: 純粋な無音を ReazonSpeech に渡すと「いい」と幻聴する（Kotlin も同じ）。無音の除外は voice の `isSilent`（手順 2）の役目
- SenseVoice（2025-09 版の `.cache/sherpa`）は開けて文字が出る（「今日天気明日会议资料送宜」）。Kotlin が使うのは 2024-07-17 版で、この PC に無いので Kotlin との一致は未確認（tidy も手順 2）。nemo 系のモデルもこの PC に無く未試験
- 未: Windows（to-fu。3b の後）、長い声での jar と C API の onnxruntime の版差

## 手順 0（Kotlin の見本。済。2026-12-01）
- F1（Fable 審査）の直しを設計に入れた（decisions.md 2026-12-01）
- `testdata/voice/`: `endpointer`・`segmenter`・`pauses`・`commands`・`spoken`・`fillers`・`tidy`・`silent`・`catalog`・`signal`（jsonl）と `earcon-*.s16`。録り直しは `./gradlew :core:recordVectors :desktop:recordVectors`（`VoiceVectorsTest`・`VoiceCatalogVectorsTest`）。形は docs/GOLDEN.md
- `testdata/golden/host-voice.jsonl`: 86 場面（個別 36＋でたらめな列 50×40）。録り直しは `./gradlew :dictool:run --args="golden record <絶対パス>/testdata/golden"`。Rust の `golden check` は `voice` 欄の場面を未対応に数える（今: host 207・engine 373・log-json 575 一致、未対応 110＝再変換 24＋音声 86）。手順 3 で流す
- Kotlin の `:core:test :desktop:test` 通過
