// 設定の画面の入口と、各ページ（入力・音声入力・ユーザー辞書・スニペット・保存と読み込み・使い方）。中身は Linux 版の設定の画面と同じ
import AppKit
import SwiftUI
import UniformTypeIdentifiers

enum Page: String, CaseIterable, Identifiable {
    case input, voice, dictionary, snippets, backup, usage, about, attention
    var id: String { rawValue }
    /** サイドバーにいつも並ぶページ（attention は確かめてほしいことがあるときだけ上に出る） */
    static let main: [Page] = [.input, .voice, .dictionary, .snippets, .backup, .usage, .about]
    var title: String {
        switch self {
        case .attention: String(localized: "page.attention")
        case .input: String(localized: "page.input")
        case .voice: String(localized: "page.voice")
        case .dictionary: String(localized: "page.userDictionary")
        case .snippets: String(localized: "page.snippets")
        case .backup: String(localized: "page.backup")
        case .usage: String(localized: "page.usage")
        case .about: String(localized: "page.about")
        }
    }
    var symbol: String {
        switch self {
        case .input: "keyboard"
        case .voice: "mic"
        case .dictionary: "character.book.closed"
        case .snippets: "text.badge.plus"
        case .backup: "arrow.up.arrow.down"
        case .usage: "questionmark.circle"
        case .about: "info.circle"
        case .attention: "exclamationmark.triangle.fill"
        }
    }
}

/** 開くページ（起動の引数。開いたまま入力メニューから選んだときは、アプリへの URL で届く） */
@MainActor @Observable
final class Navigation {
    static let shared = Navigation()
    var page: Page? = Page(rawValue: CommandLine.arguments.dropFirst().first { !$0.hasPrefix("-") } ?? "") ?? .input
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // 開発用: --snapshot <フォルダ> で、全部のページを明るい・暗い見た目で撮って PNG に書き、終わる（ssh からは画面を撮れないため）。
        // サイドバーのガラスは窓の外（WindowServer）で合わせて描くので写らない
        let args = CommandLine.arguments
        if let i = args.firstIndex(of: "--snapshot"), i + 1 < args.count {
            Task { @MainActor in await Self.snapshot(to: URL(fileURLWithPath: args[i + 1])) }
        }
        // 開発用: --download <モデル> <結果のファイル> で、画面と同じ処理でモデルを落とし（2 秒で一度止めて続きから）、結果を書いて終わる
        if let i = args.firstIndex(of: "--download"), i + 2 < args.count, let model = voiceModels.first(where: { $0.id == args[i + 1] }) {
            let out = URL(fileURLWithPath: args[i + 2])
            Task {
                let first = Task.detached { await Downloads.download(model) { _ in } }
                try? await Task.sleep(for: .seconds(2))
                first.cancel()
                let stopped = await first.value
                let part = ((try? FileManager.default.attributesOfItem(atPath: model.target(model.files[0].0).path + ".part"))?[.size] as? Int64) ?? 0
                let second = await Downloads.download(model) { _ in }
                try? "stopped=\(stopped) part=\(part) resumed=\(second) ready=\(model.ready)\n".write(to: out, atomically: true, encoding: .utf8)
                await MainActor.run { NSApp.terminate(nil) }
            }
        }
    }

    @MainActor
    static func snapshot(to dir: URL) async {
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try? await Task.sleep(for: .seconds(1))
        for (name, look) in [("light", NSAppearance.Name.aqua), ("dark", NSAppearance.Name.darkAqua)] {
            NSApp.appearance = NSAppearance(named: look)
            for page in Page.allCases {
                Navigation.shared.page = page
                try? await Task.sleep(for: .milliseconds(900))
                guard let window = NSApp.windows.first(where: { $0.isVisible }), let view = window.contentView?.superview ?? window.contentView,
                      let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { continue }
                view.cacheDisplay(in: view.bounds, to: rep)
                try? rep.representation(using: .png, properties: [:])?.write(to: dir.appendingPathComponent("\(page.rawValue)-\(name).png"))
            }
        }
        NSApp.terminate(nil)
    }
}

