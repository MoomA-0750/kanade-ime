# Rust フェーズ 3b（kanade-voice・デスクトップの音声）の設計

2026-12-01、design-planner（Opus）の案を本体が文書にしたもの。実装はまだ無い。前提: `docs/RUST-PHASE3A-DESIGN.md`（3a/3b の線は 10 行目、C2 は 54 行目、宿題 (5) は 7 章）、`docs/REWRITE-PLAN.md`（4.1・4.3・5.2・5.3）、`docs/GOLDEN.md`、`docs/RUST-PHASE3A.md`。正しい答えは Kotlin の記録とする。戻すときは配布物を戻すだけでよい（フロントは変えない）。宿題 (5) の sherpa-probe は済み（a0fdff3、docs/RUST-PHASE3B.md）。

## 1. 推す形（要約）

| 決めること | 推し |
|---|---|
| C2（二重借用） | `HostState` を「`core`（エンジン・つなぎ・`active`・`fcitx`・`fields`・`esc_taken` など今の欄の全部）」と「`voice: Option<VoiceSession<…>>`」の 2 欄に分け、同じ `Mutex` に入れる。VoiceSession は `&mut Core` を `VoiceHost` trait 越しに受ける。呼ぶ側は `let HostState { core, voice } = &mut *st;` と分けて取り、借用がぶつからないことを型で保証する。take して呼び戻す案はとらない（3 章） |
| クレート | **kanade-voice**（入出力なし。区切りの判定・セグメンター・PauseSplitter・声のコマンド・話して入れる記号・言いよどみ・効果音の合成・モデルの一覧と `tidy`・`is_silent`・幻聴の表・VoiceSession・trait）／**kanade-asr**（libloading。sherpa-onnx の C API と whisper の C の口）／**kanade-audio**（cpal。録音・効果音を鳴らす・標本化周波数の変換）。DesktopVoice（作業のスレッド・モデルの持ち方・途中の文字）は **kanade-server/src/voice.rs** |
| trait | `VoiceHost`（VoiceSession が host に頼むこと。Kotlin の `host.*`・`engine.*` の呼び出しに 1 つずつ対応）、`VoiceService`（Kotlin の同名の interface。**すべて待たない・呼び返さない**）、`Scheduler`（長押しの合図 300ms）、`Recognizer`（読み込んだモデル 1 つ。`transcribe(&mut self, &[f32]) -> Option<String>`）、`AudioInput`（マイクか wav の流し）。VoiceSession は時計を持たない（入口ごとに `now_ms` を受け、区切りの判定は音の長さで数える） |
| feature | kanade-asr は `sherpa`・`whisper`（既定でオン）。kanade-server は `audio`（cpal。**既定でオフ**。配布の組み立てと手順 5 以降で付ける）。kanade-tool は `sherpa-probe`（済） |
| sherpa の読み込み | libloading で動的に読む（最初に音声を使うときに開き、閉じない。zenz と同じ）。構造体は版固定の `c-api.h`（1.13.8）から bindgen で一度作った `sherpa_sys.rs` を commit。開いたら `SherpaOnnxGetVersionStr()=="1.13.8"` を確かめる。静的リンクと、組み立て時の動的リンクは採らない |
| whisper | `native/whisper/` に `whisper_capi.{h,cpp}`（`kw_*`、`KW_ABI_VERSION`）を足す。中身は JNI と分け合う（zenz の `zenz_core` と同じ形） |
| 一致の取り方 | (1) 部品の見本 `testdata/voice/*.jsonl`（Kotlin の試験が録り直し専用のタスク `recordVectors` で録り、ふだんは照らすだけ）。(2) host の層の新しい場面 `testdata/golden/host-voice.jsonl`（偽の認識・偽の音。答えは必ず後から届ける。新 op `audio`・`partial`・`recognized`・`holdText`・`advance`、新欄 `svc`・`earcons`）。(3) 本物の音声は `kanade-engine voice` を Kotlin と Rust で同じ wav・同じモデルにかけ文字を比べる |
| 認識の中断 | Kotlin と同じ（走っている認識は止めず、世代の数で捨てる）。区切りを捨てても番号の順番を崩さない |
| マイク | cpal の Stream は専用の録音スレッドが持つ。cpal の呼び返しは輪のバッファに書くだけ。100ms ずつ host へ送るのは別の送りスレッド。host の錠の中では録音スレッドへの指示を channel に積むだけ。録音の始めだけは、開けたかの答えを最大 1 秒待つ（Kotlin と同じく錠の中。F2 で審査） |
| 宿題 (5) | sherpa-probe は済み。mac の cpal の試しは本人が Mac の前にいる時に手順 6（仮決定 (g)）。それまでは wav の流しで進め、止めない |
| Fable 審査点 | **F1**: 手順 0 の前に、golden の音声の形（4.2）と C2 の構造（2 章）。**F2**: 手順 4 の前に、スレッド・錠・中断・終わり方（6 章） |
| change-reviewer | CR①: 手順 4 の後に FFI（kanade-asr の unsafe・`whisper_capi.cpp`・bindgen の構造体）。CR②: push の前に 3b の差分全体 |

