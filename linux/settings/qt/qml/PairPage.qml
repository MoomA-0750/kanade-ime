// ユーザー辞書とスニペット。一覧で足す・直す・消す、テキストでまとめて編集
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts
import Kanade.Backend

PrefPage {
    id: page
    property bool snippets: false
    readonly property string kind: snippets ? "snippets" : "dictionary"
    readonly property string keyLabel: snippets ? qsTr("Typed text") : qsTr("Reading")
    readonly property string valueLabel: snippets ? qsTr("Replacement") : qsTr("Word")
    property bool textMode: false
    readonly property var items: Store.revision >= 0 ? Store.entries(kind, search.text) : []

    function demo(what) {
        if (what === "edit" && items.length > 0) editor.edit(items[0])
        else if (what === "add") editor.edit(null)
        else if (what === "text") textButton.click()
    }

    PrefGroup {
        description: page.snippets
            ? qsTr("As soon as what you type with Kanade matches a key, it is replaced with the text. Examples: -> becomes →, @@ becomes your email address. Write \\n for a line break")
            : qsTr("Words you add here are shown first among the conversion candidates for their reading")
        header: RowLayout {
            width: parent ? parent.width : 0
            spacing: Pal.space.s2
            TextField {
                id: search
                Layout.fillWidth: true
                enabled: !page.textMode
                placeholderText: qsTr("Search")
                Material.containerStyle: Material.Outlined
                Material.roundedScale: Pal.smallRadius
                Material.background: Pal.view
            }
            KButton {
                id: textButton
                text: qsTr("Edit as text")
                checkable: true
                checked: page.textMode
                onClicked: {
                    page.textMode = !page.textMode
                    if (page.textMode) area.text = Store.text(page.kind)
                }
            }
            KButton {
                kind: "suggested"
                enabled: !page.textMode
                text: qsTr("Add")
                onClicked: editor.edit(null)
            }
        }
    }

    PrefGroup {
        visible: !page.textMode
        PrefRow {
            visible: page.items.length === 0
            dim: true
            title: search.text.trim().length === 0 ? qsTr("Nothing yet") : qsTr("No matches")
        }
        Repeater {
            model: page.items
            PrefRow {
                required property var modelData
                clickable: true
                title: modelData.value
                subtitle: modelData.key
                onClicked: editor.edit(modelData)
                Icon { name: "next"; color: Pal.fg; opacity: 0.6 }
            }
        }
    }

    Column {
        visible: page.textMode
        width: parent ? parent.width : 0
        spacing: Pal.space.s3
        Rectangle {
            width: parent.width
            height: 380
            color: Pal.view
            radius: Pal.panelRadius
            border.color: Pal.border
            ScrollView {
                anchors.fill: parent
                anchors.margins: 1
                clip: true
                TextArea {
                    id: area
                    font.family: "monospace"
                    font.pixelSize: 14
                    wrapMode: TextEdit.NoWrap
                    leftPadding: 10
                    rightPadding: 10
                    topPadding: Pal.space.s2
                    bottomPadding: Pal.space.s2
                    background: null
                    selectByMouse: true
                }
            }
        }
        KButton {
            anchors.right: parent.right
            kind: "suggested"
            text: qsTr("Save")
            onClicked: {
                Store.setText(page.kind, area.text)
                ApplicationWindow.window.toast(qsTr("Saved"))
            }
        }
    }

    // 足す・直す
    KDialog {
        id: editor
        parent: Overlay.overlay
        property var entry: null
        readonly property bool valid: keyField.text.trim().length > 0 && !/[ \t]/.test(keyField.text.trim()) && valueField.text.trim().length > 0
        function edit(e) {
            entry = e
            keyField.text = e ? e.key : ""
            valueField.text = e ? e.value : ""
            open()
            keyField.forceActiveFocus()
        }
        function save() {
            if (!valid) return
            Store.writeEntry(page.kind, entry ? entry.line : -1, keyField.text, valueField.text)
            close()
        }
        heading: entry === null ? qsTr("Add") : qsTr("Edit")
        TextField {
            id: keyField
            Layout.fillWidth: true
            placeholderText: page.keyLabel
            Material.roundedScale: Pal.smallRadius
            onAccepted: editor.save()
        }
        TextField {
            id: valueField
            Layout.fillWidth: true
            placeholderText: page.valueLabel
            Material.roundedScale: Pal.smallRadius
            onAccepted: editor.save()
        }
        buttons: [
            KButton { text: qsTr("Cancel"); onClicked: editor.close() },
            KButton {
                visible: editor.entry !== null
                kind: "destructive"
                text: qsTr("Delete")
                onClicked: { Store.writeEntry(page.kind, editor.entry.line, "", "", true); editor.close() }
            },
            KButton { kind: "suggested"; enabled: editor.valid; text: qsTr("Save"); onClicked: editor.save() }
        ]
    }
}
