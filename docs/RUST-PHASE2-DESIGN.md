# Rust フェーズ 2（エンジンと zenz・関門A）の設計案

**この設計は Fable の審査（2026-11-27）を受けた。8 章の「審査での修正」が本文より優先する。**

2026-11-27、design-planner（Opus）の案。**まだ実装していない。** 最初の Fable 審査点「エンジンの API と状態の型」に出す案（4 章）。実装の経過は着手後に `docs/RUST-PHASE2.md` へ。
前提: `docs/REWRITE-PLAN.md`（4.2・4.3・5.2〜5.6）、`docs/GOLDEN.md`、`docs/RUST-PHASE1.md`。Rust は実験で、関門A（共通試験の一致と速さ）を越えたら本命。Meltype はクリーンルーム。

## 1. 推す形

- 状態の型は「2層＋排他な相の enum」（S-c）。Kotlin の欄の大半は、残り香も含めてそのまま写し、互いに排他な「相」だけを enum にする
- engine 層の記録は、Kotlin の `EngineHost` に記録の口（tap）を付けて、今の host 場面（seeds 25・fuzz 100）から作る。LM の答えを含む engine 専用の場面を足す
- zenz は `native/zenz_bridge.cpp` の中身を共通の関数に括り出し、JNI と `extern "C"` の両方から呼ぶ。Rust からは libloading で開き、同期の trait で使う
- 記録と再生は2段。① engine 層の場面に LM の答えを書く。② ネイティブとの境（score・verify・greedy の入出力）の生の値を記録して再生する

### 1.1 `Engine` の公開 API（kanade-engine）

```rust
pub struct Engine { session: Session, comp: Composition, phase: Phase, /* source, tables */ }
impl Engine {
  pub fn new(settings: EngineSettings, source: Box<dyn CandidateSource>, emoji: Arc<EmojiShortcodes>) -> Self;
  pub fn handle(&mut self, input: KeyInput, now_ms: u64) -> EngineResult;        // {commands, consumed}
  pub fn on_reranked(&mut self, id: u64, ranked: Vec<U16String>, now_ms: u64) -> Vec<ImeCommand>;
  pub fn on_predictions_ranked(&mut self, id: u64, ranked: Vec<U16String>, now_ms: u64) -> Vec<ImeCommand>;
  pub fn commit_all(&mut self, how: CommitHow, now_ms: u64) -> Vec<ImeCommand>;
  pub fn reset(&mut self, now_ms: u64);
  pub fn set_context(&mut self, left: U16String, right: U16String);  // 切り詰めは host（Kotlin の EngineHost と同じ）
  pub fn set_settings(&mut self, s: EngineSettings);                 // 並べ替えの覚えを捨てる
  pub fn clear_rerank_cache(&mut self); pub fn set_snippets(&mut self, s: Snippets);
  // 見るだけ: japanese, is_composing, is_converting, composing_text, composing_reading, composing_romaji, last_typed_char, left_context
  // 記録: set_log_field / set_log_source / set_log_by / flush_log(now) / log_voice(..) / drain_events() -> Vec<InputEvent>
  // 後回し（フェーズ 5 の前）: reconvert(selected) -> Option<Vec<ImeCommand>>, reading_of(text)
}
```

