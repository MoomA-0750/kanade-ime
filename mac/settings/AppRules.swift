// アプリごとの打ち始め（SPEC 2-6）。保存の形は core の AppRules.kt と同じ:
// 規則を ; で区切り、中は app=…&title=…&start=…（値は英数字と -._~ 以外を %XX）
import AppKit
import SwiftUI

struct AppRule: Identifiable, Equatable {
    static let claudeCode = "@claude-code"
    let id = UUID()
    var app: String
    var title: String
    var start: String

    private static let plain = CharacterSet(charactersIn: "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-._~")

    static func parse(_ text: String) -> [AppRule] {
        text.split(separator: ";").compactMap { item in
            var f: [String: String] = [:]
            for pair in item.trimmingCharacters(in: .whitespaces).split(separator: "&") {
                guard let eq = pair.firstIndex(of: "=") else { continue }
                let value = String(pair[pair.index(after: eq)...])
                f[String(pair[..<eq])] = value.removingPercentEncoding ?? value
            }
            let app = f["app"] ?? "", title = f["title"] ?? ""
            guard let start = f["start"], ["ENGLISH", "JAPANESE", "NONE"].contains(start), !(app.isEmpty && title.isEmpty) else { return nil }
            return AppRule(app: app, title: title, start: start)
        }
    }

    static func format(_ rules: [AppRule]) -> String {
        func enc(_ s: String) -> String { s.addingPercentEncoding(withAllowedCharacters: plain) ?? "" }
        return rules.map { "app=\(enc($0.app))&title=\(enc($0.title))&start=\($0.start)" }.joined(separator: ";")
    }
}

/** bundle id から、画面に出すアプリの名前（見つからなければ id のまま） */
private func appDisplayName(_ id: String) -> String {
    if id.isEmpty { return String(localized: "input.appRules.anyApp") }
    guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id) else { return id }
    // 拡張子を表示する設定の Mac でも、アプリの名前に ".app" を付けない
    let name = FileManager.default.displayName(atPath: url.path)
    return name.hasSuffix(".app") ? String(name.dropLast(4)) : name
}

/** 追加の画面で選べるアプリ: 動いているアプリと、Kanade で最近打ったアプリ */
private func knownApps() -> [String] {
    var ids = Set(NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular }.compactMap(\.bundleIdentifier))
    let recent = (try? String(contentsOf: support.appendingPathComponent("recent-apps.txt"), encoding: .utf8)) ?? ""
    ids.formUnion(recent.split(separator: "\n").map(String.init))
    return ids.sorted { appDisplayName($0).localizedStandardCompare(appDisplayName($1)) == .orderedAscending }
}

private struct StartPicker: View {
    @Binding var start: String

    var body: some View {
        Picker(String(localized: "input.appRules.start"), selection: $start) {
            Text(String(localized: "input.startMode.english")).tag("ENGLISH")
            Text(String(localized: "input.startMode.japanese")).tag("JAPANESE")
            Text(String(localized: "input.appRules.unspecified")).tag("NONE")
        }
    }
}

struct AppRulesSection: View {
    @Bindable var settings: SettingsFile
    @State private var rules: [AppRule] = []
    @State private var adding = false

    var body: some View {
        Section {
            ForEach(rules) { rule in
                LabeledContent {
                    HStack {
                        StartPicker(start: Binding(get: { rule.start }, set: { change(rule, to: $0) }))
                            .labelsHidden()
                            .fixedSize()
                        Button(role: .destructive) {
                            save(rules.filter { $0.id != rule.id })
                        } label: {
                            Image(systemName: "trash")
                        }
                        .help(String(localized: "common.delete"))
                        .accessibilityLabel(String(localized: "common.delete"))
                    }
                } label: {
                    Text(appDisplayName(rule.app))
                    if !rule.title.isEmpty {
                        Text(rule.title == AppRule.claudeCode
                             ? String(localized: "input.appRules.titleClaude")
                             : String(localized: "input.appRules.titleContainsValue \(rule.title)"))
                    }
                }
            }
            Button(String(localized: "input.appRules.add")) { adding = true }
        } header: {
            Text(String(localized: "input.appRules.header"))
        } footer: {
            Text(String(localized: "input.appRules.footer"))
        }
        .onAppear { rules = AppRule.parse(settings.values["app_rules"] ?? "") }
        .onChange(of: settings.values["app_rules"]) { _, text in
            if AppRule.format(rules) != text ?? "" { rules = AppRule.parse(text ?? "") }
        }
        .sheet(isPresented: $adding) {
            AddAppRule { rule in
                // 同じアプリと条件の規則は置き換える
                save(rules.filter { !($0.app == rule.app && $0.title == rule.title) } + [rule])
            }
        }
    }

    private func change(_ rule: AppRule, to start: String) {
        var next = rules
        if let i = next.firstIndex(where: { $0.id == rule.id }) { next[i].start = start }
        save(next)
    }

    private func save(_ next: [AppRule]) {
        rules = next
        settings.set("app_rules", AppRule.format(next))
    }
}

private struct AddAppRule: View {
    let onAdd: (AppRule) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var app = ""
    @State private var titleKind = "none"
    @State private var titleText = ""
    @State private var start = "ENGLISH"
    @State private var apps: [String] = []

    private var title: String {
        switch titleKind {
        case "claude": AppRule.claudeCode
        case "contains": titleText.trimmingCharacters(in: .whitespaces)
        default: ""
        }
    }

    private var valid: Bool {
        (!app.trimmingCharacters(in: .whitespaces).isEmpty || !title.isEmpty) && (titleKind != "contains" || !title.isEmpty)
    }

    var body: some View {
        VStack(spacing: 0) {
            Form {
                LabeledContent(String(localized: "input.appRules.app")) {
                    HStack {
                        TextField("", text: $app, prompt: Text(String(localized: "input.appRules.anyApp")))
                            .textFieldStyle(.roundedBorder)
                        Menu(String(localized: "input.appRules.choose")) {
                            ForEach(apps, id: \.self) { id in Button(appDisplayName(id)) { app = id } }
                        }
                        .fixedSize()
                    }
                }
                Picker(String(localized: "input.appRules.windowTitle"), selection: $titleKind) {
                    Text(String(localized: "input.appRules.unspecified")).tag("none")
                    Text(String(localized: "input.appRules.titleClaude")).tag("claude")
                    Text(String(localized: "input.appRules.titleContains")).tag("contains")
                }
                if titleKind == "contains" {
                    TextField(String(localized: "input.appRules.text"), text: $titleText)
                }
                StartPicker(start: $start)
            }
            .formStyle(.grouped)
            HStack {
                Spacer()
                Button(String(localized: "common.cancel"), role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button(String(localized: "common.add")) {
                    onAdd(AppRule(app: app.trimmingCharacters(in: .whitespaces), title: title, start: start))
                    dismiss()
                }
                .keyboardShortcut(.defaultAction)
                .disabled(!valid)
            }
            .padding()
        }
        .frame(width: 460, height: 300)
        .onAppear { apps = knownApps() }
    }
}
