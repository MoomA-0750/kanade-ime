# macOS の画面の日本語（前後）

2026-12-05、commit 9efc402。行番号はその commit のもの。表の後に、そのあとの追加の直しと、両対応で変えたものを書く。

| ファイル:行 | 前 | 後 | 理由（決まりのどれ） |
|---|---|---|---|
| mac/ime/Sources/Setup.swift:148 | Kanade を入れられませんでした | Kanade をインストールできませんでした | IT 用語（インストール） |
| mac/ime/Sources/Setup.swift:151 | Kanade を入れました | Kanade をインストールしました | IT 用語（インストール） |
| mac/ime/Sources/Setup.swift:153 | Kanade を足してください | Kanade を追加してください | 見慣れた言い方 |
| mac/ime/Sources/Setup.swift:153 | 許可が要ります | 許可が必要です | 見慣れた言い方 |
| mac/ime/Sources/Setup.swift:153 | 「音声入力」から落とせます | 「音声入力」からダウンロードできます | 落とす→ダウンロード |
| mac/ime/Sources/Setup.swift:153 | もう消してかまいません | もう削除してかまいません | 消す→削除 |
| mac/settings/App.swift:13 / Attention.swift:105,138 | 確かめてほしいこと | 確認が必要な項目 | 報告文の言い回しを画面に出さない |
| mac/settings/Attention.swift:119 | 確かめてほしいことはありません | 確認が必要な項目はありません | 同上 |
| mac/settings/App.swift:161 | 切ると Space を押すまで | オフにすると Space を押すまで | 切ると→オフにすると |
| mac/settings/App.swift:194 | キーを通すアプリ（足す分） | キーを通すアプリ（追加分） | 見慣れた言い方 |
| mac/settings/App.swift:195 | カンマで区切って足します | カンマで区切って追加します | 見慣れた言い方 |
| mac/settings/App.swift:266,288 | 消す…（ボタン） | 削除… | 消す→削除 |
| mac/settings/App.swift:268 | 覚えたものを消す | 覚えたものを削除 | 消す→削除 |
| mac/settings/App.swift:269 | すべて消します（ユーザー辞書は消えません） | すべて削除します（ユーザー辞書は削除されません） | 消す→削除 |
| mac/settings/App.swift:290 | 入力の記録を全部消す | 入力の記録をすべて削除 | 全部消す→すべて削除 |
| mac/settings/App.swift:309 | 覚えたものを消しますか？ | 覚えたものを削除しますか？ | 消す→削除 |
| mac/settings/App.swift:310,320,583,663 | 消す（ボタン） | 削除 | 消す→削除 |
| mac/settings/App.swift:319 | 入力の記録を全部消しますか？ | 入力の記録をすべて削除しますか？ | 全部消す→すべて削除 |
| mac/settings/App.swift:327 | 消しました | 削除しました | 消す→削除 |
| mac/settings/App.swift:335 | 記録を全部消します | 記録をすべて削除します | 全部消す→すべて削除 |
| mac/settings/App.swift:358 | 外す（録音キーのボタン） | 削除 | ボタンは見慣れた動詞 |
| mac/settings/App.swift:370 | 押している間だけ録音するキーを足す… | 押している間だけ録音するキーを追加… | 見慣れた言い方 |
| mac/settings/App.swift:373 | 変える… | 変更… | ボタンは短い名詞 |
| mac/settings/App.swift:387 | アクセシビリティの許可が要ります | アクセシビリティの許可が必要です | 見慣れた言い方 |
| mac/settings/App.swift:393 | 「…サウンドエフェクトを再生」を切っていると | 「…」をオフにしていると | 切ると→オフにすると |
| mac/settings/App.swift:419 | 使うには落としておきます（途中で止めても続きから落とせます） | 使うにはダウンロードしておきます（途中で停止しても続きからダウンロードできます） | 落とす→ダウンロード |
| mac/settings/App.swift:446 | どちらも「Kanade」を入にします | どちらも「Kanade」をオンにします | 見慣れた言い方（macOS のスイッチはオン/オフ） |
| mac/settings/App.swift:513 | 止める（ダウンロード中のボタン） | 停止 | ボタンは短い名詞（続きから再開できるので「キャンセル」でなく「停止」） |
| mac/settings/App.swift:517 | 消す（ゴミ箱へ） | ゴミ箱に入れる | macOS の Finder と同じ言い方 |
| mac/settings/App.swift:520 | 落とす | ダウンロード | 落とす→ダウンロード |
| mac/settings/App.swift:587 | 探す（検索欄） | 検索 | 見慣れた言い方 |
| mac/settings/App.swift:605,655 | 足す | 追加 | ボタン・見出しは短い名詞 |
| mac/settings/App.swift:655 | 直す（編集の見出し） | 編集 | 見慣れた言い方 |
| mac/settings/App.swift:666 / Keys.swift:58 | やめる | キャンセル | やめる→キャンセル |
| mac/settings/Keys.swift:54,55 | （Esc でやめる） | （Esc でキャンセル） | やめる→キャンセル |
| mac/settings/App.swift:728,730 | 取り除く／取り除く… | アンインストール／アンインストール… | IT 用語 |
| mac/settings/App.swift:732 | Kanade を取り除く | Kanade をアンインストール | IT 用語 |
| mac/settings/App.swift:741 | Kanade を取り除きますか？ | Kanade をアンインストールしますか？ | IT 用語 |
| mac/settings/App.swift:742 | 取り除く（設定と辞書は残す） | アンインストール（設定と辞書は残す） | IT 用語 |
| mac/settings/App.swift:743 | 設定・辞書・音声のモデルも取り除く | 設定・辞書・音声のモデルも削除 | 消す→削除 |
| mac/settings/App.swift:745 | 落とした音声のモデルは、残すと入れ直したときに | ダウンロードした音声のモデルは、残すとインストールし直したときに | 落とす→ダウンロード、IT 用語 |
| mac/settings/App.swift:766 | Kanade を取り除きました。 | Kanade をアンインストールしました。 | IT 用語 |
| mac/settings/App.swift:771 | 取り除けませんでした: | アンインストールできませんでした: | IT 用語 |
| mac/settings/App.swift:881 | 組んだ日時 | ビルド日時 | IT 用語 |
| mac/settings/Attention.swift:37 | 日本語の「Kanade」を足します | 日本語の「Kanade」を追加します | 見慣れた言い方 |
| mac/settings/Attention.swift:43 | 使うのに要ります／「Kanade」を入にします／もう入なのに出るときは、前の版の許可／− で外し | 使うのに必要です／オンにします／オンなのに表示されるときは、以前のバージョンの許可／「−」で削除し | 版→バージョン、見慣れた言い方 |
| mac/settings/Attention.swift:49 | 音声入力に要ります／入にします | 音声入力に必要です／オンにします | 見慣れた言い方 |
| mac/settings/Attention.swift:57 | モデルを1つ落とします | モデルを1つダウンロードします | 落とす→ダウンロード |
| mac/settings/Attention.swift:61 | 選んだモデルを落としていません | 選んだモデルをダウンロードしていません | 落とす→ダウンロード |
| mac/settings/Attention.swift:62 | まだ落としていません。落とすか、落としたモデルを選びます | まだダウンロードしていません。ダウンロードするか、ダウンロード済みのモデルを選びます | 落とす→ダウンロード済み |
| mac/settings/Models.swift:90 | 落とせませんでした: | ダウンロードできませんでした: | 落とす→ダウンロード |
| mac/settings/Models.swift:128 | の大きさが合いません | のサイズが合いません | 見慣れた言い方 |

