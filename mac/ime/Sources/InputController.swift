// 入力欄ごとの入力方式（InputMethodKit）。キーをエンジンへ送り、返ってきた命令で入力中の文字・確定・候補の窓を書く
// 日本語と英字（エンジンの直接入力）の切り替えはエンジンの状態だけで行い、macOS の入力ソースの切り替えは通さない
// （Tahoe 以降、入力ソースの切り替えは遅れたり効かなかったりするため）。切り替えたときの「あ」「A」は自分で出す
import AppKit
import Carbon.HIToolbox
import InputMethodKit

@objc(KanadeInputController)
final class KanadeInputController: IMKInputController, CommandTarget {
    private var composing = false
    private var down = Set<Int>()
    private var rightOptionDown = false
    private static let context = 64
    /** 再変換できる長さ（UTF-16。エンジンの MAX_CONTEXT と同じ） */
    private static let maxReconvert = 40

    private var textClient: (any IMKTextInput & NSObjectProtocol)? { client() }

    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask([.keyDown, .flagsChanged]).rawValue)
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        EngineLink.shared.target = self
        StatusMenu.shared.refresh()
        startWatchingTitle()
        guard EngineLink.shared.ensureConnected() else { return }
        sendFocus()
    }

    override func deactivateServer(_ sender: Any!) {
        titleTimer?.invalidate()
        titleTimer = nil
        commitAll()
        // 次の入力欄の activateServer が先に来ていたら、focus 0 は送らない（接続は全部の欄で 1 本）
        if EngineLink.shared.connected && EngineLink.shared.target === self { EngineLink.shared.send(["focus", "0"]) }
        if EngineLink.shared.target === self { EngineLink.shared.target = nil }
        StatusMenu.shared.refresh()
        Panels.hideAll()
        super.deactivateServer(sender)
    }

    /** アプリが入力中の文字を終わらせたい（マウスで入力欄を触ったなど）。入力中の文字は確定する（Windows 版と同じ） */
    override func commitComposition(_ sender: Any!) {
        commitAll()
        Panels.candidates.orderOut(nil)
    }

    private func sendFocus() {
        EngineLink.shared.send(["focus", "1"])
        sendTitleOnFocus()
        lastField = nil
        sendField()
    }

    private var titleTimer: Timer?
    private var lastTitle = ""
    private var readingTitle = false
    private static let titleQueue = DispatchQueue(label: "dev.mooma.kanade.title")

    /// アプリごとの打ち始め（SPEC 2-6）のため、タイトルが変わったかを見る（端末のタブの切り替えや、中で claude を起動したとき）
    private func startWatchingTitle() {
        titleTimer?.invalidate()
        titleTimer = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { [weak self] _ in
            self?.refreshTitle()
        }
    }

    /// 裏のスレッドでタイトルを読み、変わっていたら知らせる。打鍵の処理の中では読まない
    /// （キーを待っているアプリはアクセシビリティの問い合わせに応えられず、打つたびに待たされる）
    private func refreshTitle() {
        guard !readingTitle, EngineLink.shared.connected, EngineLink.shared.target === self,
              let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier else { return }
        readingTitle = true
        Self.titleQueue.async { [weak self] in
            let title = Self.windowTitle(pid)
            DispatchQueue.main.async {
                guard let self else { return }
                self.readingTitle = false
                guard let title, title != self.lastTitle, EngineLink.shared.connected, EngineLink.shared.target === self else { return }
                self.lastTitle = title
                EngineLink.shared.send(["title", title])
            }
        }
    }

    /// 入力欄に入ったときは、field より先にタイトルを知らせる（読めなければ送らず、タイマーで追いつく）
    private func sendTitleOnFocus() {
        lastTitle = ""
        guard let pid = NSWorkspace.shared.frontmostApplication?.processIdentifier, let title = Self.windowTitle(pid) else { return }
        lastTitle = title
        EngineLink.shared.send(["title", title])
    }

    /// そのアプリの、フォーカスのある窓のタイトル。アクセシビリティの許可（音声入力と同じ）が無い・読めないときは nil
    private static func windowTitle(_ pid: pid_t) -> String? {
        guard AXIsProcessTrusted() else { return nil }
        let app = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(app, 0.1)
        var window: CFTypeRef?
        guard AXUIElementCopyAttributeValue(app, kAXFocusedWindowAttribute as CFString, &window) == .success, let window else { return nil }
        var title: CFTypeRef?
        guard AXUIElementCopyAttributeValue(window as! AXUIElement, kAXTitleAttribute as CFString, &title) == .success,
              let text = title as? String else { return nil }
        return String(text.prefix(255)).replacingOccurrences(of: "\t", with: " ").replacingOccurrences(of: "\n", with: " ")
    }

    private var lastField: String?

    /// 入力の記録のため、今の入力欄の種類（セキュア入力中は secret。システム全体の印）とアプリの bundle id を知らせる。
    /// ふつうの欄と確かめる手段が無いので、secret でなければ plain（日本語オフの語は記録しない）。
    /// 変わったときだけ送る（focus 1 の直後は lastField を消してから呼ぶので必ず送る）
    private func sendField() {
        let secret = IsSecureEventInputEnabled()
        let app = (textClient?.bundleIdentifier() ?? "").replacingOccurrences(of: "\t", with: " ").replacingOccurrences(of: "\n", with: " ")
        let kind = secret ? "secret" : "plain"
        let key = kind + "\t" + app
        if key == lastField { return }
        lastField = key
        EngineLink.shared.send(["field", kind, app, ""])
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event else { return false }
        // リモートデスクトップなどが手前にあるときは、キーを全部そのまま通す（向こう側のホストへ届ける）
        if RemoteApps.isFrontmost { return false }
        EngineLink.shared.target = self
        var k: WinKey
        var release = false
        var repeatKey = false
        switch event.type {
        case .keyDown:
            k = KeyMap.winKey(event)
            repeatKey = event.isARepeat
        case .flagsChanged:
            // 修飾キーのうち使うのは、右 Option の単押し（日本語のオン/オフ。エンジンが決める）だけ
            guard Int(event.keyCode) == kVK_RightOption else { return false }
            let pressed = event.modifierFlags.contains(.option)
            if pressed == rightOptionDown { return false }
            rightOptionDown = pressed
            k = WinKey(vk: VK.rmenu, ch: 0, mods: KeyMap.mods(event.modifierFlags))
            release = !pressed
        default:
            return false
        }
        if k.vk == 0 && k.ch == 0 { return false }
        let link = EngineLink.shared
        guard link.ensureConnected() else { return false }
        if !release { sendField() }
        if !composing && !release { sendContext() }
        let id = link.newId()
        var fields = ["key", String(id), release ? "u" : "d", String(k.vk), String(k.ch), String(k.mods), repeatKey ? "1" : "0"]
        // 再変換を始めうるキーには、選んでいる文字を 8 欄目に付ける（始めるかはエンジンが決める）
        let redo = k.vk == VK.r && k.mods == 3  // Control+Shift+R（ことえりと同じ。US 配列にもある）
        if !composing && !release && !repeatKey && ((k.vk == VK.space && k.mods == 0) || k.vk == VK.kana || redo), let selected = selectedText() {
            fields.append(selected)
        }
        guard let consumed = link.request(id, fields) else {
            // エンジンが遅い（起動の直後など）。キーは食べて、返事が来たら書く
            return link.connected && !release
        }
        return release ? false : consumed
    }

    // ---- エンジンからの命令 ----

    func apply(_ commands: [[String]]) {
        guard let client = textClient else { return }
        for c in commands {
            switch c[0] {
            case "compose" where c.count >= 2:
                setMarked(client, c)
            case "commit" where c.count >= 2:
                client.insertText(c[1], replacementRange: NSRange(location: NSNotFound, length: 0))
                composing = false
            case "mode" where c.count >= 2:
                // 切り替わったときだけ、カーソルの近くに「あ」「A」を少し出す（入力欄に入っただけでは出さない）
                let on = c[1] == "1"
                let link = EngineLink.shared
                if let before = link.japanese, before != on { Panels.indicator.show(on ? "あ" : "A", ms: 800, caret: caretRect(client)) }
                link.japanese = on
            case "cands" where c.count >= 3:
                Panels.candidates.onSelect = { i in
                    if EngineLink.shared.connected { EngineLink.shared.send(["select", String(i)]) }
                }
                Panels.candidates.show(c, caret: caretRect(client, at: focusedStart))
            case "hidecands":
                Panels.candidates.orderOut(nil)
            case "indicator" where c.count >= 2:
                Panels.indicator.show(c[1], ms: c.count >= 3 ? Int(c[2]) ?? 0 : 0, caret: caretRect(client))
            case "hideindicator":
                Panels.indicator.hide()
            case "replace" where c.count >= 4:
                replaceBeforeCursor(client, c[1], c[2], c[3])
            case "voiceaction" where c.count >= 2:
                voiceAction(client, c[1], c.count >= 3 ? c[2] : "")
            default:
                break
            }
        }
    }

    private var focusedStart = 0

    /** compose <文字> <カーソル> <選んでいる文節> <文節の長さ,…>。長さとカーソルは UTF-16 の数（NSString と同じ） */
    private func setMarked(_ client: any IMKTextInput & NSObjectProtocol, _ c: [String]) {
        let text = c[1]
        composing = !text.isEmpty
        let none = NSRange(location: NSNotFound, length: 0)
        if text.isEmpty {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: none)
            focusedStart = 0
            return
        }
        let length = (text as NSString).length
        let focused = c.count >= 4 ? Int(c[3]) ?? -1 : -1
        let lengths = c.count >= 5 && !c[4].isEmpty ? c[4].split(separator: ",").compactMap { Int($0) } : []
        let s = NSMutableAttributedString(string: text)
        var start = 0
        focusedStart = -1
        if lengths.count <= 1 {
            let style = focused == 0 ? kTSMHiliteSelectedConvertedText : kTSMHiliteRawText
            apply(style: style, to: s, range: NSRange(location: 0, length: length))
            if focused == 0 { focusedStart = 0 }
        } else {
            for (i, n) in lengths.enumerated() {
                let len = i == lengths.count - 1 ? length - start : min(n, length - start)
                if len <= 0 { break }
                let isFocused = i == focused
                if isFocused { focusedStart = start }
                apply(style: isFocused ? kTSMHiliteSelectedConvertedText : kTSMHiliteConvertedText, to: s, range: NSRange(location: start, length: len))
                start += len
            }
        }
        let cursor = c.count >= 3 ? Int(c[2]) ?? -1 : -1
        let at = focusedStart >= 0 ? focusedStart : (cursor < 0 ? length : min(cursor, length))
        if focusedStart < 0 { focusedStart = 0 }
        client.setMarkedText(s, selectionRange: NSRange(location: at, length: 0), replacementRange: none)
    }

    private func apply(style: Int, to s: NSMutableAttributedString, range: NSRange) {
        if let attrs = mark(forStyle: style, at: range) as? [NSAttributedString.Key: Any] {
            s.addAttributes(attrs, range: range)
        } else {
            s.addAttribute(.underlineStyle, value: (style == kTSMHiliteSelectedConvertedText ? NSUnderlineStyle.thick : .single).rawValue, range: range)
        }
    }

    /** 入力中の文字（[at] 文字目）の行の、画面上の四角 */
    private func caretRect(_ client: any IMKTextInput & NSObjectProtocol, at: Int = 0) -> NSRect {
        var rect = NSRect.zero
        client.attributes(forCharacterIndex: at, lineHeightRectangle: &rect)
        if rect == .zero {
            let m = NSEvent.mouseLocation
            rect = NSRect(x: m.x, y: m.y - 20, width: 1, height: 20)
        }
        return rect
    }

    /** アプリで選んでいる文字（再変換のため）。選んでいない・長すぎる・改行やタブをまたぐ・秘密の欄なら nil */
    private func selectedText() -> String? {
        guard !IsSecureEventInputEnabled(), let client = textClient else { return nil }
        let sel = client.selectedRange()
        guard sel.location != NSNotFound, sel.length > 0, sel.length <= Self.maxReconvert,
              let text = client.attributedSubstring(from: sel)?.string, !text.isEmpty,
              text.rangeOfCharacter(from: .controlCharacters) == nil, text.rangeOfCharacter(from: .newlines) == nil
        else { return nil }
        return text
    }

    /** 入力を始める前の、カーソルの前後の文（zenz の文脈） */
    private func sendContext() {
        guard let client = textClient else { return }
        let sel = client.selectedRange()
        guard sel.location != NSNotFound else { return }
        let total = client.length()
        let from = max(0, sel.location - Self.context)
        let left = client.attributedSubstring(from: NSRange(location: from, length: sel.location - from))?.string ?? ""
        let rStart = sel.location + sel.length
        let rLen = total > rStart ? min(Self.context, total - rStart) : 0
        let right = rLen > 0 ? client.attributedSubstring(from: NSRange(location: rStart, length: rLen))?.string ?? "" : ""
        if left.isEmpty && right.isEmpty { return }
        EngineLink.shared.send(["ctx", left, right])
    }

    /** スニペット（直接入力中）: カーソルの前が [expected] なら消して [replacement] を入れる。違えば打った文字を入れる */
    private func replaceBeforeCursor(_ client: any IMKTextInput & NSObjectProtocol, _ expected: String, _ typed: String, _ replacement: String) {
        let typedText = Int(typed).flatMap { Unicode.Scalar($0) }.map { String(Character($0)) } ?? ""
        let sel = client.selectedRange()
        let n = (expected as NSString).length
        if sel.location != NSNotFound && sel.length == 0 && sel.location >= n {
            let r = NSRange(location: sel.location - n, length: n)
            if client.attributedSubstring(from: r)?.string == expected {
                client.insertText(replacement, replacementRange: r)
                return
            }
        }
        client.insertText(typedText, replacementRange: NSRange(location: NSNotFound, length: 0))
    }

    /** 声のコマンド: send は Return、next は Tab、clear は入力欄の文字を全部消す、undo はカーソルの前が [text] なら消す */
    private func voiceAction(_ client: any IMKTextInput & NSObjectProtocol, _ kind: String, _ text: String) {
        switch kind {
        case "send": VoiceInput.postKey(kVK_Return)
        case "next": VoiceInput.postKey(kVK_Tab)
        case "clear":
            let total = client.length()
            if total > 0 { client.insertText("", replacementRange: NSRange(location: 0, length: total)) }
        case "undo":
            let sel = client.selectedRange()
            let n = (text as NSString).length
            guard n > 0, sel.location != NSNotFound, sel.length == 0, sel.location >= n else { return }
            let r = NSRange(location: sel.location - n, length: n)
            if client.attributedSubstring(from: r)?.string == text { client.insertText("", replacementRange: r) }
        default: break
        }
    }

    private func commitAll() {
        guard composing, EngineLink.shared.connected else { return }
        EngineLink.shared.target = self
        let id = EngineLink.shared.newId()
        _ = EngineLink.shared.request(id, ["commitall", String(id)])
        composing = false
    }

    // ---- 入力メニュー（メニューバーの入力ソースのメニュー） ----

    override func menu() -> NSMenu! {
        let menu = NSMenu()
        for (id, title) in MenuEntries.all {
            let item = NSMenuItem(title: title, action: #selector(menuAction(_:)), keyEquivalent: "")
            item.representedObject = id
            item.target = self
            menu.addItem(item)
        }
        return menu
    }

    @objc func menuAction(_ sender: Any?) {
        // IMK は項目そのものではなく、kIMKCommandMenuItemName に項目を入れた辞書を渡す
        let item = (sender as? NSMenuItem) ?? ((sender as? [String: Any])?[kIMKCommandMenuItemName] as? NSMenuItem)
        guard let id = item?.representedObject as? String else { return }
        if EngineLink.shared.ensureConnected() { EngineLink.shared.send(["menu", id]) }
    }
}
