# Rust フェーズ 3a（kanade-host・デスクトップの入力）の設計案

2026-11-30、design-planner（Opus）の案。手順 0〜2 は実装済み（今の状態は docs/RUST-PHASE3A.md）。 前提: `docs/REWRITE-PLAN.md`（4.1〜4.4・5.3〜5.5）、`docs/RUST-PHASE2-DESIGN.md`（8 章が優先）、`docs/RUST-PHASE2.md`、`docs/GOLDEN.md`、`docs/WINDOWS-PROTOCOL.md`。関門A までの Kotlin の記録が正。Rust は実験で、戻すのは配布物を戻すだけ（フロントは変えない。計画 4.4 の案 A）。

## 1. 推す形（要約）

| 決めること | 推し |
|---|---|
| クレート | **kanade-log**（書き手と JSON）・**kanade-settings**（設定のファイル）・**kanade-host**（lib。Protocol・WinKeyMapper・EngineHost・並べ替えの作業）・**kanade-server**（bin。ソケット・起動・engine.log・DesktopApp の役・CLI）。計画 4.1 から EngineHost・WinKeyMapper を server から host へ移す（kanade-tool の golden が使うため。bin は依存にできない） |
| 3a / 3b の線 | 3a: 音声なし（Kotlin の `voice == null` と同じ動き）。3b: kanade-voice・VoiceSession・cpal・効果音・sherpa/whisper の C の口・`voice` 行・F12 |
| 錠 | Kotlin と同じ「host の錠 1 つ」（`Mutex<HostState>`。エンジンもこの中）。答えは**作業のスレッドが錠を取って** `on_reranked`／`on_predictions_ranked` を呼ぶ。行為者の形（1 本のエンジンのスレッドへ全部を送る）は採らない |
| 並べ替えの作業 | 専用の作業スレッド 1 本（モデルを独り占め）＋**種類ごとに 1 つの受け箱（最新だけ残す）**。並べ替え（文・文節）を予測より先に取る。新しい並べ替えの依頼は走っている仕事を止める（種類を問わない。Kotlin と同じ）。新しい予測は走っている予測だけ止める |
| 中断 | 「世代の数を上げてから cancel」（host）と「`clear_cancel` してから世代を読む」（作業）の順で、取りこぼしも空振りも起きないようにする（4 章）。`Interrupted`・`Failed` はどちらも答えなし |
| プロトコル | `protocol.rs` に Kotlin の `Protocol`＋Java の `readLine` の区切り（`\n`・`\r`・`\r\n`）と UTF-8 の扱いを写す。送りはつなぎごとの書き手のスレッド（host の錠の中で socket に書かない） |
| golden の host 層 | Rust は `send` を素の `Host::on_line` に流し、全つなぎに届いた行を `out`、依頼を `req` と比べる。**答えのステップ `{"op":"rerank"|"predRank"}` と、EngineHostTest の流れを host の場面にしたもの**を Kotlin で先に録る。答えは作業のスレッドと同じ「届ける関数」を直に呼ぶ |
| 入力の記録 | kanade-log に `InputLogWriter` と `JsonLine` を 1:1 で写す（JSON は手書きでバイト一致）。host は**エンジンを呼ぶ口を 1 つの関数に集め、呼ぶたびに `drain_events()` を書き手へ渡す** |
| 宿題 (5) | sherpa-onnx の C API: この PC と `ssh mac` で、版を固定した共有ライブラリを取り ReazonSpeech の wav を Kotlin と照らす（3a の脇。本人不要）。cpal のマイク: 本人が Mac の前にいる時に、IME の子として起きる試しの道具で確かめる（3b の頭。3a を止めない） |
| 宿題 (6) | 偽のネイティブで順の決まりを数万回、本物の zenz で中断の繰り返し（`kanade-tool zenz-stress`）。手順 2 |
| Fable 審査点 | **1 つ**: 手順 2 の前に「作業・中断・錠の決まり（4 章）と答えのステップの形（5 章）」 |

