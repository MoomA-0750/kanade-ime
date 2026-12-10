# 共通試験（golden）の形

Rust 書き直しの計画（`docs/REWRITE-PLAN.md` 5.2・5.3）の「物差し」。Kotlin のエンジンに**実際に送った行**を流し、返ってきた行を記録する。Rust 版は同じ行を流して、同じ行が返るかを見る。
Kotlin 版は記録と今の出力を比べる試験（`GoldenTest`）を持ち、Rust 版は `kanade-tool golden check` で同じファイルを読む（engine の層と host の層。再変換の 24 場面だけ未対応）。
フェーズ 0 の成果物。形は Fable の審査（2026-11-23）を受けて決めた（`docs/decisions.md` の同日の項）。

## 原則

- **host の層の規範は `send`（送る行）と `out`（返った行）と `req`（エンジンが出した言語モデルの依頼）。engine の層は下の `op` と `cmds`・`consumed`。** `in`・`view` は人が読むための参考で、契約ではない。Rust は KeyScript も FakeDll も写さずに、`send` をそのまま流して `out`・`req` を比べるだけでよい
- 場面は独立。場面ごとに新しいエンジン・新しい相手・空の学習・空のキャッシュで始める。前置きの行（`hello`・`focus`・`field`・`ctx`）も隠さず最初のステップの `send` に書く
- 既定値に頼らない。記録するときは `settings`・`host` の全欄を書き出す（Kotlin の既定値が契約にならないように）
- 数は **UTF-16 の単位**（`compose` のカーソル・文節の長さ、`ctx` の切り詰め、`replace` など、プロトコルの数はすべて今の Kotlin と同じ）。記録の中に片割れの代用対が入ったら記録は失敗にする。絵文字を含む場面を必ず入れる

## 置き場所

- `testdata/golden/*.jsonl`。1行が1つの場面（JSON オブジェクト）。UTF-8、`\n` 区切り
- 比べるのは JSON を解いたあとの値（欄の順・非 ASCII のエスケープの仕方は比べない）。文字列は1文字ずつ同じ
- 許す違いは `testdata/golden/allowed.json`（場面の id・ステップ番号・期待する別の値を機械が読める形で。理由は同じ要素の `why` に書く）。作るのは違いが出たとき
- 流した場面の数と飛ばした場面の数を必ず出す。CI では飛ばしがあれば失敗にする（辞書が無いなどで eval を飛ばしたまま合格にしない）

## 場面

```json
{"v":1,"id":"romaji-basic","spec":"3-1","note":"ローマ字をかなにして Enter で確定",
 "layer":"host","dict":{"kind":"fake"},
 "settings":{"fullWidthSymbols":true,"liveConversion":true,"candidateCount":10,"punctuation":"、。","pairBrackets":true,
             "prediction":false,"predictionCount":5,"emojiShortcodes":true,"emojiPrefix":":","emojiPrefixTwice":false},
 "host":{"keyStyle":"PC","startMode":"LAST","toggles":["..."]},
 "snippets":[],"userDict":[],
 "steps":[
  {"send":["hello\t1\t0\tfake","focus\t1","field\tnormal\t\t"],"out":["c\t0\tmode\t0","done\t0\t0"],"req":[]},
  {"in":"{Ctrl+Space}ni","client":1,"send":["key\t1\td\t...","key\t2\tu\t..."],"out":["..."],"req":[],"view":{"text":"","comp":"に","cands":[]}}
 ]}
```

| 欄 | 中身 |
|---|---|
| `v` | 形の版（今は 1）。決まりは下の「版」 |
| `id` / `spec` / `note` | 場面の名前（英小文字・数字・`-`、ファイル内で一意）／確かめる SPEC の番号（なければ空）／ひとこと |
| `layer` | `host`（今のソケットのプロトコル。`EngineHost` ＋ キーの写し `WinKeyMapper` を通す）／`engine`（キーの写しの後、`KeyInput` から `ImeCommand` まで。フェーズ 2 の Rust のエンジン単体の物差し。形は下） |
| `dict` | `{"kind":"none"}`（辞書なし）／`{"kind":"fake"}`（下の偽の辞書）／`{"kind":"system","sha256":"…"}`（`dictool` で作った辞書。`system.kdic` と `connection.kcon` のハッシュ。評価セットの場面だけ） |
| `settings` | `EngineSettings` の全欄（`engine` の層も同じ） |
| `host` | `keyStyle`（`PC`・`MAC`。記録のときは明示する。`DEFAULT` は OS で変わるので使わない）、`startMode`、`toggles`（日本語のオン/オフに使うキーの集合）。`engine` の層では書かない |
| `snippets` / `userDict` | 入れておくスニペット・ユーザー辞書（なければ空）。絵文字の表は Kanade の同梱のもの（`EmojiShortcodes.default`）を使うと決め、表を変えたら録り直す |
| `steps` | 順に流す操作 |

