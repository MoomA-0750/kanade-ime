import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts
import Kanade.Backend

PrefPage {
    id: page
    readonly property var holds: Store.revision >= 0 ? Store.get("voice_hold_keys").split(",").filter(k => k.length > 0) : []
    readonly property string toggle: Store.revision >= 0 ? Store.get("voice_toggle_key") : ""

    function demo(what) {
        if (what === "key") capture.ask(false, k => {})
        else if (what === "download" || what === "resume") Models.download("reazon", "voice_final")
        else if (what === "stop") Models.stop("reazon")
    }
    function setHolds(keys) { Store.set("voice_hold_keys", keys.join(",")) }

    PrefGroup {
        title: Pal.t("録音キー", "Record keys")
        description: Pal.t("どの入力方式でも使えます。Kanade のときは日本語、ほかの入力方式（英字など）のときは英語で書きます。"
                           + "短く押すと聞き続けるモードになり、黙るたびにそこまでを入れます（もう一度押すと終わります）。録音中に Esc で取り消します",
                           "Work with any input method. With Kanade you get Japanese, with other input methods (such as English) you get English. "
                           + "A short press starts continuous listening, which writes each sentence when you pause (press again to stop). "
                           + "Press Esc while recording to cancel")
        Repeater {
            model: page.holds
            PrefRow {
                required property string modelData
                title: KeyGrab.label(modelData, Store.english)
                subtitle: Pal.t("押している間だけ録音し、離すと文字にします。短く押すと聞き続けます", "Records while held and writes the text when released. A short press keeps listening")
                prefix: Icon { name: "mic"; color: Pal.fg }
                IconButton {
                    iconName: "remove"
                    tip: Pal.t("外す", "Remove")
                    onClicked: page.setHolds(page.holds.filter(h => h !== modelData))
                }
            }
        }
        PrefRow {
            clickable: true
            centered: true
            title: Pal.t("押している間だけ録音するキーを追加…", "Add a hold-to-record key…")
            prefix: Icon { name: "add"; color: Pal.fg }
            onClicked: capture.ask(false, k => page.setHolds(page.holds.includes(k) ? page.holds : page.holds.concat([k])))
        }
        PrefRow {
            title: Pal.t("押すたびに聞き続けるモードを始める・終える", "Press to start and stop continuous listening")
            subtitle: page.toggle ? KeyGrab.label(page.toggle, Store.english) : Pal.t("使わない", "Not used")
            prefix: Icon { name: "record"; color: Pal.fg }
            KButton {
                text: Pal.t("変更…", "Change…")
                onClicked: capture.ask(true, k => Store.set("voice_toggle_key", k))
            }
            KButton {
                visible: page.toggle.length > 0
                kind: "flat"
                text: Pal.t("使わない", "Turn off")
                onClicked: Store.set("voice_toggle_key", "")
            }
        }
    }

    PrefGroup {
        title: Pal.t("書き方", "Writing")
        SwitchRow {
            key: "voice_sounds"
            title: Pal.t("録音の始めと終わりに音を鳴らす", "Sound when recording starts and stops")
            subtitle: Pal.t("録音を始めたときに上がる短い音、終えたときに下がる短い音を鳴らします", "Plays a short rising sound when recording starts and a falling one when it stops")
        }
        SwitchRow {
            key: "spoken_punctuation"
            title: Pal.t("話した句読点", "Spoken punctuation")
            subtitle: Pal.t("日本語で「まる」「てん」「かいぎょう」などを、句読点や改行にします",
                            "In Japanese, turns spoken words such as maru, ten and kaigyou into punctuation and line breaks")
        }
    }

    PrefGroup {
        title: Pal.t("聞き続けるモード", "Continuous listening")
        SwitchRow {
            key: "voice_commands"
            title: Pal.t("声のコマンド", "Voice commands")
            subtitle: Pal.t("間を空けて「送って」「次へ」「全部消して」「取り消して」「止めて」と言うと、その操作をします",
                            "Say \"okutte\" (send), \"tsugi e\" (next), \"zenbu keshite\" (clear), \"torikeshite\" (undo) or \"tomete\" (stop) with a pause before and after")
        }
        ComboRow {
            key: "continuous_idle_seconds"
            title: Pal.t("話さなければ止める", "Stop after silence")
            subtitle: Pal.t("聞き続けるモードで、この時間話さなければ終えます", "Ends continuous listening when you do not speak for this long")
            choices: [["30", Pal.t("30 秒", "30 seconds")], ["60", Pal.t("1 分", "1 minute")], ["120", Pal.t("2 分", "2 minutes")], ["0", Pal.t("止めない", "Never")]]
        }
    }

    ModelGroup {
        title: Pal.t("日本語の文を作るモデル", "Model for Japanese")
        description: Pal.t("録音を終えたときに、句読点付きの文を作るモデルです。使うにはダウンロードしておきます（途中で止めても続きからダウンロードできます）。"
                           + "ReazonSpeech は話している途中の文字にも使います",
                           "Writes the sentence with punctuation when recording ends. Download it to use it (a stopped download resumes). "
                           + "ReazonSpeech is also used for the text shown while you speak")
        key: "voice_final"
        language: "ja"
    }
    ModelGroup {
        title: Pal.t("英語の文を作るモデル", "Model for English")
        description: Pal.t("Kanade 以外の入力方式のときに使います", "Used when another input method is active")
        key: "voice_final_en"
        language: "en"
    }

    // 次に押したキーの名前を取る
    KDialog {
        id: capture
        parent: Overlay.overlay
        property bool combo: false
        property var done: null
        function ask(c, callback) { combo = c; done = callback; open() }
        heading: Pal.t("キーを押してください", "Press a key")
        body: combo ? Pal.t("Ctrl・Alt などと組み合わせたキーを押します（Esc でキャンセル）", "Press a key together with Ctrl, Alt or similar (Esc to cancel)")
                    : Pal.t("F9・右 Alt など、ふだん使わないキーを押します（Esc でキャンセル）", "Press a key you do not normally use, such as F9 or Right Alt (Esc to cancel)")
        closePolicy: Popup.NoAutoClose
        onOpened: KeyGrab.start(combo)
        onClosed: KeyGrab.stop()
        buttons: [KButton { text: Pal.t("キャンセル", "Cancel"); onClicked: capture.close() }]
        Connections {
            target: KeyGrab
            function onCaptured(name) {
                capture.close()
                if (capture.done) capture.done(name)
            }
            function onCancelled() { capture.close() }
        }
    }

    component ModelGroup: PrefGroup {
        id: group
        property string key
        property string language
        readonly property string current: Store.revision >= 0 ? Store.get(key) : ""
        ButtonGroup { id: radios }
        Repeater {
            model: Models.revision >= 0 && Store.english !== undefined ? Models.list(group.language) : []
            PrefRow {
                id: row
                required property var modelData
                readonly property string id_: modelData.id
                title: modelData.name + "（" + modelData.size + "）"
                subtitle: modelData.description
                clickable: modelData.ready
                onClicked: Store.set(group.key, id_)
                prefix: RadioButton {
                    ButtonGroup.group: radios
                    checked: row.id_ === group.current
                    enabled: row.modelData.ready
                    onClicked: Store.set(group.key, row.id_)
                }
                // 落としている途中
                ProgressBar {
                    id: bar
                    visible: row.modelData.downloading
                    Layout.preferredWidth: 140
                    value: 0
                    Connections {
                        target: Models
                        function onProgressChanged(id) { if (id === row.id_) bar.value = Models.progress(id) }
                    }
                    Component.onCompleted: value = Models.progress(row.id_)
                }
                Label {
                    visible: row.modelData.downloading
                    text: Math.floor(bar.value * 100) + "%"
                    font.pixelSize: 13
                    Layout.preferredWidth: 40
                }
                IconButton {
                    visible: row.modelData.downloading
                    iconName: "stop"
                    tip: Pal.t("停止", "Stop")
                    onClicked: Models.stop(row.id_)
                }
                // 落としてある
                Label {
                    visible: !row.modelData.downloading && row.modelData.ready && row.id_ === group.current
                    text: Pal.t("使用中", "In use")
                    opacity: 0.6
                    font.pixelSize: 13
                }
                IconButton {
                    visible: !row.modelData.downloading && row.modelData.ready
                    iconName: "delete"
                    tip: Pal.t("削除（ゴミ箱へ）", "Delete (to Trash)")
                    onClicked: Models.remove(row.id_)
                }
                // まだない
                KButton {
                    visible: !row.modelData.downloading && !row.modelData.ready
                    text: Pal.t("ダウンロード", "Download")
                    onClicked: Models.download(row.id_, group.key)
                }
            }
        }
    }
}