規模: 新しいクレート 4、kanade-engine（`DictSource` の差し替えを `&self` に）・kanade-text（UTF-16→UTF-8 の関数を移す）・kanade-tool に追加。Kotlin は desktop の 4〜6 ファイル（Golden・GoldenSeeds・EngineHost の届ける関数の切り出し・記録の口）と core の試験 1。手順 7（0〜6）。不確かさが大きいのは手順 4（Windows の AF_UNIX）と手順 2（中断の後の KV の作り直しで点数の下の桁が変わるか）。

## 2. クレート

| クレート | 中身（Kotlin の対応） | 依存 | 3a で作るか |
|---|---|---|---|
| kanade-log | `InputLogWriter`（待ち行列 4096・256 件か 2 秒でまとめて書く・あふれは数えて `dropped`・日ごとの `YYYY-MM-DD.jsonl`・頭の `start`・古い日と容量の刈り込み（今日は消さない）・1 日 20MB で止める・0600/0700・`clear_all`・`stats`・`tail`・`close` は 1 秒待って flush）、`JsonLine`（` `・` `・制御文字を `\u%04x`、片割れの代用対は `?`） | kanade-engine（`InputEvent`）、kanade-text、時刻帯の crate 1 つ（下） | 作る |
| kanade-settings | `DesktopSettings`（全キー。声の設定も読むだけは 3a で）、Java の `Properties.load` の写し（読む側）、`saveSettings` の文、`user_dictionary.txt`・`snippets.txt`・`learning.txt` の読み書き（一時ファイル→置き換え）、`version()`、`import_android`・`export_android`（JSON） | serde_json | 作る（手順 5） |
| kanade-host | `protocol`（encode・decode・行の区切り・Mods）、`winkey`（`WinKeyMapper`・`WinKey`・`WinToggle`・`KeyStyle`・VK）、`host`（`EngineHost`。`Client` trait、`HostState`、`reply`・`encode`、`fields`・`active`・`esc_taken`・fcitx のつなぎ・`voicekeys`）、`worker`（受け箱・作業のスレッド・`RerankService` trait・`ZenzService`）、`clock`（壁時計 ms を差し替えられる） | kanade-engine・kanade-lm・kanade-log | 作る（音声の口は空で置く） |
| kanade-server（bin `kanade-engine`） | `SocketServer`（受けのスレッド・つなぎごとに読みと書きのスレッド・`is_alive`・古いソケットを消す・Windows の icacls）、`Main`（`serve`・`type`・`send`・`zenz`・`import-android`）、`DesktopResources`（辞書・zenz の場所）、`DesktopApp`（設定を 2 秒ごとに見て錠の中で入れる・30 秒ごとと終わりに保存・admin・menu・入力の記録の付け外し）、engine.log（1MB で捨てる） | 上の全部 | 作る（`voice` の CLI と録音は 3b） |
| kanade-voice | 区切りの判定・VoiceSession・声のコマンド・効果音・認識の trait | — | 3b |

- 時刻帯: 日の区切りは Java の `ZoneId.systemDefault()` と同じでなければならない。`jiff`（MIT/Unlicense。Windows の時刻帯も読む）を推す。`chrono`＋`iana-time-zone` でもよい。cargo-deny の一覧に足す
- `utf16_to_utf8_java`（片割れ→`?`）は kanade-lm から kanade-text へ移し、lm・log・host が共有する（ソケットへ書く文字もこれで UTF-8 にする。Kotlin の `toByteArray(UTF_8)` と同じ）
- kanade-engine の `DictSource::set_user_dictionary`・`set_learning` は `&mut self` なので、エンジンと作業のスレッドが `Arc` で共有すると設定の読み直しで呼べない。**`&self`（中の `RwLock`・`Mutex` に書く）に変える**（`user` も `RwLock` へ）。engine 層の記録は変わらない（`cargo test` の 373 で確かめる）

## 3. host の形

