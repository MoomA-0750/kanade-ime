import QtQuick
import QtQuick.Controls

PrefPage {
    Repeater {
        model: [
            [qsTr("Typing"), [
                qsTr("Switch to Kanade in fcitx5 for Japanese; switch to keyboard-us or similar for English"),
                qsTr("Type in romaji and the converted text appears as you type (live conversion). Enter commits"),
                qsTr("Space converts; choose with Space, ↑↓, numbers or a click. ←→ moves between phrases, Shift+←→ changes the boundaries"),
                qsTr("F6–F10 (Ctrl+U/I/O/P/T) convert to hiragana, katakana, half-width kana, full-width and half-width letters"),
            ]],
            [qsTr("Voice input"), [
                qsTr("Hold a record key (F12 or Right Alt by default) to record; release it to type the sentence with punctuation"),
                qsTr("Ctrl+Alt+Space starts and stops recording. Esc cancels while recording"),
                qsTr("With Kanade you get Japanese, with other input methods English. The text appears near the cursor while you speak"),
            ]],
            [qsTr("Settings"), [
                qsTr("Changes made here take effect within about two seconds"),
                qsTr("You can also open this window from Kanade: Settings in the fcitx5 menu"),
            ]],
        ]
        PrefGroup {
            id: section
            required property var modelData
            title: modelData[0]
            card: false
            Repeater {
                model: section.modelData[1]
                Label {
                    required property string modelData
                    width: parent ? parent.width : 0
                    topPadding: 6
                    bottomPadding: 6
                    text: "・" + modelData
                    font.pixelSize: 14
                    wrapMode: Text.Wrap
                }
            }
        }
    }
}
