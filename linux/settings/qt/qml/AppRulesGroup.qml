// アプリごとの打ち始め（SPEC 2-6）。保存の形は core の AppRules.kt と同じ:
// 規則を ; で区切り、中は app=…&title=…&start=…（値は %XX）
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import Kanade.Backend

PrefGroup {
    id: group
    title: qsTr("Starting mode by app")
    description: qsTr("Sets the mode only when you switch to the app (or when the window title starts or stops matching). Modes you change afterwards are kept. Window title conditions work on Hyprland only")

    readonly property string claudeCode: "@claude-code"
    readonly property var starts: [["ENGLISH", qsTr("English")], ["JAPANESE", qsTr("Japanese")], ["NONE", qsTr("Not set")]]
    readonly property var rules: Store.revision >= 0 ? parse(Store.get("app_rules")) : []

    function decode(value) {
        try {
            return decodeURIComponent(value)
        } catch (e) {
            return value
        }
    }
    function parse(text) {
        return text.split(";").map(item => {
            const f = {}
            item.trim().split("&").forEach(pair => {
                const eq = pair.indexOf("=")
                if (eq >= 0) f[pair.slice(0, eq)] = decode(pair.slice(eq + 1))
            })
            return { app: f.app || "", title: f.title || "", start: f.start || "" }
        }).filter(r => (r.app || r.title) && ["ENGLISH", "JAPANESE", "NONE"].indexOf(r.start) >= 0)
    }
    // ほかの版と同じ文字になるように、encodeURIComponent が残す ! ' ( ) * も %XX にする
    function encode(value) {
        return encodeURIComponent(value).replace(/[!'()*]/g, c => "%" + c.charCodeAt(0).toString(16).toUpperCase())
    }
    function save(next) {
        Store.set("app_rules", next.map(r => "app=" + encode(r.app) + "&title=" + encode(r.title) + "&start=" + r.start).join(";"))
    }
    function others(app, title) { return rules.filter(r => !(r.app === app && r.title === title)) }
    function openAdd() { add.open() }

    Repeater {
        model: group.rules
        PrefRow {
            id: row
            required property var modelData
            title: modelData.app || qsTr("Any app")
            subtitle: modelData.title === "" ? "" : modelData.title === group.claudeCode ? qsTr("Claude Code") : qsTr("Title contains “%1”").arg(modelData.title)
            ComboBox {
                model: group.starts.map(c => c[1])
                implicitContentWidthPolicy: ComboBox.WidestText
                currentIndex: group.starts.findIndex(c => c[0] === row.modelData.start)
                Material.roundedScale: Pal.smallRadius
                Material.background: Pal.view
                Material.elevation: 0
                onActivated: index => group.save(group.rules.map(r => r.app === row.modelData.app && r.title === row.modelData.title
                    ? { app: r.app, title: r.title, start: group.starts[index][0] } : r))
            }
            KButton {
                text: qsTr("Delete")
                onClicked: group.save(group.others(row.modelData.app, row.modelData.title))
            }
        }
    }
    PrefRow {
        title: qsTr("Add an app…")
        clickable: true
        centered: true
        onClicked: group.openAdd()
    }

    KDialog {
        id: add
        parent: Overlay.overlay
        heading: qsTr("Add an app")
        readonly property string titleValue: kind.currentIndex === 1 ? group.claudeCode : kind.currentIndex === 2 ? text.text.trim() : ""
        readonly property string appValue: app.editText.trim()
        onAboutToShow: {
            app.model = Store.recentApps()
            app.currentIndex = -1
            app.editText = ""
            kind.currentIndex = 0
            text.text = ""
            start.currentIndex = 0
        }
        Label { text: qsTr("App") }
        ComboBox {
            id: app
            width: parent.width
            editable: true
        }
        Label { text: qsTr("Window title") }
        ComboBox {
            id: kind
            width: parent.width
            model: [qsTr("Not set"), qsTr("Claude Code"), qsTr("Contains text")]
        }
        TextField {
            id: text
            width: parent.width
            visible: kind.currentIndex === 2
            placeholderText: qsTr("Text")
        }
        Label { text: qsTr("Start with") }
        ComboBox {
            id: start
            width: parent.width
            model: group.starts.map(c => c[1])
        }
        buttons: [
            KButton {
                text: qsTr("Cancel")
                onClicked: add.close()
            },
            KButton {
                text: qsTr("Add")
                enabled: (add.appValue !== "" || add.titleValue !== "") && (kind.currentIndex !== 2 || add.titleValue !== "")
                onClicked: {
                    group.save(group.others(add.appValue, add.titleValue).concat([{ app: add.appValue, title: add.titleValue, start: group.starts[start.currentIndex][0] }]))
                    add.close()
                }
            }
        ]
    }
}
