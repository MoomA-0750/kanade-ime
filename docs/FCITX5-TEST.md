# fcitx5 でアドオン → Rust エンジンを試す

選んだ文字の再変換と、欄を離れたときの二重の確定は `linux/fcitx5/test/run.sh --reconv`（`reconv_gtk.py`。Kotlin のエンジンを `:desktop:installDist` で組んで使う）。ふつうの `run.sh` は先に `cd rust && cargo build --release -p kanade-server` が要る。

## 1. root の要らない試し（podman の中の本物の fcitx5）

`linux/fcitx5/test/run.sh`（zenz も入れるなら `--zenz`）。記録は `linux/fcitx5/test/out/`（git に入れない）。

- 先に要るもの: `rust/target/release/kanade-engine`（`cd rust && cargo build --release`）、`app/build/generated/kanadeAssets`（辞書。app の組み立てで出る）、zenz を使うなら `.cache/host-zenz/libkanade_zenz.so`（`bash scripts/build-host-zenz.sh`）
- 像 `localhost/kanade-fcitx5-test`（`linux/fcitx5/test/Containerfile`。Fedora 44・fcitx5・fcitx5-gtk・Xvfb・xdotool・dbus）を初回に作る
- 中でやること（`inside.sh`）: アドオンを組んで `/usr` に入れる → 入力方式の一覧（profile）を keyboard-us と kanade にする → Xvfb と D-Bus のつなぎを起こし → fcitx5 を起こす。エンジンは **fcitx5 のアドオンが自分で起こす**（`KANADE_ENGINE` に Rust の `kanade-engine` を指す。本物と同じ道）
- 道 1（`drive_dbus.py`）: fcitx5-gtk などが使うのと同じ D-Bus の入力の口（`org.fcitx.Fcitx.InputContext1`）からキーを打ち、入力中の文字・候補の窓・確定の知らせを見る。ローマ字 → ライブ変換の入力中の文字 → Space で変換と候補の窓 → Enter で確定／1 語を Space で候補の窓 → Space で次 → 数字の 3 で選んで確定／Escape で取り消し・BackSpace
- コンテナ内では同じ D-Bus の入力欄の `Sensitive` をオフ → オン → オフにして候補を確定する。Rust エンジン終了後の `learning.txt` に、オフのときに選んだ表記だけが入ることを確かめる（SPEC 1-4）
- 道 2（`gtk_entry.py`）: GTK3 の入力欄（`GTK_IM_MODULE=fcitx`）に xdotool で X のキーを打ち、欄に入った文字が道 1 の変換と同じかを見る
- リポジトリは読むだけでつなぐ（SELinux の札は貼り替えない `label=disable`）

- 候補の窓は kimpanel の窓の役（`org.kde.impanel2` の `SetLookupTable`）を試験が名乗って受ける（GNOME の Wayland と同じ道。X の classicui は外す）
- 見たいときは `KANADE_TEST_DEBUG=1 linux/fcitx5/test/run.sh`（D-Bus の知らせを全部出す）

結果は `docs/RUST-PHASE3A.md` の手順 6 の末尾（2026-11-30: D-Bus 13 の確かめと GTK の欄がすべて通過、zenz ありも通過）。

## 2. 本物のデスクトップでの確認（本人が行う。sudo が要る）

**2026-11-30 gco（Fedora 44・GNOME 50・Wayland、fcitx5 5.1.23 は本人が導入済み）での結果**: `fcitx5-devel` が無く sudo も使えないので、アドオンは podman の像で組んで `~/.local/share/kanade/fcitx5/` へ置いた。ログアウトはせず、`fcitx5 -d` を手で起こして `drive_dbus.py` を**ホストの fcitx5 に**向けたところ、D-Bus 13 の確かめがすべて通った（Rust エンジンはアドオンが起こした）。通らなかったのは Library の書き方だけ: `.so` を付けると fcitx5 が `kanade.so.so` を探すので、**Library は拡張子なし**（下の sed も直した）。未確認: GNOME の画面の候補の窓（kimpanel 拡張が gco に入っていない）、GTK の欄・Electron・端末、ロック画面のあと（Wayland の画面を操作する道具が無い）。後始末で fcitx5・エンジンは止めた。置いたもの（`~/.local/share/fcitx5`、`~/.local/share/kanade`、`~/.config/fcitx5/profile`）は消すだけで戻る。