| 型 | 中身（Kotlin を 1:1 で写す） |
|---|---|
| `KeyInput` | `Text(u16)`（UTF-16 の1単位。代用対の片割れが来うる）、Backspace…Other の全 22 種、`SelectCandidate(i32)`（負も来る）、`SetJapanese(bool)`、`ConvertWidth(WidthTarget)`、`ReplaceLast{text, count: i32}`。日英混在で足せるよう `#[non_exhaustive]` |
| `ImeCommand` | `SetComposing{text, segment_lengths, focused, cursor}`（-1 の決まりもそのまま）、`Commit`、`ModeChanged`、`ShowCandidates{candidates, selected, anchor_offset, labels, prediction}`、`ReplaceBeforeCursor{expected, typed: u16, replacement}`、`HideCandidates`、`RequestRerank{id, left, reading, candidates, right, sentence}`、`RequestPredictionRank{id, left, items}` |
| 文字列 | UTF-16（`Vec<u16>`）。長さ・`take_last(40)`・文節の長さもすべて UTF-16 の単位 |
| 非同期 | Kotlin と同じ「id 付きの依頼を命令で出し、答えは `on_reranked(id, …)` で受ける」。エンジンはスレッドも LM も持たない。古い id は捨てる |
| 時計 | エンジンは持たない。変える呼び出しには `now_ms` を渡す（Kotlin の `clock()` は記録の欄だけで使われる）。共通試験は予約の `t`（無ければ 0） |
| 記録 | `ImeCommand` に混ぜず、エンジンの中の受け箱に積み `drain_events()` で取り出す（計画 4.2 の `Command::Log` は外す案）。`squash` やプロトコルの命令の並びを汚さない |
| `Unit.lang` | `KanaUnit{text, raw, auto_close, lang: Lang}`、`enum Lang{Ja, En, Auto}`。今は Ja だけで、出力には出さない |

### 1.2 状態の型

```rust
struct Session {      // 入力をまたいで続くもの
  japanese, settings, left_context, right_context, snippets, emoji_recent,
  request_id: u64, prediction_request_id: u64,        // 文と文節の並べ替えで同じ数を使う。値は req に出る
  rerank_cache: Lru<RerankKey, Vec<U16String>>,       // 64 件。引くと新しい側へ動く（LinkedHashMap の accessOrder=true）
  prediction_rank_cache: Lru<..>, prediction_window_shown: bool,   // reset でも消えない（Kotlin どおり）
  committed_readings / segment_readings: 挿入の順を保つ表,         // 再変換用。後回しでも欄だけ置く
  direct_typed, replaying_emoji, log: LogState }
struct Composition {  // 入力1回分。reset で消す。Kotlin の欄をそのまま持つ（空でも残り香を持ち続ける）
  units: Vec<KanaUnit>, caret, romaji_pending, width_base, last_width, show_reading,
  bracket_choice: Option<usize>,
  live: LiveConv { conversions, pinned, candidates, candidates_for: Option<U16String> },
  pending_rerank: Option<(u64, RerankKey)>, pending_prediction, predictions, prediction_selected, predictions_for,
  zenz_top, zenz_reading }
enum Phase {          // 排他な相
  Typing,                                    // Idle は「Typing かつ units と綴りの途中が空」という見方にする
  Converting { segs: NonEmpty<Seg>, focus: usize, seg_rerank: Option<SegRerank>, reconvert_original: Option<U16String> },
  Emoji { lead: U16String, query: U16String, matches: Vec<Match>, selected: usize },
}
```

| 約束 | 防ぎ方 |
|---|---|
| 変換中なら未確定がある（FuzzTest の約束） | 一部だけ型（`segs` は空でない列）。「変換中なら units も空でない」は列挙子の作り方の検査と debug_assert |
| 絵文字の名前を打っている間は、units・文節・括弧の選択が無い | `Phase::Emoji` は Composition を持たないので型で防げる（入るのは `is_composing==false` のときだけ） |
| 括弧を選んでいる間は変換中でない | 遷移で守る |
| 再変換の中は変換中 | 型で防げる（`reconvert_original` は Converting の欄） |
| 未確定がないなら `composing_text==""` | 防げない（Kotlin は Backspace で空にしても reset せず `candidates_for` などが残る）。Rust 版の FuzzTest で確かめる |

案の比べ方: S-a（enum なし）は一致は取りやすいが負債を返せない。S-b（全部を enum にして欄を捨てる）は、Backspace で読みを空にしても `reset()` を呼ばない・遅れて届いた並べ替えの答えが Idle の中で `SetComposing("", cursor=-1)` を出す・`predictionWindowShown` は reset を越えて残る、といった Kotlin の残り香の癖が消えて LM の答えを含む fuzz で一致しなくなるので採らない。S-c を推す。関門の後に Rust を正しい答えにしてから整える。