規模: 新しいクレート 3（voice・asr・audio）／既存で変える 5（engine は `set_left_context` を足すだけ、host、server、tool、workspace）／native は whisper の 3 ファイルとビルドの道具 1／Kotlin は core の試験 1、desktop の 3〜4 ファイル（`GoldenVoice.kt` 新規、`Golden.kt`・`GoldenTest` 修正）と `docs/GOLDEN.md`／手順 0〜7 の 8 つで Fable 審査を 2 回挟む。不確かさが大きいのは: 手順 1 の onnxruntime の版差（jar と C API）、手順 5 の ALSA（この PC は開発用ヘッダ・録音機器が無い）、手順 6 の mac の TCC。

## 2. C2 の解

### Kotlin の今の動き
- VoiceSession のメソッドはどれも host の錠の中で呼ばれる（`VoiceSession.kt` 16 行目）
- 錠の中で host・エンジンを直に触る: `activateClient`、`runCommands(engine.commitAll())`、`engine.isComposing`、`engine.leftContext`、`logVoice`、`indicate`（`active` へ送る）、`publishVoiceState`（`fcitx` へ送る）、`voiceEarcon`、`replyLines`
- 裏のスレッドからの呼び返し（録音の塊・途中の文字・認識の結果・長押しの合図）は自分で `synchronized(lock)` を取る（89-97・204-206・265-278・344-353 行目）。Kotlin の錠は再入できるので、試験の偽物はその場で答えを返せる

### Rust の形
```rust
// kanade-host/src/state.rs
pub struct HostState { pub(crate) core: Core, pub(crate) voice: Option<VoiceSession<Arc<dyn Client>>> }
pub struct Core { engine: Engine, env: Arc<Env>, sink, mapper, active, fields, fcitx, esc_taken, start_mode, voice_keys, … }
impl Deref/DerefMut for HostState { type Target = Core; … }   // 今の st.engine()・st.active などはそのまま書ける
impl kanade_voice::VoiceHost for Core { type Client = Arc<dyn Client>; … }

// 両方が要る所だけ分けて取る
let HostState { core, voice } = &mut *st;
if let Some(v) = voice { cmds.extend(v.flush_pending(core, client)); }
```
- `VoiceHost` の口（Kotlin の呼び先と 1 対 1）: `same`、`activate`、`commit_all() -> Vec<ImeCommand>`（依頼は片付けた後のもの）、`is_composing`、`left_context`、`set_left_context`、`log_voice`、`log_voice_command`、`send(client, cmds)`（`reply(0, …)`）、`send_action(kind, text)`、`indicate(Option<&str>, ms)`、`publish_state(&str)`、`earcon(kind)`、`log(&str)`
- `now_ms` は `Host` の入口が `env.clock` から取って VoiceSession に渡す
- Kotlin のクロージャが握っている値は VoiceSession が表で持つ（F1）: `holds: HashMap<rec, (english, target)>`（stop のたびに入れ、HoldText で取り出す。**blur・切断・世代で捨てない**。Kotlin は捨てず、切れたつなぎへも送る）、`segs: HashMap<seq, (gen, fallback, candidate, audio_ms)>`、`hold_cue: Option<(token, rec)>`。同じ seq への 2 回目の答え・出していない seq への答えは Kotlin では以後の区切りが全部詰まる（`seq < nextDeliver`）ので、Rust は失敗にする（場面を作る側も出さない）
- `send_action(client, kind, text)` は宛先（VoiceSession の `client`）を取る。`activate` は今 `&mut HostState` を受ける自由関数なので、`&mut Core` を受ける形へ移す。`Core` は `Host::locked` の外向きの型になるので `pub`。`st.voice` と Deref 越しの `st.core` を同時に使うと E0499 で止まる（黙って通る形は無い）。決まりは「`&mut *st` を先に分けて取る」
- 音声に渡す `now_ms` は単調な時計にする（Rust の `wall_clock` は SystemTime。Kotlin の音声の時計は `nanoTime`）。違いを使うなら decisions に書く
- Deref は欄の読み書きだけに使う。`voice` と `core` を同時に要る関数（`key_line`・`test` と 6 か所の `voicePending`）は必ず分けて取る
- エンジンを呼ぶのは `Core` の関数だけ（3a の決まり）は変えない。VoiceSession が呼ぶ `commit_all`・`log_voice` も `Core` を通るので記録の口（`after()`）から漏れない
- kanade-voice は kanade-host に依存しない（kanade-engine の `ImeCommand`・`MAX_CONTEXT` と kanade-text だけ）。Android（P-8）が `VoiceHost` を実装すれば同じ VoiceSession を使える

### 差し込み口（今の `host.rs` には音声の口が無い。3a 設計の「後付けの口」も入っていない）

| 場所（Kotlin `EngineHost.kt`） | Rust（`host.rs`） |
|---|---|
| `test` の先頭: F12 なら true。Esc の押下は「録音中、ただし聞き続けるモードで打っている途中を除く」（263・265 行目） | `test()` の先頭 |
| `key` の先頭: F12 なら `voiceKey`。Esc の押下と `cancel()`、成功したら `esc_taken`（281-290 行目） | `key_line()` の先頭 |
| `voicePending` の 6 か所: `commitall`・`reset`・`select`・`mode`・`voice cancel`（`cancel` が false で打っている途中かつ `active` が同じなら `handle(Escape)` ＋ 待たせた文。193 行目）・`key`（125・137・170・176・193・296 行目） | 同じ 6 か所に `flush_pending` |
| `focus` の頭の `blur()`（147-149 行目） | `"focus"` の頭 |
| `disconnected` の `voiceSession.disconnected`（218 行目） | `disconnected()` |
| `voice` の行（180-199 行目）: `down`・`up`・`toggle`・`blur`・`cancel [quiet]`・古い形の `start`・`cue`・`stop` | `"voice" => {}` を置き換える |
| 設定 `voiceCommands`・`continuousIdleSeconds` | `Host::set_voice_commands`・`set_continuous_idle_seconds` |

