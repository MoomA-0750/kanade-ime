# Windows 版: DLL とエンジンのやりとり

TSF の DLL（`windows/tsf`、アプリのプロセスごとに1つ）と、常駐するエンジン（`desktop`、JVM のプロセス1つ）のあいだの形。
Kotlin 側は `desktop/src/main/kotlin/dev/mooma/kanade/desktop/`（`Protocol.kt`・`EngineHost.kt`）、試験用の偽の DLL は `FakeDll.kt`。

## つなぎ方

- AF_UNIX のソケット。場所は `%USERPROFILE%\.kanade\engine.sock`（AppData に置くと、パッケージ化されたアプリから WSAEINVAL でつながらない）（Linux では `$XDG_RUNTIME_DIR/kanade-engine.sock`。`XDG_RUNTIME_DIR` が無ければ共有の /tmp に直接置かず `<TMPDIR か /tmp>/kanade-<uid>/engine.sock`）。Windows の外では、エンジンは置き場のフォルダーを確かめ（無ければ 0700 で作る。シンボリックリンク・自分の持ち物でない・ほかの人が書けるなら起動を失敗にする）、ソケットを 0600 にする。fcitx5 のアドオンも、フォルダーが自分専用でなければつながない
- Windows では `admin` を別の口 `%USERPROFILE%\.kanade\admin.sock` だけで受ける。`engine.sock` は隔離されたアプリ（AppContainer。DLL はアプリの中で動く）にも開く（ALL APPLICATION PACKAGES に許し、整合性を低にする）ので、そこで `admin` を受けると、隔離されたアプリが取り込み・書き出しで任意のパスを指せる。`admin.sock` には権限を足さない（ふだんの利用者・整合性は中）。`engine.sock` で `admin` が届いたら `admin	<id>	0	この口では受けられない` を返す。ほかの OS は置き場が自分専用なので `engine.sock` で受ける
  - 名前付きパイプにしなかった理由: Java だけではパイプのサーバーを作れない（JNA が要る）。同期の読み書きは1本のパイプで直列になり、エンジンから自分から送る（並べ替えの結果）のに重なった読み書きが要る。ソケットなら Java も Winsock もそのまま両方向に使え、Linux でも同じ形で試せる
  - 気をつけること: AppContainer のアプリ（スタートメニューの検索など）からはソケットのファイルに触れない見込み。主に使うアプリ（ブラウザ・ターミナル・エディタ）は AppContainer ではない。要るときは名前付きパイプ（ACL に ALL APPLICATION PACKAGES）を足す