@main
struct KanadeSettingsApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    var body: some Scene {
        Window(String(localized: "window.title"), id: "main") {
            ContentView()
                .onOpenURL { url in
                    // kanade-settings://voice など（engine/bin/kanade-settings が開いたままの画面のページを変える）
                    if let p = Page(rawValue: url.host() ?? "") { Navigation.shared.page = p }
                }
        }
        .defaultSize(width: 820, height: 600)
    }
}

struct ContentView: View {
    @State private var settings = SettingsFile()
    @Bindable private var nav = Navigation.shared
    @Bindable private var attention = Attention.shared

    var body: some View {
        NavigationSplitView {
            List(selection: $nav.page) {
                if !attention.issues.isEmpty {
                    Section { AttentionRow(issues: attention.issues).tag(Page.attention) }
                }
                Section {
                    ForEach(Page.main) { p in
                        Label(p.title, systemImage: p.symbol).tag(p)
                    }
                }
            }
            .navigationSplitViewColumnWidth(min: 200, ideal: 220)
        } detail: {
            Group {
                switch nav.page ?? .input {
                case .input: InputPage(settings: settings)
                case .voice: VoicePage(settings: settings)
                case .dictionary: PairPage(snippets: false)
                case .snippets: PairPage(snippets: true)
                case .backup: BackupPage()
                case .usage: UsagePage()
                case .about: AboutPage()
                case .attention: AttentionPage()
                }
            }
            .id((nav.page ?? .input).rawValue)
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            settings.load()
            attention.refresh(settings: settings.values)
        }
        .onChange(of: settings.values) { _, values in attention.refresh(settings: values) }
    }
}

// ---- 入力 ----

struct InputPage: View {
    @Bindable var settings: SettingsFile
    @State private var confirmClear = false
    @State private var confirmClearLog = false
    @State private var message: String?