### ステップ（`host` の層）

| 欄 | 中身 |
|---|---|
| `send` | **規範**。エンジンへ送る行（`docs/WINDOWS-PROTOCOL.md` の DLL→エンジン）を順に。`key`・`commitall`・`focus`・`field`・`ctx`・`reset`・`mode`・`select`・`bye`・`hello` など、どの行でも書ける。行はタブ区切りのまま1行を1つの文字列にする。`key` などの id（第2欄）は、場面の頭から1ずつ数える（押下と離しはそれぞれ1つ。`focus`・`select`・`ctx`・`field` は数えない）。Rust は数え直さず、そのまま送る |
| `client` | 送る相手の番号（省略は 1）。2つ目の入力欄（別の DLL）を使う場面で 2 以上 |
| `out` | **規範**。このステップの `send` に対し、この相手へ届いた行（`c`・`done`）を届いた順に全部。`done` の id は `send` の id と同じ |
| `req` | **規範**。このステップのあいだに、エンジンが言語モデルへ出した依頼（並べ替え・予測の並べ替え）を順に。形は `{"kind":"rerank","id":3,"left":"…","reading":"…","candidates":[…],"right":"…"}`（`RequestRerank`）、`{"kind":"predRank",…}`（`RequestPredictionRank`）。フェーズ 0 の場面には依頼に答えない（zenz なし）ので、依頼を出す場面でも答えは返らない。答えを返す操作は下の「予約」 |
| `in` | 参考。`send` を作る元の書き方（`KeyScript`: 文字はそのまま、`{Space}`・`{Ctrl+Space}`・`{BS}`・`{Enter}`・`{RAlt}` など。US 配列のつもり）。Kotlin の `GoldenTest` だけが「`in` から `send` が再現できる」ことを確かめる |
| `view` | 参考。このステップの後のアプリの入力欄を `{"text":確定した文,"comp":入力中の文字,"cands":[]}`（出ていなければ空、出ていれば `[選んでいる位置, 候補…]`）。`out` と送ったキーから決まる値なので契約にしない |

### 偽の辞書（`dict: fake`）の決まり

Rust でも実装する契約。読みはひらがなの文字列で、次のとおり。
- `convert(reading)`: 1つ目は、読みを**2文字ずつ**に分けた文節（最後は1文字でもよい）。各文節の表記は `{` + 読みの2文字 + `}`。2つ目は、読み全体を1つの文節にして表記は `<` + 読み + `>`。（Kotlin の `uppercase()` には頼らない。ひらがなは大文字にならず、変換されたことが見えないため）
- `segmentCandidates(reading)`: `{読み}`、`<読み>`、読みそのもの、の順
- `pinned(reading)`: 学習で覚えた表記があれば1件（学習は場面の中だけ）
- `labelFor(reading, candidate)`: 候補が読みと同じなら「ひらがな」、それ以外は無し

### `engine` の層

キーの写し（`WinKeyMapper`）の後の、エンジン単体の呼び出しの列。Rust のフェーズ 2（関門A）の物差し。形は Fable の審査（docs/RUST-PHASE2-DESIGN.md 8 章 6）で決めた。

- 場面の欄は `host` の層と同じ（`v`・`id`・`spec`・`note`・`layer:"engine"`・`dict`・`settings`・`snippets`・`userDict`・`steps`）。`host` は書かない。host の場面から作ったものは `from`（`ファイル:id`）を持つ
- `dict`: `{"kind":"none"}`（辞書なし。`candidateSource == null`）／`{"kind":"system","sha256":{ファイル:値},"now":"2026-11-30T09:05","userDict":[行…]}`（本物の辞書。下）／`{"kind":"fake","predict":false}`（上の偽の辞書）。`predict` が true なら偽の辞書は予測も出す: 読みが「ん」で終われば無し。ほかは `読み＋か`・`読み＋さ`・`読み＋た` の組（表記は `《読みか》` など）と、読みそのもの（表記も読み）の 4 組を先頭から n 件。読みが「う」で終わるときは、組の読みを全部空にする（並べ替えを頼まない）
- 1 ステップ = エンジンの呼び出し 1 回。`op` で見分ける。知らない `op` の場面は「未対応」に数える

