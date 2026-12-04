# Android の画面の日本語（前後）

2026-12-05、commit 1e83ec5。表の後に、両対応で変えたものを書く。

| ファイル・鍵 | 前 | 後 |
|---|---|---|
| strings_app.xml `app_category_tools_title` | 試験と記録 | テストと記録 |
| strings_app.xml `app_category_tools_summary` | 試し打ち・変換の試験・キー記録 | 試し打ち・変換のテスト・キー記録 |
| strings_app.xml `app_setup_allow` | 許可する | 許可 |
| strings_app.xml `app_tools_conversion_test` | 変換の試験 | 変換のテスト |
| strings_app.xml `app_tools_failed` | 失敗: %1$s | エラー: %1$s |
| strings_app.xml `app_tools_reload` | 読み直す | 再読み込み |
| strings_app.xml `app_tools_clear` | 消す | クリア |
| strings_app.xml `app_tools_input_log_clear_all` | 全部消す | すべて削除 |
| strings_app.xml `app_tools_input_log_clear_title` | 入力の記録を全部消しますか？ | 入力の記録をすべて削除しますか？ |
| strings_app.xml `app_tools_input_log_clear_body` | この端末に残した記録を全部消します。元には戻せません。 | この端末に残した記録をすべて削除します。この操作は元に戻せません。 |
| strings_app.xml `app_tools_input_log_clear_confirm` | 消す | 削除 |
| strings_app.xml `app_tools_input_log_cancel` | やめる | キャンセル |
| strings_app.xml `app_bench_zenz_load_failed` | zenz を読み込めなかった | zenz を読み込めませんでした |
| strings_app.xml `app_backup_import_confirm_title` | 設定を読み込みますか | 設定を読み込みますか？ |
| strings_app.xml `app_backup_cancel` | やめる | キャンセル |
| strings_app.xml `app_backup_error_newer_version` | 新しい Kanade で書き出したファイルです。Kanade を新しくしてから読み込んでください | 新しいバージョンの Kanade で書き出したファイルです。Kanade をアップデートしてから読み込んでください |
| strings_ime.xml `ime_voice_stopped_idle` | 🎤 終わりました（1分話さなかったため） | 🎤 停止しました（1分間話さなかったため） |
| strings_ime.xml `ime_voice_stopped` | 🎤 終わりました | 🎤 停止しました |
| strings_ime.xml `ime_voice_listening` | 🎤 聞いています（もう一度押すと終わります） | 🎤 聞いています（もう一度押すと停止します） |
| strings_ime.xml `ime_clipboard_clear_unpinned` | ピン留めしていないものを消す | ピン留め以外を削除 |
| strings_ime.xml `ime_clipboard_pin` | ピン留めする | ピン留め |
| strings_ime.xml `ime_clipboard_crop` | 切り抜く | 切り抜き |
| strings_ime.xml `ime_clipboard_cancel` | やめる | キャンセル |
| strings_ime.xml `ime_clipboard_edit_missing` | この項目は見つかりませんでした（期限で消えたか、削除されました）。 | この項目は見つかりませんでした（期限切れか、削除された可能性があります）。 |
| strings_ime.xml `ime_voice_cancelled` | 🎤 捨てました | 🎤 キャンセルしました |
| strings_ime.xml `ime_voice_command_stop` | 止めました | 停止しました |
| strings_ime.xml `ime_voice_command_clear` | 全部消しました | すべて削除しました |
| strings_input.xml `input_clear_learning` | 学習を消す | 学習をリセット |
| strings_input.xml `input_clear_learning_message` | 覚えた候補をすべて消します（ユーザー辞書は消えません）。 | 学習した候補をすべて削除します（ユーザー辞書は削除されません）。 |
| strings_input.xml `input_clear` | 消す | 削除 |
| strings_input.xml `input_remove` | 外す | 削除 |
| strings_input.xml `input_reset` | 戻す | リセット |
| strings_voice.xml `voice_cancel` | やめる | キャンセル |
| strings_voice.xml `voice_streaming_summary` | 話している途中の文字を出します（Nemotron を落としてあればそれで、なければ ReazonSpeech で）。 | 話している途中の文字を出します（Nemotron をダウンロード済みならそれで、なければ ReazonSpeech で）。 |
| strings_voice.xml `voice_metered_dialog_confirm` | ダウンロードする | ダウンロード |
| strings_voice.xml `voice_delete_dialog_text_custom` | 取り込んだファイルを消し、一覧から外します。 | 取り込んだファイルを削除し、一覧から外します。 |
| strings_voice.xml `voice_delete_dialog_text_downloaded` | ダウンロードしたファイルを消します。もう一度ダウンロードすれば使えます。 | ダウンロードしたファイルを削除します。もう一度ダウンロードすれば使えます。 |
| strings_voice.xml `voice_delete_dialog_confirm` | 削除する | 削除 |
| strings_voice.xml `voice_download_cancelled` | やめました（途中までの分は残り、次は続きからダウンロードします） | キャンセルしました（途中までの分は残し、次回は続きからダウンロードします） |
| strings_voice.xml `voice_download_failed` | ダウンロードできませんでした: %1$s（次は続きからダウンロードします） | ダウンロードできませんでした: %1$s（次回は続きからダウンロードします） |
| strings_voice.xml `voice_download_rename_failed` | ファイルの名前を変えられません | ファイル名を変更できません |
| strings_voice.xml `voice_note_reazon` | Nemotron を落としていないときは、話している途中の文字を出すのにも使います。句読点は「くてん」のように話して入れます | Nemotron をダウンロードしていないときは、話している途中の文字を出すのにも使います。句読点は「くてん」のように話して入れます |
| strings_voice.xml `voice_note_nemotron` | NVIDIA の逐次認識のモデルです。落としてあれば、話している途中の文字はこれで出し、話し終わったら「適用」したモデルの文で書き換えます | NVIDIA の逐次認識のモデルです。ダウンロード済みなら、話している途中の文字はこれで出し、話し終わったら「適用」したモデルの文で書き換えます |
| strings_voice.xml `voice_auto_punctuation_summary` | 切ると、音声認識が自分で付ける「、」「。」を外し、話して入れた句読点だけにします。 | オフにすると、音声認識が自分で付ける「、」「。」を外し、話して入れた句読点だけにします。 |