    var body: some View {
        Form {
            Section(String(localized: "input.conversion.header")) {
                Toggle(isOn: settings.bool("live_conversion")) {
                    Text(String(localized: "input.liveConversion.title"))
                    Text(String(localized: "input.liveConversion.detail"))
                }
                Picker(selection: settings.string("zenz_mode")) {
                    Text(String(localized: "input.zenzMode.correct")).tag("CORRECT")
                    Text(String(localized: "input.zenzMode.rerank")).tag("RERANK")
                } label: {
                    Text(String(localized: "input.zenzMode.title"))
                    Text(String(localized: "input.zenzMode.detail"))
                }
                Picker(selection: settings.string("start_mode")) {
                    Text(String(localized: "input.startMode.last")).tag("LAST")
                    Text(String(localized: "input.startMode.japanese")).tag("JAPANESE")
                    Text(String(localized: "input.startMode.english")).tag("ENGLISH")
                } label: {
                    Text(String(localized: "input.startMode.title"))
                    Text(String(localized: "input.startMode.detail"))
                }
                Picker(selection: settings.string("mac_switch_keys")) {
                    Text(String(localized: "input.switchKeys.kanade")).tag("KANADE")
                    Text(String(localized: "input.switchKeys.macos")).tag("MACOS")
                } label: {
                    Text(String(localized: "input.switchKeys.title"))
                    Text(String(localized: "input.switchKeys.detail"))
                }
                LabeledContent {
                    TextField("", text: settings.string("remote_apps"), prompt: Text("com.example.app, …"))
                        .textFieldStyle(.roundedBorder)
                        .frame(maxWidth: 320)
                } label: {
                    Text(String(localized: "input.remoteApps.title"))
                    Text(String(localized: "input.remoteApps.detail"))
                }
                Toggle(isOn: settings.bool("full_width_symbols")) {
                    Text(String(localized: "input.fullWidthSymbols.title"))
                    Text(String(localized: "input.fullWidthSymbols.detail"))
                }
                Picker(selection: settings.string("punctuation")) {
                    // 「、。」だけでは小さく読みにくいので、1つずつ鉤括弧で囲んで出す
                    ForEach(["、。", "，．", "、．", "，。"], id: \.self) { p in Text(p.map { "「\($0)」" }.joined()).tag(p) }
                } label: {
                    Text(String(localized: "input.punctuation.title"))
                    Text(String(localized: "input.punctuation.detail"))
                }
                Toggle(isOn: settings.bool("pair_brackets")) {
                    Text(String(localized: "input.pairBrackets.title"))
                    Text(String(localized: "input.pairBrackets.detail"))
                }
                Toggle(isOn: settings.bool("emoji_shortcodes")) {
                    Text(String(localized: "input.emoji.title"))
                    Text(String(localized: "input.emoji.detail"))
                }
                Picker(selection: settings.string("emoji_prefix")) {
                    ForEach([":", ";", "/", "@", "!"], id: \.self) { p in Text(p).tag(p) }
                } label: {
                    Text(String(localized: "input.emojiPrefix.title"))
                }
                Toggle(isOn: settings.bool("emoji_prefix_twice")) {
                    Text(String(localized: "input.emojiPrefixTwice.title"))
                    Text(String(localized: "input.emojiPrefixTwice.detail"))
                }
            }
            AppRulesSection(settings: settings)
            Section {
                Picker(selection: settings.string("key_style")) {
                    Text(String(localized: "input.keyStyle.mac")).tag("MAC")
                    Text(String(localized: "input.keyStyle.pc")).tag("PC")
                } label: {
                    Text(String(localized: "input.keyStyle.title"))
                    Text(settings.values["key_style"] == "PC"
                         ? String(localized: "input.keyStyle.detailPC")
                         : String(localized: "input.keyStyle.detailMac"))
                }
            } header: {
                Text(String(localized: "input.keys.header"))
            } footer: {
                Text(String(localized: "input.keys.footer"))
            }
            Section {
                LabeledContent(String(localized: "input.switchingKeys.title")) {
                    Button(String(localized: "common.openKeyboardSettings")) {
                        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.Keyboard-Settings.extension")!)
                    }
                }
            } header: {
                Text(String(localized: "input.switching.header"))
            } footer: {
                Text(String(localized: "input.switching.footer"))
            }
            Section(String(localized: "input.learning.header")) {
                Toggle(isOn: settings.bool("learning")) {
                    Text(String(localized: "input.learning.title"))
                    Text(String(localized: "input.learning.detail"))
                }
                LabeledContent {
                    Button(String(localized: "input.clearLearning.button"), role: .destructive) { confirmClear = true }
                } label: {
                    Text(String(localized: "input.clearLearning.title"))
                    Text(String(localized: "input.clearLearning.detail"))
                }
            }
            Section {
                Toggle(isOn: settings.bool("input_log")) {
                    Text(String(localized: "input.inputLog.title"))
                    Text(String(localized: "input.inputLog.detail"))
                }
                LabeledContent {
                    Button(String(localized: "common.open")) {
                        let dir = support.appendingPathComponent("input-log")
                        if FileManager.default.fileExists(atPath: dir.path) { NSWorkspace.shared.open(dir) } else { message = String(localized: "common.doesNotExistYet") }
                    }
                } label: {
                    Text(String(localized: "input.inputLogFolder.title"))
                    Text(support.appendingPathComponent("input-log").path)
                }
                LabeledContent {
                    Button(String(localized: "input.clearInputLog.button"), role: .destructive) { confirmClearLog = true }
                } label: {
                    Text(String(localized: "input.clearInputLog.title"))
                    Text(String(localized: "common.cannotBeUndone"))
                }
            } header: {
                Text(String(localized: "input.inputLog.header"))
            }
        }
        .formStyle(.grouped)
        .navigationTitle(Page.input.title)
        .confirmationDialog(String(localized: "input.clearLearning.confirm"), isPresented: $confirmClear) {
            Button(String(localized: "input.clearLearning.confirmButton"), role: .destructive) {
                Task.detached {
                    let (_, text) = engineRequest("clear-learning", "")
                    await MainActor.run { message = text }
                }
            }
        } message: {
            Text(String(localized: "input.clearLearning.confirmMessage"))
        }
        .confirmationDialog(String(localized: "input.clearInputLog.confirm"), isPresented: $confirmClearLog) {
            Button(String(localized: "common.delete"), role: .destructive) {
                Task.detached {
                    var (ok, text) = engineRequest("clear-input-log", "")
                    if !ok {  // エンジンが動いていなければ、ファイルを直接消す
                        let dir = support.appendingPathComponent("input-log")
                        if let files = try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil) {
                            for f in files where f.pathExtension == "jsonl" { try? FileManager.default.removeItem(at: f) }
                            (ok, text) = (true, String(localized: "common.deleted"))
                        }
                    }
                    let shown = text
                    await MainActor.run { message = shown }
                }
            }
        } message: {
            Text(String(localized: "input.clearInputLog.confirmMessage"))
        }
        .alert(message ?? "", isPresented: Binding(get: { message != nil }, set: { if !$0 { message = nil } })) {
            Button("OK") { message = nil }
        }
    }
}

