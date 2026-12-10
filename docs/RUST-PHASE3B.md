# Rust フェーズ 3b（音声）の今の状態

設計は docs/RUST-PHASE3B-DESIGN.md。ここは進んだ分の記録（今の状態に書き換える）。

## REQ-263: 声の前に、打っている途中の文字を確定する（SPEC 8-19。2026-12-11）
- Rust にも同じ動きを入れた: `Core::orphan`（`state.rs`）・`activate`/`on_line`/`disconnected`（`host.rs`）・`VoiceHost::commit_typing`（`commit_all` を置き換え。`kanade-host/src/voice.rs`・`kanade-voice/src/session.rs`）。試験は `voice_from_another_client_commits_the_typing_where_it_was`
- **共通の見本の録り直しが要る**: `testdata/golden/host-voice.jsonl` は直す前の Kotlin の記録なので、`golden check` で声の場面 6 つ（`voice-fuzz-*`。別のつなぎが打っている途中に録音を始める）が食い違う。直した Kotlin で `golden record` してから `golden check` が通ることを確かめる（`build/req263-job.sh`。録り直しが commit に入ったら、この項の「要る」を消す）

## 宿題 (5) sherpa-probe（済。2026-12-01）
- sherpa-onnx 1.13.8 の C API を libloading で開き、ReazonSpeech の wav 2 つを Kotlin と同じ文字にできた（Linux・mac M1）。詳細と配布物の大きさは decisions.md 2026-12-01
- 流し方: `.cache/sherpa-capi` に配布物を展開し（取り方は decisions.md の版・sha256）、
  `cargo build --release -p kanade-tool --features sherpa-probe` のあと
  `LD_LIBRARY_PATH=<lib のフォルダ> kanade-tool sherpa-probe <libsherpa-onnx-c-api.so> <reazon のフォルダ> <wav>…`
- 残り: Windows（to-fu）、cpal のマイクの mac の試し（本人が Mac の前にいる時）

## F2（済。2026-12-01）
- 結論「直してから 4 へ」。足した決まり V4〜V10 は設計 6 章の末尾。録音の始めは錠の中で最大 1 秒待つ案に決めた。close と voice_event の競りは直した

## 手順 4 の前半（2026-12-01）
- whisper の C の口（`native/whisper/whisper_capi.{h,cpp}`、本体は `whisper_core`。JNI と共有）と `kanade-asr/src/whisper.rs`。**whisper-small・kotoba で wav 3 つが Kotlin と完全一致**（`tests/whisper.rs`、環境変数があるときだけ）
- `kanade-server/src/voice.rs` の `Models`（確定のモデルの読み込み）、CLI `voice <wav>…`・`voice --reazon <wav>…`

## 手順 4 の後半 DesktopVoice（済。2026-12-01）
- `kanade-server/src/desktop_voice.rs`: 録音・送り・認識の作業・途中の文字・予約の 5 スレッド（設計 6 章 V4〜V10）。`AudioInput`（`NoMic`・`WavInput`）、`Slots`（本物は `Models`）、`PartialRecognizer`（本物は `ReazonPartial`）、`VoiceSink`（`Host` に実装）、`attach`・`desktop_parts`。判断は decisions.md 2026-12-01 手順 4 の後半
- `serve` に音声を付けた（録音は「開けない口」。`KANADE_VOICE_STREAM_WAV` があればその wav を実時間で流す）。終わりは `Host::close` → `DesktopVoice::close`、合わせて 1 秒
- **`voice --listen` が Kotlin と全部一致**: wav 3 つ（`eval/voice-sample-ja.wav`・`.cache/voice-commands-ja.wav`・`voice-commands2-ja.wav`）× Rust の `--fast`・実時間、whisper-small。入った文と `voicestate`・`voiceaction`（`undo`・`next`・`clear`）の列がバイトまで同じ
- ソケット越し: `KANADE_VOICE_STREAM_WAV` つきの `serve` に `hello … fcitx5`・`voice toggle ja` を送り、`commit` が届いた（設定の `voice_final` は手順 5 で取り付けるので、今は確定のモデルが既定（parakeet）を探して無く、途中の文字の文で入る）
- 試験 `kanade-server/tests/desktop_voice.rs` 6 本（偽のマイク・偽の確定のモデル）。`cargo test --workspace`・clippy 無警告
- 流し方（比べ）: `scripts/voice-listen-compare.sh`（結果は `.cache/listen-cmp`。手元の wav が要る。Kotlin は `./gradlew :desktop:installDist` の後 `JAVA_OPTS="-Dkanade.native=$PWD/.cache/host-whisper -Dkanade.voiceFinal=whisper-small" desktop/build/install/kanade-engine/bin/kanade-engine voice --data .cache/models --listen <wav> 40000`、Rust は `KANADE_SHERPA_LIB=… LD_LIBRARY_PATH=… KANADE_WHISPER_LIB=$PWD/.cache/host-whisper/libkanade_whisper.so rust/target/release/kanade-engine --data .cache/models voice --model whisper-small --listen <wav> 120000 --fast`）
- 残り: CR①（FFI）。手順 5（kanade-audio・cpal・設定の取り付け・効果音）