| `op` | 欄 | エンジンの呼び出し |
|---|---|---|
| `key` | `k`: 1 文字（`KeyInput.Text`。`{` もそのまま 1 文字）か印 `{BS}` `{ENT}` `{SP}` `{SSP}` `{ESC}` `{TAB}` `{U}` `{D}` `{L}` `{R}` `{HOME}` `{END}` `{DEL}` `{SL}` `{SR}` `{F6}`〜`{F10}` `{OTH}` | `handle` |
| `select` | `index`（負も来る） | `handle(SelectCandidate)` |
| `mode` / `toggle` | `on` / なし | `handle(SetJapanese)` / `handle(ToggleJapanese)` |
| `replaceLast` | `text`・`count` | `handle(ReplaceLast)` |
| `commitAll` | `how`（`focus`・`other` など） | `commitAll` |
| `reset` / `ctx` | なし / `left`・`right`（入れる値そのもの。host は切り詰めてから入れる） | `reset` / `leftContext`・`rightContext` を入れる |
| `rerank` / `predRank` | `id`・`ranked`（答え） | `onReranked` / `onPredictionsRanked` |
| `settings` / `clearRerankCache` / `snippets` | `settings`（全欄） / なし / `snippets`（行の配列） | 設定の差し替え（並べ替えの覚えも捨てる） / 覚えを捨てる / スニペットの差し替え |
| `field` | `kind`（`normal`・`secret`・`nolearn`・`unknown`）・`app`・`fld`・`limited` | `logField` を入れる（違えば溜めたものを書き出す。Rust は `set_log_field`） |
| `flush` / `resetDirect` | なし | `flushLog` / `resetDirectTyped` |
| `source` / `by` | `src` / `by` | `logSource` / `logBy`（Rust は `set_log_source`・`set_log_by`） |
| `voice` / `voiceCmd` | `mode`・`model`・`text`・`audioMs` / `cmd` | `logVoice` / `logVoiceCommand` |
| `reconvert` / `readingOf` | `text` | `reconvert`（`consumed` は結果が null でないか、`cmds` は結果）/ `readingOf`（答えは `ret`。読めなければ null） |

- 本物の辞書（`dict: system`、`engine-system.jsonl`。作るのは `desktop/GoldenSystem.kt`）: `KANADE_DICT_DIR`（`scripts/rust-dict-prepare.sh` で展開したもの）の `system.kdic`・`connection.kcon`・`pos.kpos`・`symbol.ksym`・`emoji.ksym`・`english.ksym` で、デスクトップ版と同じ `DictionaryCandidateSource` を組む。`sha256` が今の辞書と違えば失敗。`now` は日付の候補の時刻（固定）、`userDict` はユーザー辞書の行、学習は空から場面の中だけ。打ち間違いの直しと逆引きは入れない。辞書が無いとき、Kotlin も Rust も流せない場面の数を出して失敗にする（辞書の用意は docs/BUILD.md「共通試験の辞書」）。記録の作り直し（`golden record`）は辞書があるときだけこのファイルを書き直す
- 再変換・打ち間違いの直し（`engine-reconv.jsonl`、`GoldenSystem.reconvScenes()`。24 場面）: `dict` に `"reverse":true`（逆引きの `reverse.kdic` を付け、`sha256` にも入る）、`"typo":true`（`typoCorrection`。フリック専用）。Kotlin の動きの正本として先に記録した。Rust は kanade-engine の `reconvert`・`reading_of` と kanade-convert の `typo_corrections` で流し、全件一致する（2026-12-11）。typo の同点の順は Java の HashMap に依存する（Rust は `typo.rs` で HashMap の箱の順を写した）ので、 `testdata/nbest/typo-*.tsv`（`typo-dump`。`T 読み 件数`・`Y コスト 表記`）も照らす
- 各ステップの `cmds` はそのとき出た命令の全部（言語モデルへの依頼も命令の 1 つとして順に入る。`req` は無い）。`handle` の op だけ `consumed` を持つ。命令は全欄を既定値なしで書く:
  - `{"c":"compose","text","segs":[…],"focus","cursor"}`（-1 もそのまま）、`{"c":"commit","text"}`、`{"c":"mode","on"}`、`{"c":"hidecands"}`
  - `{"c":"cands","candidates":[…],"selected","anchor","labels":[…],"prediction"}`（`labels` は空の配列と、`null` を含む配列を区別する）
  - `{"c":"replace","expected","typed","replacement"}`
  - `{"c":"rerank","id","left","reading","candidates":[…],"right","sentence"}`、`{"c":"predRank","id","left","items":[[読み,表記],…]}`