// ---- 音声入力 ----

struct VoicePage: View {
    @Bindable var settings: SettingsFile
    @Bindable private var downloads = Downloads.shared
    @Bindable private var attention = Attention.shared
    @State private var capture: Bool?

    private var holds: [String] { (settings.values["voice_hold_keys"] ?? "").split(separator: ",").map(String.init).filter { !$0.isEmpty } }

    var body: some View {
        Form {
            Section {
                ForEach(holds, id: \.self) { key in
                    LabeledContent {
                        Button(String(localized: "voice.holdKey.remove"), systemImage: "minus.circle") {
                            settings.set("voice_hold_keys", holds.filter { $0 != key }.joined(separator: ","))
                        }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                    } label: {
                        Label {
                            Text(KeyNames.label(key))
                            Text(String(localized: "voice.holdKey.detail"))
                        } icon: { Image(systemName: "mic") }
                    }
                }
                Button(String(localized: "voice.holdKey.add"), systemImage: "plus") { capture = false }
                LabeledContent {
                    HStack {
                        Button(String(localized: "voice.toggleKey.change")) { capture = true }
                        if !(settings.values["voice_toggle_key"] ?? "").isEmpty {
                            Button(String(localized: "voice.toggleKey.turnOff")) { settings.set("voice_toggle_key", "") }
                        }
                    }
                } label: {
                    Label {
                        Text(String(localized: "voice.toggleKey.title"))
                        Text((settings.values["voice_toggle_key"] ?? "").isEmpty ? String(localized: "voice.toggleKey.notUsed") : KeyNames.label(settings.values["voice_toggle_key"]!))
                    } icon: { Image(systemName: "record.circle") }
                }
            } header: {
                Text(String(localized: "voice.keys.header"))
            } footer: {
                Text(String(localized: "voice.keys.footer"))
            }
            Section(String(localized: "voice.writing.header")) {
                Toggle(isOn: settings.bool("voice_sounds")) {
                    Text(String(localized: "voice.sounds.title"))
                    Text(String(localized: "voice.sounds.detail"))
                }
                Toggle(isOn: settings.bool("spoken_punctuation")) {
                    Text(String(localized: "voice.spokenPunctuation.title"))
                    Text(String(localized: "voice.spokenPunctuation.detail"))
                }
            }
            Section(String(localized: "voice.continuous.header")) {
                Toggle(isOn: settings.bool("voice_commands")) {
                    Text(String(localized: "voice.commands.title"))
                    Text(String(localized: "voice.commands.detail"))
                }
                Picker(selection: settings.string("continuous_idle_seconds")) {
                    Text(String(localized: "duration.seconds \(30)")).tag("30")
                    Text(String(localized: "duration.minutes \(1)")).tag("60")
                    Text(String(localized: "duration.minutes \(2)")).tag("120")
                    Text(String(localized: "voice.idle.never")).tag("0")
                } label: {
                    Text(String(localized: "voice.idle.title"))
                    Text(String(localized: "voice.idle.detail"))
                }
            }
            ModelSection(settings: settings, key: "voice_final", title: String(localized: "voice.modelJapanese.title"),
                         footer: String(localized: "voice.modelJapanese.footer"),
                         models: voiceModels.filter(\.japanese))
            ModelSection(settings: settings, key: "voice_final_en", title: String(localized: "voice.modelEnglish.title"),
                         footer: String(localized: "voice.modelEnglish.footer"),
                         models: voiceModels.filter(\.english))
            Section {
                let perms = attention.perms
                LabeledContent {
                    Button(String(localized: "common.openPrivacySettings")) {
                        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!)
                    }
                } label: {
                    Text(String(localized: "voice.permission.accessibility"))
                    PermissionState(value: perms["accessibility"].map { $0 == "true" ? "on" : "off" })
                }
                LabeledContent {
                    Button(String(localized: "common.openPrivacySettings")) {
                        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")!)
                    }
                } label: {
                    Text(String(localized: "voice.permission.microphone"))
                    PermissionState(value: perms["microphone"].map { $0 == "authorized" ? "on" : $0 == "not_determined" ? "ask" : "off" })
                }
            } header: {
                Text(String(localized: "voice.permission.header"))
            } footer: {
                Text(String(localized: "voice.permission.footer"))
            }
        }
        .formStyle(.grouped)
        .navigationTitle(Page.voice.title)
        .sheet(item: Binding(get: { capture.map { CaptureKind(combo: $0) } }, set: { capture = $0?.combo })) { kind in
            KeyCaptureSheet(combo: kind.combo) { name in
                capture = nil
                guard let name else { return }
                if kind.combo {
                    settings.set("voice_toggle_key", name)
                } else if !holds.contains(name) {
                    settings.set("voice_hold_keys", (holds + [name]).joined(separator: ","))
                }
            }
        }
    }
}