## 2. 手順（フェーズ 2）

各手順の確かめは「そこまでの場面が全件一致」。

| # | 変える場所 | 中身 | 確かめ方 |
|---|---|---|---|
| 0 | Kotlin: `desktop/Golden.kt`、`EngineHost.kt`（tap を8か所: key・commitall・ctx・reset・focus の始めのモード・mode・select・activate の reset）、新しい `GoldenEngine.kt`、`GoldenTest`、`docs/GOLDEN.md` | engine 層の記録を作る。(a) host の seeds と fuzz から、EngineHost が呼んだエンジンの呼び出しを記録して `engine-seeds/fuzz.jsonl`。(b) engine 専用の場面: LM の答えを遅らせる・順を入れ替える・古い id で返す、3-8 の 64 件と追い出し、文節の並べ替え、ReplaceLast、予測（`dict:{"kind":"fake","predict":true}`）。答えは Kotlin の種付き乱数で作り、場面に書く | `:desktop:test` で GoldenTest が engine 層を再生して一致。**Fable 審査はここで出す** |
| 1 | `rust/crates/kanade-engine`（types・source・FakeSource・cache）、`kanade-tool golden check`（serde_json） | 型、偽の辞書、場面の読み手 | 場面を読み、件数・未対応・飛ばしを出す |
| 2 | kanade-engine の compose・live・prediction、kanade-dict に LearningHistory・UserDictionary.parsePairs・Snippets | 入力中（ローマ字・カーソル・括弧・F6〜F10・ライブ変換・依頼・覚え・予測の窓）、直接入力、スニペット | 変換と絵文字を含まない場面が一致 |
| 3 | kanade-engine の convert | 変換中（文節・resize・文節の並べ替え・選ぶ・学習・ラベル）、`on_reranked` | seeds・fuzz の host から作った engine 場面が一致 |
| 4 | kanade-engine の emoji、kanade-dict の EmojiShortcodes（core の tsv を `include_bytes!`） | 絵文字の名前、replay・squash の入れ子 | engine 層の全件が一致（5.3 の1行目） |
| 5 | `native/zenz_bridge.cpp`（共通の関数を括り出す＋C の口。core・jni・capi に分けてもよい）、`native/CMakeLists.txt` | 3 章の C ABI | Kotlin の eval-zenzai の数が基準値と同じ（daily L=3 95・daily2 94）。Android の組み立て（arm64、x86_64）が通る |
| 6 | `rust/crates/kanade-lm`（trait、prompt、Reranker、ReplayModel、ZenzModel を libloading で）、dictool に `lm-record`、kanade-tool に `lm-check`・`eval-zenzai`・`eval-context` | 段②: ネイティブとの境の記録で再生して一致、そのあと本物の zenz | 5.3 の3行目・4行目 |
| 7 | kanade-tool `bench-engine` | engine の fuzz を流して1キーごとの時間、本物の zenz で直す L=3 の時間を測る。Kotlin と同じ PC で比べる | 5.3 の速さ（手元）。Fold 7・M1 は別に測る |
| 8（関門の外） | kanade-log の出来事を作る処理、`DictionaryCandidateSource`（typo と日付を除く）、`dict: system` の engine 場面 | 入力の記録の出来事と、本物の辞書での候補の組み立て | `log` の欄、本物の辞書の場面が一致 |

### 関門A に入れるもの・後回しにするもの
- 入れる: ローマ字・入力中・括弧・F6〜F10・ライブ変換・依頼・3-8 の覚え、変換中・学習（pinned）、絵文字・スニペット・直接入力、予測の窓の論理（`handle` のたびに付く）、ReplaceLast
- 外す: 入力の記録の出来事（口 `now_ms`・受け箱だけ先に、手順 8）、再変換・readingOf・remember（フェーズ 5 の前）、typoCorrections（既定オフ・フリック専用・同点の順が HashMap 依存）、日付の候補（host が日付を渡す形で、フェーズ 3）、DictionaryCandidateSource（手順 8）、タップ補正・グライド（Android に残す。見る口だけ用意）、音声・host・スレッド（フェーズ 3）