```rust
pub trait Client: Send + Sync { fn id(&self) -> u32; fn send(&self, lines: Vec<String>); } // 行の末尾の \n は送る側
pub struct Host { st: Mutex<HostState>, jobs: Arc<Jobs>, writer: Mutex<Option<Arc<InputLogWriter>>>, /* on_menu, on_admin, clock */ }
struct HostState { engine: Engine, mapper: WinKeyMapper, active: Option<Arc<dyn Client>>, fields: HashMap<u32, LogField>,
                   fcitx: Vec<Arc<dyn Client>>, esc_taken: bool, start_mode, voice_keys, mac_switch_keys, remote_apps, limited_apps }
impl Host {
  pub fn on_line(&self, c: &Arc<dyn Client>, line: &str);   // Kotlin の onLine。admin・menu だけ別のスレッド
  pub fn disconnected(&self, c: &Arc<dyn Client>);
  pub fn locked<T>(&self, f: impl FnOnce(&mut HostState) -> T) -> T; // 設定の読み直し（DesktopApp）
  pub(crate) fn deliver_reranked(&self, id: i64, ranked: Vec<U16String>);        // 作業のスレッドと golden が呼ぶ
  pub(crate) fn deliver_predictions(&self, id: i64, ranked: Vec<U16String>);
}
```

- **エンジンを呼ぶのは `HostState::call(|e| …)` の 1 か所だけ**。中で `now_ms` を時計から取り、呼んだ後に `drain_events()` を書き手へ（`record` は待たない）、依頼の命令を受け箱へ（Kotlin の `run`）、golden の記録の口（依頼の知らせ）へ。漏れを型で防ぐため `engine` の欄は `HostState` の外から触れない
- 錠は再入しない（Kotlin の `synchronized` は再入する）。公開の関数が 1 回だけ取り、中の関数は `&mut HostState` を受ける。3b の VoiceSession も `&mut HostState` を受ける形にする。ただし VoiceSession を `HostState` の欄に置くと `st.voice.down(&mut st)` が二重借用になる（審査 C2）。3b で「`Option<VoiceSession>` を take して呼び戻す」か「エンジンの部分と音声の部分を別の構造体に分けて同じ錠に入れる」かを決める。音声の差し込み口（`voicePending` の 5 か所・focus の `blur`・`disconnected`・test と key の先頭）は、手順 2 のついでに「命令に後付けする口（今は何も足さない関数）」を 1 つ通しておく
- 錠の順: host の錠 → 受け箱の錠 → CancelHandle の錠。作業のスレッドは受け箱の錠を放してから host の錠を取る。辞書の錠（`DictSource` の `RwLock`・`Mutex`）は、作業のスレッドが `convert_with_prefix` で取るが host の錠を持たずに取るので、輪にならない
- 送りは `Client::send` がつなぎごとの書き手の待ち行列に積むだけ（錠の中で積むので、キーの返事と id 0 の行の順は Kotlin より固い。Kotlin は key・test の返事を錠の外で送る）。書けなくなったつなぎは切る（Kotlin は錠を持ったまま書くので、固まったつなぎが全体を止めうる。それは写さない）
- `test` 行の `mapper.onKeyDown` で状態を進める癖、`ctx` は入力中なら捨てる、`select` は変換中で相手が `active` のときだけ、`focus` の始めのモード（`logBy="focus"`）、別のつなぎから来たら reset、`bye`／切断で reset、`menu`・`admin` は別のスレッド（`admin` の返事 `admin id 1|0 文`）。Kotlin の `onLine` を上から写す

## 4. 並べ替えの作業と中断の決まり（宿題 (6)）

### Kotlin の今の動き（`EngineHost.kt` 398-423、`ZenzReranker.kt`、`Reranker.kt` 92・107・118-122、`zenz_bridge.cpp` 53・73・88、`zenz_core.cpp` 67-71）
1. 並べ替えの依頼ごとに切符を +1 し、`cancel()`（旗を上げる）してから FIFO の 1 本のスレッドへ積む。始めるとき切符が最新でなければ飛ばす
2. 予測の並べ替えには切符が無く、積んだものは全部走る。止めない。ただし後から来た並べ替えの `cancel()` で巻き添えに止まる
3. JNI は**呼ぶたびに**旗を下ろす。だから旗が上がったのがネイティブの呼び出しの合間（辞書を引いている間など）だと、次の呼び出しが旗を消して仕事は最後まで走る。`generate` の中で止まると null を返して `score` に進み、`score` が旗を消して最後まで走る
4. 止まったネイティブの呼び出しは KV を捨てる（`reset_cache`）。次の仕事は文脈を頭から作り直す
5. 答えが null なら何も届けない。届けるときは錠を取り、そのときの `active` へ id 0 で送る。古い id はエンジンが捨てる（正しさはこの id の確かめが守っていて、中断は速さのためだけ）