- `voice` が `None` なら今と同じ動き。今の host の 207 場面は `voice: None` で流す（Kotlin の記録も `voice == null`）
- `serve` は `audio` を付けない版でも VoiceSession を付ける（マイクの代わりに「開けない口」）。Kotlin は DesktopVoice を必ず作るので、F12 を取る動きと「マイクを使えません」の表示が同じになる

## 3. 案の比べ方と試してやめたこと

| | A. `Option` を take して呼び戻す | **B. `core` と `voice` に分け同じ錠に入れる（推し）** | C. 音声だけ別の `Mutex` | D. VoiceSession は「すること」の列を返すだけ |
|---|---|---|---|---|
| 変える場所 | 入口 12 か所前後に take と戻し | `state.rs` の組み替えと `host.rs` の取り方（Deref で大半はそのまま） | 錠 2 つと順の決まり | VoiceSession の作りを全部変える |
| 壊れやすい所 | 呼んでいる間は `voice` が `None`。中から `voicePending` を含む関数を呼ぶと黙って音声なしの動きになる。panic で戻し忘れると音声が消える。kanade-voice が kanade-host に依存し輪になる | Deref 越しだと分けて取れない（取り方を決まりにする） | key・test は host→音声、呼び返しは逆順で取るので行き詰まりの恐れ | `commitAll` の後に `Commit` を足す、途中で `isComposing` を読むなどの順を作り直し、Kotlin から離れる |
| 後の土台 | Android で使い回せない | `VoiceHost` 実装で Android も同じ VoiceSession | — | Android には素直 |

B の理由: 借用の衝突を型で保証できる／kanade-voice が host に依存しない／Kotlin の VoiceSession を上から順に写せる（golden で比べやすい）。sherpa は libloading（zenz と同じ前例。ライブラリが無ければ音声だけ使えない。組み立てに共有ライブラリが要らない）。組み立て時の動的リンク（無いとエンジン全体が起動しない）、静的リンク（onnxruntime を cmake で組む）は採らない。

その他やめた案:
- 偽の認識がその場で答える（Kotlin の `autoAnswer=true`）まま golden を録る: Rust の錠は再入できず、その場で答えると `commit` が `indicator` より先に出る。実際の動き（裏のスレッドから届く）とも違う。答えは後から届ける
- 試験の音に `sin`・`java.util.Random`: Java の `Math.sin` と Rust の libm のビット一致の保証が無い。整数の式の `gen` にする。本物の声だけ wav
- 効果音のビット一致: 同じ理由。差 1 以内
- cpal の呼び返しの中で host の錠を取る: 止める処理（`halt`）が自分の呼び返しから Stream を落として固まる／落ちる
- `audio` を既定でオン: この PC は ALSA の開発用ファイルが無く sudo も無いので workspace の `cargo test` が組めなくなる
- 認識の途中で止める: Kotlin は止めていない。sherpa の `decode` は止められない。届く文は世代で捨てるので見た目は変わらない。3b では写すだけ
- 言いよどみを `regex` で書く: 後読みが使えない。短い規則なので手で書く
- sherpa-probe を使い捨てにする: 同じ口を手順 4 でまた作ることになるので、kanade-asr の `sherpa` を本物にし、probe は kanade-tool の小さな部分コマンドにする（今の probe は試し用の塊の書き方なので、手順 1 で kanade-asr に置き換える）

## 4. 一致の取り方

### 4.1 部品の見本（`testdata/voice/`。手順 0 で Kotlin が録る）

| ファイル | 中身 | 比べ方 |
|---|---|---|
| `gen` の決まり（GOLDEN.md に書く） | 音は整数の式だけで作る。`["noise",ms,seed]` は xorshift32 で ±66、`["tone",ms,peak16]` は 220Hz 付近の三角波（整数）。i16 を 32768 で割って f32 | 両方で同じビット |
| `endpointer.jsonl` | RMS の列（Java の `Double.toString` で書く）・設定 → 出来事。VoiceTest の列と種固定の乱数の列 | 全件一致 |
| `segmenter.jsonl` | 音（`gen`、または `eval/voice-sample-ja.wav` の後ろに無音 1.5 秒）・塊の大きさ（1600・160・7）・`idleMs` → `[["start",at],["seg",at,len,fnv],["idle",at]]`、塊ごとの `buffered`、`flush` | 全件一致（`fnv` は f32 のビットの FNV-1a） |
| `pauses.jsonl` | 音・`minPauseMs`・`minSpeechMs` → 区間と `is_candidate` | 全件一致 |
| `commands.jsonl`・`spoken.jsonl`・`fillers.jsonl`・`tidy.jsonl` | 文 → 結果。VoiceTest の例＋表の言い方・句読点・数字・漢字・丁寧な言い方を種固定で混ぜた列（`autoPunctuation` オン／オフ、手で作った表 1 つ） | 全件一致 |
| `silent.jsonl` | 音 → `isSilent`・幻聴の表で捨てるか | 全件一致 |
| `earcon-{kind}.s16` | 4 種の PCM（48k・i16 LE。計 約 0.2MB） | 各標本の差が 1 以内。違った数を出す |

