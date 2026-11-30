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

- `kanade-settings`: `DesktopSettings`・`properties`（Java の `Properties.load`）・`Store`（置き場・保存・`import_android`・`export_android`）・`ui`。**Kotlin で録った見本（`testdata/settings`: props 17・import 9・保存の文面）と全件一致**（`rust/crates/kanade-settings/tests/golden.rs`。録り直しは `./gradlew :desktop:recordVectors`）。Kotlin の `DesktopStoreTest` 7 つの写し（`tests/store.rs`）と `properties` の単体 3
- `kanade-server/src/app.rs` の `DesktopApp`: 設定・ユーザー辞書・スニペット・学習の読み込み（学習は最初だけファイル、あとはエンジンが持つもの）・2 秒ごとの見張り・30 秒ごとと終わりの保存・入力の記録の付け外し（頭の `start`）・menu・admin（`import-android`・`export-android`・`clear-learning`・`clear-input-log`）。単体 10（`tests/app.rs`。`KANADE_DICT_DIR` が要る）: 起動の読み込み（設定・辞書・スニペット・前回の日本語・日付の時計）、見張りが読み直す、壊れた設定は今のまま、admin 4 つ、入力の記録の付け外し、`last_japanese` の保存
- 日付の候補: `DateCandidates::with_clock`。`serve` は地方時を渡す（手順 4 の未了 ④ は解消）。試験は「きょう」の候補に今年が入ること
- `serve` を本物の辞書で起こして確かめた: 設定の置き場が作られ（`settings.properties`・`user_dictionary.txt`・`snippets.txt`）、`hello` に返事があり、SIGTERM で「終わる」を書いて exit 0
- 数: `cargo test` 全通過・clippy 無警告・golden は engine 373/373・host 207/207（ソケット越しも全件）不変

### 手順 5 の未了
- Windows の表示言語（`Ui`）・Windows のコンパイル（`uds_windows`・`ctrlc`・`jiff`）は未実施
- 入力の記録の頭の `start` を実際のキーで書かせる通しの試験は無い（`kanade-log` の単体と、付け外しの log の行だけ）。手順 6 で本物のキーを流して確かめる
- 音声（`voice_*` 設定の host への取り付け・`earcons`）は 3b


## 手順 6（Kotlin との比較）

道具は `scripts/bench-engine.py kotlin|rust [--zenz on|off] [--runs N]`。使い捨ての設定・状態の置き場で `serve` を起こし、ソケットから `hello`・`focus`・本物のキー（`key d/u`）を流す。打つのは 5 文（128 キー押し。ローマ字 → Space で変換 → Enter で確定。1 文字ごとに 70ms 空ける）。「起動から最初のキー」は、プロセスを起こした瞬間から最初のキーの `done` が返るまで。常駐メモリは `VmRSS`。1 キーの CPU は、プロセス全体（全スレッド）の user+sys を打つ前後で引き、静かなときの CPU（実測 0〜0.003 s/s）を引いて 128 で割る。zenz が入るとその推論の CPU も含む。2026-11-30、この PC（8 コア）、各 3 回の範囲:

| 物差し | Rust（zenz なし） | Kotlin（zenz なし） | Rust（zenz あり） | Kotlin（zenz あり） |
|---|---|---|---|---|
| 起動 → 最初のキーの返事 | **226〜237ms** | 499〜573ms | 222〜233ms | 470〜685ms |
| 最初のキーの返事そのもの（キー送信→done） | 0.2〜0.3ms | 18〜29ms（JIT 前） | 0.2〜0.5ms | 14〜33ms |
| 起動 CPU（最初のキーまで） | 0.21s | 0.98〜1.05s | 0.20〜0.21s | 0.88〜1.11s |
| 常駐 RSS（起動直後） | **34MB** | 114〜115MB | 34MB | 111〜121MB |
| 常駐 RSS（5 文打った後） | **62〜63MB** | 156〜158MB | 111MB | 202〜210MB |
| 1 キーの CPU | **0.2ms** | 5.6〜5.7ms | 99.7〜105.9ms | 105.7〜112.1ms |
| キー → done の中央値 / 95% | 0.33〜0.34 / 1.5〜2.4ms | 0.76〜0.79 / 4.8〜6.6ms | 0.36〜0.44 / 2.9〜4.1ms | 0.87〜0.99 / 5.1〜8.6ms |

