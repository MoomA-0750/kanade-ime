import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import Kanade.Backend

PrefPage {
    id: page

    PrefGroup {
        title: qsTr("Moving between devices")
        description: qsTr("Settings, the user dictionary and snippets in one file, the same format as Export and Import settings in the Android app. Desktop-only items such as record keys and the English model carry over between Windows, Linux and Mac; the Android app skips them")
        PrefRow {
            title: qsTr("Import")
            subtitle: qsTr("Reads a file exported from another Kanade (Android, Windows, Linux or Mac), kanade-settings-….json. The current dictionary and snippets are kept as .bak")
            KButton { text: qsTr("Choose file…"); onClicked: importDialog.open() }
        }
        PrefRow {
            title: qsTr("Export")
            subtitle: qsTr("Writes a file that Kanade on Android, Windows, Linux and Mac can import")
            KButton { text: qsTr("Choose location…"); onClicked: exportDialog.open() }
        }
    }

    PrefGroup {
        title: qsTr("Input log")
        description: qsTr("Keeps a light record on this PC of what you typed, converted and switched, to improve Kanade later. Password fields are skipped and nothing leaves this PC")
        SwitchRow {
            key: "input_log"
            title: qsTr("Record input")
            subtitle: qsTr("When on, one line is written for each commit")
        }
        PrefRow {
            clickable: true
            title: qsTr("Open input log")
            subtitle: Store.configDir + "/input-log"
            onClicked: {
                if (!Desktop.exists(Store.configDir + "/input-log")) ApplicationWindow.window.toast(qsTr("Does not exist yet"))
                else Desktop.open(Store.configDir + "/input-log")
            }
            Icon { name: "open"; color: Pal.fg; opacity: 0.7 }
        }
        PrefRow {
            title: qsTr("Delete everything")
            subtitle: qsTr("This cannot be undone")
            KButton { kind: "destructive"; text: qsTr("Delete…"); onClicked: confirmLog.open() }
        }
    }

    KDialog {
        id: confirmLog
        parent: Overlay.overlay
        heading: qsTr("Delete the whole input log?")
        body: qsTr("All recorded lines on this PC will be deleted. This cannot be undone")
        buttons: [
            KButton { text: qsTr("Cancel"); onClicked: confirmLog.close() },
            KButton {
                kind: "destructive"
                text: qsTr("Delete")
                onClicked: { confirmLog.close(); Engine.request("clear-input-log") }
            }
        ]
    }

    PrefGroup {
        title: qsTr("Files")
        Repeater {
            model: [[qsTr("Open settings folder"), Store.configDir],
                    [qsTr("Open log"), Store.logFile]]
            PrefRow {
                required property var modelData
                clickable: true
                title: modelData[0]
                subtitle: modelData[1]
                onClicked: {
                    if (!Desktop.exists(modelData[1])) ApplicationWindow.window.toast(qsTr("Does not exist yet"))
                    else Desktop.open(modelData[1])
                }
                Icon { name: "open"; color: Pal.fg; opacity: 0.7 }
            }
        }
    }

    FileDialog {
        id: importDialog
        title: qsTr("File to import")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("Kanade settings (JSON)") + " (*.json)"]
        currentFolder: Desktop.downloadsDir()
        onAccepted: Engine.request("import-android", Desktop.localPath(selectedFile))
    }
    FileDialog {
        id: exportDialog
        title: qsTr("Export to")
        fileMode: FileDialog.SaveFile
        nameFilters: [qsTr("Kanade settings (JSON)") + " (*.json)"]
        currentFolder: Desktop.downloadsDir()
        selectedFile: currentFolder + "/kanade-settings-" + Desktop.today() + ".json"
        onAccepted: Engine.request("export-android", Desktop.localPath(selectedFile))
    }
}