- 注意: `isSilent` は `sum += v * v` を f32 で掛けてから f64 に足す。セグメンターと PauseSplitter は `buffer[i] * buffer[i].toDouble()`（f64 で掛ける）。Rust でも同じ順に書く
- `Char.isWhitespace`・`isDigit` は Java の決まりを写す（Rust の `char` の判定と範囲が違う）
- Rust は `kanade-voice/tests/golden.rs` で照らす。見本が無ければ失敗

### 4.2 host の層の音声の場面（`testdata/golden/host-voice.jsonl`。作るのは `desktop/GoldenVoice.kt`。F1 の審査で直した形）
- 場面の欄に `"voice":{"ui":"ja","commands":true,"idleSeconds":60}` を足す（`ui` は画面の文の言語。認識の言語 `ja|en` と別。`v` は 1 のまま）。**`voice` 欄は無視してはいけない欄**: `voice` を持つ場面は、音声に対応していない読み手は未対応に数える（GOLDEN.md の版の節）。手順 0 と同じ commit で Rust の `golden_host.rs` に「`voice` 欄があれば未対応」を入れ、手順 3 までは `host-voice.jsonl` の未対応が場面数ちょうどであることを合格条件にする。Kotlin は `Ui.english` を場面の前に入れ、`finally` で戻す
- **時計**: `voice` の場面は `record` に関わらず全ステップに `t`（減らない）を書く。時計を動かすのは `t` だけ。予約の期限は「予約した時の `t` ＋ ms」。**予約を起こすのは `advance` だけ**で、ほかのステップは `t` が期限を過ぎていても起こさない（PRESSED のまま 300ms 以上たって離す経路を場面にできる）。`advance` は「時計をこのステップの `t` にして、期限 ≤ `t` の予約を（期限、予約の番号）の順に 1 つずつ起こす」
- 偽の `VoiceService` は答えをすぐ返さない。偽の `Scheduler` は予約を覚えるだけ。偽物は **自分で通し番号を数える**（VoiceSession の内部の番号は使わない。`recording` は `stopListening` でも進むので Rust の `rec` と一致しない）: `start #k`（k は start の k 回目。1 から。失敗も数える）、`stop #k`（最後に始めた start の k）、`recognize #n`（n は recognize の n 回目。0 から）、`schedule #m`（m は schedule の m 回目。1 から）。Rust の偽物は `rec`・`seq`・`token` を受け取るが、文には自分の通し番号を書く
- 新しい op（どれも `out`・`req`・`log`・`svc`・`earcons`・`t` を持つ）: `{"op":"audio","gen":[…],"chunk":1600,"rec":k?}`（`rec` を省くと最後に始めた start、書けば古い回へ送る。`chunk` で割り切れない最後の塊は短いまま。途中で回が終わっても残りを最後まで送る＝古い回の塊が捨てられることを見る。start が一度も成功していなければ何もしない）／`{"op":"partial","text":…,"rec":k?}`／`{"op":"recognized","seq":n,"text":…|null}`（n は `recognize #n`）／`{"op":"holdText","stop":k,"text":…|null}`（k は `stop #k`）／`{"op":"advance"}`／`{"op":"mic","ok":false|true}`（次からの start の返り値。`svc` は `start ja #k fail`）。**答えは `svc` に出た番号に 1 回だけ**。出ていない番号・2 回目の答えは場面を作る側が出さず、Rust の読み手は未対応でなく失敗にする
- `svc` と `earcons` は `voice` の場面の全ステップ（答えのステップ・普通の `send` も）に空でも書き、`voice` の無い場面には書かない（既存 207 場面の不変）。`svc` は VoiceService と Scheduler を呼んだ順の文の列: `"start ja #1"`・`"stop #1"`・`"cancel"`・`"halt"`・`"trim 0"`・`"recognize #0 ja 35200 fnv=…"`・`"schedule 300 #1"`・`"unschedule #1"`。**`unschedule` は、まだ起きていない予約を実際に消したときだけ書く**（Kotlin は `cancelHoldCue` を null に戻さず古い取り消しを何度も呼ぶので、回数は契約にしない）。偽物の `modelName` は `fake-ja`・`fake-en`。`earcons` は `["START_TAP",…]`
- 場面: VoiceSessionTest の 17 の流れ（答えを後から届ける形に直す）／EngineHostTest の音声 2（古い形の `start`・`stop`・`cue` と `voicekeys`）／Windows の F12 と Esc（離しも・`repeat` の F12）／`record:true` の版（`voice`・`voice_cmd` の出来事。古い形の `start`→`stop` も）／長押しを 2 回続けて答えを逆順で届ける／長押しの答えの前に blur・`bye`・別のつなぎへ移る／PRESSED のまま 300ms 以上たって `up`／聞き続けるモードで打っている途中の `voice cancel`（待たせた文つき）と 6 か所それぞれの待たせた文／マイクが開けない（`mic` で `ok:false`: 打っている途中に `voice down`・F12・`toggle`）／同じ答え「送って」を短い区切りではコマンド、長い区切り（2 秒超）では文として入る対（`isCandidate` は音で決まるので `gen` の長さに注意）／2 つのつなぎを行き来するでたらめな列（種固定、50 場面×40 操作。キー・`focus`・`bye`・音声の行・音・答えの順の入れ替え・`advance`・`mic` を混ぜる）
- **既存の場面で本番の経路を守る**: 既存の host の場面のうち F12（vk 123）と `voice` の行を含まないものは、何も答えない偽の音声を付けた host でも流し、`out`・`req`・`log` が記録と同じことを Kotlin（GoldenTest）と Rust（`golden check`）の両方で確かめる。新しい記録は作らない。`golden check --socket` は `voice` の場面を流さない（または op を `Host::voice_event` に直に入れ、行数を待つ）
- Rust は `golden_host.rs` に同じ偽物を作って流す。今の host 207・engine 373・log-json 575 は変わらない

