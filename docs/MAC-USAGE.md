# Kanade（macOS 版）の使い方

Android 版・Windows 版・Linux 版と同じ入力（ライブ変換・zenz の並べ替え・音声入力）を、macOS の入力ソースとして使う。中身は Windows 版・Linux 版と同じエンジンで、入力ソースのアプリ（InputMethodKit）が Windows の TSF の DLL の代わりをする。macOS 14 以上、Apple シリコン（pkg は Apple シリコン向けだけ組んでいる。Intel は同じ手順で Intel の Mac の上で組む）。

## 入れる・外す

- 入れる: `Kanade-mac-<arch>.pkg` を開き、インストーラーの案内どおりに進める（Mac のパスワードを1回求める）。全員分に入り、入れた人の入力ソースへの登録まで済む。入れ終えたらインストーラーがログアウトを求めるので、ログインし直してから入力メニューで「Kanade」を選ぶ（入力ソースの一覧はログインのときに読まれ、ログインし直すまでは選んでも文字が入らない）
  - Homebrew なら `brew install --cask MoomA-0750/tap/kanade`（同じ pkg を GitHub の Release から入れる。終わったらログアウトしてログインし直す）
  - Developer ID の署名が無い版は、ダウンロードした pkg を開くときに macOS に止められる。システム設定 → プライバシーとセキュリティの「このまま開く」で開く
  - 入れ直す（新しい版にする）ときも、新しい pkg を入れるだけ（`brew upgrade --cask kanade`）。落とした音声のモデル・設定・辞書・学習は残る。前に本人のフォルダー（`~/Library/Input Methods`）へ入れた版はゴミ箱へ移る
  - 入力ソースは `/Library/Input Methods/Kanade.app`、設定の画面は `/Applications/Kanade Settings.app`
  - エンジン・辞書・音声のモデルは `~/Library/Application Support/Kanade/engine`、設定・ユーザー辞書・学習は `~/Library/Application Support/Kanade`、記録は `~/Library/Logs/Kanade/engine.log`・`ime.log`（入れたときの記録は `/tmp/kanade-postinstall.log`）
  - Mac のほかのユーザーは、システム設定 → キーボード → 入力ソースの「編集…」で「日本語」の Kanade を足す
  - 音声入力のモデルは、入力メニューの「設定…」→「音声入力」から落とす
- 外す: 設定の画面の「設定の保存と読み込み」→「Kanade をアンインストール」。Mac のパスワードを求め、入力方式・設定の画面・エンジンをゴミ箱へ移す。設定・辞書・音声のモデルも削除するかを選べる。Homebrew で入れたなら `brew uninstall --cask kanade`（設定と記録も消すなら `--zap`）
- 組み立て（開発用）: リポジトリの手元で `scripts/mac.sh build <ssh の相手>`。要るのは組む Mac の Xcode（swiftc・codesign・pkgbuild）だけで、JDK・cmake は手元から送る。ネイティブ・入力ソース・設定の画面は相手の Mac の上でビルドし、`dist/` に pkg・版・tar.gz を作る（`scripts/mac.sh fetch <ssh の相手>` で持ってくる）。相手の Mac に Developer ID Application の証明書があれば .app を、Developer ID Installer があれば pkg を署名する。ssh から組むのでログインのキーチェーンは使えず、証明書は Kanade 専用のキーチェーン（`~/.kanade-sign`）に `scripts/mac-devid.sh` で入れる（`csr` で鍵と CSR を作り、developer.apple.com で作った .cer を置いて `import`）。公証も出すときは、相手の Mac で `xcrun notarytool store-credentials <名前> --keychain ~/.kanade-sign/kanade.keychain-db` をしておき、`KANADE_NOTARY_PROFILE=<名前>` を付けて組む
  - Release と Homebrew の tap を新しい版にするのは `scripts/mac-release.sh`
  - `scripts/mac.sh install <ssh の相手> --voice` は、相手の Mac で tar.gz の `install.sh` を動かし、本人のフォルダー（`~/Library/Input Methods`）へ入れる（sudo は要らない。`--voice` で音声のモデル（日本語の parakeet-ja 656MB・ReazonSpeech 73MB と、英語の parakeet-tdt v3 670MB）も落とす）。外すのは tar.gz の `uninstall.sh`（設定・辞書・音声のモデルも消すときは `--all`。消したものはゴミ箱へ）

## 使い始める

1. メニューバーの入力メニューで「Kanade」を選ぶ（出ていなければ、システム設定 → キーボード → 入力ソース → 編集 で「日本語」の中の Kanade を足す）
2. 初めて選んだとき、アクセシビリティの許可を求められる（音声入力の録音キーに使う）。システム設定 → プライバシーとセキュリティ → アクセシビリティ で Kanade を入にする
3. 初めて録音したとき、マイクの許可を求められる
- 許可が足りないとき（入れたのに録音キーが効かないなど）は、設定の画面のサイドバーの上に「確認が必要な項目」が出る。押すと、直すボタン（許可の設定を開く）がある
- 2026.11.19 より前の版（ad-hoc 署名）から入れ替えたときは、アクセシビリティの一覧の古い「Kanade」を「−」で消してから入にし直す（署名の主が変わったため。これからは入れ替えても許可が残る）
- 録音を始めると上がる短い音、終えると下がる短い音が鳴る（設定の画面の「音声入力」で切れる。システム設定の「ユーザインターフェイスのサウンドエフェクトを再生」を切っていると鳴らない）

