# Kanade（Linux 版）の使い方

Android 版・Windows 版と同じ入力（ライブ変換・zenz の並べ替え・音声入力）を、Linux の fcitx5 の入力方式として使う。中身は Windows 版と同じエンジンで、fcitx5 のアドオンが Windows の TSF の DLL の代わりをする。

GitHub Releases で配布しているバイナリは **`x86_64`（AVX2 / FMA / F16C / BMI2 対応、x86-64-v3 相当、AVX-512 不使用。glibc 2.38 以上・`libstdc++` GCC 13 以上 / `GLIBCXX_3.4.32`）**。目安は Debian 13 以降、Ubuntu 25.04 以降、Fedora 39 以降、Arch Linux（Debian 12 以前・Ubuntu 22.04 は本体非対応。Ubuntu 24.04 LTS は Qt 6.4 のため `--qt` 配布バイナリ非対応）。`aarch64`（Apple M1 の Asahi Linux など）や古い CPU で使う場合は、下の「ソースからビルドする」を使う。

## GitHub Releases から入れる（一般向け）

[GitHub Releases](https://github.com/MoomA-0750/kanade-ime/releases) から `Kanade-linux-x64.tar.gz` をダウンロードして入れる。Java の事前インストールも sudo も要らない（実行環境は配布物に入っている）。

### 1. 事前依存パッケージ

- **Arch Linux**
  ```sh
  sudo pacman -S fcitx5 fcitx5-gtk fcitx5-qt fcitx5-configtool curl python python-gobject libadwaita
  # Hyprland / Omarchy / KDE などで QML 版の設定画面を使う場合（追加）
  sudo pacman -S qt6-base qt6-declarative qt6-wayland libxkbcommon
  ```
- **Fedora**
  ```sh
  sudo dnf install fcitx5 fcitx5-autostart fcitx5-gtk fcitx5-qt6 fcitx5-configtool curl python3 python3-gobject libadwaita
  # Hyprland / KDE などで QML 版の設定画面を使う場合（追加）
  sudo dnf install qt6-qtbase qt6-qtdeclarative qt6-qtwayland libxkbcommon
  ```
- **Ubuntu / Debian**
  ```sh
  sudo apt install fcitx5 fcitx5-frontend-gtk3 fcitx5-frontend-gtk4 fcitx5-frontend-qt6 fcitx5-config-qt curl python3 python3-gi gir1.2-adw-1
  # Hyprland / KDE などで QML 版の設定画面を使う場合（追加。配布バイナリは Qt 6.8 以上）
  sudo apt install libqt6gui6 libqt6network6 libqt6qml6 libqt6quick6 libqt6quickcontrols2-6 qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtquick-templates qml6-module-qtquick-shapes qml6-module-qtquick-dialogs qt6-wayland libxkbcommon0
  ```

### 2. 展開とインストール

```sh
tar -xzf Kanade-linux-x64.tar.gz
cd Kanade-linux-x64
./install.sh --voice --add-im
```

- エンジン・辞書・音声のモデル・アドオンは `~/.local/share/kanade`、設定・ユーザー辞書・学習は `~/.config/kanade`、記録は `~/.local/state/kanade/engine.log`
- fcitx5 のアドオンの設定は `~/.local/share/fcitx5/{addon,inputmethod}/kanade.conf`（`Library` に `.so` のフルパスを書く）。入れたあと fcitx5 を起こし直す（systemd のユーザーサービスで動いていれば自動。それ以外は `fcitx5 -r -d` か再ログイン）
- 設定の画面をアプリの一覧に「Kanade の設定」として足す（本体には GTK 版が入る）
- **QML 版の設定画面（Hyprland / Omarchy / KDE 向け）**: 本体を入れたあとに `./install.sh --qt` で別に入れる（`~/.local/share/kanade/qt`。エンジンと fcitx5 には触らない）。配布バイナリの QML 版は **Qt 6.8 以上**が必要
- `--voice`: 音声入力のモデル（日本語の parakeet-ja 656MB・ReazonSpeech 73MB と、英語の parakeet-tdt v3 670MB）を落とす。設定の画面からも落とせる
- `--add-im`: fcitx5 の入力方式の一覧の最後に Kanade を足す（既定の入力方式は変えない。前の設定は `~/.config/fcitx5/profile.before-kanade`）。`~/.config/fcitx5/profile` がまだ無い初回環境では、fcitx5 を一度起動してから再実行するか `fcitx5-configtool` で足す
- エンジンは fcitx5 の起動と一緒にアドオンが起こす（起動に数秒かかり、そのあいだのキーは素通しになる）
- **GNOME（Wayland）で使う場合**: 候補ウィンドウを出すには GNOME 拡張の [Input Method Panel (kimpanel)](https://extensions.gnome.org/extension/261/kimpanel/) が必要

### 3. 外す

```sh
~/.local/share/kanade/uninstall.sh --qt   # QML 版の設定画面だけ外す（GTK 版に戻る）
~/.local/share/kanade/uninstall.sh        # 本体を外す（設定・辞書・音声のモデルは残す）
~/.local/share/kanade/uninstall.sh --all  # 設定・辞書・音声のモデルも含めてゴミ箱へ移す
```

## ソースからビルドする（開発用・aarch64 等）

ビルドに必要なもの:
- **Arch Linux**: `fcitx5 cmake gcc pkgconf gettext curl python`（QML 版も組むなら `qt6-base qt6-declarative qt6-wayland qt6-tools libxkbcommon`）
- **Fedora**: `fcitx5-devel cmake gcc-c++ pkgconf gettext curl python3`（QML 版も組むなら `qt6-qtbase-devel qt6-qtdeclarative-devel qt6-linguist libxkbcommon-devel`）
- **Ubuntu / Debian**: `build-essential cmake pkg-config gettext curl python3 fcitx5-modules-dev libfcitx5core-dev libfcitx5config-dev libfcitx5utils-dev`（QML 版も組むなら `qt6-base-dev qt6-declarative-dev qt6-l10n-tools qt6-tools-dev libxkbcommon-dev libgl1-mesa-dev`）

組む機械に Qt が無ければ QML 版は組まず、GTK 版だけになる。

- 組み立て（リモート）: リポジトリの手元で `scripts/linux.sh build <ssh の相手>` を実行する（事前に JDK 21 と Gradle で `:desktop:installDist` を組める環境、または `KANADE_ENGINE_DIR` の指定が要る）。既定では相手の機械の CPU に合わせてビルドする（配布向けに組むときは `KANADE_PORTABLE=1` を付ける。x86_64 は `KANADE_CPU_LEVEL=v2|v3`、既定 `v3`）
- 入れる: `scripts/linux.sh install <ssh の相手> --voice --add-im`（QML 版は `scripts/linux.sh install <ssh の相手> --qt`）
- 取得: `scripts/linux.sh fetch <ssh の相手>`（`dist/` へ `.tar.gz` と `.version` を持ってくる）
- 配布用アーカイブの再現コンテナ: `linux/Containerfile.build`（Debian 13 / glibc 2.41 / Qt 6.8.2）

## 打つ

- 日本語と英字の切り替えは fcitx5 が受け持つ（英字は keyboard-us）。fcitx5 の設定のキー（既定は Ctrl+Space。左 Shift の単押し・変換・無変換・半角/全角などに変更している環境もある）で Kanade に入ると、日本語から始まる（アプリごとの打ち始めを設定している場合を除く）
  - Kanade の中では Ctrl+Space・右 Alt での切り替えは使わない（fcitx5 やデスクトップがそのキーを先に使うことがある。Hyprland 環境では右 Alt を音声入力の「押して話す」に割り当てる構成もある）
- ローマ字で打つと、打つたびに変換した結果が出る（ライブ変換）。Enter で確定
- Space で変換し、候補の窓（fcitx5 が描く）から Space・↑↓・数字・クリックで選ぶ。9件ずつの頁で、頁が2つ以上なら窓の上に「1/3」のように出る。←→ で文節を移り、Shift+←→ で区切りを変える
- 再変換: アプリで文字を選んで、Ctrl+Shift+R・変換キー・Space（日本語オンのとき）のどれかを押すと、変換し直す。Ctrl+Shift+R と Space はかなか漢字を含む選択のとき。fcitx5 でほかの入力方式（keyboard-us など）に切り替えているときは効かない。Esc で元の文字に戻る。40 文字まで。fcitx5 に選択を渡さないアプリ（多くの端末、GTK3 の一行の欄、Qt のアプリなど）と、パスワードの欄では何もしない（Space は選んだ文字を空白に置き換える）
- F6〜F10（または Ctrl+U/I/O/P/T）でひらがな・カタカナ・半角カナ・全角英数・半角英数。設定の「入力中の Ctrl のキー」を「macOS と同じ」にすると、Ctrl のほうは Ctrl+J・K・L・;（ひらがな・カタカナ・全角英字・半角英字）
- `:` に続けて絵文字の英語の名前を打つと、合う絵文字が候補に出る（`:rocket` → 🚀。Enter・数字・閉じの `:` で入る。Esc でふつうの文字に戻る。詳しくはリポジトリの `docs/USAGE.md` の「絵文字を名前で入れる」）

## 音声入力（どの入力方式でも）

- F12 か右 Alt を押している間だけ録音し、離すと句読点付きの文が入る。Ctrl+Alt+Space は押すたびに録音を始める・終える。録音中の Esc で取り消す。すぐ離した（0.3 秒より短い）ときは何も入れない
- 録音を始めると上がる短い音、終えると下がる短い音が鳴る（設定の画面の「音声入力」の「録音の始めと終わりに音を鳴らす」で切れる。設定のファイルでは `voice_sounds`）
- Kanade のときは日本語（既定 parakeet-ja）、ほかの入力方式（keyboard-us など）のときは英語（既定 parakeet-tdt v3）で書く。話している途中の文字（日本語は ReazonSpeech、英語は英語のモデル）と「認識中」は、カーソルの近くの窓に出る
- キーとモデルは設定の画面の「音声入力」で変える。入力欄のないところ（デスクトップそのものなど）では効かない
- Superwhisper など、同じキーを使うほかの音声入力と一緒には動かさない。Omarchy は口述の道具（Superwhisper・voxtype）が入っていると、右 Alt と Alt+Space を Hyprland で先に取る

## 設定

設定の画面は、アプリの一覧の「Kanade の設定」か、fcitx5 のトレイのメニュー（Kanade を使っているとき）の「Kanade: 設定…」「音声入力…」「ユーザー辞書…」「スニペット…」で開く（`~/.local/share/kanade/bin/kanade-settings [input|voice|dictionary|snippets|backup|usage]`）。中身は入力・音声入力（録音キー・モデルを落とす）・ユーザー辞書・スニペット・Android 版の設定の読み込みと書き出し・使い方。変えると、エンジンが 2 秒ほどで読み直す。

画面は2つあり、中身は同じ:

- GTK 版（GTK4・libadwaita、`bin/kanade-settings-gtk`）: GNOME の設定アプリと同じ見た目
- QML 版（Qt Quick・Material、`qt/kanade-settings-qt`。`install.sh --qt` で入れる）: Omarchy のテーマの色（`~/.local/state/omarchy/current/theme/colors.toml`）と Hyprland の角の丸み（`decoration:rounding`）に合わせる。テーマを替えると開いたままでも色が変わる

表示の言語は OS の言語に従う（日本語なら日本語、ほかは英語。fcitx5 のメニューも同じ）。画面の中に言語の切り替えは無い。

`kanade-settings` はどちらかを選んで開く: `KANADE_UI=gtk` か `KANADE_UI=qt` があればそれ。なければ、QML 版が入っていてデスクトップが GNOME でない（`XDG_CURRENT_DESKTOP` に GNOME が無い）ときは QML 版、ほかは GTK 版。

ファイルを直接書き換えてもよい:

- `~/.config/kanade/settings.properties`: 項目は Windows 版と同じ（`live_conversion`・`zenz_mode`（`CORRECT` は確かめて直す・`RERANK` は並べ替え）・`start_mode`（入力欄に入ったときのモード。`LAST` は前のまま・`JAPANESE`・`ENGLISH`）・`full_width_symbols`・`punctuation`・`pair_brackets`・`emoji_shortcodes`・`emoji_prefix`（入り口の文字。既定 `:`）・`emoji_prefix_twice`（2回続けたときだけ）・`toggle_triggers`・`spoken_punctuation`・`voice_final`・`learning`・`ui_language`）と、Linux 版だけの `voice_final_en`（parakeet-en・whisper-small・whisper-turbo）・`voice_hold_keys`（fcitx5 のキーの名前をカンマ区切り。例 `F12,Alt_R`）・`voice_toggle_key`（例 `Control+Alt+space`。空なら使わない）
  - `voice_final` は parakeet・reazon・sensevoice・whisper-small・whisper-kotoba・whisper-turbo（落としたものだけ使える。parakeet と reazon 以外は自分で `~/.local/share/kanade/data` に置く）
  - `ui_language`（auto・ja・en）: 表示には使わない（いつも OS の言語）。書き出し・読み込みの形に値を残しているだけ
- `~/.config/kanade/user_dictionary.txt`・`snippets.txt`: 書式は Android 版と同じ
- Android 版の設定（「設定の書き出し」の JSON）を読み込む: `~/.local/share/kanade/bin/kanade-engine import-android <json>`

## アプリごとの打ち始め

設定の「入力」→「アプリごとの打ち始め」で、アプリごとに英字か日本語を選ぶ。アプリに切り替えたときだけ、入力方式を Kanade か keyboard-us にする。
Hyprland ではウィンドウのタイトルの条件（Claude Code など）も使える。ほかの環境ではアプリだけ。

## まだできないこと

- 聞き続けるモード、声のコマンド・取り消しなど Android 版だけの音声の機能（Windows 版と同じ）
- IBus（Fedora・Ubuntu の GNOME の既定）。fcitx5 だけ
