# Rust 書き直し フェーズ 2（エンジンと zenz・関門A）の今の状態

設計は `docs/RUST-PHASE2-DESIGN.md`（8 章「審査での修正」が本文より優先）。判断の理由は `docs/decisions.md` 2026-11-27。この文書は上書きで今の状態だけを書く。

## 今の状態（2026-11-27）: 手順 0〜7 が済んだ。関門A の 4 行（engine 層・本物の zenz・文脈・速さ）は満たした

### 共通試験 engine 層（手順 0〜4、手順 5〜7 の後も同じ）

| 場面 | 数 | 一致 |
|---|---|---|
| `engine-seeds.jsonl` | 26 | 26 |
| `engine-fuzz.jsonl` | 100 | 100 |
| `engine-special.jsonl` | 16 | 16 |
| `engine-efuzz.jsonl` | 100 | 100 |
| 計 | 242 | **242**（許した違い 0） |

### 段②: ネイティブとの境の再生（手順 6、`kanade-tool lm-check`）

`dictool lm-record` が eval-zenzai の 7 方式・eval-context の 2 方式を流しながら記録した `testdata/lm/*.tsv` を、Rust が文×方式ごとに順に再生する。i 番目の呼び出しの入力（プロンプトと候補の UTF-8 のバイト列・最大のトークン数）が記録と同じで、1 位も同じなら一致。

| 記録 | 列（文×方式） | 一致 |
|---|---|---|
| daily（102 文×7＋特別な 2 列） | 716 | 716 |
| daily2（100 文×7＋2） | 702 | 702 |
| context（30 文×2） | 60 | 60 |
| context-right（10 文×2） | 20 | 20 |
| extra（daily2 の先頭 30 文×5 方式。並べ替え＋生成・予測・プロフィール） | 150 | 150 |
| 計 | 1648 | **1648** |

- 特別な 2 列（`left-rerank10`・`left-correct3`）は、絵文字で終わる 42 単位の左文脈で `takeLast(40)` が先頭の絵文字を割る。JVM の `encodeToByteArray` は片割れを `?`（0x3F）にし（記録のプロンプトが `ee b8 82 3f …`）、Rust の `utf16_to_utf8_java` も同じバイト列を作った
- `ln(1f + i)`（i=0..10）の f32 のビットは Kotlin と 11 個とも同じ（記録の `ln` の行と、`kanade-lm` の単体試験）

### 本物の zenz（手順 6、`kanade-tool eval-zenzai`・`eval-context`、手元の `.cache/host-zenz/libkanade_zenz.so` を C の口で）

| 物差し | Kotlin（基準値） | Rust | 文ごとの違い |
|---|---|---|---|
| daily 辞書だけ | 78 | 78 | — |
| daily 並べ替え10件 / 直す L=1 / L=3 / L=5 | 97 / 95 / 95 / 95 | 97 / 95 / 95 / 95 | 0 |
| daily 並べ替え＋直す L=1 / L=3＋辞書3件 / L=1＋辞書3件 | 95 / 97 / 97 | 95 / 97 / 97 | 0 |
| daily2 辞書だけ | 74 | 74 | — |
| daily2 並べ替え10件 / 直す L=1 / L=3 / L=5 | 92 / 93 / 94 / 94 | 92 / 93 / 94 / 94 | 0 |
| daily2 並べ替え＋直す L=1 / L=3＋辞書3件 / L=1＋辞書3件 | 94 / 92 / 91 | 94 / 92 / 91 | 0 |
| context 辞書だけ・文脈なし・文脈あり | 14・18・24 | 14・18・24 | 0 |
| context-right 同 | 4・5・9 | 4・5・9 | 0 |

文ごとの違いは、Kotlin の記録の 1 位（`testdata/lm`）と、Rust が本物の zenz で出した 1 位を文×方式ごとに照らした数。全方式で 0 文（同じ .so を同じ順に呼ぶので、KV の使い回しも同じになる）。

### 速さ（手順 7、この PC = x86 Linux。参考の値）

