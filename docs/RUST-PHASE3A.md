# Rust フェーズ 3a（kanade-host・デスクトップの入力）の今の状態

設計は docs/RUST-PHASE3A-DESIGN.md（8 章が手順）。経緯は docs/decisions.md の 2026-11-30 の各項。

## できたこと

| 手順 | 中身 | 確かめ |
|---|---|---|
| 0（Kotlin） | 届ける関数の切り出し、golden の答えのステップ・`record`・予測、host-special・host-afuzz・log-json の記録 | `:core:test :desktop:test`、既存の記録は不変 |
| 1 | kanade-host（protocol・winkey・state・host）、golden の host 層 | host の層 207/207、engine 層 373/373（再変換 24 は未対応） |
| 2 | 並べ替えの作業のスレッドと中断（`jobs.rs`、R1〜R7）、`kanade-tool zenz-stress` | 下の「中断の試験」 |
| 3 | `kanade-log`（`InputLogWriter`・`encode_event`）、`Host::enable_input_log`・`disable_input_log`・`save_input_log`・`clear_input_log`、`golden check` の log-json.txt | **log-json.txt 575 行すべてバイト一致**（壊すと落ちることも確認）、Kotlin `InputLogWriterTest` 8 つ＋`tail` の写し 9、host の付け外し 1（`kanade-host/tests/input_log.rs`） |
| 4 | `kanade-server`（lib＋bin `kanade-engine`）: `socket.rs`（AF_UNIX の待ち受け・つなぎごとに読みと書きのスレッド・`Client` の実装）、`resources.rs`（辞書・`.kgz` の展開）、CLI `serve`・`send`・`zenz`。`golden check --socket` | **host の層 207/207 をソケット越しで全件一致**（engine 373/373 不変）、`kanade-server/tests/socket.rs` 4 つ、本物の辞書・zenz で `serve` を起こして `send` が返事を受けた |

## 流し方

手順 4（kanade-server）:

```sh
cd rust && cargo build --release -p kanade-server           # bin は target/release/kanade-engine
# 辞書は KANADE_DATA（.kgz のままでも展開して読む。無ければ ../data、app/build/generated/kanadeAssets）。zenz は KANADE_ZENZ_LIB と <data>/zenz.gguf
KANADE_DATA=$D target/release/kanade-engine serve --socket $S/e.sock &
target/release/kanade-engine send --socket $S/e.sock "hello	1	1	fake" "focus	1"   # タブ区切りの行をそのまま送り、1 秒のあいだに届いた行を出す
KANADE_DICT_DIR=$D cargo run --release -p kanade-tool -- golden check --socket   # host の層をソケット越しで（約 30 秒）
```

```sh
D=$(mktemp -d); scripts/rust-dict-prepare.sh "$D"
cd rust && KANADE_DICT_DIR=$D cargo test            # 単体（kanade-host の tests/worker.rs は約 7 秒）
KANADE_DICT_DIR=$D cargo run --release -p kanade-tool -- golden check
# 本物の zenz（既定は .cache/host-zenz/libkanade_zenz.so と app/build/generated/kanadeAssets/zenz.gguf。
# KANADE_ZENZ_LIB・KANADE_ZENZ_MODEL で替える）
KANADE_DICT_DIR=$D cargo run --release -p kanade-tool -- zenz-stress ../app/build/generated/kanadeAssets/eval-daily.tsv [文の数]
```

`zenz-stress` は中断のたびに llama.cpp が `llama_decode: failed to decode` などを標準エラーに出す（中断の知らせで、失敗ではない）。

## 中断の試験

### 単体（偽のモデル。`rust/crates/kanade-host/tests/worker.rs`）

偽のモデルは旗を見ながら乱数の長さ（0〜150µs）回る。旗の上げ下ろしと「走り切った」の判定は同じ錠の中。

- (a)(b) 依頼 2 万回（並べ替え 2/3・予測 1/3、間は 0〜120µs の乱数）×種 3 つ。約 20 回に 1 回、静かになるのを待って最後の依頼が 2 秒以内に届くかを確かめる。最新でない仕事が走り切った回数は 0。届いた id は増える一方。1 回の流しで走り切り 約 7,500・中断 約 8,000
- (c) 手が空いているときに旗が上がっていても、次の仕事は止まらない
- (d) 依頼を積み続けている最中の close（種 19 個）。1 秒以内に終わり、開いたモデルは作業のスレッドが落とす。閉じた後の依頼は積まない
- (e) 本物の `Host::on_line`（偽の辞書）から入って、答えが Client に id 0 の `compose`…`done` で届く。確かめて直すの設定では文全体の依頼で `verify` が呼ばれる。予測の答えも届く
- (f) 届ける途中に積んだ依頼も、また走って届く
- モデルが開けなければ受け箱を閉じ、engine.log に 1 行。Host を落とすと作業のスレッドも終わる
- 試験の強さ: 世代の確かめを外すと 3/3 で落ちる。cancel を受け箱の錠の外に出す壊し方は、間が数 ns で捕まらない（錠の中で呼ぶ作りで守る。decisions.md）

### 本物の zenz（`kanade-tool zenz-stress`）

daily の 102 文を、読みの頭から 1 文字ずつ伸ばして依頼する（1 文字ごとに、確かめて直す L=3 の文全体の並べ替えと、辞書の上位 5 件の予測の並べ替えを積む。間は 0〜80ms の乱数、種固定）。文の最後の依頼だけ答えを待つ。同じ依頼を止めずに順に流した答え（基準。作業のスレッドと同じ口）と比べる。zenz のスレッド数は eval-zenzai と同じ 4。

