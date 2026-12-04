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
        title: qsTr("Record keys")
        description: qsTr("Works with any input method. With Kanade you get Japanese, with other input methods (such as English) you get English. A short press starts continuous listening, which writes each sentence when you pause (press again to stop). Press Esc while recording to cancel")
        Repeater {
            model: page.holds
            PrefRow {
                required property string modelData
                title: KeyGrab.label(modelData)
                subtitle: qsTr("Records while held and writes the text when released. A short press keeps listening")
                prefix: Icon { name: "mic"; color: Pal.fg }
                IconButton {
                    iconName: "remove"
                    tip: qsTr("Remove")
                    onClicked: page.setHolds(page.holds.filter(h => h !== modelData))
                }
            }
        }
        PrefRow {
            clickable: true
            centered: true
            title: qsTr("Add a hold-to-record key…")
            prefix: Icon { name: "add"; color: Pal.fg }
            onClicked: capture.ask(false, k => page.setHolds(page.holds.includes(k) ? page.holds : page.holds.concat([k])))
        }
        PrefRow {
            title: qsTr("Press to start and stop continuous listening")
            subtitle: page.toggle ? KeyGrab.label(page.toggle) : qsTr("Not used")
            prefix: Icon { name: "record"; color: Pal.fg }
            KButton {
                text: qsTr("Change…")
                onClicked: capture.ask(true, k => Store.set("voice_toggle_key", k))
            }
            KButton {
                visible: page.toggle.length > 0
                kind: "flat"
                text: qsTr("Turn off")
                onClicked: Store.set("voice_toggle_key", "")
            }
        }
    }

    PrefGroup {
        title: qsTr("Writing")
        SwitchRow {
            key: "voice_sounds"
            title: qsTr("Sound when recording starts and stops")
            subtitle: qsTr("Plays a short rising sound when recording starts and a falling one when it stops")
        }
        SwitchRow {
            key: "spoken_punctuation"
            title: qsTr("Spoken punctuation")
            subtitle: qsTr("In Japanese, turns spoken words such as maru, ten and kaigyou into punctuation and line breaks")
        }
    }

    PrefGroup {
        title: qsTr("Continuous listening")
        SwitchRow {
            key: "voice_commands"
            title: qsTr("Voice commands")
            subtitle: qsTr("Say \"okutte\" (send), \"tsugi e\" (next), \"zenbu keshite\" (clear), \"torikeshite\" (undo) or \"tomete\" (stop) with a pause before and after")
        }
        ComboRow {
            key: "continuous_idle_seconds"
            title: qsTr("Stop after silence")
            subtitle: qsTr("Ends continuous listening when you do not speak for this long")
            choices: [["30", qsTr("30 seconds")], ["60", qsTr("1 minute")], ["120", qsTr("2 minutes")], ["0", qsTr("Never")]]
        }
    }

    ModelGroup {
        title: qsTr("Model for Japanese")
        description: qsTr("Writes the sentence with punctuation when recording ends. Download it to use it (a stopped download resumes). ReazonSpeech is also used for the text shown while you speak")
        key: "voice_final"
        language: "ja"
    }
    ModelGroup {
        title: qsTr("Model for English")
        description: qsTr("Used when another input method is active")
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
        heading: qsTr("Press a key")
        body: combo ? qsTr("Press a key together with Ctrl, Alt or similar (Esc to cancel)")
                    : qsTr("Press a key you do not normally use, such as F9 or Right Alt (Esc to cancel)")
        closePolicy: Popup.NoAutoClose
        onOpened: KeyGrab.start(combo)
        onClosed: KeyGrab.stop()
        buttons: [KButton { text: qsTr("Cancel"); onClicked: capture.close() }]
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
            model: Models.revision >= 0 ? Models.list(group.language) : []
            PrefRow {
                id: row
                required property var modelData
                readonly property string id_: modelData.id
                title: qsTr("%1 (%2)").arg(modelData.name).arg(modelData.size)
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
                    tip: qsTr("Stop")
                    onClicked: Models.stop(row.id_)
                }
                // 落としてある
                Label {
                    visible: !row.modelData.downloading && row.modelData.ready && row.id_ === group.current
                    text: qsTr("In use")
                    opacity: 0.6
                    font.pixelSize: 13
                }
                IconButton {
                    visible: !row.modelData.downloading && row.modelData.ready
                    iconName: "delete"
                    tip: qsTr("Move to Trash")
                    onClicked: Models.remove(row.id_)
                }
                // まだない
                KButton {
                    visible: !row.modelData.downloading && !row.modelData.ready
                    text: qsTr("Download")
                    onClicked: Models.download(row.id_, group.key)
                }
            }
        }
    }
}