## 3. zenz のつなぎ

- C の口: `kz_abi_version()`、`kz_init(path,len,threads,n_ctx)->*kz`、`kz_free`、`kz_cancel`（どのスレッドからでも）、`kz_set_threads`、`kz_score(kz, prompt,len, cands**,lens*, n, float* out)->int`（0 成功・1 中断・負 失敗）、`kz_verify(..., kz_bytes* out)`、`kz_greedy(..., max_tokens, kz_bytes* out)`、`kz_bytes_free`。出力のバイト列はライブラリが確保。中身は今の JNI の本体を `score_impl` などの共通の関数に括り出して共有し、JNI の関数はそれを包むだけにする
- Rust の trait:

```rust
pub trait LanguageModel {
  fn score(&mut self, left: &[u16], reading: &[u16], cands: &[U16String], right: &[u16]) -> Result<Vec<f32>, Interrupted>;
  fn generate(&mut self, ...) -> Result<Option<U16String>, Interrupted>;
  fn score_readings(&mut self, left: &[u16], items: &[(U16String, U16String)]) -> Result<Option<Vec<f32>>, Interrupted>; // None は対応していない
  fn verify(&mut self, left, reading, cand, right) -> Result<U16String /* 空なら合格 */, Interrupted>;
  fn canceller(&self) -> CancelHandle; // Send+Sync。Arc で中身を持つので、free の後に cancel が走らない
}
```
- プロンプトの組み立て（ZenzModel.kt の `prompt`・`normalize`・`profilePart`、私用領域の印の文字）も Rust に写し、段②で確かめる
- 確かめて直す: `Reranker::rerank(&req, correct_limit, constrained: Option<&mut dyn FnMut(&[u16]) -> Option<U16String>>)`。フェーズ 2 では kanade-tool が `convert_with_prefix` を渡す。フェーズ 3 のため `convert_with_prefix` は `&self`（Send+Sync）のまま
- スレッドはフェーズ 2 では同期の口だけ。エンジンは LM を持たず、共通試験は答えを場面から入れる。「新しい依頼が古い依頼を止める」仕組みはフェーズ 3 の kanade-host

## 4. 共通試験の engine 層（GOLDEN.md の予約を具体化する案）

- `kanade-tool golden check` は `testdata/golden/*.jsonl` の全部を読み、`layer:host` は「未対応」として数え（合格に含めない）、`layer:engine` を流す
- 1ステップ = エンジンの呼び出し1回（`consumed` が呼び出しごとに出るため）:
```json
{"op":"key","k":"{SP}","t":0,"cmds":[{"c":"compose","text":"…","segs":[2,2],"focus":0,"cursor":-1},{"c":"rerank","id":3,"left":"","reading":"…","candidates":[…],"right":"","sentence":false}],"consumed":true}
{"op":"commitAll","how":"focus","cmds":[…]}  {"op":"reset"}  {"op":"ctx","left":"…","right":"…"}
{"op":"rerank","id":3,"ranked":[…],"cmds":[…]}  {"op":"predRank","id":2,"ranked":[…],"cmds":[…]}
```
- 依頼は `cmds` の中に置く（engine 層では依頼も命令の1つ）。GOLDEN.md で予約した `{"keys","cmds","req"}` から `req` を外す変更
- キーの書き方は INPUT-LOG の印（`keyToken`）に `{JA1}`・`{JA0}`・`{TOG}`・`{RL<n>:<text>}` を足す（今の `keyToken` は ReplaceLast と文字を区別できず、SetJapanese を書けないため）
- 偽の辞書に予測を足すときは `dict` の欄を足すだけ（`"predict":true`）。今の `fake` の意味は変えない
- 段②: dictool の `lm-record` が eval-zenzai の7方式を流しながら、ネイティブとの境（score・verify・greedy の入力のバイト列と出力。score は f32 のビット列を 16 進）を順に記録する。Rust の `ReplayModel` は入力で引き、引けなければ失敗（プロンプトの組み立ての違いを検出）。最後に、文ごと・方式ごとの1位を比べる