### Rust の決まり（R1〜R7）
- R1 受け箱は `rerank: Option<Job>`・`predict: Option<Job>` と世代の数 `gen: AtomicU64`（種類ごと）。積むと前のものを捨てて上書き（来ても走らなかった古い依頼は走らせない。Kotlin の 1 の切符を予測にも広げたもの）
- R2 host（錠の中）: 受け箱に積む → `gen` を +1（SeqCst）→ 走っている仕事が止める対象なら `cancel()`。止める対象: 新しい並べ替えはどの仕事も、新しい予測は予測だけ
- R3 作業のスレッド: 取り出す（並べ替えを先に）→ `clear_cancel()` → **その後で** `gen` を読み、取り出した仕事の世代でなければ捨てる → 走らせる。R2 の cancel が `clear_cancel` より前なら世代の確かめで捨て、後なら旗が残って止まる。どちらでも新しい依頼の後に古い仕事が最後まで走ることは無い。**実装で足した（2026-11-30 手順 2）**: 予測の仕事は、取り出した後に並べ替えの世代が進んでいても捨てる（R2 で止める対象なので、cancel の間合いで結果を変えない）。仕事が終わったら届ける前に「走っている種類」を空に戻す（A5 の旗が立たない）
- R4 `Interrupted` は `?` で仕事全体を抜ける（Kotlin の 3 の「合間の cancel を取りこぼす」「generate の中断の後も走る」は写さない。どちらも答えは古い id でエンジンが捨てるので、届く行は変わらない）。`Failed` も答えなし、engine.log に 1 行（続けて同じなら数だけ）
- R5 届けるのは `deliver_*`（錠を取る → `active` が無ければ捨てる → `on_reranked(id, ranked, now)` → 依頼が出ればまた受け箱へ → 記録を流す → `active` へ id 0）。世代は届ける前には見ない（Kotlin と同じく、id の確かめはエンジンに任せる）
- R2 の補足（審査 A1）: **cancel は受け箱の錠を持ったまま呼ぶ**。host 側の「積む・gen+1・走っている種類を読む・cancel」と、作業側の「取り出す・走っている種類を書く」は同じ受け箱の錠の中。外で cancel すると、J2 を取り出して走り始めた後に遅れて届いた cancel が最新の仕事を止め、答えが永久に来ない。錠の順（受け箱→CancelHandle）は変わらない（cancel は旗を立てるだけで短い）
- R5 の補足（審査 A5）: `deliver_*` は仕事の**最後の動作**にする（deliver が出した依頼の push が「走っている自分の仕事」に旗を立てる。次の取り出しの `clear_cancel` で消えるので今は無害だが、届けた後にモデルを使う仕事を足さない）
- R6 の補足（審査 A4）: 開いた後の順は「開く → 取っ手（CancelHandle）を受け箱の錠の中で置く → `clear_cancel` → 世代を読む」。開けなければ受け箱を `enabled=false` に戻して積むのもやめる
- R6 モデルは最初の仕事のときに作業のスレッドで開く（Kotlin と同じく起動を遅くしない）。開けなければ以後は答えなし。開いたら `CancelHandle` を受け箱の横に置く（host はそれで止める）。スレッド数は `min(2, CPU 数)`、`KANADE_ZENZ_THREADS` で替えられる
- R7 終わり（Fable 審査 A2・A3 で改訂）: **明示の `close()`**（Kotlin と同じ）。`close()` は host の錠を持たずに、閉じた印を**受け箱の錠の中で**立て（condvar で寝ている作業を起こす）→ cancel → 作業のスレッドの終わりを 1 秒まで待つ（std に時間切れつきの join が無いので終わりの知らせは channel か condvar）。**モデルは作業のスレッドが持ち、落とすのも作業のスレッドだけ**。時間切れなら待つのをやめて放っておく（使用中のモデルを別のスレッドから free しない。ライブラリは閉じないのと同じ考え）。`Host` の `Drop` は閉じた印と cancel だけで待たない。作業のスレッドは `Arc<Host>` を持たない（輪になって Drop が走らない）。`deliver_*` を呼ぶ口は作業の側へ `Weak` で渡し、upgrade した Arc を作業のスレッドで落とさない（落とすと Drop が作業のスレッド上で自分を待つ）か、`deliver` 用の小さな口（`Arc<dyn Deliver>`、Host の錠の外の殻）だけを渡す
- 確かめて直す（`zenz_mode=CORRECT`）の呼び返しは `|prefix| source.convert_with_prefix(&req.reading, prefix).map(|c| c.text())`。`source` は `Arc<DictSource>`（エンジンと同じもの）