2026-11-30、この PC（8 コア）:

| 物差し | 結果 |
|---|---|
| 文・依頼 | 102 文、依頼 1215 組 |
| (a) 固まった文（2 秒で答えなし） | **0** |
| (b) 届いた答えのうち基準と違うもの | **0**（並べ替え 491・予測 2 が届いた） |
| (c) 文の最後の 1 位が基準と違う文 | **0**（合格は 2 文まで） |
| 中断 | 並べ替え 676、予測 452（cancel 1628 回）。取り出した後に世代で捨てた 0 |
| cancel から中断で抜けるまで | 中央値 2.1ms、95% 11.2ms、最大 21.7ms（1128 回） |
| 最後の依頼から答えまで | 中央値 81.4ms、95% 148.8ms、最大 237.0ms |
| かかった時間 | 基準 315s ＋ 試し 約 2 分 |

- 予測は 1113 件積んで 2 件しか届かない。打っている間は、次の文字の並べ替えが予測を止める（Rust の R2。Kotlin は JNI が呼ぶたびに旗を下ろすので、たいてい走り切る）。打つのを止めた後は、最後の並べ替えの後に予測が走るので届く（この試しでは最後の依頼に予測を付けていない）。手順 6 で、打ち終えてから予測が出るまでの時間を Kotlin と比べる
- 止めた後の仕事（KV を捨てて文脈を頭から作り直す）の答えが、止めずに流した答えとすべて一致した

## 手順 4（kanade-server）の形と未了

- つなぎごとに読みのスレッド（`LineReader` で行を切って `Host::on_line`。1 行ごとに `catch_unwind`、落ちても必ず `disconnected`）と書きのスレッド（待ち行列 4096 塊。`Client::send` は `try_send` だけで、あふれたら socket を `shutdown` して切る）。読み手が終わっても socket は閉じず、残りの返事を書きのスレッドが書き切ってから閉じる（片方向だけ閉じて返事を待つ道具のため。最初は閉じていて試験で返事が落ちた）
- 既定のソケットの場所・古いソケットの置き換え・動いているエンジンの確認・engine.log（1MB で捨てる）は Kotlin と同じ
- **未了**: ① Windows（`uds_windows`＋icacls）はコードだけで、この PC では組んでいない・動かしていない ② `type`（キー列を同じプロセスで流す）と `dictool golden socket`（Kotlin のエンジンに同じ試験を当てる）は未実装。Kotlin 側の一致は、同じ記録を Kotlin の `GoldenTest` が in-process で通していることで代える ③ この PC で fcitx5 から 1 回つなぐ試しは、fcitx5 が動いていないので未実施（手順 6 のとき、または本人の環境で） ④ 日付の候補（「あした」など）は `DictSource` が起動時の時刻を 1 つ持つ作りで、`serve` は時刻を渡さない（出ない）。手順 5 の DesktopApp で今の時刻を渡し直す形にする ⑤ 設定（DesktopApp）は手順 5。今は `EngineSettings::default()`

## 手順 5（kanade-settings・DesktopApp の役）の形

- `kanade-settings`: `DesktopSettings`・`properties`（Java の `Properties.load`）・`Store`（置き場・保存・`import_android`・`export_android`）・`ui`。**Kotlin で録った見本（`testdata/settings`: props 17・import 9・保存の文面）と全件一致**（`rust/crates/kanade-settings/tests/golden.rs`。録り直しは `KANADE_RECORD=1 ./gradlew :desktop:test --tests '*DesktopSettingsGoldenTest*'`）。Kotlin の `DesktopStoreTest` 7 つの写し（`tests/store.rs`）と `properties` の単体 3
- `kanade-server/src/app.rs` の `DesktopApp`: 設定・ユーザー辞書・スニペット・学習の読み込み（学習は最初だけファイル、あとはエンジンが持つもの）・2 秒ごとの見張り・30 秒ごとと終わりの保存・入力の記録の付け外し（頭の `start`）・menu・admin（`import-android`・`export-android`・`clear-learning`・`clear-input-log`）。単体 10（`tests/app.rs`。`KANADE_DICT_DIR` が要る）: 起動の読み込み（設定・辞書・スニペット・前回の日本語・日付の時計）、見張りが読み直す、壊れた設定は今のまま、admin 4 つ、入力の記録の付け外し、`last_japanese` の保存
- 日付の候補: `DateCandidates::with_clock`。`serve` は地方時を渡す（手順 4 の未了 ④ は解消）。試験は「きょう」の候補に今年が入ること
- `serve` を本物の辞書で起こして確かめた: 設定の置き場が作られ（`settings.properties`・`user_dictionary.txt`・`snippets.txt`）、`hello` に返事があり、SIGTERM で「終わる」を書いて exit 0
- 数: `cargo test` 全通過・clippy 無警告・golden は engine 373/373・host 207/207（ソケット越しも全件）不変

### 手順 5 の未了
- Windows の表示言語（`Ui`）・Windows のコンパイル（`uds_windows`・`ctrlc`・`jiff`）は未実施
- 入力の記録の頭の `start` を実際のキーで書かせる通しの試験は無い（`kanade-log` の単体と、付け外しの log の行だけ）。手順 6 で本物のキーを流して確かめる
- 音声（`voice_*` 設定の host への取り付け・`earcons`）は 3b