/** 許可の様子（入力方式が書いたもの）。入力方式がまだ動いていなければ何も出さない */
struct PermissionState: View {
    let value: String?

    var body: some View {
        switch value {
        case "on": Label(String(localized: "voice.permission.allowed"), systemImage: "checkmark.circle.fill").foregroundStyle(.green)
        case "off": Label(String(localized: "voice.permission.notAllowed"), systemImage: "xmark.circle.fill").foregroundStyle(.red)
        case "ask": Label(String(localized: "voice.permission.ask"), systemImage: "questionmark.circle")
        default: EmptyView()
        }
    }
}

struct CaptureKind: Identifiable {
    let combo: Bool
    var id: Bool { combo }
}

struct ModelSection: View {
    @Bindable var settings: SettingsFile
    let key: String
    let title: String
    let footer: String
    let models: [VoiceModel]
    @Bindable private var downloads = Downloads.shared

    var body: some View {
        Section {
            let _ = downloads.revision
            ForEach(models) { m in
                let ready = m.ready
                let current = settings.values[key] == m.id
                HStack(spacing: Kasane.Space.s3) {
                    Image(systemName: current ? "largecircle.fill.circle" : "circle")
                        .foregroundStyle(current ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                        .opacity(ready ? 1 : 0.4)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(String(localized: "model.nameSize \(m.name) \(m.size)"))
                        Text(m.detail).font(.caption).foregroundStyle(.secondary)
                        if let error = downloads.errors[m.id] {
                            Label(error, systemImage: "exclamationmark.triangle.fill").font(.caption).foregroundStyle(.red)
                        }
                    }
                    Spacer()
                    if let f = downloads.progress[m.id] {
                        ProgressView(value: f).frame(width: 120)
                        Text(f, format: .percent.precision(.fractionLength(0))).monospacedDigit().foregroundStyle(.secondary)
                        Button(String(localized: "model.stop"), systemImage: "stop.circle") { downloads.stop(m.id) }
                            .labelStyle(.iconOnly).buttonStyle(.borderless)
                    } else if ready {
                        if current { Text(String(localized: "model.inUse")).foregroundStyle(.secondary) }
                        Button(String(localized: "model.moveToTrash"), systemImage: "trash") { downloads.delete(m) }
                            .labelStyle(.iconOnly).buttonStyle(.borderless)
                    } else {
                        Button(String(localized: "model.download")) {
                            downloads.start(m) { settings.set(key, m.id) }
                        }
                    }
                }
                .contentShape(.rect)
                .onTapGesture { if ready { settings.set(key, m.id) } }
            }
        } header: {
            Text(title)
        } footer: {
            Text(footer)
        }
    }
}