| 物差し | Kotlin | Rust |
|---|---|---|
| エンジンの 1 キー（engine 層 242 場面を 6 周、最初の 1 周を除く `handle` 33720 回） | 中央値 3.86 / 4.48µs、平均 17.1 / 21.2µs | 中央値 0.46 / 0.48µs、平均 2.0 / 2.0µs |
| 直す L=3 の中央値 daily（2 回ずつ） | 73.7 / 76.2ms | 65.5 / 82.5ms |
| 直す L=3 の中央値 daily2（2 回ずつ） | 74.0 / 64.2ms | 65.5 / 73.5ms |
| 直す L=3 の中央値の平均（4 つ） | 72.0ms | 71.8ms |
| ネイティブの外の時間の中央値の平均（宿題 (4)。14 の物差し） | 0.495ms | 0.224ms |

- 測り方: eval-zenzai を Rust → Kotlin → Kotlin → Rust の順に流した（ほかの重い処理は止めた）。Kotlin の 1 キーは `dictool bench-engine`（素の InputEngine に同じ op を流す。GoldenTest 相当）
- 直す L=3 は時間のほとんどがネイティブ（同じ .so）なので、Rust と Kotlin の差は同じ言語の 2 回の差（±10ms）より小さい。平均では Rust が 0.2ms 短い。関門の「Kotlin 以下」は満たすが、差はばらつきの内
- M1（`ssh mac`）では測っていない（必須ではない。mac で libkanade_zenz.dylib と kanade-tool を組む手順が要る）

## 作ったもの（手順 5〜7）

| 場所 | 中身 | 行数の目安 |
|---|---|---|
| `native/zenz_core.{h,cpp}` | 推論の本体（旧 zenz_bridge.cpp の中身）。中断の旗は触らない。0 成功・1 中断・負 失敗 | 330 |
| `native/zenz_bridge.cpp` | JNI。本体を包むだけ。今どおり呼ぶたびに `abort=false` | 95 |
| `native/zenz_capi.{h,cpp}` | C の口 `kz_*`（版 1）。`kz_clear_cancel` を仕事の頭で 1 回、`kz_score` などは旗を下ろさない | 170 |
| `native/CMakeLists.txt`・`scripts/win.sh`・`scripts/build-host-zenz.sh` | 3 つのソース、macOS は `_kz_*` も外へ出す | 差分 約 15 |
| `zenz/.../ZenzModel.kt` | `nativeTap`（ネイティブとの境の入出力を受け取る口。普段は null） | 差分 約 25 |
| `dictool/.../LmRecord.kt`・`BenchEngine.kt`・`Main.kt` | `lm-record`、`bench-engine`、eval の 2 関数に記録の口 | 約 150 |
| `rust/crates/kanade-lm` | trait・プロンプト・Reranker・ReplayModel・ZenzModel（libloading）・UTF の行き来 | 約 1500（試験込み） |
| `rust/crates/kanade-tool/src/lm.rs`・`main.rs`・`golden.rs`・`tests/lm_match.rs` | `lm-check`・`eval-zenzai`・`eval-context`・`bench-engine`、golden の op を読むのと流すのを分けた | 約 650 |

記録の形（`testdata/lm/*.tsv`）は `dictool/.../LmRecord.kt` の頭に書いた（1 行 1 つ、バイト列は 16 進、score の出力は f32 のビット）。

## 流し方

```sh
export JAVA_HOME=$HOME/.local/opt/jdk-21.0.12.1+1
D=$(mktemp -d); scripts/rust-dict-prepare.sh $D     # 辞書を展開
bash scripts/build-host-zenz.sh                      # 手元の libkanade_zenz.so（JNI と kz_*）
G=$PWD/app/build/generated/kanadeAssets/zenz.gguf L=$PWD/.cache/host-zenz/libkanade_zenz.so
# 段②の記録を作り直す（zenz・プロンプト・Reranker・評価セットを変えたとき）
./gradlew :dictool:run --args="lm-record $D $PWD/testdata/lm $G $L $PWD/eval/daily.tsv $PWD/eval/daily2.tsv $PWD/eval/context.tsv $PWD/eval/context-right.tsv"
./gradlew :dictool:run --args="bench-engine $PWD/testdata/golden 6"

cd rust
KANADE_DICT_DIR=$D cargo test                                   # lm_match（1498 列）・kotlin_match・golden_match
KANADE_DICT_DIR=$D cargo run --release -p kanade-tool -- lm-check
KANADE_DICT_DIR=$D cargo run --release -p kanade-tool -- eval-zenzai ../eval/daily.tsv ../eval/daily2.tsv
KANADE_DICT_DIR=$D cargo run --release -p kanade-tool -- eval-context ../eval/context.tsv ../eval/context-right.tsv
cargo run --release -p kanade-tool -- bench-engine 6
```