## 英語側（日本語に合わせて直したもの）

| 鍵 | 前 | 後 |
|---|---|---|
| ime_voice_cancelled | 🎤 Discarded | 🎤 Canceled |
| voice_download_cancelled | Stopped (the partial download is kept, …) | Canceled (the partial download is kept, …) |
| app_tools_failed | Failed: %1$s | Error: %1$s |
| input_clear_learning | Clear learning | Reset learning |

## 両対応（2026-12-05）
- 仕組みは前から Android 標準の values（英語・基準）と values-ja（日本語）。コードに直に書いた画面の文言は無かった（候補の説明の対応表・ログ・キーの字は除く）
- アプリの中の「表示言語」（その他 → 表示言語）を外した。言語は端末の言語に従い、Android 13 以降は端末の設定の「アプリの言語」でも選べる（`res/xml/locales_config.xml`）。消した鍵: app_category_language_title/summary、app_language_title/description/system/japanese/english/requires_android13
- 数の入る文を plurals に: app_tools_input_log_days_value、app_backup_settings_count・app_backup_files_count（app_backup_imported に差し込む）、app_bench_cases・app_bench_threads（app_bench_eval_header に差し込む）、app_bench_eval_threads、ime_clipboard_sensitive_hint、voice_bench_threads。app_tools_input_log_stats は日数を plurals で作って差し込む
- 鍵の抜け・差し込みの食い違いは `app/src/test/.../StringResourcesTest.kt` で見る