// ---- ユーザー辞書・スニペット ----

struct PairPage: View {
    let snippets: Bool
    @State private var entries: [PairEntry] = []
    @State private var query = ""
    @State private var textMode = false
    @State private var text = ""
    @State private var editing: EditTarget?
    @State private var saved = false

    private var url: URL { support.appendingPathComponent(snippets ? "snippets.txt" : "user_dictionary.txt") }
    private var keyLabel: String { snippets ? String(localized: "snippets.key") : String(localized: "dictionary.reading") }
    private var valueLabel: String { snippets ? String(localized: "snippets.value") : String(localized: "dictionary.word") }
    private var shown: [PairEntry] { query.isEmpty ? entries : entries.filter { $0.key.contains(query) || $0.value.contains(query) } }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(snippets
                 ? String(localized: "snippets.footer")
                 : String(localized: "dictionary.footer"))
                .font(.callout).foregroundStyle(.secondary)
                .padding([.horizontal, .top])
            if textMode {
                TextEditor(text: $text)
                    .font(.body.monospaced())
                    .padding()
            } else {
                List {
                    if shown.isEmpty {
                        Text(query.isEmpty ? String(localized: "pairs.empty") : String(localized: "pairs.noMatches")).foregroundStyle(.secondary)
                    }
                    ForEach(shown) { e in
                        Button { editing = EditTarget(entry: e) } label: {
                            HStack {
                                VStack(alignment: .leading) {
                                    Text(e.value)
                                    Text(e.key).font(.caption).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Image(systemName: "chevron.right").foregroundStyle(.tertiary)
                            }
                            .contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        .contextMenu {
                            Button(String(localized: "common.delete"), role: .destructive) { change(e, nil) }
                        }
                    }
                }
                .searchable(text: $query, prompt: String(localized: "common.search"))
            }
        }
        .navigationTitle(snippets ? Page.snippets.title : Page.dictionary.title)
        .toolbar {
            ToolbarItem {
                Toggle(String(localized: "pairs.editAsText"), systemImage: "doc.plaintext", isOn: $textMode)
            }
            if textMode {
                ToolbarItem {
                    Button(String(localized: "common.save")) {
                        PairFile.write(url, text)
                        reload()
                    }
                    .keyboardShortcut("s")
                }
            } else {
                ToolbarItem {
                    Button(String(localized: "common.add"), systemImage: "plus") { editing = EditTarget(entry: nil) }
                }
            }
        }
        .onChange(of: textMode) { _, on in if on { text = PairFile.read(url) } else { reload() } }
        .task(id: snippets) { reload() }
        .sheet(item: $editing) { target in
            PairEditor(entry: target.entry, keyLabel: keyLabel, valueLabel: valueLabel) { result in
                editing = nil
                switch result {
                case .save(let k, let v): change(target.entry, "\(k) \(v)")
                case .delete: change(target.entry, nil)
                case .cancel: break
                }
            }
        }
    }

    private func reload() { entries = PairFile.entries(url) }

    private func change(_ entry: PairEntry?, _ line: String?) {
        PairFile.change(url, entry, line)
        reload()
    }
}

struct EditTarget: Identifiable {
    let entry: PairEntry?
    var id: Int { entry?.line ?? -1 }
}

enum PairEditResult {
    case save(String, String), delete, cancel
}

struct PairEditor: View {
    let entry: PairEntry?
    let keyLabel: String
    let valueLabel: String
    let done: (PairEditResult) -> Void
    @State private var key = ""
    @State private var value = ""