- `t`: そのステップの時刻（ミリ秒。Kotlin の `clock()` が返す値、Rust の `now_ms`）。書かないときは 0。入力の記録を取る場面は正の値で書く（Kotlin は `logStart > 0` を「未設定」の印にしているため）
- 入力の記録（`engine-log.jsonl`。作るのは `desktop/GoldenLog.kt`）: 場面に `"record":true` があれば、記録の受け口を付けて流し（Kotlin は `recorder`、Rust は `set_recording(true)`）、各ステップに `log`（そのステップで出た出来事を順に。空の配列も書く）を持つ。出来事は `{"ev":…, 欄…}` で、`t`（ステップの `t` と同じ）と `seq` を除いた全欄（`fix` の `ref` は seq を指すので、seq の数え方はそこで確かめる）。欄の順は比べない。`log` の違いは `allowed.json` で許さない。手書き 18 場面（確定のきっかけ・持ち越し・取り消し・切り替え・英字の語と鍵に見える語・印なしの欄（`plain`）で弱い合言葉が残らない・確定の直後の Backspace の窓・入力欄の種類と `limited`・前の文・言語モデルの 1 位・文節の伸び縮み・絵文字・予測・音声・キーの印・256 の上限・左の文脈・辞書なし）と、記録の op も混ぜたでたらめな列（`logfuzz-*`、種 20261130、60 場面×60 op。時刻の飛びに 5 秒の窓の前後を入れる）
- 記録の作り方は 2 通り:
  1. host の場面（seeds・fuzz）を流し、`EngineHost` がエンジンを呼んだ順を記録の口（`engineTap`）で拾う（`engine-seeds.jsonl`・`engine-fuzz.jsonl`）。拾うのは `key`・`commitall`・`ctx`（入力中でなく実際に入れたときだけ、切り詰めた後の値）・`reset`・`focus` の始めのモード・`mode`・`select`・別の入力欄へ移ったときの `reset`・切断（`bye`）の `reset`。音声（VoiceSession）からの呼び出しは拾わない
  2. engine 専用の場面（`engine-special.jsonl`）と、答えも混ぜたでたらめな列（`engine-efuzz.jsonl`、種 20261127、100 場面×40 op。最新の id・古い id・どの依頼でもない id・空・候補に無い文字・前後が合わない文節の答え・重ねた答え、`commitAll`・`reset`・`ctx`・設定と覚えの差し替えを混ぜる。片割れの代用対が出た場面は捨てて、同じ乱数の続きで作り直す）。場面の定義は `desktop/GoldenEngine.kt`
- 流し直しは、Kotlin も Rust も `EngineHost` を通さず、素のエンジンに op を順に流す（記録の口の漏れは Kotlin の `GoldenTest` で先に落ちる）

### 答えのステップ・入力の記録（host の層。`host-special.jsonl`・`host-afuzz.jsonl`。作るのは `desktop/GoldenHost.kt`）