zenz の置き場所は `KANADE_ZENZ_LIB`・`KANADE_ZENZ_MODEL` で変えられる（既定は上の 2 つ）。

## 入れていないもの

- 設計 2 章の「外す」のうち、再変換・readingOf、typoCorrections、タップ補正・グライド、音声・host・スレッドは手順 0〜4 のまま（`DictionaryCandidateSource`・日付・入力の記録の出来事は宿題 (1) で入れた。下）
- 新しい依頼が古い依頼を止める仕組み・並べ替えのスレッドはフェーズ 3（kanade-host）。Rust は同期の口と `CancelHandle` だけ
- `rank_predictions`（予測の並べ替え）と `generate`（並べ替え＋生成）は単体試験だけで、段②の記録には入っていない（eval-zenzai の方式が使わない）

## 不確かな点・分かったこと

- Kotlin の不具合は見つからなかった。癖: JNI は中断と失敗をどちらも null で返すので Kotlin では区別できない（C の口は 1 と負で分けた。JNI の動きは変えていない）
- 速さの「直す L=3」は同じネイティブを呼ぶので、差は測るたびのばらつき（±10ms）に埋もれる。関門の判断で「Kotlin 以下」を厳しく見るなら、ネイティブの外の時間（辞書の探し直し・プロンプトの組み立て）だけを分けて測る道がある（辞書だけの変換はフェーズ 1 で Rust が約 3 倍速い）
- M1・Fold 7 では測っていない

## フェーズ 3 の入口の宿題 (1) の前半（2026-11-30）: 本物の辞書の候補

- `rust/crates/kanade-engine/src/dict_source.rs`: `DictSource`（Kotlin の `DictionaryCandidateSource`）、`DateCandidates`（時刻は外から渡す）、`EnglishSpelling`。学習・ユーザー辞書・予測・英語の表記・記号・絵文字・括弧・日付・全角半角の組・語＋助詞の言い換え・ラベル。写していないのは打ち間違いの直し（フリック専用）と音声の文へのユーザー辞書の当てはめ（3b）
- 共通試験 `testdata/golden/engine-system.jsonl`（`desktop/GoldenSystem.kt`）: 手で書いた 24 場面（文 15・学習・ユーザー辞書・予測・英語・記号・日付・幅・語＋助詞・並べ替えの答え）とでたらめな列 30 場面（種 20261130）。**Rust で 54/54 一致（ステップ 2112、許した違い 0）**。engine 層の計は 296/296
- 流し方: `KANADE_DICT_DIR=$D cargo run --release -p kanade-tool -- golden check`。記録の作り直しは `KANADE_DICT_DIR=$D ./gradlew :dictool:run --args="golden record $PWD/testdata/golden"`

## フェーズ 3 の入口の宿題 (1) の後半（2026-11-30）: 入力の記録

- `rust/crates/kanade-engine/src/log.rs`: Kotlin の `InputEngine` の「入力の記録」の節の写し（出来事 commit・cancel・switch・direct・fix・voice・voice_cmd、キーの並びと持ち越し、確定の直後の Backspace の 5 秒の窓、英字の語と鍵に見える語の捨て方、入力欄の種類と `limited`、前の文）。出来事は受け箱に積んで `drain_events()`。口は `set_recording`・`set_log_field(field, now)`・`set_log_source`・`set_log_by`・`flush_log(now)`・`log_voice(.., now)`・`log_voice_command(.., now)`・`reset_direct_typed(now)`。型は `InputEvent {t, ev, fields}`・`LogValue`・`LogField`・`FieldKind`・`looks_like_secret`
- 共通試験 `testdata/golden/engine-log.jsonl`（`desktop/GoldenLog.kt`。手書き 17・でたらめ 60、出来事 570）。**Rust で 77/77 一致（ステップ 5392、許した違い 0）**。engine 層の計は 373/373。`log` を 1 か所わざと崩すと落ちることを確かめた
- 既知の違い（記録に出ない）: 直接入力の語の区切りに使う `isLetterOrDigit` は、ASCII の外を Rust の `is_alphanumeric` で近似している（Java は L*・Nd、Rust は Nl・No・一部の結合文字も英数字に数える。例: ①・Ⅳ）。直接入力はほぼ ASCII なので後回し。場面には入れていない
- JSON Lines に書き出す部分（Kotlin の `InputLogWriter`・欄の順の `toJson`）は host の側なのでフェーズ 3

