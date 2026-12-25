# Kanade（kanade-ime）

Samsung DeX で物理キーボードを使うための Android 日本語 IME。Windows 版・Linux 版（fcitx5）もある。

- 物理キーボードでの入力を第一にする。物理キーボードがあるときは画面キーボードや余計なポップアップを出さず、無いときだけ画面キーボードを出す
- かな漢字変換は zenz（Zenzai）などのニューラル言語モデルで行い、ライブ変換を持つ
- 音声入力は、押している間だけ録音し、話しながら文字を出して、離したら句読点付きの文にする
- 変換・音声認識は端末内（ローカル）で動かす

仕様の正本は [SPEC.md](SPEC.md)。

## いまできること（2026-10-14）

- ローマ字かな入力、JIS（変換・無変換など）と US（右 Alt・Ctrl+Space・F13）の日本語オン/オフ、「あ」「A」の表示
- かな漢字変換: Mozc の辞書でラティスを作り、zenz（v3.2。Android は small、PC は xsmall）で直す。日常文の評価で1位の正解が辞書だけの約 75% から約 94% に
- ライブ変換、文節の区切り・伸縮・移動、候補の窓（カーソルの近く、縦並び、指で選択、説明付き）、記号・絵文字・日付・時刻、全角/半角、カタカナ語の英語の表記（アップル→Apple）、括弧の対
- ユーザー辞書（変換で優先）、スニペット（打った瞬間に置き換え）、学習（前に選んだ候補を上に）
- F6〜F10・Ctrl+U/I/O/P/T、未確定文字列の中のカーソル移動
- 音声入力: 録音キー（既定 F12）を押している間だけ録音。話しながら ReazonSpeech で文字を出し、離したら確定用のモデル（既定は parakeet-ja。whisper なども選べる）で句読点付きの文にする。短く押すと聞き続ける
- Termux のように未確定文字列を出せないアプリでは、入力中の文字を候補の窓に出す
- 物理キーボードがないときだけ出る画面キーボード: 配列はグライド（なぞって入力）・フルキー（払って数字・記号、Ctrl/Alt/Fn/Esc/矢印も）・テンキー（12 キーのフリック）。好きな位置に浮かせるフロート、絵文字パネル（検索つき）、クリップボード（履歴・ピン留め・編集・切り抜き）
- 設定画面（Material 3 Expressive）、設定・ユーザー辞書・スニペットの書き出しと読み込み、英語と日本語の表示
- Windows 版: 同じ入力と音声入力（whisper small）を Windows の入力方式として使える。使い方は [docs/WINDOWS-USAGE.md](docs/WINDOWS-USAGE.md)
- Linux 版: 同じ入力を fcitx5 の入力方式として使える。音声入力はどの入力方式でも使え、英字のときは英語で書く。設定の画面は GTK4・libadwaita の版と、Omarchy・Hyprland などのテーマに合わせる Qt Quick（QML）の版があり、デスクトップに合わせて開く。GitHub Releases の配布物は `x86_64`（`aarch64` はソースビルド）。使い方は [docs/LINUX-USAGE.md](docs/LINUX-USAGE.md)

主な利用端末は Galaxy Z Fold 7（Snapdragon 8 Elite、One UI 8.5 / Android 16）を DeX で使う形。

## Linux 版のインストール