- 答えのステップ: `{"op":"rerank"|"predRank","id":3,"ranked":[…],"out":[…],"req":[…]}`（`client`・`send` は無い。`v` は据え置き）。意味は「作業のスレッドがこの答えを出し終えた」。`EngineHost.deliverReranked`・`deliverPredictions`（作業のスレッドと同じ関数）を直に呼ぶ。世代の確かめ（中断）は通らない。届け先は今の `active` なので、`out` は全つなぎの行を届いた順に集めたもの（`active` が無ければ空）。答えが出した依頼（予測の答えなど）は `req`
- 場面の `dict` の `predict`（`true` のときだけ書く）: 偽の辞書が予測も出す（engine 層と同じ決まり）。予測の依頼は読みが 2 文字以上のとき出る
- 場面の `record`（`true` のときだけ書く）: 入力の記録を取る。各ステップに `t`（ms。正の値。1 ステップごとに 10 ずつ進み、`later` で飛ぶ）と `log`（そのステップで出た出来事。`t`・`seq` を除く。engine 層と同じ形）。答えのステップにも書く。Rust は `Host` の時計を `t` に合わせる
- `host-front.jsonl`（13 場面）: 再変換（SPEC 4-9。`key` の 8 欄目）とアプリごとの打ち始め（SPEC 2-6。`title`・`enter`、`host` の `appRules` は設定の `app_rules` の文字列で、無ければ規則なし）
- `host-special.jsonl`（31 場面）: EngineHostTest のうち `seeds` に無い流れ（日本語のオン/オフのキー・右 Alt の組み合わせ・`test` 行・ショートカット・幅・大文字・知らない命令・始めのモード・`mode`・`select`・`bye`・`ctx`・`commitall`・`reset`・`hello` の種類 fcitx5/macos・`field` の種類）、答えのステップ（最新・古い id・別のつなぎへ移った後・`bye` の後・文節・覚え済み・ふぞろいな答え・予測）、入力の記録（`inputLog*` 4 つと、答え・入力欄の切り替え・`bye`）
- `host-afuzz.jsonl`（50 場面×40 操作、種 20261130）: 2 つのつなぎを行き来し、キー・`commitall`・`reset`・`ctx`・`select`・`mode`・`focus`・`bye`・答え（最新が多め・古い・どの依頼でもない id・混ぜた答え）を混ぜる。片割れの代用対が出た場面は捨てて作り直す
- 流さないもの: `menu`・`admin`（別のスレッドで返事が来て順が決まらない）、音声（`voice` 行は音声なしの動き = 何もしない、だけ）
- `log-json.txt`: 入力の記録の JSON の書き出し。engine 層の記録の場面（`GoldenLog.scenes()`）の全出来事 570 と、手書きの出来事 5（U+2028・U+2029・制御文字・DEL・絵文字・片割れの代用対・Long の端・入れ子）を `InputEvent.toJson()` にした行（`t`・`seq` つき。片割れの代用対は UTF-8 にして `?`）。Rust の kanade-log の書き手とバイトで比べる。数は整数だけ。Kotlin の `GoldenTest.logJsonMatchesRecording` が確かめる

### 音声の部品の見本（`testdata/voice/`。作るのは core の `VoiceVectorsTest`・desktop の `VoiceCatalogVectorsTest`。3b の手順 0）

Rust の kanade-voice が同じ入力から同じ結果を出すことの正本。ふだんは照らすだけで、録り直しは専用のタスク `./gradlew :core:recordVectors :desktop:recordVectors` だけで行う（記録が無ければ失敗。ふだんの `test` で環境変数 `KANADE_RECORD` が残っていると失敗する）。1 行 1 件の JSON。実数は Java の `Double.toString`、文字は ASCII 以外を `\uXXXX`（UTF-16 の単位）で書く。

- **音の作り方（`gen`）**: 試験の音は整数の式だけで作る（`sin`・乱数のライブラリは言語でビットが違いうる）。16kHz・モノラル、各標本は 16bit の整数を 32768 で割った f32。実装は `core/.../voice/TestSignal.kt`
  - `["noise",ms,seed]`: xorshift32（`x ^= x<<13; x ^= x>>17; x ^= x<<5`、32bit）。各標本は `(x を符号なしで 133 で割った余り) − 66`。`seed` は 0 でない（0 なら 1）
  - `["tone",ms,peak16]`: 周期 73 標本の三角波。標本 i の `q = i mod 73`、`tri = q ≤ 36 ? q : 73 − q`、値 = `(tri×2 − 36) × peak16 / 36`（0 へ丸める整数の割り算）
  - 長さは `16000 × ms / 1000`（64bit で計算して切り捨て）。`["wav"]` は `eval/voice-sample-ja.wav`（16kHz・モノラル 16bit。RIFF の部品をたどって `data` を読む）。`gen` の列は順につなぐ
  - `fnv`: 標本の f32 の生のビット（IEEE754）を、低い桁のバイトから順に FNV-1a（32bit。初期値 0x811c9dc5、素数 16777619）にかけた値