## 打つ

- Kanade には「ひらがな」（あ）と「英字」（A）の2つのモードがあり、英字を打つのに ABC へ移らなくてよい。切り替えは、メニューバーの入力メニュー、Control+Space、地球儀キー、JIS 配列のかな・英数キー、F13（右 Option の単押しも。既定では録音キーなので、録音キーを変えたときだけ）。Control+Space は直前の入力ソースへ戻すので、ABC を入力ソースに残していると ABC へ行くこともある。要らなければ入力ソースから外す
- ローマ字で打つと、打つたびに変換した結果が出る（ライブ変換）。Return で確定
- Space で変換し、候補の窓から Space・↑↓・数字・クリックで選ぶ。9件ずつの頁で、頁が2つ以上なら窓の右下に「1/3」。←→ で文節を移り、Shift+←→ で区切りを変える
- 再変換: アプリで文字を選んで control+shift+R を押すと、変換し直す（Kanade の英字のときは「ひらがな」にしてから。ほかの入力ソースを選んでいるときは効かない）。「ひらがな」のときは Space か JIS 配列のかなキーでもよい。かなか漢字を含む選択のとき。Esc で元の文字に戻る。40 文字まで。選択を読めないアプリ・パスワードの欄では何もしない
- `:` に続けて絵文字の英語の名前を打つと、合う絵文字が候補に出る（`:rocket` → 🚀。Return・数字・閉じの `:` で入る。Esc でふつうの文字に戻る。詳しくは `docs/USAGE.md` の「絵文字を名前で入れる」）
- Control+J・K・L・; でひらがな・カタカナ・全角英字・半角英字（macOS の日本語入力と同じ。Control+: も半角英字）。設定の「入力中の Control のキー」を「Windows 版・Android 版と同じ」にすると Control+U/I/O/P/T（ひらがな・カタカナ・半角カナ・全角英数・半角英数）
- F6〜F10 でひらがな・カタカナ・半角カナ・全角英数・半角英数（F6〜F10 は、システム設定で「F1、F2 などのキーを標準のファンクションキーとして使用」を入にするか、fn と一緒に押す）

## 音声入力（どの入力ソースでも）

- 右 Option か F12 を押している間だけ録音し、離すと句読点付きの文が入る。Control+Option+Space は押すたびに録音を始める・終える。録音中の Esc で取り消す。すぐ離した（0.3 秒より短い）ときは何も入れない
- Kanade のときは日本語（既定 parakeet-ja）、ほかの入力ソースのときは英語（既定 parakeet-tdt v3）で書く。ほかの入力方式（ことえりなど）のときは、クリップボードを借りて貼る（すぐ元に戻す）
- 右 Option を録音キーにしているあいだは、右 Option で特殊な文字（Option+e など）を打てない。左 Option は使える。録音キーは設定の画面の「音声入力」で変える

## 設定

入力メニューの「設定…」「音声入力…」「ユーザー辞書…」「スニペット…」か、`~/Applications/Kanade Settings.app` で開く。中身は Linux 版・Windows 版と同じで、入力・音声入力（録音キーを押して決める、モデルを落とす・消す）・ユーザー辞書とスニペット（一覧で足す・直す・消す、テキストでまとめて編集）・設定の保存と読み込み・使い方。変えると、エンジンが 2 秒ほどで読み直す。ファイル（`~/Library/Application Support/Kanade/settings.properties` など）を直接書き換えてもよい。項目は Linux 版と同じ（`docs/LINUX-USAGE.md`）。

## アプリごとの打ち始め

設定の「入力」→「アプリごとの打ち始め」で、アプリごとに英字か日本語を選ぶ。アプリに切り替えたときだけそろえ、そのあと手で切り替えたモードはそのまま。
ウィンドウのタイトルの条件（アクセシビリティの許可が要る）も付けられる。例: 「ターミナル → 英字」と「すべてのアプリ・Claude Code → 日本語」。
herdr を通すときは、herdr の `window_title` に `{terminal_title}` を入れる。

## ほかの Kanade との行き来

設定の画面の「設定の保存と読み込み」で、設定・ユーザー辞書・スニペットを1つのファイル（kanade-settings-….json）に書き出し、ほかの Kanade で読み込む。Android・Windows・Linux・Mac のどれで書き出したものも、どれでも読める。録音キー・英語のモデル・表示の言語は Windows・Linux・Mac のあいだで引き継ぎ、Android 版は読み飛ばす（Android 版は、PC の版から読んだときは、ファイルに無い Android 版だけの設定を今のまま残す）。

## まだできないこと

- 聞き続けるモード、声のコマンド・取り消しなど Android 版だけの音声の機能（Windows 版・Linux 版と同じ）
- メニューバーの印は「日本語」のときも直接入力のときも同じ