画面の名前に合わせて文書も直した: SPEC.md 12-7（題「確かめてほしいこと」→「確認が必要な項目」）、docs/MAC-USAGE.md（「Kanade を取り除く」→「Kanade をアンインストール」、「確かめてほしいこと」→「確認が必要な項目」）。

## そのあとの追加の直し（両対応と同時、未 commit）

| 場所（鍵） | 前 | 後 | 理由 |
|---|---|---|---|
| 入力メニュー・メニューバー `menu.log` | 記録 / Log | ログ / Log | engine.log を開くものは「ログ」（Windows に合わせた） |
| 設定の画面 `backup.log.title` | 記録を開く / Open the log | ログを開く / Open Log | 同上 |
| バージョン情報の場所 `about.locations.log` | 記録 / Logs | ログ / Log | 同上 |
| 設定の画面の「入力」 | 「表示」の節（表示の言語の選択） | 消した | アプリの中に言語の切り替えを置かない |

「入力の記録」（入力のログの機能。`input.inputLog.*`・`input.clearInputLog.*`・`input.inputLogFolder.title`）は「記録」のまま。

## 直さなかったが迷ったもの

- 入力メニューの「日本語入力にする」「英字入力にする」: 動作を言うメニュー項目として自然なので残した（「日本語入力に切り替え」も候補）
- 録音キーの「使わない」（トグルキーを外すボタン・状態）: 状態の表示と対で分かりやすいので残した（英語のボタンは Turn Off）
- zenz の方式「確かめて直す」「並べ替え」: Android と同じ名前なので残した
- 「…ファイル…を読みます」（読み込みの説明）、「PC の版だけの項目」: 意味は通るので残した
- 「確認が必要な項目」はサイドバーの題（SPEC 12-7 に「長いと切れる」とある）。前より短いので切れないはずだが、実機の表示は見ていない

## 両対応

- 仕組み: String Catalog。基準（sourceLanguage）は en、ja は訳
  - 設定の画面: `mac/settings/Resources/Localizable.xcstrings`（199 鍵。複数形 2 つ）、`mac/settings/Resources/InfoPlist.xcstrings`（表示名「Kanade Settings」/「Kanade の設定」）
  - 入力方式: `mac/ime/Resources/Localizable.xcstrings`（11 鍵: メニュー・インストールのダイアログ・起動中の表示）、`mac/ime/Resources/InfoPlist.xcstrings`（入力ソースの名前・マイクの許可の説明。前の `ime/Resources/{ja,en}.lproj/InfoPlist.strings` はこれに置き換え、元のファイルは `.trash/mac-ime-lproj/`）
  - 鍵は英語の意味の名前（`page.voice`・`input.liveConversion.detail`・`common.delete`・`menu.log` など）。差し込みのある鍵は `model.downloadFailed %@` の形
