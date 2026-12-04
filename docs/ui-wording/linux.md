# Linux の画面の日本語（前後）

2026-12-05、commit 1e83ec5（文言の見直し）。対象は設定の画面の QML 版（`linux/settings/qt`）・GTK 版（`linux/settings/kanade-settings-gtk.py`）と fcitx5 のアドオン（`linux/fcitx5/src/kanade.cpp`）。表の後に、両対応で変えたものを書く。

| ファイル | 前 | 後 |
|---|---|---|
| GTK 版 | {name} の大きさが合いません | {name} のサイズが合いません |
| GTK 版・InputPage.qml | 打つたびに変換した結果を出します。切ると Space を押すまでかなのままです | 打つたびに変換した結果を出します。オフにすると Space を押すまでかなのままです |
| GTK 版・InputPage.qml | 覚えたものを消す | 覚えたものを削除 |
| GTK 版・InputPage.qml | 学習した変換をすべて消します（ユーザー辞書は消えません） | 学習した変換をすべて削除します（ユーザー辞書は消えません） |
| GTK 版・BackupPage.qml・InputPage.qml・PairPage.qml | 消す | 削除 |
| GTK 版・InputPage.qml | 覚えたものを消しますか？ | 覚えたものを削除しますか？ |
| GTK 版・BackupPage.qml・InputPage.qml・PairPage.qml・VoicePage.qml | やめる | キャンセル |
| GTK 版・BackupPage.qml | 入力の記録を全部消しますか？ | 入力の記録をすべて削除しますか？ |
| GTK 版・BackupPage.qml | この PC に残した記録を全部消します。元に戻せません | この PC に残した記録をすべて削除します。元に戻せません |
| GTK 版 | 消しました | 削除しました |
| GTK 版・VoicePage.qml | 押している間だけ録音するキーを足す… | 押している間だけ録音するキーを追加… |
| GTK 版・VoicePage.qml | 変える… | 変更… |
| GTK 版・VoicePage.qml | 録音を終えたときに、句読点付きの文を作るモデルです。使うには落としておきます（途中で止めても続きから落とせます）。 | 録音を終えたときに、句読点付きの文を作るモデルです。使うにはダウンロードしておきます（途中で止めても続きからダウンロードできます）。 |
| GTK 版・VoicePage.qml | Ctrl・Alt などと組み合わせたキーを押します（Esc でやめる） | Ctrl・Alt などと組み合わせたキーを押します（Esc でキャンセル） |
| GTK 版・VoicePage.qml | F9・右 Alt など、ふだん使わないキーを押します（Esc でやめる） | F9・右 Alt など、ふだん使わないキーを押します（Esc でキャンセル） |
| GTK 版・VoicePage.qml | 止める | 停止 |
| GTK 版・VoicePage.qml | 消す（ゴミ箱へ） | 削除（ゴミ箱へ） |
| GTK 版・VoicePage.qml | 落とす | ダウンロード |
| GTK 版 | {model.name} を落としました | {model.name} をダウンロードしました |
| GTK 版 | 落とせませんでした: {error} | ダウンロードできませんでした: {error} |
| GTK 版・PairPage.qml | 探す | 検索 |
| GTK 版・PairPage.qml | 足す | 追加 |
| GTK 版・PairPage.qml | 直す | 編集 |
| GTK 版・BackupPage.qml | 全部消す | すべて削除 |
| GTK 版・BackupPage.qml | 消す… | 削除… |
| models.cpp |  の大きさが合いません |  のサイズが合いません |
| models.cpp |  を落としました |  をダウンロードしました |
| models.cpp | 落とせませんでした:  | ダウンロードできませんでした: |
| fcitx5 のメニュー・BackupPage.qml・GTK 版（engine.log を開くもの。両対応のときに直した） | 記録／記録を開く | ログ／ログを開く（英語 Log／Open log） |

直さなかったが迷ったもの:

- 「ファイルを選ぶ…」「保存先を選ぶ…」: 標準のアプリなら「ファイルを選択…」だが、動詞のボタンで決まりに反してはいないので残した
- 録音の切り替えキーの「使わない」ボタン: 「オフ」も考えたが、副題の「使わない」と対になっていて意味が通るので残した
- 録音キーのツールチップ「外す」: キーそのものを消すわけではないので「削除」にしなかった
- 「（ユーザー辞書は消えません）」: 「削除されません」より自然なので残した
- 設定ファイル（settings.properties）に書くコメント（store.cpp と GTK 版の同じ表）: 画面ではなくファイルの中身。GTK 版と同じ文を tst_backend・compat.sh が照らしているので、日本語のまま触らなかった
- fcitx5 の状態の印「あ」「A」: 言語ではなく入力のモードの印なので訳さない

## 両対応

選んだ仕組み:

- QML 版: Qt の標準（QML は `qsTr("英語")`、C++ は `tr()`・`QT_TRANSLATE_NOOP`）。訳は `linux/settings/qt/i18n/kanade-settings_ja.ts`（文脈は QML のファイル名と Engine・Models・KeyCapture）。CMake の `qt_add_translations` で .qm にして `:/i18n` に埋める（`kanade_backend` に入れたので本体と tst_backend の両方に入る）。`src/i18n.cpp` が `QLocale::system().uiLanguages()` の一番目を見て、日本語なら訳（と Qt の部品の qt_ja）を入れる
- GTK 版: gettext（ドメイン `kanade-settings`）。文言は `_("英語")`・`ngettext`・`N_`（表に置くモデルの説明とキーの名前）。訳は `linux/settings/po/ja.po`。読むのは `kanade-settings-gtk.py` の隣の `locale/ja/LC_MESSAGES/kanade-settings.mo`
- fcitx5 のアドオン: fcitx5 の標準の `fcitx-utils/i18n.h`（ドメイン `fcitx5-kanade`、`N_` と `_`）。訳は `linux/fcitx5/po/ja.po`。CMake が msgfmt で `locale/ja/LC_MESSAGES/fcitx5-kanade.mo` を作り、アドオンは自分の .so の隣の `locale/` を `registerDomain` する（無ければ組み立てのときの `CMAKE_INSTALL_FULL_LOCALEDIR`）
- 言語の決め方は3つとも同じ: gettext と同じ順（ロケールが C でなければ `LANGUAGE`、次に `LC_ALL`・`LC_MESSAGES`・`LANG`）のいちばん先が `ja` なら日本語、ほかは英語。`LANGUAGE=en_US:ja` のように英語が先なら英語（gettext に任せると訳の無い en を飛ばして ja に落ちるため、一番目だけを見る）
- 画面の「表示」→「表示の言語」の選択を消した（QML 版・GTK 版）。`ui_language` は設定の既定・読み書きにそのまま残る（tst_backend で値が通ることを確かめる）
- 数の入る文: GTK 版の入力の記録の「{n} 日分、… MB」を ngettext にした（日本語は形が1つ）。QML 版には数の入る文が無い
- 英語の直し: 「Open the input log」→「Open input log」、「Open the log」→「Open log」、「Open the settings folder」→「Open settings folder」、「Choose where…」→「Choose location…」、「Delete (to Trash)」→「Move to Trash」、「Work with any input method.」→「Works with …」、エンジンの「The Kanade engine is not running (…)」→「The Kanade engine isn't running. Type one character with Kanade to start it.」、「Download failed: …」→「Couldn't download: …」、「Moved … to the trash」→「Moved … to the Trash」。モデル名の「（656MB）」は英語では「 (656MB)」（`%1 (%2)` を訳す）
- fcitx5 の入力モードの表示: 前は日本語のときも英語のときも「ひらがな」「Direct」だった。今は英語の原文「Hiragana」「English」、日本語の訳「ひらがな」「英字」（設定の画面の「英字」とそろえた）

ファイルの置き場所:

- `linux/settings/qt/i18n/kanade-settings_ja.ts`、`linux/settings/qt/src/i18n.{h,cpp}`
- `linux/settings/po/ja.po`
- `linux/fcitx5/po/ja.po`
- 抜けの確かめ: `linux/settings/tests/check-i18n.py`（python3 だけで動く。コードの文言と3つの訳を照らし、訳が無い・空・使われていない・差し込み（%1・{name}）が違う・fuzzy・unfinished を失敗にする。msgfmt があれば `--check` も通す）

組み立てに足した手順:

- QML 版の CMake: `find_package(Qt6 … LinguistTools)` と `qt_add_translations`。組む機械に lrelease が要る（Arch `qt6-tools`、Fedora `qt6-linguist`、Debian・Ubuntu `qt6-l10n-tools qt6-tools-dev`）。無いと QML 版は組まれず、build.sh は今までどおり GTK 版だけにする
- fcitx5 の CMake: `find_package(Gettext REQUIRED)` と msgfmt の手順、`${CMAKE_DL_LIBS}`（dladdr）
- `linux/build.sh`: GTK 版の .mo を msgfmt で `settings/locale/` に作り、アドオンの `locale/` を `fcitx5/` に写す。要るものに gettext を足した
- `linux/install.sh`: `fcitx5/locale` を `~/.local/share/kanade/fcitx5/` へ写す（settings は今までどおり丸ごと写るので .mo も入る）
- `linux/fcitx5/test/Containerfile`: gettext を足した（像は作り直していない。下の確かめは中で dnf で入れた）
- `docs/LINUX-USAGE.md` の「要るもの」に gettext と lrelease、表示の言語は OS に従うことを書いた。`SPEC.md` 11-4 に言語の決め方・訳の置き場所・確かめ方と、文言（ダウンロード・削除・ログ）を書いた
- 訳を足すとき: QML 版は `.ts` に足す（`lupdate qml src -ts i18n/kanade-settings_ja.ts` で拾い直してもよい）。GTK 版・fcitx5 は `.po` に足す。どちらも `check-i18n.py` を通す

確かめた結果（2026-12-05、podman の像 `localhost/kanade-fcitx5-test`（Fedora 44）に gettext・qt6-qtbase-devel・qt6-qtdeclarative-devel・qt6-linguist・libxkbcommon-devel・libadwaita を入れて、リポジトリを読むだけでつないだ。手順は `.cache/ui/linux/build-in-podman.sh`（git の外））:

- `check-i18n.py`: ok（QML 版 162・GTK 版 158・fcitx5 8 の文言に抜けなし）
- fcitx5 のアドオン: 組めた。`locale/ja/LC_MESSAGES/fcitx5-kanade.mo` もできた
- QML 版（Qt 6.11.2）: 警告・エラーなしで組めた（lrelease で .qm を作って埋めた）
- tst_backend: 13 件すべて通過。新しい `language` は、言語の決め方（ja-JP・ja,en-US は日本語、en-US,ja-JP・C・空は英語）と、埋めた .qm を入れると「Ctrl+右 Alt」・エンジンの「動いていません」・BackupPage の「キャンセル」・Models の「x をダウンロードしました」になり、外すと英語に戻ることを見る
- compat.sh: GTK 版と QML 版が同じファイルを書くことを5つとも確かめた
- GTK 版（手元）: msgfmt で .mo を作り、`LANG=ja_JP.UTF-8` で「キャンセル」「ログを開く」「Ctrl+右 Alt」「3 日分、1.2 MB（/x）」・モデルの説明が日本語、`LANG=en_US.UTF-8` で英語になることを確かめた

確かめられなかったこと:

- 画面を開いての見た目（QML 版の `tests/shoot.sh` の日本語・英語、GTK 版の窓）。tst_backend で訳の中身は見たが、QML の qsTr が実際の窓で日本語になるところは撮っていない
- fcitx5 のメニュー・通知・入力モードの表示が、本物の fcitx5 の上で日本語・英語になるところ（inside.sh の試験はメニューを見ない）
- Qt 6.5〜6.6 での組み立て（確かめたのは 6.11）。`qt_add_translations` の書き方は 6.5 からあるもの
