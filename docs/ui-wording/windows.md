# Windows の画面の日本語（前後）

2026-12-05、commit 59ad079。表の後に、両対応で変えたものを書く。

| ファイル:行 | 前 | 後 | 理由（決まりのどれ） |
|---|---|---|---|
| windows/settings/Pages/InputPage.xaml:13 | 打つたびに変換した結果を出します。切ると Space を押すまで… | …オフにすると Space を押すまで… | 「切ると」→「オフにすると」 |
| windows/settings/Pages/InputPage.xaml:108 | 覚えたものを消す（見出し） | 学習をリセット | Android の input_clear_learning にそろえる |
| windows/settings/Pages/InputPage.xaml:109 | 学習した変換をすべて消します（ユーザー辞書は消えません） | 学習した変換をすべて削除します（ユーザー辞書は削除されません） | 「消す」→「削除」 |
| windows/settings/Pages/InputPage.xaml:111 | 消す（ボタン） | 削除 | 「消す」→「削除」 |
| windows/settings/Pages/InputPage.xaml:124 | 入力の記録を全部消す | 入力の記録をすべて削除 | 「全部消す」→「すべて削除」 |
| windows/settings/Pages/InputPage.xaml:125 | 元に戻せません | この操作は元に戻せません | Android の文にそろえる |
| windows/settings/Pages/InputPage.xaml:127 | 消す…（ボタン） | 削除… | 「消す」→「削除」 |
| windows/settings/Pages/InputPage.xaml.cs:69 | 覚えたものを消しますか？ | 学習をリセットしますか？ | 見出しにそろえる |
| windows/settings/Pages/InputPage.xaml.cs:70 | 元に戻せません。ユーザー辞書は残ります | 学習した変換をすべて削除します。この操作は元に戻せません。ユーザー辞書は削除されません | 何が消えるかを書く（Android にそろえる） |
| windows/settings/Pages/InputPage.xaml.cs:71, 97 | 消す | 削除 | 確定ボタン |
| windows/settings/Pages/InputPage.xaml.cs:72, 98 | やめる | キャンセル | 取り消しボタン |
| windows/settings/Pages/InputPage.xaml.cs:95 | 入力の記録を全部消しますか？ | 入力の記録をすべて削除しますか？ | 「全部消す」→「すべて削除」 |
| windows/settings/Pages/InputPage.xaml.cs:96 | この PC に残した記録を全部消します。元に戻せません | この PC に残した記録をすべて削除します。この操作は元に戻せません | 同上 |
| windows/settings/Pages/InputPage.xaml.cs:107 | 消しました | 削除しました | ボタンの「削除」にそろえる |
| windows/settings/Pages/PairPage.xaml:21 | 探す（検索欄） | 検索 | 標準アプリの言い方 |
| windows/settings/Pages/PairPage.xaml:25 | 足す（ボタン） | 追加 | 標準アプリの言い方 |
| windows/settings/Pages/PairPage.xaml.cs:66 | 足す／直す（ダイアログの題） | 追加／編集 | 標準アプリの言い方 |
| windows/settings/Pages/PairPage.xaml.cs:69 | 消す | 削除 | 「消す」→「削除」 |
| windows/settings/Pages/PairPage.xaml.cs:70 | やめる | キャンセル | 取り消しボタン |
| windows/settings/Pages/VoicePage.xaml:42 | 使うには落としておきます（途中で止めても続きから落とせます）。 | 使うにはダウンロードしてください（途中でキャンセルしても続きからダウンロードできます）。 | 「落とす」→「ダウンロード」 |
| windows/settings/Pages/VoicePage.xaml.cs:63 | 止める／消す／落とす（モデルのボタン） | キャンセル／削除／ダウンロード | ダウンロードの中止は Android の「キャンセルしました」にそろえる |
| windows/settings/Pages/VoicePage.xaml.cs:76 | 使っているモデルは消せません／…にしてから消してください。 | 使用中のモデルは削除できません／…にしてから削除してください。 | 「消す」→「削除」、Android の「使用中」 |
| windows/settings/Pages/VoicePage.xaml.cs:95 | 落とせませんでした | ダウンロードできませんでした | 「落とす」→「ダウンロード」 |
| windows/settings/Pages/BackupPage.xaml:28 | 記録を開く（engine.log） | ログを開く | IT 用語「ログ」。「入力の記録」と取り違えないように |
| windows/tsf/src/LangBarButton.cpp:209 | 記録（タスクバーのメニュー。engine.log） | ログ | 同上 |
| windows/installer/install.ps1:15 | Kanade を $dest に入れます | Kanade を $dest にインストールします | 定着した IT 用語 |
| windows/installer/install.ps1:85 | 入れました。…（エンジンは最初のキーで立ち上がります） | インストールしました。…（エンジンは最初のキー入力で起動します） | 同上 |
| windows/installer/uninstall.ps1:35 | 一部のファイルは使用中で消せませんでした。…$dest を消してください | 一部のファイルは使用中のため削除できませんでした。…$dest を削除してください | 「消す」→「削除」 |
| windows/installer/uninstall.ps1:42 | 外しました | アンインストールしました | 定着した IT 用語 |
| docs/WINDOWS-USAGE.md:10 | 新しい版／前の版 | 新しいバージョン／前のバージョン | 「版」→「バージョン」（設定の画面の「使い方」に出る文書） |
| docs/WINDOWS-USAGE.md:30〜33 | 覚えたものを消す／落とす・消す・使う／足す・直す・消す／記録を開く | 学習をリセット／ダウンロード・削除・使う／追加・編集・削除／ログを開く | 画面の名前に合わせる |
| SPEC.md 10-2, 10-5 | 記録を開く／足す/直す/消す | ログ／追加/編集/削除 | 画面の名前に合わせる |