## 手順 3 VoiceSession と host の差し込み（済。2026-12-01）
- `kanade-voice/src/session.rs`（`VoiceSession`・`VoiceHost`・`VoiceService`・`Scheduler`・`VoiceEvent`）、`kanade-host` の `HostState { core, voice }`（`state.rs`）・`Core` の `VoiceHost` 実装（`voice.rs`）・`host.rs` の差し込み（F12・Esc・`voice` の行・待たせた文の 6 か所・`focus` の blur・切断）、`Host::set_voice`・`voice_event`・`set_voice_commands`・`set_continuous_idle_seconds`・`set_voice_ui_english`・`set_earcon_sink`・`set_diag_log`・`with_clocks`、kanade-engine の `set_left_context`
- **`host-voice.jsonl` 86/86 全件一致**（ステップ 2449。`svc`・`earcons` も）。host 294/294（音声の無い場面は何も答えない偽の音声つきでも一致）・engine 374/374・log-json 583 行一致。`--socket` でも同じ。未対応は再変換の 24 だけ
- `kanade-host/tests/voice_session.rs`: VoiceSessionTest 17 本の写し＋close の後の答えを捨てる 1 本
- サーバー（`serve`）にはまだ音声を付けていない（手順 4 の DesktopVoice で付ける）。判断は decisions.md 2026-12-01 手順 3

## 手順 2 kanade-voice の session 以外（済。2026-12-01）
- 新 `kanade-voice`（依存は kanade-text・kanade-dict だけ。入出力なし）: `endpointer`・`segmenter`・`pause`（PauseSplitter）・`commands`（VoiceCommand・`is_candidate`）・`spoken`（SpokenPunctuation。UTF-16 で扱う）・`fillers`・`earcon`（`pcm(kind, cents)`。48k）・`catalog`（モデル一覧・`tidy`・`is_silent`・`should_drop`・幻聴の表）・`signal`（試験用の音 gen・fnv）・`jchar`（Java の `isWhitespace`・`isDigit`・`trim`）
- **`testdata/voice` の全件一致**（`tests/golden.rs` 11 本）: endpointer 47 件・segmenter（音 12 種×塊×idle ほか）・pauses・commands・spoken（既定 150 件＋固定＋カスタム表 40 件）・fillers・tidy・silent（音の作りまで fnv で照合）・catalog・signal・効果音 4 種。**効果音は 4 種とも標本が 1 つも違わない**（最大の差 0）。見本が無ければ失敗
- 写し: `tests/voice_test.rs` に VoiceTest 9・ContinuousSegmenterTest 8（`java.util.Random` を写して同じ雑音）・VoiceEarconTest 1。endpointer の係数を 1 つ変えると見本の照合が落ちることを確かめた
- 仕様の置き方: Kotlin の `Regex`（Fillers）は手で書いた（`\s` は ASCII の空白だけ・後読みは直前の元の文字を見る）。`Char.isDigit` は BMP の Nd の表（JDK 21）。ほかは decisions.md 2026-12-01 手順 2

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
- `testdata/golden/host-voice.jsonl`: 86 場面（個別 36＋でたらめな列 50×40）。録り直しは `./gradlew :dictool:run --args="golden record <絶対パス>/testdata/golden"`。手順 3 で Rust も流せるようになった（上）
- Kotlin の `:core:test :desktop:test` 通過