### 4.3 本物の音声
- `kanade-engine voice` の CLI（Kotlin と同じ口）: `voice <wav>…`／`--reazon <wav>…`／`--listen <wav> [待ち]`（Rust は `--fast` で実時間を待たずに流せる。区切りは音の長さで数えるので結果は同じ）／`--mic 秒`（`audio` を付けた版だけ）。Kotlin の `-D` に当たるのは `--english`・`--model <id>`
- 照らす wav: commit 済みの `eval/voice-sample-ja.wav`。手元だけの `.cache/voice-commands-ja.wav`・`voice-commands2-ja.wav`（CI に入れない。無ければ「飛ばした」と数を出す）
- モデル: この PC は ReazonSpeech（`.cache/reazon`）・whisper-small・kotoba（`.cache/models`）。`ssh mac` の engine/data に parakeet-ja・sensevoice・parakeet-en（あれば）
- 基準: 1 回で文字にする場合は文字が全部一致。`--listen` は入った文・`voiceaction`・`voicestate` の列が一致。途中の文字は時刻に左右されるので比べない（出ることだけ見る）
- sherpa は jar と C API で onnxruntime が違うとまれに違いうる（手順 1 の probe では 2 つの wav で Linux・mac とも完全一致）。違えば decisions に理由を書き原因を調べる

## 5. 手順

| # | 変える場所 | 中身 | 確かめ |
|---|---|---|---|
| **F1**（済 2026-12-01） | — | Fable: 4.2 の形と 2 章の構造。結果は 4.2・2 章へ反映（svc の通し番号・答えの宛先・時計は `t` と `advance`・`mic`・`voice` 欄は未対応に数える・6 か所・表で持つクロージャの値） | 済 |
| 0（Kotlin） | core の試験に `VoiceVectorsTest`（`gen` は `TestSignal`）、desktop に `GoldenVoice.kt`・`VoiceCatalogVectorsTest`、`Golden.kt`（op と欄）、`GoldenTest`、`docs/GOLDEN.md`、Rust `golden_host.rs`（`voice` 欄 → 未対応） | 4.1 と 4.2 を録る。`Ui.english` は場面の `lang` で決める | `:core:test :desktop:test` 通過。今の golden・settings の見本が `git diff` で不変 |
| 1（脇 A、probe は済） | 新 kanade-asr（`sherpa`・`sherpa_sys`）、kanade-tool の probe を asr 経由に | 1.13.8 の C API を開く（RPATH `$ORIGIN`、onnxruntime は隣）。ReazonSpeech で wav を文字に。他の model 種（nemo・sense_voice）も | この PC と `ssh mac` で Kotlin の `voice --reazon` と同じ文字（probe では済）。**どれかの OS で通らなければ本人に「音声だけ Kotlin に残すか、フェーズ 3 を止めるか」を聞く**（decisions 849 行目） |
| 2 | 新 kanade-voice（session 以外） | 部品 | VoiceTest 9・ContinuousSegmenterTest 8・VoiceEarconTest 1 の写しと 4.1 の全件 |
| 3 | kanade-voice の `session`・`ui`、kanade-host の `state.rs`・`host.rs`・`voice.rs`（`voice_event`・`VoiceHost` 実装）、kanade-engine の `set_left_context`、kanade-tool の `golden_host.rs` | 2 章 | host-voice 全件一致。host 207・engine 373 不変。偽の `VoiceHost` での VoiceSession 単体（VoiceSessionTest の写し） |
| **F2**（済 2026-12-01） | — | Fable: 6 章。結論「直してから 4 へ」。足した決まり V4〜V10 は 6 章の末尾。close の競り（V9 の前半）は直した | 済 |
| 4 | native の `whisper_capi.{h,cpp}`・`whisper_bridge.cpp`・CMakeLists、`scripts/build-host-whisper.sh`、kanade-asr の `whisper`、kanade-server の `voice.rs`・`main.rs` | DesktopVoice と CLI | 4.3 の比べ。偽の Recognizer（遅れ・順の入れ替え）で: 認識の途中で blur・切断しても古い文が入らない／close しても固まらず close の後に届けない／録音を始めてすぐ止める操作の嵐（種固定）。Kotlin の whisper の試験も不変 |
| **CR①** | — | change-reviewer: kanade-asr・whisper_capi・bindgen の構造体 | 直す |
| 5 | 新 kanade-audio、kanade-server の `audio` feature・`app.rs`（`spoken_punctuation`・`voice_sounds`・`voice_final`・`voice_final_en`・`voice_commands`・`continuous_idle_seconds`）、`deny.toml` | 録音・効果音・設定・`KANADE_VOICE_STREAM_WAV` | `audio` を付けて組める（ALSA の開発用ファイルを `.cache` に置くか podman で）。効果音／設定を替えると次の回から効く（単体）。`serve` で wav を流しソケット越しに `voice toggle` → `commit` が届く。podman の fcitx5 でも 1 回 |
| 6（本人） | `kanade-mic-probe`、mac の engine を一時的に包みに替える（3a 設計 7 章。`.trash/` へ退避し戻したことを記録） | mac の TCC。cramgent で本人が使う（関門B） | RMS が 0 でない・許可の窓が出るか。困らないか |
| 7 | `docs/RUST-PHASE3B.md`・HANDOFF・decisions・REWRITE-PLAN 4.1。SPEC は動きを変えないので直さない | 数と未了 | — |
| **CR②** | — | change-reviewer: push の前に 3b 全体 | — |