## フェーズ 3 の入口の宿題 (2)（2026-11-30）: 段②の拡張と件数の等号

- 記録の頭に `meta` 行（辞書 system・connection の sha256、gguf の sha256、llama.cpp の commit）。`lm-check` はいまの環境の同じものと比べ、記録に無い・環境で引けない・違うは失敗にする（`kanade-tool` の `env_meta`・`check_meta`。gguf は `KANADE_ZENZ_MODEL`、llama.cpp は `third_party/llama.cpp` の `git rev-parse HEAD`）
- 新しい記録 `testdata/lm/extra.tsv`（daily2 の先頭 30 文×5 方式＝150 列）: `gen-rerank10`（並べ替え＋生成 = `use_generation`）、`predict`（予測の並べ替え。左文脈「今日は」、組は辞書の 10 件）、`profile-rerank10`・`profile-correct3`（空白つきの短いプロフィール）、`profile-long-rerank10`（25 字を超える長いプロフィール＝切り詰め）。`LanguageModel` に `set_profile` を足した（Zenz が実装）。Rust で **150/150 一致**。既存の 4 記録は `meta` 行が増えただけで列は同じ（Kotlin が決定的な確認）
- **lm の計 1648/1648**（1498＋150）。`lm_match` は 5 ファイル・計 1648 の等号
- 本物の zenz の比較（`eval-zenzai`・`eval-context`）は「Kotlin の記録と照らした文の数」を出し、引けない・1位が違う・数が文の数と合わないと失敗（終了コード 1）にした。daily 102/102・daily2 100/100（7 方式とも）、context 60/60・context-right 20/20（文×方式）で全部照らせて違い 0
- engine 層の未対応 0 は、host の層を流せるようになってから（今は host の 126 が未対応のまま。フェーズ 3a の出口）
- 記録の作り直し: 上の「流し方」の `lm-record`（`daily2.tsv` を渡すと extra も書く）

## フェーズ 3 の入口の宿題 (3)（2026-11-30）: 未移植の領域の Kotlin の記録

- 再変換: golden の `reconvert`・`readingOf` の op と、場面の `dict.reverse`（逆引きの辞書）。`testdata/golden/engine-reconv.jsonl` の 12 場面（逆引きで読む文 12・覚えた文・できない状態（空・入力中・変換中・日本語オフ・300 字・読めない）・漢字かな英数の混在）
- 打ち間違いの直し: 場面の `dict.typo`。同じ engine-reconv の 9 場面（打ち間違いのあるローマ字 8 ＋ 直しが無い対照）。加えて辞書の層の記録 `testdata/nbest/typo-{daily,tests,typed-daily,typed-daily2,random}.tsv`（`typoCorrections` の結果を順に。typed-* は daily の読みにフリックの打ち間違いを入れたもの。`scripts/rust-phase1-dump.sh`）。同点の順が Java の HashMap の順に依存する正本
- 日付は (1) の前半で済み。Rust はこれらを「未対応 150」に数える（host の 126＋新しい 24。合格に含めない）。engine 層 373/373 は変わらず、既存の記録は 1 行も変わらない
- host の層の答えのステップは、フェーズ 3a で kanade-host を作るときに足す（engine の層には `rerank`・`predRank` の答えが既にある）。記録の口は GOLDEN.md「答えのステップ」

## 再変換と打ち間違いの直しを Rust へ（2026-12-11、REQ-269 フェーズ 2）
- `kanade-engine` に `reconvert.rs`（`reconvert`・`reading_of`・`can_reconvert`、`pieces_of` の区切りの少ない分け方）、`kanade-convert` に `typo.rs`（`FlickTypos` の表と `typo_corrections`）を足した。`DictSource` は `typo_correction` が立っていれば、文全体の N-best と文節の候補に直した候補を Kotlin と同じ位置に混ぜる（上位 3 件に打ったままの 1 位を残す、文節の読みは打った読みから切り出し直す）
- typo の同じコストの並びは Kotlin の `HashMap<String, Int>` を回した順に依存する。Rust は Java の `String.hashCode` と箱の数（16 から 0.75 で倍）で箱の順を求め、同じ箱の中は入れた順にして写した（1 つの箱が木になる場合は写していない。直しの候補は多くて数十なので起きない）。`typo-*.tsv` 5 本（661 読み）が全件一致
- 結果: `golden check` は engine 398/398（engine-reconv 24 を含む）・host 294/294・未対応 0。`golden_match` の試験は未対応 0 を求める形に替えた
- この決定は docs/decisions.md にも載せる（main の作業ツリーで REQ-263 が decisions.md を編集中だったので、merge を止めないようここに置いた。REQ-263 の commit の後に写す）

