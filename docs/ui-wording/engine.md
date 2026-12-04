# PC の版のエンジンの文言（前後）

2026-12-05。対象は Kotlin の `desktop/src/main`（`Ui.t`）と Rust の `rust/crates`（kanade-voice・kanade-server・kanade-settings・kanade-host）が画面に出す文。ログ（engine.log・標準エラー）・CLI の出力・コメントは対象外。

## 仕組み

- 文言は `resources/strings/engine/en.json`・`ja.json` の一組（英語が基準、キーは英語の意味の名前、差し込みは `{path}` のような名前付き）。数の入る文は `{"one": …, "other": …}` にして `count` の値で選ぶ（日本語は `other` だけ）。二つの数が入る読み込みの結果は、数の部分（`admin.import_settings`・`admin.import_files`）を先に作って `admin.import_done` に差し込む
- Kotlin: `desktop/build.gradle.kts` が `../resources` を resources に足し、`Ui`（`desktop/.../Ui.kt`）がクラスパスの `/strings/engine/<en|ja>.json` を読む。`Ui.t(key, "name" to value)`
- Rust: 新しい crate `kanade-strings` が `include_str!` で埋める。`kanade_strings::t(key, &[("name", &value)])`、言語を指定するときは `text(english, …)`。`kanade_settings::ui` はその再輸出
- 表示の言語は OS に従う（日本語なら日本語、ほかは英語）。設定の `ui_language` は読み書き・書き出し/読み込みに残すが表示には使わない（Kotlin の `DesktopApp.apply`、Rust の `DesktopApp::apply` から言語を決める行を外した）
  - Rust: `KANADE_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG`。どれも無ければ Windows は `GetUserDefaultUILanguage`（主言語 0x11 なら日本語）、ほかは英語
  - Kotlin: JVM の表示のロケール（`Locale.Category.DISPLAY`）
- 鍵の抜けの試験: Rust `kanade-strings` の `keys_match`、Kotlin `UiStringsTest.keysMatch`（en と ja の鍵・差し込みの名前・数の形の有無が同じ。英語の数の形は one と other を持つ）。鍵が無いと Rust は debug の組み立てで止まり、ふだんは鍵そのものを出す
- golden: `host-voice.jsonl` は場面の `voice.ui`（ja・en）で言語を固定して流す（Kotlin は `Ui.english`、Rust は `set_voice_ui_english`）。今までどおり

## 前後

| 鍵 | 前（日本語） | 後（日本語） | 前（英語） | 後（英語） |
|---|---|---|---|---|
| `voice.listening` | 🎤 聞いています | （同じ） | 🎤 Listening | （同じ） |
| `voice.recognizing` | 🎤 認識中 | （同じ） | 🎤 Recognizing | （同じ） |
| `voice.stopped` | 🎤 止めました | 🎤 停止しました | 🎤 Stopped | （同じ） |
| `voice.stopped_no_speech` | 🎤 話さなかったので止めました | 🎤 停止しました（音声が検出されませんでした） | 🎤 Stopped (no speech) | 🎤 Stopped (no speech detected) |
| `voice.canceled` | 🎤 取り消しました | 🎤 キャンセルしました | 🎤 Canceled | （同じ） |
| `voice.mic_unavailable` | マイクを使えません | マイクを使用できません | Microphone unavailable | （同じ） |
| `voice.mic_lost`（Rust だけ） | 🎤 マイクが使えなくなりました | 🎤 マイクを使用できなくなりました | 🎤 Microphone unavailable | （同じ） |
| `voice.command` | 🎤 {名前} | （同じ） | 🎤 {name} | （同じ） |
| `voice.command.send` | 送信 | （同じ） | Send | （同じ） |
| `voice.command.next` | 次へ | 次の欄へ | Next | Next field |
| `voice.command.stop` | 止める | 停止 | Stop | Stop listening |
| `voice.command.undo` | 取り消し | （同じ） | Undo | （同じ） |
| `voice.command.clear` | 全部消す | すべて削除 | Clear | Clear all |
| `admin.import_done` ほか | 設定 N 件、ユーザー辞書・スニペット M 件を読み込みました | （同じ） | Imported N settings and M dictionary/snippet files | 単数・複数を分けた（1 setting / 1 dictionary/snippet file） |
| `admin.export_done` | 書き出しました: {path} | （同じ） | Exported: {path} | Exported to {path} |
| `admin.learning_reset` | 覚えたものを消しました | 学習をリセットしました | Cleared the learned conversions | Learning has been reset |
| `admin.input_log_deleted` | 入力の記録を消しました（N 日分） | 入力の記録を削除しました（N 日分） | Cleared the input log (N days) | Deleted the input log (1 day / N days) |
| `admin.unknown_command` | 知らない頼みごとです: {command} | 不明なコマンドです: {command} | Unknown request: {command} | Unknown command: {command} |
| `admin.unavailable` | できません | 利用できません | Not available（Rust は日本語だけだった） | Not available |
| `settings_file.not_kanade` | Kanade の設定のファイルではありません | （同じ。Android と同じ） | This is not a Kanade settings file | This isn't a Kanade settings file |
| `settings_file.newer_version` | 新しい Kanade で書き出したファイルです | 新しいバージョンの Kanade で書き出したファイルです。Kanade をアップデートしてから読み込んでください | This file was exported by a newer Kanade | This file was exported by a newer version of Kanade. Update Kanade, then import it |

声のコマンドの名前は Android の `ime_voice_command_*` の名詞の形（送信・次の欄へ・停止・取り消し・すべて削除。英語も同じ）にそろえた。Android は実行の後に「停止しました」「取り消しました」「すべて削除しました」と出すが、エンジンは押した名前を出す作りなので名詞のままにした。

録音の停止は RULES.md の「止めました→停止しました」に合わせた。Android の `ime_voice_stopped` は「終了しました」で、言い方が分かれている（どちらにそろえるかは取りまとめ役の判断）。

## 確かめた結果（2026-12-05、この機械で nice を付けて。claude-lab はテンプレート作りがロックを持っていて使えなかった）

- golden を Kotlin で録り直し（`./gradlew :dictool:run --args="golden record <絶対パス>/testdata/golden"`、辞書つき）: 変わったのは `host-voice.jsonl` だけ（58 行）。違いは文言だけ（キャンセルしました 44・停止しました 64・使用できません 25・コマンドの名前 4・音声が検出されませんでした 1 か所）
- Rust `golden check`: engine の層 374/374・host の層 294/294（host-voice 86/86）・log-json 583 行一致
- Kotlin `:core:test :desktop:test --rerun-tasks`（辞書つき）合格。`UiStringsTest` 2 本を含む
- Rust `cargo test --workspace`（辞書つき）211 件合格、`cargo clippy --workspace --all-targets -- -D warnings` 無警告
- `cargo check --target x86_64-pc-windows-gnu`（kanade-strings・kanade-settings・kanade-voice・kanade-host・kanade-server）通過
- 試験の中で古い文言を直に書いていた `kanade-server/tests/desktop_voice.rs` の 1 か所は鍵から引く形に直した

## 確かめられなかったこと

- Windows の実機で `GetUserDefaultUILanguage` から日本語・英語に分かれること（組み立ての型チェックだけ）
- Mac で `KANADE_LANG` を渡して起こしたときの表示（Mac 側の担当が入れる）
- `resources/` は repo の最上位にあり、Rust は `include_str!("../../../../resources/...")` で読む。`rust/` だけを別の機械へ写して組むと通らない（win-vm の写しを作るときは `resources/strings/engine` も一緒に写す）