[GitHub Releases](https://github.com/MoomA-0750/kanade-ime/releases) から `Kanade-linux-x64.tar.gz` をダウンロードして導入できます（sudo・Java の事前導入は不要）。

- **対応環境（配布物）**: `x86_64`（AVX2 / FMA / F16C / BMI2 対応 CPU、x86-64-v3 相当、AVX-512 不使用）、glibc 2.38 以上・`libstdc++`（GCC 13 以上 / `GLIBCXX_3.4.32`）、fcitx5。`aarch64` や古い CPU は配布物に含まれないため、[docs/LINUX-USAGE.md](docs/LINUX-USAGE.md) のソースビルド手順を使ってください。
- **ディストリビューション目安**: Debian 13 以降、Ubuntu 25.04 以降、Fedora 39 以降、Arch Linux（Debian 12 以前・Ubuntu 22.04 は本体非対応。Ubuntu 24.04 LTS は Qt 6.4 のため QML 版 `--qt` 配布バイナリは非対応）。
- **注意**: 設定の画面の QML 版（`--qt`）の配布バイナリは **Qt 6.8 以上**が必要です（ソースビルド時は Qt 6.5 以上）。

### 1. 事前依存パッケージ

**Arch Linux**
```sh
sudo pacman -S fcitx5 fcitx5-gtk fcitx5-qt fcitx5-configtool curl python python-gobject libadwaita
# Hyprland / Omarchy / KDE 等で QML 版の設定画面を使う場合（追加）
sudo pacman -S qt6-base qt6-declarative qt6-wayland libxkbcommon
```

**Fedora**
```sh
sudo dnf install fcitx5 fcitx5-autostart fcitx5-gtk fcitx5-qt6 fcitx5-configtool curl python3 python3-gobject libadwaita
# Hyprland / KDE 等で QML 版の設定画面を使う場合（追加）
sudo dnf install qt6-qtbase qt6-qtdeclarative qt6-qtwayland libxkbcommon
```

**Ubuntu / Debian**
```sh
sudo apt install fcitx5 fcitx5-frontend-gtk3 fcitx5-frontend-gtk4 fcitx5-frontend-qt6 fcitx5-config-qt curl python3 python3-gi gir1.2-adw-1
# Hyprland / KDE 等で QML 版の設定画面を使う場合（追加、Qt 6.8 以上）
sudo apt install libqt6gui6 libqt6network6 libqt6qml6 libqt6quick6 libqt6quickcontrols2-6 qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-layouts qml6-module-qtquick-templates qml6-module-qtquick-shapes qml6-module-qtquick-dialogs qt6-wayland libxkbcommon0
```

### 2. ダウンロード・展開・インストール

```sh
tar -xzf Kanade-linux-x64.tar.gz
cd Kanade-linux-x64
./install.sh --voice --add-im
```

- `--voice`: 音声入力モデル（約 1.4GB。日本語 parakeet-ja・ReazonSpeech、英語 parakeet-tdt v3）を `~/.local/share/kanade/data` にダウンロードします（設定画面からも取得できます）。
- `--add-im`: fcitx5 の入力方式一覧に Kanade を追加します（既存プロファイルは `~/.config/fcitx5/profile.before-kanade` に退避）。`~/.config/fcitx5/profile` がまだ無い初回環境では、fcitx5 を一度起動してから再実行するか `fcitx5-configtool` で追加してください。
- **Hyprland / Omarchy / KDE 等で QML 版の設定画面を使う場合**: 本体を入れた後に次を実行します。
  ```sh
  ./install.sh --qt
  ```

### 3. fcitx5 での有効化

- systemd のユーザーサービスで fcitx5 が動いている場合は自動で再起動します。それ以外は `fcitx5 -r -d` で再起動するか、ログインし直してください。
- `--add-im` を付けなかった場合は `fcitx5-configtool` を開き、入力方式に **Kanade** を追加します（既定の切り替えキーは Ctrl+Space）。
- GNOME（Wayland）で候補ウィンドウを出すには、[Input Method Panel (kimpanel)](https://extensions.gnome.org/extension/261/kimpanel/) 拡張機能が必要です。

### 4. アンインストール

```sh
~/.local/share/kanade/uninstall.sh --qt   # QML 設定画面のみ外す（GTK 版に戻る）
~/.local/share/kanade/uninstall.sh        # 本体を外す（設定・学習・音声モデルは残す）
~/.local/share/kanade/uninstall.sh --all  # 設定・学習・音声モデルも含めてゴミ箱へ移す（engine.log と profile.before-kanade は残る）
```

詳しい使い方・ソースビルド手順（開発用・`aarch64` 向け）は [docs/LINUX-USAGE.md](docs/LINUX-USAGE.md) を参照してください。

## 文書

- [SPEC.md](SPEC.md) — 今どう動くべきか（仕様の正本）と未決事項
- [docs/decisions.md](docs/decisions.md) — なぜそうしたか、試してやめたこと
- [docs/PLAN.md](docs/PLAN.md) — 方針・段階計画と作業の記録（Windows 版は [docs/WINDOWS-PLAN.md](docs/WINDOWS-PLAN.md)）
- [STATUS.md](STATUS.md) — 現在の進み具合と次の一手
- [docs/USAGE.md](docs/USAGE.md) — 使い方（キー操作、ユーザー辞書、スニペット、音声入力）。アプリの設定画面の「使い方を見る」でも読める
- [docs/THIRD-PARTY.md](docs/THIRD-PARTY.md) — 取り込んでいる第三者のもの（辞書・モデル・ライブラリ）とライセンス
- [docs/BUILD.md](docs/BUILD.md) — ビルドとエミュレータでの確認の手順

リポジトリは https://github.com/MoomA-0750/kanade-ime （公開）。push は本人に確かめてから行う。

## ライセンス

Kanade のコードは MIT（[LICENSE](LICENSE)）。取り込んでいる第三者のもの（辞書・モデル・ライブラリ・アイコン）は、それぞれのライセンスに従う（[docs/THIRD-PARTY.md](docs/THIRD-PARTY.md)）。