- モデル: 手順 3・4 と F2 の後の直しは Opus（並行処理）、ほかは Sonnet
- 各手順の終わりに `cargo test`・clippy・`golden check`・Kotlin の試験を流す

## 6. スレッドと錠（F2 で審査）

- スレッド（どれも `Weak<Host>` を持つ）: 録音（cpal の Stream を持つ。`!Send` なのでここから出さない）／送り（輪のバッファ → 1600 標本 → `voice_event(Audio)`）／認識の作業 1 本（順に処理。モデルを持ち、落とすのもここ）／途中の文字（600ms ごと）／host の予約 1 本／効果音 1 本
- 錠の順は「host の錠 → 音のバッファの錠（`trim` と snapshot）」と「host の錠 → 指示の channel」。逆向きは作らない。送りスレッドはバッファの錠を放してから host の錠を取る。認識の作業はモデルの錠を放してから届ける。届けるのは仕事の最後の動作（3a の A5 と同じ）
- 錠の中でスレッドの終わりを待たない（join しない）。Kotlin の `close()` は錠の中で録音スレッドを最大 500ms 待つ（`DesktopVoice.kt` 140-150 行目）が、写さない
- 録音の始めだけ錠の中で「開けたか」を最大 1 秒待つ（Kotlin は錠の中で `open`。85 行目）。代案は「後から開けなかったと知らせる」（`start` は true を返し、出来事の列が Kotlin と変わる）。どちらにするかは F2 で決める
- 中断: 認識は止めない。`generation`・`seq` は Kotlin のまま（`TreeMap` の代わりに `BTreeMap`）。古い世代の区切りを走らせず `None` として届け番号の順を保つ案は 3b では入れない
- 終わり方: `Host::close` は録音の停止・作業スレッドの閉じた印を立て、1 秒まで待つ。時間切れなら放置（使っているモデルを別スレッドから free しない）。Drop は印だけで待たない。close の後の `voice_event` は捨てる
- **V1**: `VoiceService`・`Scheduler` は host の錠の中で呼ばれる。待たない（channel に積むか短い錠だけ）、呼び返さない。結果は必ず `VoiceEvent`（`Audio{rec,chunk}`・`Partial{rec,text}`・`HoldText{rec,text}`・`Segment{seq,text}`・`Timer{token}`）として後から `Host::voice_event` に入れる（Rust の錠は再入しない。偽物も同じ）
- **V2**: 送り手は `Weak<dyn VoiceSink>`（3a の R7 と同じく輪にしない）。`listening`（錠の外の `AtomicU32`）の確かめは送り手ごとに書かず、`Host::voice_event` の入口が `Audio` のとき錠を取る前に行う（違えば錠を取らず捨てる。Kotlin の `@Volatile listening`）。golden も本物の送りスレッドも同じ入口を通る
- **V3**: Kotlin で `stop` のあとに読む `downAt` は結果が届いた時の値を使う（新しい回が始まっていれば新しい回の値）。このくせも写し、decisions に書く（判断 (c)）