## 5. 一致が取りにくい所（Kotlin の実装の順に依存）

| 所 | 対策 |
|---|---|
| `requestId` の数え方（文と文節で同じ数。reset・stopConverting・refresh・文節の依頼で増える） | 増やす場所を同じに。値は `cmds` に出る |
| 覚え（LinkedHashMap の accessOrder。引くと新しい側へ。64 件・5000 件を超えたら古い方を捨てる） | LRU を写し、引いたら新しい側へ。3-8 の場面で確かめる |
| 挿入の順の表（`piecesOf`） | 順を保つ表（indexmap）。再変換を後回しにするなら影響なし |
| `distinct`・`sortedByDescending`（先に出たものを残す、同点は安定） | 安定な並べ替え、distinct は手で |
| 浮動小数（`ln(1f + i)` は double で計算して float、`Float.compareTo`、採点できない候補は -INFINITY） | `((1.0+i) as f64).ln() as f32`、比べ方は Java の `Float.compare` を写す（`total_cmp` は NaN が違う） |
| `mod`・Char の引き算 | `rem_euclid`、i32 |
| 入れ子（`replayEmoji` が `handleJapanese` を呼び直し、`squash` は最後の compose と rerank だけ残す。`handle` の最後に予測の窓の命令を足す） | 同じ再帰で書く |
| 本物の zenz（KV の使い回しが呼ぶ順に依存しうる） | 関門の基準は正解数（文ごとの違いは2文まで）。Kotlin と同じ順で呼ぶ |
| 絵文字の表 | core の tsv を埋め込む。変えたら両方を録り直す |

2回直しても分からないとき: ①違いを最小の場面に縮め root-cause-investigator に回す、②Kotlin の不具合なら Kotlin を先に直し SPEC と共通試験を同じ commit で録り直してから Rust を合わせる、③使う人に見えない実装順の偶然は `allowed.json` に理由付きで載せる、④関門の行に効く違いで理由が分からなければフェーズ 2 を止めて本人に報告（計画 5.6）。

## 6. Fable 審査点（作り始める前に）

1. 状態の型の境目（S-c）。残り香（Backspace で空にした後の古い答えが `SetComposing("")` を出す癖）を写すか、Kotlin を先に直すか
2. engine 層の記録の形（1 呼び出し 1 ステップ・op の種類、キーの書き方の拡張、`cmds` の JSON、`req` を外して `cmds` に入れる GOLDEN.md の変更、EngineHost の tap で作る方法、`dict` の `predict`）
3. 時刻と記録の口（`now_ms` を引数で渡す、記録は受け箱から `drain_events()`、計画の `Command::Log` を外す）
4. zenz の C ABI と Rust の trait（関数の一覧、出力バイト列の持ち主、版の確かめ、ソースの分け方、`Result<_, Interrupted>` と `Option` の使い分け、CancelHandle の寿命、フェーズ 2 は同期だけ、段②をネイティブとの境で記録する）

## 7. 本人に決めてほしいこと（推し）

- Kotlin の癖が不具合と分かったときの扱い: ★Kotlin を先に直して録り直す／allowed.json に載せる
- allowed.json の件数の上限: ★seeds 0 件、fuzz と engine 専用場面で数件まで
- 手順 8 を関門A の前に済ませるか: ★関門の外（フェーズ 2 の最後に回す）
- 関門A の速さの物差し: ★この PC で Kotlin 以下（直す L=3 の中央値、エンジンの1キーの時間）。Fold 7・M1 は別に測る

規模: Rust は新しいクレート 2（kanade-lm・kanade-engine。kanade-log は手順 8）と kanade-dict・kanade-tool への追加。Kotlin は 4〜5 ファイル。ネイティブは 1〜3 ファイル。手順 9。不確かさが大きいのは手順 0（記録の形）と手順 4（絵文字の入れ子）。