- `endpointer.jsonl`: `{"cfg":[endSilenceMs,startSpeechMs,maxSpeechMs],"in":[[rms,ms],…],"out":"S.E…","speech":"0011…"}`（`out` は各入力ごとに START=`S`・END=`E`・なし=`.`、`speech` は入力のあとの `inSpeech`）
- `segmenter.jsonl`: `{"audio","gen","chunk","idleMs","events":[["start",at],["seg",at,len,fnv],["idle",at]],"buffered":[…],"flush":null|[len,fnv]}`（`at` はそれまでに渡した標本数。`buffered` は塊ごとの `bufferedSamples()`）
- `pauses.jsonl`: `PauseSplitter.split` の区間 `{"minPauseMs","minSpeechMs","spans":[[start,end],…]}` と、`VoiceCommand.isCandidate` の `{"candidate":bool}`
- `commands.jsonl`・`spoken.jsonl`・`fillers.jsonl`・`tidy.jsonl`: 文 → 結果。`spoken` の `table` は `"default"`（`DEFAULT_TEXT`）か表の文字列そのもの、`auto` は `autoPunctuation`
- `silent.jsonl`: `isSilent`（`{"name","len","fnv","silent"}`）と、幻聴の表で捨てるか（`{"text","drop"}`）。`isSilent` は `sum += v*v` を f32 で掛けてから f64 に足す
- `catalog.jsonl`: `VoiceFinal` の一覧と `of`・`english`（`of` の既定は OS で変わる。見本は Linux）
- `earcon-{kind}.s16`: 効果音の PCM（48kHz・i16 リトルエンディアン）。Kotlin は自分の出力とバイトで同じことを確かめ、Rust は各標本の差 1 以内で合格にする（`Math.sin` と libm のビット一致は保証されないため）
- `signal.jsonl`: `gen` の見本（`fnv`・先頭の標本）。Rust の `gen` が同じビットを作ることの確かめ

### 音声の場面（host の層。`host-voice.jsonl`。作るのは `desktop/GoldenVoice.kt`。設計は docs/RUST-PHASE3B-DESIGN.md 4.2）

- 場面の欄 `"voice":{"ui":"ja","commands":true,"idleSeconds":60}`（`ui` は画面の文の言語。認識の言語 `ja|en` とは別）。**この欄は無視してはいけない**: 音声に対応していない読み手は、`voice` を持つ場面を未対応に数える。`voice` の場面は全ステップに `t`（減らない）・`svc`・`earcons` を書く（空でも。`record` は別）。`t` が時計を決める
- 偽の VoiceService・Scheduler は答えをすぐ返さない。偽物が自分で通し番号を数えて `svc`（呼んだ順の文の列）に書く: `start <ja|en> #k`（k は start の k 回目。1 から。失敗は `… #k fail`）・`stop #k`（最後に始めた start の k）・`cancel`・`halt`・`trim <標本数>`・`recognize #n <ja|en> <標本数> fnv=<fnv>`（n は 0 から）・`schedule <ms> #m`（m は 1 から）・`unschedule #m`（まだ起きていない予約を実際に消したときだけ）。偽物の `modelName` は `fake-ja`・`fake-en`。`earcons` は鳴らした効果音の名前の列（`START_TAP` など）
- op（どれも `out`・`req`・`log`・`t`・`svc`・`earcons` を持つ）: `{"op":"audio","gen":[…],"chunk":1600,"rec":k?}`（`rec` を省くと最後に始めた start。`chunk` で割り切れない最後の塊は短いまま。回が終わっても残りを最後まで送る。start が一度も成功していなければ何もしない）／`{"op":"partial","text":…,"rec":k?}`／`{"op":"recognized","seq":n,"text":…|null}`／`{"op":"holdText","stop":k,"text":…|null}`／`{"op":"advance"}`（時計をこのステップの `t` にして、期限 ≤ `t` の予約を（期限、番号）の順に起こす。**予約を起こすのは `advance` だけ**）／`{"op":"mic","ok":false|true}`（次からの start の返り値）。答えは `svc` に出た番号に 1 回だけ（出ていない・2 回目は場面を作る側が出さない。読み手は失敗にする）
- 場面（36 + でたらめな列 50×40）: 短押し・長押し・Windows の F12/Esc・順の入れ替え・blur/bye/別のつなぎの後の答え・待たせた文（`commitall`・`select`・`mode`・`key`・`reset`・`voice cancel`）・声のコマンド（短い区切りと 2 秒超の区切りの対）・idle・マイクが開けない・古い形の `start`/`cue`/`stop`・`record:true`・`ui:"en"`
- 既存の host の場面のうち、F12（vk 123）と `voice` の行を含まないものは、何も答えない偽の音声を付けても `out`・`req`・`log` が記録と同じ（Kotlin の `GoldenTest.existingScenesAreUnchangedWithIdleVoice`、Rust の `golden check` が場面ごとに流し直す）