### 中断の試験（手順 2 で作る）
1. 単体（`cargo test`、偽の `NativeLm`）: 旗を見ながら回る偽の `score`。host 役と作業役のスレッドで依頼と中断を 2 万回、乱数（種固定）の間合いで混ぜる。確かめ: (a) 最後の依頼は必ず最後まで走って届く、(b) 最新でない仕事が「最後まで走って届く」回数が 0、(c) 手が空いているときの cancel の後の仕事は止まらない、(d) 落としている最中の cancel で落ちない
2. 本物の zenz（`kanade-tool zenz-stress`。`KANADE_ZENZ_LIB`・`KANADE_ZENZ_MODEL`）: daily の 102 文を「依頼 → 0〜80ms の乱数の後に次の依頼」で流し、各文の最後の依頼だけ待つ。確かめ: (a) 固まらない（1 仕事 2 秒で失敗）、(b) 止めた仕事が部分の答えを返さない、(c) 止めた後の仕事の並びが、止めずに流した Rust の並び（`eval-zenzai` と同じ方式）と同じ文の数。1 位の違いは 2 文まで（関門と同じ物差し）で、違った文は書き出す。止めた回数・止まるまでの時間（cancel から戻るまで）の中央値と 95% も出す
3. Kotlin の側は変えない（JNI の旗の扱いはそのまま。基準値を動かさない）
4. 単体の追加（審査 B1。golden は受け箱を enable しないので作業側の経路を通らない）: 本物の `Host::on_line` から入って Client に届く行まで通し、(e) 種類ごとに正しい deliver が呼ばれ id が合う・`sentence` が依頼に載る、(f) deliver が出した依頼がまた走る、を確かめる。zenz-stress は「止めた予測の数」も出す（新しい並べ替えに巻き添えで止まった予測は Rust では消える。Kotlin は JNI が旗を消してたいてい走り切る）
5. 錠・Client（審査 A6）: `Client::send` は待たない・host を呼び返さない（`disconnected` は書き手のスレッドから）。手順 3・4 の書き手の試験に「send の中から disconnected を呼ばない」を入れる。つなぎの読み手は `catch_unwind` し、落ちても `disconnected` を呼ぶ（手順 4。Kotlin の `SocketServer` と同じ）。数に直せない欄の行を捨てたときは engine.log に 1 行出す（手順 4。いまは黙って無視）

## 5. golden の host 層（宿題 (3) の続き）