テストの期待値: Windows の画面の文字列を照らす自動テストは無かった。

## 直さなかったが迷ったもの

- モデルを選ぶラジオボタンの「使う」。Android は「適用」だが、ラジオボタンなので「使う」のまま
- ダウンロード中のボタンは「キャンセル」（途中までの分は残り続きから再開するので「停止」も考えたが、Android にそろえた）
- Store.cs が settings.properties に書く「#」のコメントは画面ではないので対象外
- docs/WINDOWS-USAGE.md は全体が常体（「〜する」）で、見出しも「入れる・外す」。名前の言い換えと「版」だけ直した
- 対象外: Probe.cpp・TypeTest.cpp・AppContainerRun.cpp（標準出力・試験の結果だけ）、tools/*（開発用）、installer/package.ps1（配布物を作る開発者用）

## 両対応（日本語・英語）

### 選んだ仕組みと置き場所

| 部品 | 仕組み | 置き場所 |
|---|---|---|
| 設定の画面（WinUI 3） | MRT Core の .resw。XAML は `x:Uid`、コードは `Microsoft.Windows.ApplicationModel.Resources.ResourceLoader`（`Strings.cs` の `Res.Get`・`Res.Format`） | `windows/settings/Strings/en-US/Resources.resw`（基準）・`Strings/ja-JP/Resources.resw`（訳）。鍵 137 |
| 使い方の文書 | どちらを出すかを資源 `UsageDocument`（en は `WINDOWS-USAGE.en.md`、ja は `WINDOWS-USAGE.md`）で決める。画面の文字と同じく MRT Core が選ぶ | `docs/WINDOWS-USAGE.md`・`.en.md`（埋め込み） |
| TSF の DLL | `.rc` の STRINGTABLE（`LANGUAGE LANG_ENGLISH` と `LANG_JAPANESE`）。`UiString(id)`（`src/Strings.cpp`）が `GetUserDefaultUILanguage()` を見て日本語の表、無ければ英語の表を `FindResourceExW` で読む。`LoadStringW` はアプリのスレッドの言語で選ぶので使わない | `windows/tsf/kanade_tsf.rc`・`src/resource.h`（ID 13）・`src/Strings.{h,cpp}` |
| インストーラー | `Import-LocalizedData`（`$PSUICulture` の `<言語>\Installer.psd1`）。見つからない言語（en-GB・fr-FR など）は `-UICulture en-US` で読み直す | `windows/installer/en-US/Installer.psd1`・`ja-JP/Installer.psd1`（鍵 7、BOM 付き UTF-8）。install.ps1 は `C:\Program Files\Kanade` にも写す（アンインストール用）。`scripts/win.sh package` も配布物へ写す |

- 言語の決め方: どれも Windows の表示言語。日本語なら日本語、ほかは英語（MRT Core は `<DefaultLanguage>en-US</DefaultLanguage>` を既定にした）
- 消したもの: 設定の画面の「表示」の欄（表示の言語の選択）、`Lang`（`ui_language` で選ぶ）、`App.Reopen`（言語を変えたときに窓を作り直す）、DLL の `UiEnglish()`（settings.properties の `ui_language` を読む）。`ui_language` は Store.cs で読み書きだけ残す（ほかの版との書き出し・読み込みのため）
- ToggleSwitch の「オン」「オフ」は書かず、WinUI の既定（WinUI 自身の訳）に任せる
- 英語で直したもの: 「Clear what Kanade has learned?」→「Reset learning?」、本文に何が消えるかを足した。「This model is in use」→「Can't delete a model in use」。ダウンロード中のボタン「Stop」→「Cancel」（日本語の「キャンセル」と同じ意味に）。「Choose where…」→「Choose location…」。「This cannot be undone」→「This can't be undone」。入力の記録を削除したときの「Deleted」→「Input log deleted」。表示属性の説明に英語を足した（今までは日本語だけ）
- 複数形: Windows の画面に数を差し込む文は無い（「30 seconds」「1 minute」「2 minutes」は決まった選択肢なので、それぞれ別の文字にした）。MRT Core と .rc には複数形の仕組みが無いので、数を差し込む文を足すときは単数・複数の鍵を分ける
- 鍵の抜けの検査
  - `windows/tools/check-strings.py`: resw の en-US と ja-JP の鍵が同じ、XAML の `x:Uid` とコードの `Res.Get/Format`・音声モデルの説明の鍵が resw にある、`.rc` の英語と日本語の表に `resource.h` の ID がすべてある、`UiString(IDS_…)` が `resource.h` にある、psd1 の鍵が同じで ps1 の `$S.<鍵>` がある、`{local:L}`・`Lang.T(` が残っていない。`scripts/win.sh` の `tsf`・`settings`（と、それを呼ぶ `package`）が組み立ての前に走らせる
  - 設定の画面の組み立ての中の検査: `Kanade.Settings.csproj` の `CheckResourceKeys`（XmlPeek で二つの resw の鍵を比べ、抜けがあれば組み立てを失敗にする）

### 確かめた結果（to-fu、Windows 11、表示言語は en-US）

- `scripts/win.sh settings` で組めた（警告は前からある IL2104 の切り詰めの警告だけ）。出力に `Kanade.Settings.pri` が入る（パッケージにしないアプリでも出る）。`makepri dump` で、鍵ごとに JA-JP と EN-US の 2 つがあり、EN-US が既定（scoreAsDefault 1.0）なのを見た
- `scripts/win.sh tsf Release`・`tsf Release x86` で組めた（RC も組まれた）。組んだ DLL を datafile として読み、13 の ID すべてに英語（0x0409）と日本語（0x0411）の文字があるのを見た
- インストーラー: PowerShell 5.1 で install.ps1・uninstall.ps1 の構文の誤りが無い。`Import-LocalizedData` が ja-JP で日本語、en-US で英語、fr-FR・en-GB で英語に戻るのを見た
- `check-strings.py` は今の状態で通り、ja-JP の鍵を 1 つ変えると両方向の抜けを出して 1 で終わるのを見た
- 組んだ設定の画面を to-fu で開いた（英語の Windows）。入力・音声入力・スニペット・使い方の画面が英語で出た。XAML の x:Uid、コードの `Res.Get`・`Res.Format`（モデルの説明と大きさ）、`UsageDocument` による英語の文書の選択、ToggleSwitch の既定の「On」を見た。パッケージにしないアプリでも `new ResourceLoader()` が `Kanade.Settings.pri` を見つけた（settings-error.log なし）

### 確かめられなかったこと

- 日本語の Windows での見た目。to-fu の表示言語は en-US で、本人の環境の言語は変えなかった。PRI に ja-JP の文字が入り、DLL に日本語の表があることまでは見た。日本語の表示言語の機械（または to-fu の表示言語を日本語にして）で、設定の画面・タスクバーのメニュー・インストーラーを一度見る必要がある
- タスクバーのメニュー・ツールチップは、DLL を登録して見てはいない（表の中身を DLL から読んで確かめただけ）
- インストーラーは管理者で通しては動かしていない（構文と `Import-LocalizedData` の読み込みだけ）。`scripts/win.sh package`（エンジンの組み立てが手元で重い）も走らせていない