    private var valid: Bool {
        let k = key.trimmingCharacters(in: .whitespaces)
        return !k.isEmpty && !k.contains(" ") && !k.contains("\t") && !value.trimmingCharacters(in: .whitespaces).isEmpty
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Kasane.Space.s4) {
            Text(entry == nil ? String(localized: "common.add") : String(localized: "common.edit")).font(.headline)
            Form {
                TextField(keyLabel, text: $key)
                TextField(valueLabel, text: $value)
            }
            .formStyle(.grouped)
            HStack {
                if entry != nil {
                    Button(String(localized: "common.delete"), role: .destructive) { done(.delete) }
                }
                Spacer()
                Button(String(localized: "common.cancel")) { done(.cancel) }
                    .keyboardShortcut(.cancelAction)
                Button(String(localized: "common.save")) {
                    done(.save(key.trimmingCharacters(in: .whitespaces), value.trimmingCharacters(in: .whitespaces)))
                }
                .keyboardShortcut(.defaultAction)
                .disabled(!valid)
            }
        }
        .padding(Kasane.Space.s5)
        .frame(width: 420)
        .onAppear {
            key = entry?.key ?? ""
            value = entry?.value ?? ""
        }
    }
}

// ---- 設定の保存と読み込み ----

struct BackupPage: View {
    @State private var message: String?
    @State private var busy = false
    @State private var confirmRemove = false
    @State private var removed = false

    var body: some View {
        Form {
            Section {
                LabeledContent {
                    Button(String(localized: "backup.import.button")) { importFile() }
                } label: {
                    Text(String(localized: "backup.import.title"))
                    Text(String(localized: "backup.import.detail"))
                }
                LabeledContent {
                    Button(String(localized: "backup.export.button")) { exportFile() }
                } label: {
                    Text(String(localized: "backup.export.title"))
                    Text(String(localized: "backup.export.detail"))
                }
            } header: {
                Text(String(localized: "backup.transfer.header"))
            } footer: {
                Text(String(localized: "backup.transfer.footer"))
            }
            Section(String(localized: "backup.files.header")) {
                LabeledContent {
                    Button(String(localized: "common.open")) { open(support) }
                } label: {
                    Text(String(localized: "backup.settingsFolder.title"))
                    Text(support.path)
                }
                LabeledContent {
                    Button(String(localized: "common.open")) { open(logFile) }
                } label: {
                    Text(String(localized: "backup.log.title"))
                    Text(logFile.path)
                }
            }
            Section(String(localized: "backup.uninstall.header")) {
                LabeledContent {
                    Button(String(localized: "backup.uninstall.button"), role: .destructive) { confirmRemove = true }
                } label: {
                    Text(String(localized: "backup.uninstall.title"))
                    Text(String(localized: "backup.uninstall.detail"))
                }
            }
        }
        .formStyle(.grouped)
        .disabled(busy)
        .navigationTitle(Page.backup.title)
        .confirmationDialog(String(localized: "backup.uninstall.confirm"), isPresented: $confirmRemove) {
            Button(String(localized: "backup.uninstall.keepData"), role: .destructive) { remove(removeData: false) }
            Button(String(localized: "backup.uninstall.removeData"), role: .destructive) { remove(removeData: true) }
        } message: {
            Text(String(localized: "backup.uninstall.confirmMessage"))
        }
        .alert(message ?? "", isPresented: Binding(get: { message != nil }, set: { if !$0 { message = nil } })) {
            Button("OK") {
                message = nil
                if removed { NSApp.terminate(nil) }
            }
        }
    }

    private func remove(removeData: Bool) {
        busy = true
        // NSAppleScript（パスワードを求める）は main thread で動かす
        Task { @MainActor in
            let outcome = Uninstaller.run(removeData: removeData)
            do {
                busy = false
                switch outcome {
                case .removed:
                    removed = true
                    message = String(localized: "backup.uninstall.done")
                case .cancelled:
                    break
                case .failed(let text):
                    message = String(localized: "backup.uninstall.failed \(text)")
                }
            }
        }
    }