- 辞書だけ（zenz なし）は Rust が起動 2 倍以上速く、メモリは約 1/3、1 キーの CPU は約 1/28。キーの返事そのものは Kotlin も十分速い（ms 以下）が、最初の 1 キーだけ JIT 前で 15〜30ms かかる
- zenz ありの 1 キーの CPU（約 100ms）は推論が支配していて、Rust と Kotlin に差は小さい（Rust が 5〜10% 少ない）。zenz は同じ llama.cpp のネイティブなので予想どおり。メモリの差（Rust 111MB 対 Kotlin 約 205MB）は、JVM のヒープの分
- 注意: Rust の zenz は最初に要るときに作業のスレッドで開くので、起動直後の RSS・起動時間に zenz の読み込みは入らない（打った後の RSS に入る）。Kotlin は起動時に開く
- **起動から zenz の並べ替えが届くまで**（2026-12-01、`scripts/bench-engine.py <kind> --latency`。起動してすぐ「kyou」を打ち、id 0 の compose・cands が初めて届くまで）: Rust 272〜405ms（3 回）、Kotlin 570〜792ms（3 回）。Rust は最初の仕事で開くが、それでも速い
- **打ち終えてから並べ替え・予測が届くまで**（同じ道具。5 文を 70ms ごとに打ち、最後のキーの done から 5 秒のあいだに届いた id 0 の compose・cands）: 中央値 Rust 144〜207ms、Kotlin 147〜150ms（3 回のうち 1 回は 15ms）。5 文のうち届いたのは Rust 2、Kotlin 2〜3（残りは打ち終えた時点で答えがそろっている・並べ替えても変わらないので行が出ない見込み）。差は 1 回の推論（約 100ms）の範囲で、手順 2 の仮決定（打っている間は予測を止める）を戻す理由は見えない

### fcitx5 から Rust エンジンへつなぐ試し（podman の中の本物の fcitx5）

この PC には fcitx5 が無く sudo が off なので、root の要らない podman の中（Fedora 44・fcitx5 5.1.23・Xvfb・dbus）で行った。道具と流し方は **docs/FCITX5-TEST.md**（`linux/fcitx5/test/run.sh [--zenz]`）。2026-11-30:

- アドオンを組んで入れ、fcitx5 を起こすと、**アドオンが Rust の `kanade-engine serve` を自分で起こし**（`KANADE_ENGINE`）、つないで `hello` を送った。止めると engine.log に「終わる」
- D-Bus の入力の口（fcitx5-gtk などと同じ `org.fcitx.Fcitx.InputContext1`）と、候補の窓は kimpanel（GNOME の Wayland の拡張と同じ `org.kde.impanel2`）で受けて、13 の確かめが全部通った: 17 キーを食べる・ライブ変換の入力中の文字「今日はいい天気です」・Space で候補の窓・Enter で確定・Space で次の候補・数字で選んで確定・Escape で取り消し・BackSpace
- GTK3 の入力欄（`GTK_IM_MODULE=fcitx`）に xdotool で X のキーを打ち、欄に「今日はいい天気です」が入った
- zenz ありでも全部通り、候補の順が zenz で変わった（「あい」が「愛」でなく「あい」のまま、など）
- 素で 3 回・zenz で 1 回、揺れなし
- 分かったこと: D-Bus の口から `ClientSideInputPanel`（1<<39）を名乗っても fcitx5 は落とす（`SetSupportedCapability` を先に呼んでも cap は 0x12）。kimpanel は窓の役が `impanel2` を名乗ると、候補を知らせでなく窓の役の関数 `SetLookupTable` を呼んで渡し、頁の印（「1/8」）を札の無い頭の行に入れる
- **残り**: 本物のデスクトップ（GNOME の Wayland の下線・候補の窓の位置・Electron・端末）は本人の環境で。手順は docs/FCITX5-TEST.md の 2 章（sudo で fcitx5 を入れる）