読んでいない範囲（設計者）: docs/WINDOWS-PROTOCOL.md、MIXED-INPUT の本文、INPUT-LOG.md、KanadeInputMethodService.kt、DictionaryCandidateSource.kt の本体、DateCandidates.kt、InputLogWriter.kt、UserDictionary.kt、CharWidth.kt、FakeDll.kt、WinKeyMapper.kt、GoldenTest、rust/crates/* のソース。


## 8. 審査での修正（Fable、2026-11-27。本文より優先）

方針（S-c、`req` を `cmds` に入れる、`now_ms` 引数、`drain_events()`、C ABI を共通関数から出す）は採る。作り始める前に次を直す。

1. **`Phase::Emoji` の間も Composition は生きていて書き換わる**（1.2 の「型で防げる」は誤り）。Kotlin では絵文字の名前を打っている最中に古い並べ替えの答えが届くと `candidates` を書き換え `SetComposing(":r", cursor=-1)` を出す（`InputEngine.kt` 851-866・369-371・1310-1316・1002-1006・1056-1059）。Composition は常に Engine の横に置き、`on_reranked`・`on_predictions_ranked` は相で分岐しない。表の「型で防げる」は「遷移で守る（入るのは `is_composing==false` のとき。ただし `live`・`pending_rerank`・`candidates_for` などの残り香は生きている）」に直す。手順 0(b) の場面に `a`→`{BS}`→`:`→`r`→答え、`a`→`{BS}`→日本語オフ→答え、の2つの列を名指しで入れる
2. **中断の旗を各ネイティブ呼び出しの頭で下ろす作りを C ABI にしない。** 共通関数（`score_impl` など）は旗を触らない。JNI の包みが今どおり `abort=false` にしてから呼ぶ（Kotlin の動き・基準値は変わらない）。C の口に `kz_clear_cancel(kz)` を足し、仕事の頭で 1 回だけ呼ぶ。`kz_score`・`kz_verify`・`kz_greedy` は旗を下ろさない。Rust の `Interrupted` は `?` で仕事全体を抜ける。C ABI の関数は 1 つ増える（`native/zenz_bridge.cpp` 181・264・311 行、`Reranker.kt` 118 行）
3. **片割れの代用対**: 左文脈の `takeLast(40)` が絵文字を割ると、Java の `encodeToByteArray()` は `?`（0x3F）、Rust の `from_utf16_lossy` は U+FFFD にする。kanade-lm に「UTF-16→UTF-8、片割れは 0x3F」の関数を置き、`from_utf16_lossy` は使わない。段② に「絵文字で終わる 40 単位超の左文脈」を 1 件足す（JVM が `?` にするかの確認を兼ねる）。engine 層は片割れが出る場面を書かない決まりのまま、「40 単位で割れたときの `left`」は Rust の単体試験で押さえる。`KeyInput::Text(u16)` に片割れを渡す経路は共通試験の外と明記
4. **`reconvert_original` は Composition に置く**（Converting の欄にしない。Kotlin では `reset()` でしか消えず、再変換→Backspace→Space→Esc で元の文字を Commit する。946・1262-1269・1158-1161・1172-1176 行）。`seg_rerank` は Converting の欄でよいが、焦点の移動や resize で古い `SegRerank` が残る癖（1246 行）は写す。表の「再変換の中は変換中」は型で防げない
5. **`Engine::new` の辞書は `Option<Arc<dyn CandidateSource + Send + Sync>>`**（辞書なし＝null の動きを表す。「空を返す辞書」とは動きが違う。1273・1204・1280 行）。`learn` は `&self`（中で錠）。フェーズ 3 で並べ替えのスレッドが同じ辞書の `convertWithPrefix` を呼べる。記録に `dict:{"kind":"none"}` の場面を足す
6. **engine 層の記録の形**: `op` で統一する（`{"op":"key","k":…}` と `{"op":"rerank","id":…,"ranked":…,"cmds":…}`。GOLDEN.md で予約した `{"keys","cmds","req"}`・`{"rerank":{…}}` を変更する。engine 層の記録はまだ無いので `v` は据え置き。host 層のフェーズ 3 の答えのステップも同じ `op` 形）。知らない `op` は「未対応」に数える。`{RL<n>:<text>}` は止め（`}` を逃がさず曖昧）、キーは単純な約 20 種だけ印（1 ステップに印 1 つ）にし、ReplaceLast は `{"op":"replaceLast","text":…,"count":1}`、モードは `{"op":"mode","on":true}`・`{"op":"toggle"}`、設定の差し替え `{"op":"settings",…}`・`{"op":"clearRerankCache"}`・`{"op":"snippets",…}` を `handle`/各口に流す。`cmds` の JSON は全欄を既定値なしで書く（`labels` は空配列と null 入りを区別、`anchor`・`prediction`・`cursor`・`focus`・`sentence` も省略しない）。tap は設計の 8 か所に `disconnected`（`bye`・切断）の `engine.reset()` を加え、`ctx` は実際に入れたとき（`isComposing` でないとき）だけ切り詰めた後の値で記録。**Kotlin の `GoldenTest` の engine 層の再生は EngineHost を通さず素の `InputEngine` に op を流す**（漏れた tap は Kotlin の再生で先に落ちる）。手順 0 に、答えを乱数で混ぜる engine-fuzz（最新の id・古い id・空・候補に無い文字列・前後が合わない文節の答え。件数つき）を足す。`golden check` の報告は「未対応 N（host 層）」を「飛ばし」と分けて出す
7. **時刻と記録の口**: `now_ms` は **`i64`**（エポックからの壁時計。Kotlin の `System.currentTimeMillis` と同じ。EngineHost の音声用 `nanoTime` とは別）。`set_log_field`・`reset_direct_typed` にも `now_ms` が要る（内部で `flush_log`→emit）。`on_reranked`・`on_predictions_ranked` は時刻を使わないが揃えて付けてよい。`logStart > 0` を「未設定」の印にしているので、`log` を比べる場面は `t` を正の値で書く。受け箱には `set_recording(bool)`（既定オフ。Kotlin の `recorder == null` と同じ）を入れる。REWRITE-PLAN 4.2 の `Command::Log` を外す旨を decisions に書く
8. **zenz の trait・寿命・段②**: `enum LmError { Interrupted, Failed(i32) }`（host は両方「答えなし」、評価の道具は Failed で止める）。`CancelHandle` は「生死の旗つきの小さな錠」（cancel は読み、Drop は書いてから free。cancel は推論の錠を待たない）。libloading の `Library` は落とさず `static` に置く（dlclose で llama.cpp のスレッド・全体状態が壊れうる）。空の候補・長さ 0 の `kz_bytes`（ptr が null）に `from_raw_parts` を使わない。段②は入力で引かず、文×方式ごとの列を**順に**読んで i 番目の入力が同じでなければ失敗にする（KV の使い回しで呼ぶ順に依存しうるため）。`ln(1+i)` は順位 0〜10 の 11 個を f32 のビットで Kotlin から出して Rust の単体試験で照らす（`(1f32 + i as f32)` を f64 にして ln）。`&mut self` の trait のままでよい。`profile` は `ZenzModel` の欄に持ち、変えたら host がエンジンの覚えを捨てる

審査点 1 の問い（残り香を写すか、Kotlin を先に直すか）: **写す**。関門A までは Kotlin が正で、先に直すと `requestId` の数え方と覚えの入り方が変わり全件録り直しになり、残り香は 1 つではない（上の 1・4、`predictionWindowShown`、古い `SegRerank`）。S-c のまま Composition を平らに写し、enum は `Typing`・`Converting`・`Emoji` の 3 つ（`reconvert_original` は外）。排他は変換中と絵文字（965・479 行）、括弧の選択と変換中（970 行が先、984-993 行）。

仮決定（本人の 4 点の推し、戻せる）: Kotlin の癖が不具合と分かったら Kotlin を先に直して録り直す／allowed.json は seeds 0 件、fuzz と engine 専用場面で数件まで／手順 8 は関門の外／関門A の速さは「この PC で Kotlin 以下」。