この PC（Fedora 44・GNOME 50・Wayland）には fcitx5 が入っていない。GNOME の既定は IBus なので、fcitx5 に切り替えると**ほかの入力方式の設定も変わる**（戻し方は下）。

### 入れる

```sh
sudo dnf install fcitx5 fcitx5-autostart fcitx5-gtk fcitx5-qt fcitx5-configtool 
```

- `fcitx5-autostart`: ログインで fcitx5 を起こし、`XMODIFIERS` などの環境変数を入れる（/etc/xdg/autostart と /etc/profile.d）
- GNOME の Wayland で候補の窓を出すには、GNOME の拡張機能 Input Method Panel（kimpanel、https://extensions.gnome.org/extension/261/kimpanel/ 。Fedora の dnf には無い。sudo は要らない）を入れてオンにする

### Kanade のアドオンを入れる（sudo は要らない）

```sh
cd ~/Documents/git-cloned/kanade-ime
cd rust && cargo build --release && cd ..
cmake -S linux/fcitx5 -B "$(mktemp -d)/b"   # 組んだ場所を控える（以下 $B）
cmake --build $B
mkdir -p ~/.local/share/kanade/fcitx5 ~/.local/share/fcitx5/addon ~/.local/share/fcitx5/inputmethod
cp $B/kanade.so ~/.local/share/kanade/fcitx5/
sed "s|^Library=.*|Library=$HOME/.local/share/kanade/fcitx5/kanade|" linux/fcitx5/kanade-addon.conf > ~/.local/share/fcitx5/addon/kanade.conf
cp linux/fcitx5/kanade.conf ~/.local/share/fcitx5/inputmethod/kanade.conf
mkdir -p ~/.local/share/kanade/bin && ln -sf "$PWD/rust/target/release/kanade-engine" ~/.local/share/kanade/bin/kanade-engine
```

- Rust のエンジンは辞書の場所を `KANADE_DATA` で受ける。fcitx5 の起動の環境に入れる: `mkdir -p ~/.config/environment.d && echo "KANADE_DATA=$PWD/app/build/generated/kanadeAssets" > ~/.config/environment.d/kanade.conf`
- 配布物の Kotlin 版（`linux/install.sh`）を入れているなら、`~/.local/share/kanade/bin/kanade-engine` を上の ln で置き換える前に `.trash/` へ写しておく

### 試す

1. ログアウトしてログインし直す（fcitx5 が起き、IBus の代わりになる）
2. `fcitx5-configtool` で入力方式に Kanade を足す（keyboard-us の次）
3. gedit（GTK）・端末・Firefox などで Ctrl+Space で Kanade にし、`kyouhaiitenkidesu` → Space → Enter。候補の窓（2 回目の Space）、数字で選ぶ、Esc で取り消す
4. `pgrep -a kanade-engine` で Rust のエンジンが動いていること、`~/.local/state/kanade/engine.log` を見る
5. 確かめてほしいこと: GNOME の Wayland で入力中の下線と候補の窓が出るか、Electron（VS Code など）と端末で入るか、ロックの画面から戻ったあと

### 戻す

```sh
sudo dnf remove fcitx5-autostart     # これだけで、次のログインから IBus に戻る
rm ~/.config/environment.d/kanade.conf
```

fcitx5 の本体も消すなら `sudo dnf remove fcitx5 fcitx5-gtk fcitx5-qt fcitx5-configtool`。kimpanel は「拡張機能」アプリで外す。