    private func open(_ url: URL) {
        if FileManager.default.fileExists(atPath: url.path) { NSWorkspace.shared.open(url) } else { message = String(localized: "common.doesNotExistYet") }
    }

    private func run(_ work: @escaping @Sendable () -> (Bool, String)) {
        busy = true
        Task.detached {
            let (_, text) = work()
            await MainActor.run {
                message = text
                busy = false
            }
        }
    }

    private func importFile() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.json]
        panel.directoryURL = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first
        if panel.runModal() == .OK, let url = panel.url { run { importSettings(url.path) } }
    }

    private func exportFile() {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.json]
        let f = DateFormatter()
        f.dateFormat = "yyyyMMdd"
        panel.nameFieldStringValue = "kanade-settings-\(f.string(from: Date())).json"
        if panel.runModal() == .OK, let url = panel.url { run { engineRequest("export-android", url.path) } }
    }
}

// ---- 使い方 ----

struct UsagePage: View {
    var body: some View {
        Form {
            section(String(localized: "usage.typing.header"), [
                String(localized: "usage.typing.switch"),
                String(localized: "usage.typing.live"),
                String(localized: "usage.typing.convert"),
                String(localized: "usage.typing.controlKeys"),
            ])
            section(String(localized: "usage.voice.header"), [
                String(localized: "usage.voice.hold"),
                String(localized: "usage.voice.toggle"),
                String(localized: "usage.voice.language"),
            ])
            section(String(localized: "usage.settings.header"), [
                String(localized: "usage.settings.applied"),
                String(localized: "usage.settings.open"),
            ])
        }
        .formStyle(.grouped)
        .navigationTitle(Page.usage.title)
    }

    private func section(_ title: String, _ items: [String]) -> some View {
        Section(title) {
            ForEach(items, id: \.self) { Text($0) }
        }
    }
}


/** バージョン情報。入っている Kanade の版（pkg の版と同じ 年.月.日.時分）と、組んだ日時・場所 */
struct AboutPage: View {
    private let stamp: String? = {
        let url = support.appendingPathComponent("engine/VERSION")
        return (try? String(contentsOf: url, encoding: .utf8))?.trimmingCharacters(in: .whitespacesAndNewlines)
    }()

    private var version: String {
        guard let s = stamp, s.count >= 12, s.allSatisfy(\.isNumber) else { return String(localized: "about.builtUnknown") }
        let c = Array(s)
        return "\(String(c[0..<4])).\(Int(String(c[4..<6]))!).\(Int(String(c[6..<8]))!).\(String(c[8..<12]))"
    }

    private var built: String? {
        guard let s = stamp, s.count >= 14, s.allSatisfy(\.isNumber) else { return nil }
        let c = Array(s)
        return "\(String(c[0..<4]))-\(String(c[4..<6]))-\(String(c[6..<8])) \(String(c[8..<10])):\(String(c[10..<12])):\(String(c[12..<14]))"
    }

    private var os: String { ProcessInfo.processInfo.operatingSystemVersionString }
    private var arch: String {
        #if arch(arm64)
        "Apple silicon"
        #else
        "Intel"
        #endif
    }

    var body: some View {
        Form {
            Section("Kanade") {
                LabeledContent(String(localized: "about.version")) { Text(version).textSelection(.enabled) }
                if let built { LabeledContent(String(localized: "about.built")) { Text(built).textSelection(.enabled) } }
                LabeledContent("macOS") { Text("\(os)（\(arch)）").textSelection(.enabled) }
            }
            Section(String(localized: "about.locations.header")) {
                LabeledContent(String(localized: "about.locations.settings")) { Text(support.path).textSelection(.enabled) }
                LabeledContent(String(localized: "about.locations.log")) { Text("~/Library/Logs/Kanade").textSelection(.enabled) }
                Link("GitHub", destination: URL(string: "https://github.com/MoomA-0750/kanade-ime")!)
            }
        }
        .formStyle(.grouped)
        .navigationTitle(Page.about.title)
    }
}