### F2（Fable 審査、2026-12-01）で足した決まり
- **録音の始め（問 2 の決定）**: 錠の中で「開けたか」を最大 1 秒待つ案にする（後から知らせる案は `voicestate hold`・`schedule 300` が先に出て golden の `mic` と 86 場面の意味が変わり、`down_at` もマイクが開く前に数え始める）。条件は V5・V6
- **V4（答えは必ず 1 回）**: `recognize(seq)` には `Segment{seq}` を、`stop(rec)` には `HoldText{rec}` を、成功・失敗・モデルなし・録音していない・panic のどれでも、ちょうど 1 回、**必ず別のスレッドから**返す（その場で `voice_event` を呼ぶと錠の再入で固まる）。仕事ごとに「未回答のまま抜けたら None を届ける」ガードと `catch_unwind`。close の後だけは返さなくてよい。返らないと `next_deliver` の順待ちで以後の区切りが全部詰まる
- **V5（開くのを待つ時間切れの競り）**: 回ごとに状態（Opening / Opened / Abandoned）を CAS で決める。host は時間切れで Opening→Abandoned、録音スレッドは開けたら Opening→Opened。負けた録音スレッドはその場で Stream を落とす。保険に `active_rec: AtomicU32`（0 は録音なし。`start` 成功で入れ、`stop`・`cancel`・`halt` で 0）を置き、送りスレッドは塊ごとに比べて違えば「閉じろ」を積む。前の回の Opening が返っていない間の `start` は待たずに false
- **V6（録音のスレッドは host を呼ばない）**: 録音スレッドと cpal の呼び返しは host（`voice_event`・host の錠を取る記録の口）を一切呼ばない。記録は engine.log へ直に。指示の channel は順に処理する（前の回の Stream を落とす時間も次の 1 秒に入る）
- **V7（モデルの持ち方）**: 日本語の途中の文字（ReazonSpeech）は途中の文字のスレッド 1 本が持ち、落とすのもそこ。確定のモデルは `Mutex<Slots>` に入れ、読み込み・差し替え・5 分後の解放は作業スレッドだけがこの錠の中で行う。途中の文字のスレッド（英語は確定のモデルを使う）は「錠を取り、今あれば使い、無ければ飛ばす」だけ（読み込まない・取り出さない）。モデルを free するのはモデルの錠を持っている時だけ、close の時間切れでは free せず漏らす。**モデルの錠は host の錠の中で取らない**（`model_name` は設定の値だけを読む）。5 分の解放は「最後の仕事から 5 分、かつ `active_rec == 0`」のときだけ（Kotlin は録音中にも解放しうる。写さない）
- **V8（回ごとの音）**: 回ごとに `Arc<Rec>`（rec・輪・ためた音・最後の途中の文字・状態）を作る。`stop(rec)` は指示を積むだけで、送りスレッドが輪を最後まで（端数も）汲み、ためた音を作業スレッドへ渡す。ためた音への追記は送りスレッドだけ、「追記 → `voice_event(Audio)`」の順（`trim(keep)` が区切りの判定と同じ窓を指すため）
- **V9（終わり方）**: `Host::close` は錠の中で閉じた印を立ててすぐ放し、`voice_event` は錠を取った後にもう一度印を見る（済。手順 3 の後の直し）。kanade-server が DesktopVoice の取っ手を別に持ち、「`Host::close` → `voice.close(残り時間)`」の順、締め切りは合わせて 1 秒。`voice.close` は `active_rec=0`・録音スレッドへ「閉じろ」・各スレッドへ閉じた印を出して待ち、時間切れなら放置。VoiceService・Scheduler・EarconSink の **Drop は印と channel を落とすだけで join しない**（最後の `Arc<Host>` が裏のスレッドの上で落ちうるため）。`set_voice` は起動時に 1 回だけ（差し替えると古い回の `Segment{seq:0}` が新しい回の seq 0 に当たる）。設定は取っ手で替える。終了時に FFI の中のスレッドで落ちるなら、記録を流した後に `_exit`
- **V10（細かい決め）**: 本物の Scheduler の `cancel` は表から消すだけ（発火中の呼び返しを待たない）。予約スレッドは表の錠を放してから `voice_event`。錠の順に「host → 予約の表」を足す。効果音の口は channel に積むだけ（mac の `defaults read` は鳴らすスレッドで）。途中の文字の 600ms は `recv_timeout` で待ち閉じた印ですぐ抜ける。送りスレッドは `listening != rec` の間、塊を作る前に捨ててよい。録音の途中で機器が消えたら（読み込みが panic したときも）記録して録音を閉じ、送りスレッドが `Lost` を host へ知らせて表示を off に戻す（押している間は捨てる・聞き続けるモードはためた音まで文字にする。SPEC 8-16）。片付けた後に届く `Finish{deliver}` には空の答えを返す（V4）。`AudioInput` は「開く（待つ・失敗しうる）→ 塊を出す → 閉じる」だけにし、回のバッファ・2 分の上限（頭の 2 分を残す）・送りスレッドは cpal に依らない側に置く（試験と `KANADE_VOICE_STREAM_WAV` が cpal なしで動くように）
- 手順 4 の試験に足す: 開くのに 0ms・900ms・1100ms・返らない偽の `AudioInput`（「Off なら必ず閉じている」）、panic する回を混ぜた偽の Recognizer（V4）、close の直前に積んだ出来事が close の後に届かない（V9）

`VoiceService` の形:
```rust
pub trait VoiceService: Send {
    fn start(&mut self, english: bool, rec: u32) -> bool;   // 塊・途中の文字は rec を付けて VoiceSink へ
    fn stop(&mut self, rec: u32);                            // 結果は後で VoiceEvent::HoldText
    fn cancel(&mut self); fn halt(&mut self);
    fn trim(&mut self, keep_samples: usize);
    fn recognize(&mut self, seq: u32, pcm: Vec<f32>, english: bool); // 結果は後で VoiceEvent::Segment
    fn model_name(&self, english: bool) -> String;
}
pub trait Scheduler: Send { fn schedule(&mut self, ms: i64, token: u64); fn cancel(&mut self, token: u64); }
```

## 7. クレートの中身

