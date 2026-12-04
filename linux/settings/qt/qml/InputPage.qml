import QtQuick
import QtQuick.Controls
import Kanade.Backend

PrefPage {
    id: page
    function demo(what) {
        if (what === "clear") confirm.open()
        else if (what === "combo") punctuationRow.openPopup()
    }

    PrefGroup {
        title: Pal.t("変換", "Conversion")
        SwitchRow {
            key: "live_conversion"
            title: Pal.t("ライブ変換", "Live conversion")
            subtitle: Pal.t("打つたびに変換した結果を出します。オフにすると Space を押すまでかなのままです",
                            "Shows the converted text as you type. When off, text stays in kana until you press Space")
        }
        ComboRow {
            key: "zenz_mode"
            title: Pal.t("zenz の使い方", "zenz mode")
            subtitle: Pal.t("「確かめて直す」は軽く、「並べ替え」は打つたびに CPU を多く使います",
                            "Verify is light; Rerank uses much more CPU on each keystroke")
            choices: [["CORRECT", Pal.t("確かめて直す", "Verify")], ["RERANK", Pal.t("並べ替え", "Rerank")]]
        }
        ComboRow {
            key: "start_mode"
            title: Pal.t("入力欄に入ったときのモード", "Mode when entering a text field")
            subtitle: Pal.t("入力欄に入るたび（アプリを替えたときも）、日本語か英字から打ち始めます。「前のまま」は最後に使ったモードです",
                            "Starts in Japanese or English every time you enter a text field (including switching apps). \"Keep the last mode\" uses the mode you used last")
            choices: [["LAST", Pal.t("前のまま", "Keep the last mode")], ["JAPANESE", Pal.t("日本語", "Japanese")], ["ENGLISH", Pal.t("英字", "English")]]
        }
        SwitchRow {
            key: "full_width_symbols"
            title: Pal.t("数字・記号を全角にする", "Full-width numbers and symbols")
            subtitle: Pal.t("日本語入力中の数字・記号・大文字を全角で入れます（Space は半角のまま）",
                            "Types numbers, symbols and capital letters in full width while typing Japanese (Space stays half width)")
        }
        ComboRow {
            id: punctuationRow
            key: "punctuation"
            title: Pal.t("句読点", "Punctuation")
            subtitle: Pal.t("「,」と「.」で入る句読点です", "The marks typed with the comma and period keys")
            choices: ["、。", "，．", "、．", "，。"].map(p => [p, p.split("").map(c => "「" + c + "」").join("")])
        }
        SwitchRow {
            key: "pair_brackets"
            title: Pal.t("括弧を対で入れる", "Insert brackets in pairs")
            subtitle: Pal.t("開き括弧を打つと閉じ括弧も入れ、カーソルを中に置きます。空の括弧で Space を押すと括弧の種類が替わります",
                            "Typing an opening bracket also inserts the closing one and puts the cursor between them. "
                            + "Press Space in empty brackets to change their kind")
        }
        SwitchRow {
            key: "emoji_shortcodes"
            title: Pal.t("絵文字を名前で入れる", "Emoji by name")
            subtitle: Pal.t("入り口の文字（既定は :）に続けて絵文字の英語の名前を打つと、候補から選べます（:rocket → 🚀）。名前は Slack・GitHub と同じ。Enter・数字・入り口の文字で入り、Esc でふつうの文字に戻ります",
                            "Type the start character (: by default) and an emoji name to pick it from the candidates (:rocket → 🚀). Names are the same as on Slack and GitHub. Enter, a number or the start character inserts it; Esc types the letters as usual")
        }
        ComboRow {
            key: "emoji_prefix"
            title: Pal.t("絵文字の名前の入り口の文字", "Character that starts an emoji name")
            choices: [":", ";", "/", "@", "!"].map(p => [p, p])
        }
        SwitchRow {
            key: "emoji_prefix_twice"
            title: Pal.t("2回続けて打ったときだけ始める", "Start only when typed twice")
            subtitle: Pal.t("入り口の文字を1回打つとふつうの文字になり、2回続けて打つと絵文字の名前を打てます（::rocket → 🚀）",
                            "Typing the start character once types it as usual; typing it twice in a row starts an emoji name (::rocket → 🚀)")
        }
    }

    PrefGroup {
        title: Pal.t("キーの割り当て", "Key assignments")
        ComboRow {
            key: "key_style"
            title: Pal.t("入力中の Ctrl のキー", "Ctrl keys while typing")
            subtitle: Pal.t("「Windows 版・Android 版と同じ」は Ctrl+U・I・O・P・T（MS-IME と同じ）、「macOS と同じ」は Ctrl+J・K・L・; で、ひらがな・カタカナなどにします。F6〜F10 はどちらでも使えます",
                            "Same as Windows and Android: Ctrl+U, I, O, P and T (as in Microsoft IME). Same as macOS: Ctrl+J, K, L and ;. They change the text to hiragana, katakana and so on. F6 to F10 work either way")
            choices: [["PC", Pal.t("Windows 版・Android 版と同じ", "Same as Windows and Android")], ["MAC", Pal.t("macOS と同じ", "Same as macOS")]]
        }
    }

    PrefGroup {
        title: Pal.t("日本語と英字の切り替え", "Switching between Japanese and English")
        description: Pal.t("fcitx5 が受け持ちます。Kanade に切り替えると、いつも日本語から始まります。英字は fcitx5 の keyboard-us などで打ちます",
                           "fcitx5 handles this. Switching to Kanade always starts in Japanese; type English with fcitx5's keyboard-us or similar")
        PrefRow {
            visible: Desktop.hasProgram("fcitx5-configtool")
            title: Pal.t("切り替えのキーを変える", "Change the switching keys")
            subtitle: Pal.t("fcitx5 の設定の「全体の設定」で決めます", "Set them under Global Options in the fcitx5 settings")
            KButton {
                text: Pal.t("fcitx5 の設定を開く", "Open fcitx5 settings")
                onClicked: Desktop.launch("fcitx5-configtool")
            }
        }
    }

    PrefGroup {
        title: Pal.t("学習", "Learning")
        SwitchRow {
            key: "learning"
            title: Pal.t("選んだ変換を覚える", "Remember chosen conversions")
            subtitle: Pal.t("候補から選んで確定したものを、次から先に出します", "Candidates you pick are shown first next time")
        }
        PrefRow {
            title: Pal.t("覚えたものを削除", "Clear learned conversions")
            subtitle: Pal.t("学習した変換をすべて削除します（ユーザー辞書は消えません）", "Deletes everything learned (your user dictionary is kept)")
            KButton {
                kind: "destructive"
                text: Pal.t("削除", "Clear")
                onClicked: confirm.open()
            }
        }
    }

    PrefGroup {
        title: Pal.t("表示", "Display")
        ComboRow {
            id: languageRow
            key: "ui_language"
            title: Pal.t("表示の言語（Language）", "Language（表示の言語）")
            subtitle: Pal.t("この画面・メニュー・カーソルの近くの表示の言語です", "The language of this window, the menu and the messages near the cursor")
            choices: [["auto", Pal.t("システムに合わせる", "Same as the system")], ["ja", "日本語"], ["en", "English"]]
        }
    }

    KDialog {
        id: confirm
        parent: Overlay.overlay
        heading: Pal.t("覚えたものを削除しますか？", "Clear what Kanade has learned?")
        body: Pal.t("元に戻せません。ユーザー辞書は残ります", "This cannot be undone. Your user dictionary is kept")
        buttons: [
            KButton { text: Pal.t("キャンセル", "Cancel"); onClicked: confirm.close() },
            KButton {
                kind: "destructive"
                text: Pal.t("削除", "Clear")
                onClicked: { confirm.close(); Engine.request("clear-learning") }
            }
        ]
    }
}