### 予約（今は書かない。足すとき形を変えない）

- `settings` の新しい欄（日英混在 `mixed_input` など）は、足すだけで形を変えない

## 一致の基準

- zenz なしの場面は、`send` を流して `out` と `req` が全件一致。違いを許すのは `allowed.json` に載せたものだけ
- `view` は比べない（参考）。ただし Kotlin の `GoldenTest` は `view` も確かめる
- 時刻・乱数・スレッドの順に左右される行は、場面に入れない。音声・タイマー・非同期の並べ替えは予約の欄ができるまで使わない
- 記録は必ず `FakeDll.inProcess`（同期。2 秒待ちで `consumed=false` になる経路を通さない）で行う
- `dict: system` の評価セットの場面は、5.3 の「N-best 上位10件」の物差しと役割が重なるので、少ない文数に絞る（同じコストの並びを炙り出す目的）

## 版

- `v` は各行にある。欄を**足すだけ**なら `v` は据え置く。既存の欄の意味を変えたら `v` を上げ、全件を録り直し、Kotlin と Rust の両方を同じ commit で直す
- 読み手は、知らない最上位の欄は無視してよい（ただし動きを変える欄は別。`voice` 欄を持つ場面は、音声に対応していない読み手は未対応に数える）。知らない操作・`layer`・`dict.kind` の場面は「未対応」として数え、合格にはしない

## 場面の種（フェーズ 0）

1. `seed-*`: 今の単体テスト（`InputEngineTest`・`EngineHostTest` など）の動きを、読みやすい名前の場面に直したもの（SPEC の番号を付ける）。絵文字を含む場面を必ず入れる
2. `fuzz-*`: 固定した種の乱数で作ったでたらめなキー列。100 場面×30 キー（`FuzzTest` の 3000 回をそのまま記録しない）。乱数は記録を作る Kotlin の側だけで使い、記録には打ったキー（`send`）だけを書く
3. `eval-*`: 評価セット（`eval/daily*.tsv`）の読みをローマ字にして打ったもの（`dict: system`）。辞書が無いときは飛ばし、飛ばした数を出す
4. `engine` の層（フェーズ 2）: host の seeds・fuzz から作ったもの、engine 専用（`lm-*` など）、答えを混ぜたでたらめな列（`efuzz-*`）
5. `log-*`・`logfuzz-*`（入力の記録つき。`engine-log.jsonl`）
6. `voice-*`・`voice-fuzz-*`（音声。`host-voice.jsonl`。3b）

## 作り方と流し方

- 記録: `./gradlew :dictool:run --args="golden record <絶対パス>/testdata/golden"`（`:dictool:run` の作業フォルダーは dictool/ なので絶対パス。host の層は `desktop` の `Golden` が `FakeDll.inProcess` で流して書く。場面の定義は `GoldenSeeds.kt`。engine の層は `GoldenEngine.kt`）
- 確かめ: `./gradlew :desktop:test`（`GoldenTest` が `testdata/golden/*.jsonl` を読み、今のエンジンの出力と記録を比べる）。Rust は `cargo run -p kanade-tool -- golden check`（engine の層と host の層を流す。host の層は kanade-host の `Host::on_line` に `send` を流して `out`・`req`・`log` を比べ、答えのステップは `deliver_*` を直に呼ぶ）。記録を作り直すのは、動きを変える commit のなかで、SPEC を直すのと同じ commit で行う
- 本人の実際の入力（入力の記録）から作った場面は、リポジトリの外に置く（`docs/MIXED-INPUT.md` 決定 13）