| クレート | 中身（Kotlin の対応） | 依存 |
|---|---|---|
| kanade-voice | `endpointer`（VoiceEndpointer）、`segmenter`（ContinuousSegmenter）、`pause`（PauseSplitter・`is_candidate`）、`commands`（VoiceCommand）、`spoken`（SpokenPunctuation。UTF-16 で扱う）、`fillers`（手で書く。デスクトップでは使っていないので取り付けない）、`earcon`（`pcm(kind, rate)`。48k なら Kotlin と同じ）、`catalog`（VoiceFinal の一覧・`is_ready`・`tidy`・`is_silent`・幻聴の表）、`session`、`ui`（表示の文。日英） | kanade-engine（型だけ）・kanade-text |
| kanade-asr | `sherpa`（`OfflineRecognizer`: transducer・nemo_ctc・nemo_transducer・sense_voice。前後 0.5 秒の無音を足し `tidy`）、`sherpa_sys`（bindgen、commit）、`whisper`（`kw_*`） | libloading・kanade-voice |
| kanade-audio | `mic`（録音スレッドが Stream を持つ。輪のバッファ・1600 標本の塊・16k モノラル f32 へ変換・2 分の上限）、`player`（機器の標本化周波数で合成。mac は `defaults read -g com.apple.sound.uiaudio.enabled` を 10 秒ごとに見る）、`resample` | cpal（feature `audio`） |
| kanade-server | `voice.rs`（作業スレッド 1 本・モデルを言語ごとに 1 つ・5 分使わなければ放す・途中の文字は 600ms ごと後ろ 30 秒・同じモデルを順に使う錠・話して入れる記号・`KANADE_VOICE_STREAM_WAV`・`KANADE_VOICE_WAV`）、`main.rs` の `voice` CLI、`app.rs` の設定の取り付け、`resources.rs` のライブラリの場所（`KANADE_SHERPA_LIB`・`KANADE_WHISPER_LIB`、既定は zenz の隣） | 上の全部 |

## 8. 不確かな点

### 確かめていない前提
- JNI の jar と C API の配布物の onnxruntime の版差（probe の 2 wav では差なし。長い声・他モデルで手順 1 で見る）
- bindgen の構造体が配布物の `.so`・`.dylib` と合うか（版の確かめで守る。Windows の `.dll` は手元に無い）
- cpal の録音が mac で Kanade.app の子のプロセスに TCC の許可を受けるか／許可の窓のあいだ Stream の作成が待たされるか（手順 6。本人が要る）
- この PC に録音の機器が無い（Linux の本物のマイクは cramgent）。ALSA の開発用ファイルは sudo なしで `dnf download alsa-lib-devel` と `rpm2cpio` で `.cache` に展開し `PKG_CONFIG_PATH` を通す。無理なら podman
- mac の CoreAudio の入力が 16k を直に出せるか。出せなければ変換の質が精度に効く（rubato か自作か。rubato のライセンスは未確認）
- Kotlin の `Ui.english` を場面ごとに替えても他の試験へ漏れないか（@Volatile の大域の値）
- parakeet-ja・sensevoice・parakeet-en は `ssh mac` の engine/data にある見込み（未確認）
- Windows（WASAPI・`kanade_whisper.dll` の `kw_*`・sherpa の win-x64）はコードだけになる。3a の未了と一緒に to-fu で

### 読んでいない範囲
`InputEngine.kt` の `logVoice` の本体／`Golden.kt`・`GoldenHost.kt`・`FakeDll.kt` の本体／`EngineHostTest` の音声 2 試験の全文／Rust の `jobs.rs` の 70 行目以降・`golden_host.rs` の 60 行目以降・`kanade-settings/src/ui.rs`／`mac/ime`・`linux/fcitx5` の `voicestate`・`indicator` の扱い／`docs/CONTINUOUS-PC.md`・SPEC の 8 章／whisper.cpp と sherpa の Windows の組み方／Kotlin の `Ui.t` と Rust の `ui` の文が同じか

### 本人に決めてほしいこと（どれも仮決定で進めてよく、戻せる。仮決定は推し）
- (a) `audio` の feature は既定でオフ、配布の組み立てで付ける／既定でオン
- (b) 認識は止めず世代で捨てる（Kotlin と同じ）／古い世代の区切りは走らせない
- (c) Kotlin のくせ（長押しの結果が届いた時の `downAt`）を写す／直して違いを記録
- (d) `.cache/voice-commands*.wav` は commit しない（声の主が本人なら個人の内容）
- (e) parakeet などの照らしは `ssh mac` の手元のモデル／この PC に落とす
- (f) 効果音は標本ごとの差 1 以内で合格／ビットで一致
- (g) 手順 6 で mac の engine を一時的に包みに替える（本人が Mac の前にいる時だけ。3a の仮決定 (c) と同じ）
- (h) この PC に ALSA の開発用ファイルを `.cache` に展開する（消せば戻る）／組むのは podman の中だけ
- (j) 長押しの答えが届いたとき、Kotlin は `activate` せずに `engine.commitAll()` を呼び、その命令を録音を始めたつなぎへ送る（別のアプリで打っている途中なら打ちかけの文字が移る）。仮決定は写して decisions に書く（(c) と同じ。直すなら Kotlin と Rust を同時に直して録り直す）
- (i) 言いよどみはデスクトップに取り付けない（Kotlin のデスクトップも使っていない）／設定を足して使う
