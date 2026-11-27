# Rust 書き直し フェーズ 2（エンジンと zenz・関門A）の今の状態

設計は `docs/RUST-PHASE2-DESIGN.md`（8 章「審査での修正」が本文より優先）。判断の理由は `docs/decisions.md` 2026-11-27。この文書は上書きで今の状態だけを書く。

## 今の状態（2026-11-27）: 手順 0〜4 が済んだ。engine 層の全場面が Kotlin と一致

| 場面 | 数 | 一致 |
|---|---|---|
| `engine-seeds.jsonl`（host の seeds から作った） | 26 | 26 |
| `engine-fuzz.jsonl`（host の fuzz から作った） | 100 | 100 |
| `engine-special.jsonl`（engine 専用: 答えの遅れ・入れ替え・古い id・空、3-8 の 64 件と追い出し、文節の並べ替え、ReplaceLast、予測、辞書なし、設計 8 章 1 の 2 つの列、設定・スニペットの差し替え） | 16 | 16 |
| `engine-efuzz.jsonl`（答えも混ぜたでたらめな op。100 場面×41 op） | 100 | 100 |
| 計 | 242 | **242**（許した違い 0、`allowed.json` は作っていない） |

- host の層（`seeds.jsonl` 26・`fuzz.jsonl` 100）は Rust では「未対応 126」として数える（フェーズ 3）。飛ばしは 0
- 比べ方が空振りしていないことは、記録の `consumed`・`anchor` を 1 か所ずつ書き換えて違いが出ることで確かめた
- Kotlin の `:core:test :desktop:test`、Rust の `cargo test`（辞書あり）・`cargo clippy --all-targets -- -D warnings`・`cargo fmt --check` が通る

## 作ったもの

| 場所 | 中身 | 行数の目安 |
|---|---|---|
| `desktop/.../EngineHost.kt` | 記録の口 `engineTap`（`EngineCall`）。エンジンを呼ぶ所を `handle`・`commitAll`・`resetEngine` に寄せた | 差分 約 40 |
| `desktop/.../GoldenEngine.kt` | engine 層の op・命令の JSON、host の場面からの変換、engine 専用の場面、efuzz、記録と読み | 約 550 |
| `desktop/.../Golden.kt`・`GoldenSeeds.kt`・`GoldenTest.kt` | 偽の辞書の予測、tap の受け取り、engine 層を素の InputEngine で流し直す試験 | 差分 約 60 |
| `rust/crates/kanade-dict` | `AccessOrderMap`（LinkedHashMap の accessOrder）、`LearningHistory`、`parse_pairs`・`UserDictionary`、`Snippets`、`EmojiShortcodes`（core の tsv を埋め込み） | 約 550 |
| `rust/crates/kanade-engine` | 型（`types.rs`）、`FakeSource`、エンジン（`engine.rs` 入力中・`convert.rs` 変換中・`predict.rs` 予測の窓・`emoji.rs` 絵文字）、単体試験（片割れの代用対の left、8 章 1 の列、FuzzTest の写し 2000 回） | 約 2550（fmt 後） |
| `rust/crates/kanade-tool` | `golden check`（`golden.rs`）と結合試験 `tests/golden_match.rs`（辞書不要） | 約 460 |

状態の型は設計どおり S-c: `Session`（入力をまたぐもの）＋`Composition`（入力 1 回分。reset で消す。絵文字の相の間も生きている）＋`Phase{Typing, Converting(Conv), Emoji(EmojiState)}`。`reconvert_original` は Composition、`seg_rerank` は Converting の欄。辞書は `Option<Arc<dyn CandidateSource>>`（`CandidateSource: Send + Sync`、`learn` は `&self`）。時刻は `now_ms: i64` を引数で受け、記録は受け箱（`set_recording`・`drain_events`。出来事を作る処理は手順 8）。

## 流し方

```sh
# Kotlin の記録を作り直す（エンジンの動きを変えたとき。host 層と engine 層を両方書く）
export JAVA_HOME=$HOME/.local/opt/jdk-21.0.12.1+1
./gradlew :dictool:run --args="golden record $PWD/testdata/golden"
./gradlew :core:test :desktop:test          # GoldenTest が engine 層も素の InputEngine で流し直す

cd rust
cargo run -p kanade-tool -- golden check    # 辞書は要らない
cargo test                                  # kotlin_match（フェーズ 1）は KANADE_DICT_DIR が要る
```

## 入れていないもの（設計 2 章の「外す」）

- 再変換・`readingOf`（`remember` で表は作っている）、typoCorrections、日付の候補、`DictionaryCandidateSource`（手順 8）、入力の記録の出来事（受け箱の口だけ。手順 8）、タップ補正・グライド、音声・host・スレッド（フェーズ 3）
- 偽の辞書では `isLearned`・`corrected`・`convertWithPrefix`・`reverseReading` がいつも偽・空なので、これらの道は共通試験で通っていない（本物の辞書の場面は手順 8）

## 不確かな点・分かったこと

- Kotlin の不具合は見つからなかった。癖は設計 8 章どおり全部写した。記録で目に見える癖: (1) `a`→`{BS}`→`:r` の最中に古い答えが届くと `compose(":r")` を出し直す、(2) 日本語を切った後に古い答えが届くと `compose("")` を出す、(3) 並べ替え済みの文節へ戻ると古い `SegRerank` が残り、焦点の外の文節の答えが入って未確定の文字が変わる（候補の窓は焦点の文節のまま）、(4) 言語モデルが候補に無い文字を返すと、それが 1 位・文節の候補に入る（`X{あい}`）
- `KeyInput::Text(u16)` に片割れの代用対を渡す道は共通試験の外。左文脈の `takeLast(40)` が絵文字を割ると、依頼の `left` に片割れが残ることは Rust の単体試験で押さえた（UTF-8 にするときの 0x3F は kanade-lm の仕事）
- engine-fuzz は片割れの代用対が出た場面を捨てて作り直している（今の種では作り直しは起きていないかもしれない。数は数えていない）
- 速さはまだ測っていない（手順 7）

## 次にやること

1. 手順 5: `native/zenz_bridge.cpp` の本体を共通の関数に括り出し、C の口（`kz_*`、`kz_clear_cancel` を含む。設計 3 章と 8 章 2・8）を足す。Kotlin の eval-zenzai が基準値（daily L=3 95・daily2 94）と同じか、Android の組み立て（arm64・x86_64）が通るかで確かめる
2. 手順 6: `rust/crates/kanade-lm`（trait・prompt・Reranker・ReplayModel・ZenzModel を libloading で）、dictool に `lm-record`、kanade-tool に `lm-check`・`eval-zenzai`・`eval-context`。段②はネイティブとの境の記録を文×方式ごとに順に読む。片割れは 0x3F。`ln(1+i)` の 11 個を Kotlin のビットで照らす
3. 手順 7: `kanade-tool bench-engine`（engine の fuzz を流して 1 キーの時間、本物の zenz で直す L=3 の時間。Kotlin と同じ PC で）
4. 手順 8（関門の外）: 入力の記録の出来事、`DictionaryCandidateSource`、`dict: system` の engine 場面