- 1行1メッセージ。UTF-8、`\n` で区切る。欄はタブ区切り。欄の中の `\`・タブ・改行・CR は `\\`・`\t`・`\n`・`\r`
- エンジンが動いていない・返事が遅い（DLL 側で 200ms 程度）ときは、DLL はキーを素通しにする

## DLL → エンジン

| 行 | 意味 |
|---|---|
| `hello	<版>	<pid>	<exe>` | つないだ直後。エンジンは `mode` を返す（id 0） |
| `test	<id>	<d\|u>	<vk>	<char>	<mods>	<repeat>` | （前の版の DLL だけが使う）OnTestKeyDown/Up。返事 `done	<id>	<1\|0>`（1 なら OnKeyDown/Up に回してほしい）。今の DLL は OnTestKeyDown の時点で `key` を送る（下） |
| `key	<id>	<d\|u>	<vk>	<char>	<mods>	<repeat>	[<選んでいる文字>]` | OnKeyDown/Up。8 欄目は無くてもよい（下の「再変換」）。返事は命令の行と `done	<id>	<consumed>`。consumed が 0 なら DLL はキーを食べずにアプリへ渡す（OnKeyDown で `*pfEaten = FALSE`） |
| `commitall	<id>` | 入力中の文字を確定してほしい（マウスで入力欄を触ったなど） |
| `ctx	<左の文>	<右の文>` | 入力を始める前の、カーソルの前後の文（zenz の文脈）。入力中でなければ受け取る。エンジンは `focus 1` で前の欄の文脈を捨てる（次の `ctx` までは空） |
| `reset` | アプリが入力中の文字を終わらせた（OnCompositionTerminated）。エンジンは入力を捨てる |
| `focus	<1\|0>` | フォーカスを得た/失った。得たら、エンジンはこの DLL を「いまの相手」にして `mode` を返す |
| `field	<normal\|plain\|secret\|nolearn>	<app>	<fld>` | 今の入力欄の種類（入力の記録のため）。`focus 1` の直後に送り、入力中に変わったと分かったときにも送る。`app` は Windows は exe 名・fcitx5 は program・macOS は bundle id（分からなければ空）、`fld` は `url`・`email` などに丸めたもの（なければ空）。エンジンは相手ごとに種類を持ち、`focus` を受けたら「分からない」に戻して、`field` が届くまで何も記録しない（古いフロントは送らないので記録されない）。`normal`・`plain` 以外では出来事を作らない。`plain`（秘密の印が無いだけ。ふつうの欄と確かめられない）では日本語オフで打った語を記録しない。読めなかったときは `secret` を送る。見るもの: Windows は InputScope（`IS_PASSWORD`・`IS_NUMERIC_PASSWORD`・`IS_NUMERIC_PIN`・`IS_ALPHANUMERIC_PIN`・`IS_ALPHANUMERIC_PIN_SET`）、fcitx5 は `capabilityFlags()` の `Password`・`Sensitive`、macOS は `IsSecureEventInputEnabled()`。形は docs/INPUT-LOG.md の 3 |
| `title	<タイトル>	[late]` | （DLL と macOS の入力方式）前面のウィンドウのタイトル。アプリごとの打ち始め（SPEC 2-6）のため。`focus 1` のあと `field` の前に送り、フォーカスがあるまま変わったときにも送る（0.5 秒ごとに見る）。`late` はキーを押して初めて変化に気づいた印で、次のキーが日本語の切り替えなら、エンジンは規則のモードを捨てる。エンジンはフォーカスの無い相手のタイトルでは何もしない。タイトルはメモリーに持つだけで、記録には残さない。アプリ名は `field` から取る |
| `enter	<app>	<タイトル>	<focus\|title>` | （fcitx5 のアドオン）入力欄に入った（`focus`）・タイトルが変わった（`title`）。どの入力方式でも送る。パスワード欄では送らない。エンジンは必要なら `c 0 startim <1\|0>` と `done 0 0` を返す |
| `caret	<left>	<top>	<right>	<bottom>` | （前の版の DLL だけ）入力中の文字の画面上の位置。今は候補の窓を DLL が描くので送らない |
| `select	<番号>` | 候補の窓で候補をクリックした（数字キーと同じ）。結果はエンジンから id 0 で届く |
| `mode	<1\|0>` | 言語バーなど、キー以外で日本語のオン/オフが変わった |
| `menu	<項目>` | タスクバーの入力の表示の右クリックのメニューで選んだ（`settings`・`user-dictionary`・`snippets`・`import-android`・`log`）。エンジンが画面を開く |
| `admin	<id>	<頼みごと>	<引数>` | 設定の画面（windows/settings）から（Windows は `admin.sock` だけ）。`import-android <json>`・`export-android <json>`・`clear-learning`・`clear-input-log`（入力の記録を全部消す）。返事は `admin	<id>	<1\|0>	<文>` |
| `voice	<down\|toggle>	<ja\|en>`・`voice	up`・`voice	cancel`・`voice	blur` | （fcitx5 のアドオンと macOS の入力方式）入力方式に関わらない音声入力。録音キーを押した（`down`。`ja` は Kanade のとき、`en` はほかの入力方式のときで英語のモデル）・離した（`up`）をそのまま送る。押し方の判定はエンジン: 0.3 秒以上押していたら押している間だけ録音して離したら文字にし、それより短ければ聞き続けるモード（黙るたびにそこまでを `commit` で id 0 で返す。もう一度 `down` で終える）。`toggle` は押すたびに聞き続けるモードを始める・終えるキー。`cancel` は Esc（録音を捨てる。聞き続けるモードなら話している途中を捨てて終える）。`blur` は録音を始めた入力欄から離れた（聞き続けるモードを終える）。Windows の DLL は F12・Esc を `key` で送り、`focus` で入力欄の移動が分かるので、これは使わない |
| `voice	<start\|stop\|cancel\|cue>	…` | 古いフロントのための形（押し方をフロントが決める）。`start ja\|en [hold\|tap\|none]` で押している間の録音を始め、`stop` で文字にする。`cue tap\|hold` は始めの音。新しいフロントは使わない |
| `bye` | 切る |

- `vk` は仮想キー。右 Alt は DLL が VK_RMENU（0xA5）に直す。`char` は ToUnicodeEx の結果（なければ 0）。`mods` は Shift=1・Ctrl=2・Alt=4・Win=8
- キーの割り当て（どのキーで何をするか）は全部エンジン（`WinKeyMapper.kt`）が決める。DLL は決めない
- DLL は OnTestKeyDown の時点で `key` を送ってエンジンに処理させ、返事を取っておく。使わず書くものもないキーには「使わない」と答え（アプリへ届く）、それ以外は OnKeyDown で取っておいた命令を書く。IMM のアプリ（EDIT など）では、OnTestKeyDown で「使う」と答えたキーを OnKeyDown で「使わない」と返すと、キーが消えるため。OnTestKeyDown を呼ばないアプリ（RichEdit など）では OnKeyDown で送る

### 再変換（`key` の 8 欄目）

フロントは、次のすべてを満たすときだけ、アプリで選んでいる文字を 8 欄目に付ける: 押し下げ（`d`）で連打でない／入力中の文字を持っていない／キーが Space（修飾なし）・変換（0x1C）・かな（0x15）・Ctrl+Shift+R（0x52、mods が 3）／選択が 40 文字（UTF-16）までで改行・タブを含まない／秘密の欄でない。始めるかはエンジンが決める。始めたときはふつうの `compose`・`cands` が返り、フロントはいつもどおり書く（入力中の文字が選択を置き換える）。取り消し（Esc）は `commit <元の文字>`。古いエンジンは 8 欄目を読まず、古いフロントは送らないので、どちらの組み合わせでもキーはふだんどおりに働く。

## エンジン → DLL

命令は `c	<id>	<命令>...` の行で並べ、最後に `done	<id>	<consumed>` を送る。id が 0 のものはエンジンから自分から送るもの（並べ替えの結果、フォーカス時のモード）で、DLL は UI のスレッドに渡して非同期の編集セッションで書く。

| 命令 | 意味 |
|---|---|
| `compose	<文字>	<カーソル>	<選んでいる文節>	<文節の長さ,区切り>` | 入力中の文字を置き換える（空なら消す）。カーソルは先頭からの文字数、-1 は末尾。文節がなければ空 |
| `commit	<文字>` | 確定する（入力中の文字は消える） |
| `mode	<1\|0>` | 日本語のオン/オフ（DLL は言語バーのアイコンなどを合わせる） |
| `cands	<選んでいる位置>	<数>	<候補1>	<説明1>	<候補2>	<説明2>...` | 候補の窓を出す（説明がなければ空）。DLL が入力中の文字（選んでいる文節）の下に描く |
| `startim	<1\|0>` | （fcitx5 だけ）入力方式を Kanade（1）か英字のキーボード（0）にする |
| `hidecands` | 候補の窓を消す |
| `indicator	<文字>	<ミリ秒>` | カーソルの近くに小さな表示を出す（音声入力の「🎤」と話している途中の文字など）。0 なら消すまで |
| `hideindicator` | その表示を消す |
| `voicekeys	<押している間のキー>	<トグルのキー>` | （`hello` の exe が `fcitx5` のときだけ）どの入力方式でも効く録音キー（fcitx5 のキーの名前。前はカンマ区切り、後ろは空なら使わない）。つないだときと設定を変えたときに id 0 で送る |
| `voicestate	<off\|hold\|listen>` | （fcitx5 と macOS のつなぎだけ）音声入力の様子。`hold` は録音中（押している間）、`listen` は聞き続けるモード。エンジンが自分で終える（無音・「止めて」・入力欄の移動）ので、フロントはこれを見て Esc を取るかを決める。id 0 |
| `voiceaction	<send\|next\|clear\|undo>	[文]` | 声のコマンドの実行を頼む（id 0）。`send` は Enter（送信）、`next` は Tab（次の欄）、`clear` は入力欄の文字を全部消す、`undo` はカーソルの前が [文] ならそれを消す（違えば何もしない）。確かめられないとき（端末など）は何もしない |
| `replace	<前の文字>	<打った文字>	<置き換え>` | スニペット（直接入力中）。カーソルの前が「前の文字」なら消して「置き換え」を入れる。違えば「打った文字」を入れる |

候補の窓と、カーソルの近くの「あ」「A」（DLL がモードの切り替えを見て自分で出す）・音声入力の様子は、DLL がアプリの中に描く。
