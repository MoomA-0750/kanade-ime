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
        title: qsTr("Conversion")
        SwitchRow {
            key: "live_conversion"
            title: qsTr("Live conversion")
            subtitle: qsTr("Shows the converted text as you type. When off, text stays in kana until you press Space")
        }
        ComboRow {
            key: "zenz_mode"
            title: qsTr("zenz mode")
            subtitle: qsTr("Verify is light; Rerank uses much more CPU on each keystroke")
            choices: [["CORRECT", qsTr("Verify")], ["RERANK", qsTr("Rerank")]]
        }
        ComboRow {
            key: "start_mode"
            title: qsTr("Mode when entering a text field")
            subtitle: qsTr("Starts in Japanese or English every time you enter a text field (including switching apps). \"Keep the last mode\" uses the mode you used last")
            choices: [["LAST", qsTr("Keep the last mode")], ["JAPANESE", qsTr("Japanese")], ["ENGLISH", qsTr("English")]]
        }
        SwitchRow {
            key: "full_width_symbols"
            title: qsTr("Full-width numbers and symbols")
            subtitle: qsTr("Types numbers, symbols and capital letters in full width while typing Japanese (Space stays half width)")
        }
        ComboRow {
            id: punctuationRow
            key: "punctuation"
            title: qsTr("Punctuation")
            subtitle: qsTr("The marks typed with the comma and period keys")
            choices: ["、。", "，．", "、．", "，。"].map(p => [p, p.split("").map(c => "「" + c + "」").join("")])
        }
        SwitchRow {
            key: "pair_brackets"
            title: qsTr("Insert brackets in pairs")
            subtitle: qsTr("Typing an opening bracket also inserts the closing one and puts the cursor between them. Press Space in empty brackets to change their kind")
        }
        SwitchRow {
            key: "emoji_shortcodes"
            title: qsTr("Emoji by name")
            subtitle: qsTr("Type the start character (: by default) and an emoji name to pick it from the candidates (:rocket → 🚀). Names are the same as on Slack and GitHub. Enter, a number or the start character inserts it; Esc types the letters as usual")
        }
        ComboRow {
            key: "emoji_prefix"
            title: qsTr("Character that starts an emoji name")
            choices: [":", ";", "/", "@", "!"].map(p => [p, p])
        }
        SwitchRow {
            key: "emoji_prefix_twice"
            title: qsTr("Start only when typed twice")
            subtitle: qsTr("Typing the start character once types it as usual; typing it twice in a row starts an emoji name (::rocket → 🚀)")
        }
    }

    AppRulesGroup {}

    PrefGroup {
        title: qsTr("Key assignments")
        ComboRow {
            key: "key_style"
            title: qsTr("Ctrl keys while typing")
            subtitle: qsTr("Same as Windows and Android: Ctrl+U, I, O, P and T (as in Microsoft IME). Same as macOS: Ctrl+J, K, L and ;. They change the text to hiragana, katakana and so on. F6 to F10 work either way")
            choices: [["PC", qsTr("Same as Windows and Android")], ["MAC", qsTr("Same as macOS")]]
        }
    }

    PrefGroup {
        title: qsTr("Switching between Japanese and English")
        description: qsTr("fcitx5 handles this. Switching to Kanade always starts in Japanese; type English with fcitx5's keyboard-us or similar")
        PrefRow {
            visible: Desktop.hasProgram("fcitx5-configtool")
            title: qsTr("Change the switching keys")
            subtitle: qsTr("Set them under Global Options in the fcitx5 settings")
            KButton {
                text: qsTr("Open fcitx5 settings")
                onClicked: Desktop.launch("fcitx5-configtool")
            }
        }
    }

    PrefGroup {
        title: qsTr("Learning")
        SwitchRow {
            key: "learning"
            title: qsTr("Remember chosen conversions")
            subtitle: qsTr("Candidates you pick are shown first next time")
        }
        PrefRow {
            title: qsTr("Clear learned conversions")
            subtitle: qsTr("Deletes everything learned (your user dictionary is kept)")
            KButton {
                kind: "destructive"
                text: qsTr("Clear")
                onClicked: confirm.open()
            }
        }
    }

    KDialog {
        id: confirm
        parent: Overlay.overlay
        heading: qsTr("Clear what Kanade has learned?")
        body: qsTr("This cannot be undone. Your user dictionary is kept")
        buttons: [
            KButton { text: qsTr("Cancel"); onClicked: confirm.close() },
            KButton {
                kind: "destructive"
                text: qsTr("Clear")
                onClicked: { confirm.close(); Engine.request("clear-learning") }
            }
        ]
    }
}