- Rust の流し方: 場面ごとに `Host`（偽の辞書・`settings`・`host` の欄・`snippets`、モデルなし、依頼の知らせを記録）を作り、`steps` の `send` を `client` の番号のつなぎから順に `on_line` へ。全つなぎに届いた行を届いた順に `out`、依頼を `req`（`{"kind","id","left","reading","candidates","right"}`・`predRank`）と比べる。Kotlin の `FakeDll` は写さない（GOLDEN.md の原則）
- **答えのステップ（新しい形。`v` は据え置き、op を足すだけ）**: `{"op":"rerank","id":3,"ranked":[…],"out":[…],"req":[…]}`・`{"op":"predRank",…}`。意味は「作業のスレッドがこの答えを出し終えた」。`deliver_*` を直に呼ぶ（世代の確かめは通らない。届いたものをエンジンがどう扱うかを比べる）。届け先は `active` なので、`out` は全つなぎの行で比べる（今の Kotlin の `Golden.Run` も全つなぎを 1 つの `out` に集めている）
- Kotlin の側: `EngineHost` の 405-409・417-421 行を `internal fun deliverReranked(id, ranked)`・`deliverPredictions` に切り出し、作業のスレッドもそれを呼ぶ（動きは変わらない）。`Golden.Step` に op を足し、`Golden.Run` が呼ぶ。既存の `seeds`・`fuzz` は録り直して 1 バイトも変わらないことを確かめる
- 足す場面（Kotlin で録る。`testdata/golden/host-special.jsonl`・`host-afuzz.jsonl`）:
  - EngineHostTest の流れのうち音声以外で、今の `seeds` に無いもの（全 21 の試験のうち音声 2・記録 5・Protocol の単体 1 を除いた約 13 から、seeds と重なるものを引く。PC/MAC の Ctrl・オン/オフのキー・右 Alt の組み合わせと離しだけ・ショートカット・幅・別のつなぎが取る・候補の窓とクリックの `select`・大文字の Shift・知らない命令・始めのモード）
  - 今の host の場面に無い行: `mode`・`select`（変換中・変換中でない・別のつなぎ）・`bye`（入力中）・`test`（前の版）・入力中の `ctx`・`commitall`・`reset`（相手でないつなぎ）・`hello … fcitx5`（`voicekeys` の行）・`field secret`
  - 答え: 最新・古い id・別のつなぎへ移った後・`active` が無い（`bye` の後）・文節の答え・予測の答え（`dict.predict`）
  - 答えを混ぜたでたらめな列（種固定、50 場面×40 操作。2 つのつなぎを行き来する）
  - 入力の記録（`"record":true`、各ステップに `log`）: EngineHostTest の `inputLog*` 4 つ（`field` が届くまで記録しない・secret・つなぎごと・`limited`）
- 手順 0 の確かめ: `:desktop:test` の GoldenTest が新しい場面を再生して一致。手順 1 の確かめ: `golden check` で host 層の未対応 0（再変換の 24 は別に数える）

## 6. 入力の記録の書き出し

- host: 設定の `input_log` がオンになったら `InputLogWriter` を作り（頭の `start` は `v`・`os`・`front:"desktop"`・`build`・`zenz`・`zenz_mode`・`live`）、錠の中で `engine.set_recording(true)`。オフにするときは錠の中で `flush_log(now)` → 流す → `set_recording(false)`、錠の外で `close()`。`clear-input-log` は書き手が無くても消す。保存の時（30 秒ごと）に `flush_log` と `writer.flush()`
- 書き手の作り: `Mutex<VecDeque<InputEvent>>`＋`Condvar`（4096 を超えたら捨てて数える。256 に達したら起こす。2 秒で起きる）。ファイルの操作は別の錠（`io`）。Kotlin の `queue.drainTo` と同じく、flush はその時の全部を取る
- JSON: `t`・`ev` を先に、欄は出来事の順（`Vec<(&str, LogValue)>`）。数は i64 だけ（浮動小数は無い）。文字は UTF-16 のまま見て逃がし、最後に片割れ→`?` で UTF-8
- 確かめ: (1) Kotlin の `InputLogWriterTest` 8 つを Rust に写す。(2) Kotlin に小さな書き出し（`engine-log.jsonl` の全出来事 570 を `InputEvent.toJson()` にした行、`testdata/golden/log-json.txt`。`U+2028`・制御文字・タブを含む手書きの出来事を足す）を作り、Rust の JSON とバイトで一致。(3) host の場面の `log`（5 章）

## 7. 宿題 (5) の試し

| 試し | 場所 | やり方 | 確かめ | 本人 |
|---|---|---|---|---|
| sherpa-onnx の C API | この PC（linux-x64）と `ssh mac`（osx-arm64）。Windows は to-fu（任意） | 1.13.8（今の jar と同じ版）の C API の共有ライブラリの配布物を取り、sha256 を固定（`.cache/sherpa-capi`）。`rust/crates/kanade-tool` の feature `sherpa-probe` に、libloading で `SherpaOnnxCreateOfflineRecognizer` などを開き ReazonSpeech で wav を文字にする小さな口 | Kotlin の `kanade-engine voice --reazon <wav>` と同じ文字。配布物の大きさ・依存（onnxruntime を同梱か）・mac の署名の要否を decisions に書く | 不要 |
| cpal のマイク（mac） | `ssh mac` で組み、Mac の画面の前で | 2 秒録って RMS を書く道具 `kanade-mic-probe`（cpal）を engine.entitlements（`audio-input` など）で署名。`~/Library/Application Support/Kanade/engine/bin/kanade-engine` を `.trash/` に退避し、「試しを裏で動かしてから本物を exec する」包みに一時的に替える。IME に engine を起こし直させる | 試しの子が TCC の許可を IME から受けて音を取れるか（RMS が 0 でない・許可の窓が出るか出ないか）。終わったら包みを戻し、戻したことを記録 | **要る**（話す・許可の窓）。3b の頭。3a を止めない |