## フェーズ 3 の入口の宿題 (4)（2026-11-30）: 速さの本来の物差し（全体 − ネイティブ）

- 測り方: 文ごとに「全体の時間 − ネイティブ（kz_score・kz_verify・kz_greedy / JNI の同名）の呼び出しの時間の合計」を出し、方式ごとの中央値を比べる。Kotlin は `ZenzModel.nativeNanos`、Rust は `NativeZenz::native_ns`。`eval-zenzai` が「ネイティブの外 <方式>」の行を出す。辞書の最初の探索（10 件）は Rust が方式ごとに計測の中で行うので、Kotlin も文ごとにその時間を足してそろえた（最初の測定は Kotlin が辞書の探索を計測の外に置いていて不公平だった。直した）。順は Rust → Kotlin → Kotlin → Rust、この PC（x86 Linux）、daily 102 文・daily2 100 文、7 方式
- 結果（中央値、ms。2 回の値）: 7 方式×2 評価セットの 14 の物差しすべてで Rust が Kotlin より短い。Rust 0.19〜0.27（平均 0.224）、Kotlin 0.41〜0.61（平均 0.495）。**ネイティブの外の時間は Rust が約 2.2 倍速い**（辞書だけの変換の約 3 倍より小さいのは、Kotlin の「ネイティブ」の窓に JNI の配列の受け渡しが入って外から引かれるため。Rust の窓は FFI の呼び出しだけ）
- 全体の時間は同じ .so が支配するので差が見えない（前の表。直す L=3 で 72ms 対 72ms）。実際の IME が体感する「Rust にしたことで増減する時間」は上のネイティブの外のほう（約 0.27ms 短くなる）で、1 変換 30〜250ms の 1% 未満
- 不確かな点: Kotlin の JIT の温まり（最初の数文を含む。中央値なので影響は小さい）、Kotlin の窓に JNI の受け渡しが入ること、この PC だけ（M1・Fold 7 は未）

## 次にやること

1. フェーズ 3a（kanade-host）（decisions.md 2026-11-27 関門A の判断）
2. フェーズ 3（kanade-host。Rust への再変換・typo の移植を含む）: 並べ替えのスレッド、新しい依頼で古い依頼を止める（`CancelHandle` と `kz_clear_cancel`）

## 実機（Fold 7、arm64 Android）での確かめ（2026-11-28）

`scripts/rust-android.sh`（`aarch64-linux-android` 向けに kanade-tool を組み、adb で `/data/local/tmp/kanade-rust` へ送って流す。`KANADE_REPO_ROOT` で記録の置き場を指す）。

| 項目 | 結果 |
|---|---|
| engine 層の共通試験 | 242/242 場面一致（許した違い 0、未対応 126 は host 層） |
| 辞書の N-best・逆引き・表・ローマ字 | 699/699 読み、表は全部一致（PC と同じ） |
| 辞書だけの変換（10 件）の中央値 | 0.012〜0.049ms、95% 0.027〜0.102ms |
| エンジンの 1 キー（`handle` 33720 回） | 中央値 0.36µs、95% 2.71µs、99% 7.29µs、平均 1.09µs |
| 起動して「きょうはいいてんきです」を変換して終わるまで | 14ms（辞書は mmap） |
| 辞書を開いて bench を流す間の常駐メモリの最大 | 約 51MB（Kotlin の JVM デスクトップは約 123MB だが、物差しが違う。M1 の比較が関門B の基準） |

- 一致の数は PC（x86）と同じ。アーキテクチャの違い（浮動小数・整列・エンディアン）で外れる所は無かった
- zenz（本物の LM）は実機では流していない（Android 用の libkanade_zenz.so と gguf の送り込みが要る）。宿題 4 の「ネイティブを除いた比較」は別
- 速さは Kotlin の Android 実機の値を取っていないので、関門B の比較にはまだ使えない（Kotlin 側を同じ端末で測る手順が要る）