- コード: `T("日本語","English")`・`L.t(...)`・設定の `ui_language` で言語を決める `ja`／`uiJapanese` を消し、`String(localized: "鍵")` で引く。音声のモデルの説明は `VoiceModel.detail`、キーの名前は `KeyNames.label` の switch で鍵を引く
  - 言語は OS に従う（バンドルの `CFBundleDevelopmentRegion` を en にし、`CFBundleLocalizations` を en・ja に。日本語以外の OS は英語）。設定の画面の「表示」の節（表示の言語の選択）を消した。`ui_language` は settings.properties の既定値と書き出し・読み込みの形式には残る（読み書きはするが表示には使わない）
  - 入力方式がエンジンを起こすとき、`Locale.preferredLanguages` の先頭の言語コード（ja・en など）を `KANADE_LANG` に入れて渡す（`EngineLink.swift`。LANG が無ければ従来どおり ja_JP.UTF-8 / en_US.UTF-8 も入れる）
  - 数の入る文: 「話さなければ止める」の 30 秒・1 分・2 分を `duration.seconds %lld`・`duration.minutes %lld`（英語は one/other）に。ダウンロードの進み具合は `Text(f, format: .percent)` で地域の書式に任せた。モデルの名前と大きさは `model.nameSize %@ %@`（英語は半角の括弧、日本語は全角）
  - 英語の書き方: Apple の HIG に合わせ、ボタン・メニュー・ページの題を Title case に（Voice Input・User Dictionary・Backup and Restore・How to Use・Needs Your Attention・Open Keyboard Settings・Open Privacy Settings・Choose Model・Choose File…・Choose Location…・Edit as Text・Move to Trash・Turn Off・Add Hold-to-Record Key…・Uninstall Kanade?）。「取り除く」は日本語に合わせて Uninstall に。マイクの許可の説明を英語で書いた
- 組み立てに足した手順（`mac/ime/build-app.sh`・`mac/settings/build-app.sh`）
  1. 組む前に `python3 ../check-strings.py <settings|ime>` を走らせる。新しい `mac/check-strings.py` は、どの鍵にも en と ja の訳があること・en と ja で書式（%@・%lld）の数が同じこと・Swift の `String(localized: "…")` の鍵と Localizable.xcstrings の鍵が過不足なく一致することを見て、だめなら組み立てを止める。手元（Linux）でも `python3 mac/check-strings.py` で走る
  2. `Resources/*.xcstrings` を `xcrun xcstringstool compile … --output-directory "$APP/Contents/Resources"` で en.lproj・ja.lproj の .strings／.stringsdict にしてバンドルへ入れる
- 確かめた結果（2026-12-05、`ssh mac`）
  - 型チェック: `swiftc -typecheck`（settings は macos14.0、ime は -swift-version 5 macos13.0）がどちらもエラーなし
  - 2 つの build-app.sh を Mac の一時フォルダで走らせ、Kanade.app と Kanade Settings.app を組めた（swiftc -O まで通った）。Resources に en.lproj・ja.lproj が両方入り、鍵の集合が en と ja で同じ: Kanade.app は Localizable.strings 11/11・InfoPlist.strings 5/5、Kanade Settings.app は Localizable.strings 197/197・Localizable.stringsdict 2/2・InfoPlist.strings 2/2。Info.plist の CFBundleDevelopmentRegion=en・CFBundleLocalizations=[en, ja]
  - 組んだ文字列で小さな試しのプログラムを `-AppleLanguages (ja)`・`(en)`・`(fr)` で動かし、ja は日本語、en と fr は英語になること、複数形（30 seconds・1 minute／30 秒・1 分）、差し込み（parakeet-ja（656MB）／parakeet-ja (656MB)）、`\n` をそのまま見せる文が正しく出ることを見た
  - 検査の失敗の向き: ja の訳を 1 つ消し、使わない鍵を 1 つ足した写しで `check-strings.py` が 2 件を挙げて終了コード 1 で止まることを見た
- 確かめられなかったこと
  - `scripts/mac.sh build mac` の全体（pkg まで）は走らせていない。この機械で別のセッションが gradle を動かしていてメモリが苦しく、`mac.sh build` は手元で `:desktop:installDist` を組むため。Mac の `~/kanade-build/dist` には触れていない（12/3 のまま）。変えたのは build-app.sh の中だけで、上のとおり 2 つの .app はそれ単体で組めている。次に pkg を組むときに通るかを見る
  - 実機の画面（日本語・英語の両方）で設定の画面と入力メニューを開いて見ること。`--snapshot` で撮るのは未実施
  - エンジンが `KANADE_LANG` を読むのは別の担当の変更。入力方式が渡すところまでを入れた