- cpal の試しは ssh だけのセッションでは TCC の許可が付かないので、結果の代わりにならない（ssh で動かして「動いた」を合格にしない）

## 8. 手順

| # | 変える場所 | 中身 | 確かめ |
|---|---|---|---|
| 0 | Kotlin: `EngineHost.kt`（届ける関数）、`Golden.kt`（答えの op・`record`）、`GoldenSeeds.kt` か新しい `GoldenHost.kt`、`GoldenTest`、core の試験に `log-json` の書き出し、`docs/GOLDEN.md` | 5 章の場面と 6 章の書き出しを録る | `:core:test :desktop:test` が通る。既存の `seeds`・`fuzz`・engine の全ファイルが `git diff` で不変 |
| 1 | kanade-text（UTF の関数を移す）、kanade-engine（`DictSource` の `&self`）、新 kanade-host（protocol・winkey・host。受け箱は「積むだけ」の偽物）、kanade-tool `golden check` の host 層 | 作業のスレッド以外の host | host 層 126＋新しい場面が全件一致、engine 層 373 は不変。Protocol の単体（`\` で終わる行、知らない逃がし、`\r` の区切り、壊れた UTF-8）|
| **Fable** | — | 4 章（R1〜R7・錠の順・試験）と 5 章の答えのステップ | 直しを本文に反映してから 2 へ |
| 2 | kanade-host `worker`、kanade-tool `zenz-stress` | 4 章 | 4 章の単体の 4 つ、本物の zenz の (a)〜(c)。数を `docs/RUST-PHASE3A.md` に |
| 3 | 新 kanade-log、host の付け外し | 6 章 | 6 章の (1)〜(3) |
| 4 | 新 kanade-server | ソケット（Unix は std。Windows は `uds_windows` か `windows-sys` の Winsock の AF_UNIX）、つなぎごとの読み書きのスレッド、CLI（`serve`・`type`・`send`・`zenz`） | Kotlin の `FakeDll` をソケット越しに使う小さな道具（`dictool golden socket <sock>`: host 層の場面の `send` をソケットで流し `out` を比べる。2 秒待ちの経路を通るので遅い機械では待ちを延ばす）を Kotlin のエンジンと Rust のエンジンの両方に当てて一致。この PC で fcitx5 から 1 回つなぐ（Kotlin のエンジンを止めて Rust を同じソケットで起こす。戻すのは止めるだけ）|
| 5 | 新 kanade-settings、server の DesktopApp の役（設定の読み直し・保存・admin・menu・学習） | 2 章の表 | Kotlin の `DesktopStoreTest` 7 つの写し、Kotlin で録った設定の見本（読みにくい properties・書き出しの JSON・読み込みの結果）と一致。admin 4 つの単体 |
| 6 | `docs/RUST-PHASE3A.md`・HANDOFF・decisions・REWRITE-PLAN 4.1 の表 | 起動から最初のキーまでの時間と常駐のメモリを、この PC で Kotlin と比べる（関門B の物差しの下見）。1 キーの CPU 時間（0.15 秒に 1 キー 30 秒） | 数が文書にある |
| 脇 A | kanade-tool `sherpa-probe` | 7 章の 1 行目 | 7 章 |
| 脇 B | kanade-engine・kanade-convert | 再変換・`reading_of`・typo（`engine-reconv` 24、`typo-*.tsv`）。デスクトップの host は使わない（Android 向け）ので 3a の道と分ける。ファイルが重ならないので別のセッション（worktree）でよい | engine 層の未対応 0 |

- モデル: 手順 2 は Opus（並行処理）。ほかは Sonnet でよい
- 各手順の終わりに `cargo test`・clippy・Kotlin の試験。push は本人の確認の後

## 9. 試してやめた案

| 案 | やめた理由 |
|---|---|
| 行為者の形（エンジンを 1 本のスレッドが持ち、つなぎの読み手と作業はそこへ通知を送る） | 錠が要らず順が決まる良さはあるが、キーの返事が往復になり、Kotlin の `onLine` の形（錠の中で返事を作る）から大きく離れる。3b の VoiceSession（Kotlin は同じ錠を使う）も全部書き直しになる。golden は同期の `on_line` で流すので、どちらでも順は同じ |
| Kotlin どおりの FIFO（予測は切符なし・全部走る） | 速く打つと予測の仕事が溜まって全部走る（どれも古い id で捨てられる）。届く行は変わらない範囲の直しなので、受け箱へ |
| 呼ぶたびに旗を下ろす（Kotlin の JNI と同じ） | Phase 2 の 8 章 2 で C の口に採らないと決めた。合間の cancel を取りこぼす |
| 答えを届ける前に世代を見て捨てる | エンジンの id の確かめと二重になり、golden の答えのステップと作業のスレッドで届け方が分かれる |
| EngineHost・WinKeyMapper を server（bin）に置く（計画 4.1 のまま） | kanade-tool の golden が依存できない |
| kanade-host と log・settings を 1 つのクレートにまとめる | 書き手は Android（フェーズ 5）でも使う。settings はデスクトップだけ。依存の向きを分けたほうが戻しやすい |
| 書き手の JSON を serde_json で作る | 逃がし方（`U+2028`・制御文字）と欄の順が Kotlin とバイトで合わない。比べるのは解いた値でもよいが、手書きでも短い |
| 錠の中で socket に書く（Kotlin どおり） | 固まったつなぎ 1 つで全部が止まる。順は待ち行列でも保てる |
| 音声も 3a に入れる | cpal とマイクの許可が分からないまま host の土台が止まる。`voice == null` の Kotlin の動きが golden の基準なので、外しても一致は取れる |

## 10. 不確かな点・本人に決めてほしいこと

- Windows の AF_UNIX: Rust の std は Windows の AF_UNIX を持たない。`uds_windows` の保守の様子とライセンス、または `windows-sys` で手で書く。to-fu で確かめるまで分からない（手順 4。Linux で先に済ませ、Windows は手順 4 の終わりかフェーズ 4）
- 中断の後は KV を頭から作り直すので、止めずに流したときと点数の下の桁が変わりうる（llama.cpp の batch の分け方）。並びが変わる文がどれだけ出るかは試すまで分からない。2 文を超えたら、比べる相手を「止めた後と同じく KV を捨ててから流した並び」に替えるかを決める
- 時刻帯の crate（jiff か chrono）で、Java の `systemDefault()` と夏時間・Windows の時刻帯名まで同じになるか
- Java の `Properties.load` の細かい決まり（行の継ぎ・`\uXXXX`・`:` の区切り）を全部写すか。本人や設定の画面が書く形だけなら小さく済む。推し: 全部写す（見本で照らす）
- admin の返事の文（日英）は Kotlin の `Ui.t` の文をそのまま写す。設定の画面（windows/settings）が文を見て分岐していないかは読んでいない
- 予測の新しい依頼で走っている予測を止める（R2）のは Kotlin に無い動き。体感で困らないかは関門B で見る
- 読んでいない範囲: `VoiceSession.kt`・`DesktopVoice.kt`（3b）、`DesktopStore.kt` の import/export の本体、`FakeDll.kt` の後半、`WinKeyMapper.kt` の 40 行目以降、`linux/fcitx5`・`mac/ime` の再接続と待ち時間の作り、`windows/tsf` の 200ms の扱い、`InputEngine.kt` の記録の節、Rust の `golden.rs` の本体、`log.rs` の 300 行目以降
- 本人に決めてほしいこと（仮決定で進めてよいもの）: (a) 受け箱＋予測も止める（推し）か Kotlin どおりの FIFO か、(b) 脇 B（再変換・typo）を 3a の出口に入れるか（推し: 入れない。Android 向けなのでフェーズ 5 の前まででよい）、(c) cpal の試しのために Mac の engine を一時的に包みに替えてよいか（本人が Mac の前にいる時。戻せる）
