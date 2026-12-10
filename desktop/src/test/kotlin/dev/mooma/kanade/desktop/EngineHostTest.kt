package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.AppRule
import dev.mooma.kanade.core.AppRules
import dev.mooma.kanade.core.AppStart
import dev.mooma.kanade.core.CandidateSource
import dev.mooma.kanade.core.Conversion
import dev.mooma.kanade.core.InputEngine
import dev.mooma.kanade.core.Segment
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class EngineHostTest {
    private fun dll(host: EngineHost = EngineHost(InputEngine())) = FakeDll.inProcess(host).apply { hello() }

    /** 学習した表記を覚えておくだけの辞書 */
    private class LearningSource : CandidateSource {
        val learned = mutableListOf<String>()
        override var learningPaused = false
        override fun convert(reading: String, n: Int) = listOf(Conversion(listOf(Segment(reading, "{$reading}"))))
        override fun segmentCandidates(reading: String, n: Int) = listOf("{$reading}", "<$reading>")
        override fun learn(reading: String, surface: String) {
            if (!learningPaused) learned += surface
        }
    }

    @Test
    fun noLearningInPrivateAndSecretFields() {
        val source = LearningSource()
        val d = dll(EngineHost(InputEngine(candidateSource = source)))
        d.type("{Ctrl+Space}")
        // 2 番目の候補を選んで確定する（学習する操作）
        fun chooseSecond(reading: String) = d.type("$reading{Space}{Space}{Enter}")
        fun enter(kind: String) {
            d.focus(false)
            d.focus()
            d.field(kind, "browser")
        }
        enter("normal")
        chooseSecond("a")
        enter("nolearn")
        chooseSecond("i")
        // field が届くまでは、前の欄の扱いのまま
        d.focus()
        chooseSecond("u")
        enter("secret")
        chooseSecond("e")
        enter("plain")
        chooseSecond("o")
        assertEquals(listOf("<あ>", "<お>"), source.learned)
    }

    @Test
    fun protocolEscapes() {
        val fields = listOf("commit", "a\tb\\c\nd\re", "", "末尾\\")
        assertEquals(fields, Protocol.decode(Protocol.encode(fields)))
        assertFalse(Protocol.encode(fields).contains('\n'))
    }

    @Test
    fun directModePassesKeys() {
        val d = dll()
        d.type("Hello, world{BS}D")
        assertEquals("Hello, worlD", d.toString())
        assertFalse(d.japanese)
    }

    @Test
    fun romajiThenEnter() {
        val d = dll()
        d.type("{Ctrl+Space}")
        assertTrue(d.japanese)
        d.type("nihongo")
        assertEquals("[にほんご]", d.toString())
        d.type("{Enter}")
        assertEquals("にほんご", d.toString())
        // 入力中でなければ Enter はアプリへ
        d.type("{Enter}")
        assertEquals("にほんご\n", d.toString())
    }

    @Test
    fun pcStyleCtrlKeysConvertWidth() {
        val d = dll()
        d.type("{Ctrl+Space}kana{Ctrl+I}")
        assertEquals("[カナ]", d.toString())
        d.type("{Ctrl+T}")
        assertEquals("[kana]", d.toString())
        // PC の割り当てでは Ctrl+K は変換に使わず、確定してアプリへ渡す
        d.type("{Ctrl+K}")
        assertEquals("kana", d.toString())
    }

    @Test
    fun macStyleCtrlKeysConvertWidth() {
        val d = dll(EngineHost(InputEngine()).apply { keyStyle = KeyStyle.MAC })
        d.type("{Ctrl+Space}kana{Ctrl+K}")
        assertEquals("[カナ]", d.toString())
        d.type("{Ctrl+L}")
        assertEquals("[ｋａｎａ]", d.toString())
        d.type("{Ctrl+J}")
        assertEquals("[かな]", d.toString())
        d.type("{Ctrl+;}")
        assertEquals("[kana]", d.toString())
        d.type("{Ctrl+J}{Ctrl+Shift+:}")
        assertEquals("[kana]", d.toString())
        // Mac・Linux は ; を文字で送る（JIS 配列で仮想キーが違っても文字で決まる）
        d.type("{Ctrl+J}")
        d.key(WinKey(true, VK.OEM_PLUS, ';'.code, Mods.CTRL)); d.key(WinKey(false, VK.OEM_PLUS, 0, Mods.CTRL))
        assertEquals("[kana]", d.toString())
        // macOS の割り当てでは Ctrl+I は変換に使わない
        d.type("{Ctrl+I}")
        assertEquals("kana", d.toString())
    }

    @Test
    fun toggleKeys() {
        val d = dll()
        d.type("{RAlt}")
        assertTrue(d.japanese)
        d.type("{RAlt}")
        assertFalse(d.japanese)
        d.type("{Henkan}")
        assertTrue(d.japanese)
        d.type("{Muhenkan}")
        assertFalse(d.japanese)
        d.type("{Zenkaku}")
        assertTrue(d.japanese)
    }

    @Test
    fun rightAltWithAnotherKeyDoesNotToggle() {
        val d = dll()
        d.key(WinKey(true, VK.RMENU, 0, Mods.ALT))
        d.key(WinKey(true, 'X'.code, 0, Mods.ALT))
        d.key(WinKey(false, 'X'.code, 0, Mods.ALT))
        d.key(WinKey(false, VK.RMENU, 0, 0))
        assertFalse(d.japanese)
    }

    @Test
    fun rightAltUpAloneTogglesEvenIfDownWasNotSeen() {
        // RichEdit などでは Alt を押したことが届かない
        val d = dll()
        d.type("ab")
        d.key(WinKey(false, VK.RMENU, 0, 0))
        assertTrue(d.japanese)
    }

    @Test
    fun shortcutCommitsThenPasses() {
        val d = dll()
        d.type("{Henkan}ka{Ctrl+s}")
        assertEquals("か", d.toString())
    }

    @Test
    fun widthKeys() {
        val d = dll()
        d.type("{Henkan}kana{F7}")
        assertEquals("[カナ]", d.toString())
        d.type("{Ctrl+t}")
        assertEquals("[kana]", d.toString())
    }

    @Test
    fun anotherClientTakesOver() {
        val host = EngineHost(InputEngine())
        val a = FakeDll.inProcess(host, 1).apply { hello() }
        val b = FakeDll.inProcess(host, 2).apply { hello() }
        a.type("{Henkan}ka")
        assertEquals("[か]", a.toString())
        // b にフォーカスが移った（a の入力中の文字は TSF がそのまま確定させる）。モードは共通
        b.type("ki{Enter}")
        assertEquals("き", b.toString())
    }

    /** 試験用の候補（「かな」→ 仮名・カナ・かな） */
    private val source = object : dev.mooma.kanade.core.CandidateSource {
        override fun convert(reading: String, n: Int) =
            listOf(dev.mooma.kanade.core.Conversion(listOf(dev.mooma.kanade.core.Segment(reading, if (reading == "かな") "仮名" else reading))))
        override fun segmentCandidates(reading: String, n: Int) = if (reading == "かな") listOf("仮名", "カナ", "かな") else listOf(reading)
    }

    @Test
    fun candidatesGoToDllAndClickSelects() {
        val d = FakeDll.inProcess(EngineHost(InputEngine(candidateSource = source))).apply { hello() }
        d.type("{Henkan}kana{Space}{Space}")
        assertEquals(listOf("仮名", "カナ", "かな"), d.candidates, d.received.toString())
        d.select(2)
        assertTrue(d.candidates.isEmpty())
        assertEquals("かな", d.toString())
    }

    /** 確定した「仮名」を選んだ状態にする（日本語オン） */
    private fun selectedKana(host: EngineHost = EngineHost(InputEngine(candidateSource = source))) =
        FakeDll.inProcess(host).apply {
            hello()
            type("{Henkan}kana{Space}{Enter}")
            assertEquals("仮名", toString())
            selectText("仮名")
        }

    @Test
    fun spaceReconvertsSelectionAndEscapeRestores() {
        val d = selectedKana()
        d.type("{Space}")
        assertEquals("[仮名]", d.toString())
        d.type("{Space}")
        assertEquals("[カナ]", d.toString())
        d.type("{Esc}")
        assertEquals("仮名", d.toString())
    }

    @Test
    fun henkanTurnsJapaneseOnAndReconverts() {
        val d = selectedKana()
        d.type("{Muhenkan}")
        d.type("{Henkan}")
        assertTrue(d.japanese)
        assertEquals("[仮名]", d.toString())
        d.type("{Enter}")
        assertEquals("仮名", d.toString())
    }

    /** US 配列にもあるキー（SPEC 4-9）。日本語オフからでも始まる */
    @Test
    fun ctrlShiftRReconvertsFromOnAndOff() {
        for (prefix in listOf("", "{Muhenkan}")) {
            val d = selectedKana()
            d.type("$prefix{Ctrl+Shift+R}")
            assertTrue(d.japanese)
            assertEquals("[仮名]", d.toString())
            d.type("{Esc}")
            assertEquals("仮名", d.toString())
        }
    }

    @Test
    fun ctrlShiftRStaysWithTheAppForAsciiOrSecret() {
        // 英数字だけの選択・秘密の欄では、アプリのショートカットのまま（日本語もオンにしない）
        val ascii = selectedKana()
        ascii.type("{Muhenkan}abc")
        ascii.selectText("abc")
        ascii.type("{Ctrl+Shift+R}")
        assertFalse(ascii.japanese)
        assertEquals("abc", ascii.toString())
        val secret = selectedKana()
        secret.field("secret")
        secret.type("{Muhenkan}{Ctrl+Shift+R}")
        assertFalse(secret.japanese)
        assertEquals("仮名", secret.toString())
    }

    @Test
    fun spaceDoesNotReconvertWhenOffOrAsciiOrSecret() {
        // 日本語オフの Space は、選んだ文字を空白に置き換える
        val off = selectedKana()
        off.type("{Muhenkan}{Space}")
        assertEquals(" ", off.toString())
        // 英数字だけの選択も同じ（日本語オン。空白はエンジンが入れるか、アプリが入れる）
        val ascii = selectedKana()
        ascii.type("{Muhenkan}abc{Henkan}")
        ascii.selectText("abc")
        ascii.type("{Space}")
        assertFalse(ascii.toString().contains("abc"), ascii.toString())
        assertFalse(ascii.toString().contains("["), ascii.toString())
        // 秘密の欄では再変換しない
        val secret = selectedKana()
        secret.field("secret")
        secret.type("{Henkan}")
        assertEquals("仮名", secret.toString())
    }

    @Test
    fun unreadableSelectionKeepsUsualKey() {
        // 覚えていない漢字は読めないので、Space はふだんどおり（選んだ文字は空白に置き換わる）
        val d = FakeDll.inProcess(EngineHost(InputEngine(candidateSource = source))).apply { hello() }
        d.type("{Henkan}")
        d.selectText("漢字")
        d.type("{Space}")
        assertFalse(d.toString().contains("漢字"), d.toString())
        assertFalse(d.toString().contains("["), d.toString())
        // 変換キーは日本語オンにするだけで、選んだ文字はそのまま
        d.type("{Muhenkan}")
        d.selectText("漢字")
        d.type("{Henkan}")
        assertTrue(d.japanese)
        assertEquals("漢字", d.selection)
    }

    @Test
    fun keyScriptMarksShiftForCapitals() {
        val keys = KeyScript.parse("A{Ctrl+Space}")
        assertEquals(Mods.SHIFT, keys[0].mods)
        assertEquals(VK.SPACE, keys[2].vk)
        assertEquals(Mods.CTRL, keys[2].mods)
    }

    @Test
    fun unknownCommandDoesNotBreak() {
        val host = EngineHost(InputEngine())
        val d = FakeDll.inProcess(host)
        host.onLine(object : Client {
            override val id = 9
            override fun send(lines: List<String>) {}
        }, "nonsense\tx")
        d.hello()
        d.type("ok")
        assertEquals("ok", d.toString())
    }

    /** 試験用の音声入力: 止めたら、英語かどうかで決まった文を返す */
    private class FakeVoice : VoiceService {
        var recording = false
        var english: Boolean? = null
        var canceled = 0
        override fun start(english: Boolean, onPartial: (String) -> Unit, onAudio: ((FloatArray) -> Unit)?): Boolean {
            recording = true
            this.english = english
            return true
        }
        override fun stop(onText: (String?) -> Unit) {
            recording = false
            onText(if (english == true) "Hello world." else "こんにちは。")
        }
        override fun cancel() {
            recording = false
            canceled++
        }
    }

    @Test
    fun voiceFromAnyInputMethod() {
        val voice = FakeVoice()
        val host = EngineHost(InputEngine(), voice = voice)
        val d = FakeDll.inProcess(host).apply { hello("fcitx5") }
        // つないだら録音キーが届く
        assertTrue(d.received.any { it == listOf("voicekeys", "F12,Alt_R", "Control+Alt+space", "KANADE", "") })
        // 英字（keyboard-us）のときに録音キー → 英語のモデルで、確定が届く
        d.send("voice", "start", "en")
        assertTrue(voice.recording)
        assertEquals(true, voice.english)
        assertTrue(d.received.any { it[0] == "indicator" && it[1] == "🎤 EN" })
        d.send("voice", "stop")
        assertEquals("Hello world.", d.toString())
        // Kanade のときは日本語。入力中の文字は先に確定する
        d.type("{Ctrl+Space}ka")
        d.send("voice", "start", "ja")
        assertEquals(false, voice.english)
        assertEquals("Hello world.か", d.toString())
        d.send("voice", "stop")
        assertEquals("Hello world.かこんにちは。", d.toString())
        // Esc での取り消し: 文字は入らない
        d.send("voice", "start", "ja")
        d.send("voice", "cancel")
        assertEquals(1, voice.canceled)
        d.send("voice", "stop")
        assertEquals("Hello world.かこんにちは。", d.toString())
        // 設定で録音キーを替えたら、すぐ届く
        host.voiceKeys = "F9" to ""
        assertTrue(d.received.any { it == listOf("voicekeys", "F9", "", "KANADE", "") })
        // macOS の Control+Space・🌐 を macOS に任せる設定も、録音キーと一緒に届く
        host.macSwitchKeys = "MACOS"
        assertTrue(d.received.any { it == listOf("voicekeys", "F9", "", "MACOS", "") })
    }

    @Test
    fun startModeAppliesWhenEnteringAField() {
        val host = EngineHost(InputEngine())
        val d = FakeDll.inProcess(host).apply { hello("macos") }
        // 英字から始める設定: 入力欄に入るたびに英字になる（日本語にしていても戻る）
        host.startMode = "ENGLISH"
        d.type("{Ctrl+Space}")
        assertTrue(host.engine.japanese)
        d.send("focus", "1")
        assertTrue(!host.engine.japanese)
        d.received.clear()
        d.send("focus", "1")
        assertTrue(d.received.any { it == listOf("mode", "0") })
        // 日本語から始める
        host.startMode = "JAPANESE"
        d.send("focus", "1")
        assertTrue(host.engine.japanese)
        // 前のまま: 触らない
        host.startMode = "LAST"
        d.type("{Ctrl+Space}")
        d.send("focus", "1")
        assertTrue(!host.engine.japanese)
    }

    private fun ruleHost() = EngineHost(InputEngine()).apply {
        appRules = listOf(
            AppRule("WindowsTerminal.exe", "", AppStart.ENGLISH),
            AppRule("", AppRules.CLAUDE_CODE, AppStart.JAPANESE),
            AppRule("claude.exe", "", AppStart.JAPANESE),
        )
    }

    /** 新しいフロントの順番: focus 1 → title → field */
    private fun FakeDll.enter(app: String, title: String = "") {
        send("focus", "1")
        send("title", title)
        send("field", "normal", app, "")
    }

    @Test
    fun appRuleAppliesOnlyWhenEnteringTheApp() {
        val host = ruleHost()
        val d = FakeDll.inProcess(host).apply { hello() }
        d.enter("claude.exe")
        assertTrue(host.engine.japanese)
        d.enter("WindowsTerminal.exe", "PowerShell")
        assertTrue(!host.engine.japanese)
        // 本人が切り替えたら、同じ場所の欄の移動・フォーカスの揺れでは戻さない
        d.type("{Ctrl+Space}")
        d.send("focus", "0")
        d.enter("WindowsTerminal.exe", "PowerShell")
        assertTrue(host.engine.japanese)
        // 別のアプリへ行って戻れば、また規則から始める
        d.enter("notepad.exe")
        assertTrue(host.engine.japanese)
        d.enter("WindowsTerminal.exe", "PowerShell")
        assertTrue(!host.engine.japanese)
    }

    @Test
    fun taskbarAndSearchDoNotCountAsLeavingTheApp() {
        val host = ruleHost()
        val d = FakeDll.inProcess(host).apply { hello() }
        d.enter("windowsterminal.exe", "PowerShell")
        d.type("{Ctrl+Space}")
        d.enter("explorer.exe")
        d.enter("searchhost.exe", "検索")
        d.enter("windowsterminal.exe", "PowerShell")
        assertTrue(host.engine.japanese)
        // フォルダーの窓はふつうのアプリとして数える
        d.enter("explorer.exe", "ダウンロード")
        d.enter("windowsterminal.exe", "PowerShell")
        assertTrue(!host.engine.japanese)
    }

    @Test
    fun titleChangeSwitchesInsideTerminal() {
        val host = ruleHost()
        val d = FakeDll.inProcess(host).apply { hello() }
        d.enter("WindowsTerminal.exe", "PowerShell")
        assertTrue(!host.engine.japanese)
        d.send("title", "✳ Claude Code")
        assertTrue(host.engine.japanese)
        d.type("{Ctrl+Space}")
        // 作業中の記号が回っても、同じ規則のままなので触らない
        d.send("title", "◐ kanade-ime")
        d.send("title", "◑ kanade-ime")
        assertTrue(!host.engine.japanese)
        d.send("title", "PowerShell")
        d.send("title", "✳ kanade-ime")
        assertTrue(host.engine.japanese)
        d.send("title", "PowerShell")
        assertTrue(!host.engine.japanese)
        // 裏のウィンドウのタイトルは見ない
        d.send("focus", "0")
        d.send("title", "✳ kanade-ime")
        assertTrue(!host.engine.japanese)
    }

    @Test
    fun lateTitleYieldsToToggleKey() {
        val host = ruleHost()
        val d = FakeDll.inProcess(host).apply { hello() }
        d.enter("WindowsTerminal.exe", "PowerShell")
        d.send("title", "✳ x", "late")
        // 次が切り替えのキーなら、見えていた英字から切り替える
        d.type("{Ctrl+Space}")
        assertTrue(host.engine.japanese)
        d.enter("notepad.exe")
        d.enter("WindowsTerminal.exe", "PowerShell")
        d.send("title", "✳ x", "late")
        // 文字のキーなら、そろえてからその文字を打つ
        d.type("ka")
        assertTrue(host.engine.japanese)
        assertEquals("[か]", d.toString())
    }

    @Test
    fun appRuleWithoutFieldLineAndWithGlobalMode() {
        val host = ruleHost().apply { startMode = "ENGLISH" }
        val d = FakeDll.inProcess(host).apply { hello() }
        // 規則の無いアプリは全体の設定（入るたび）
        d.enter("notepad.exe")
        d.type("{Ctrl+Space}")
        d.enter("notepad.exe")
        assertTrue(!host.engine.japanese)
        // 秘密の欄は場所を動かさない
        d.enter("claude.exe")
        d.type("{Ctrl+Space}")
        d.send("focus", "1")
        d.send("field", "secret", "msedge.exe", "")
        d.enter("claude.exe")
        assertTrue(!host.engine.japanese)
        // field を送らないフロントでは、最初のキーで全体の設定にそろえる
        d.type("{Ctrl+Space}")
        d.send("focus", "1")
        d.type("a")
        assertTrue(!host.engine.japanese)
    }

    @Test
    fun fcitxEnterSwitchesInputMethod() {
        val host = ruleHost()
        val d = FakeDll.inProcess(host).apply { hello("fcitx5") }
        fun enter(app: String, title: String, why: String): List<String>? {
            d.received.clear()
            d.send("enter", app, title, why)
            return d.received.firstOrNull { it[0] == "startim" }
        }
        assertEquals(listOf("startim", "1"), enter("claude.exe", "", "focus"))
        assertEquals(null, enter("claude.exe", "", "focus"))
        assertEquals(listOf("startim", "0"), enter("WindowsTerminal.exe", "zsh", "focus"))
        assertEquals(listOf("startim", "1"), enter("WindowsTerminal.exe", "✳ x", "title"))
        // 全体の「英字」は、規則の無いアプリで入力方式を英字にする
        host.startMode = "ENGLISH"
        assertEquals(listOf("startim", "0"), enter("gedit", "", "focus"))
        assertEquals(null, enter("gedit", "b", "title"))
    }

    private fun loggingHost(events: MutableList<dev.mooma.kanade.core.log.InputEvent>) = EngineHost(
        InputEngine().apply { recorder = { events += it } },
    )

    @Test
    fun inputLogWaitsForFieldLine() {
        val events = mutableListOf<dev.mooma.kanade.core.log.InputEvent>()
        val d = FakeDll.inProcess(loggingHost(events)).apply { hello() }
        d.focus()
        d.type("{Henkan}ka{Enter}")
        // focus 1 だけでは分からないので記録しない
        assertTrue(events.none { it.ev == "commit" }, events.toString())
        d.field("normal", "com.example", "email")
        d.type("ki{Enter}")
        val c = events.single { it.ev == "commit" }
        assertEquals("com.example", c.fields["app"])
        assertEquals("email", c.fields["fld"])
        assertEquals("き", c.fields["text"])
    }

    @Test
    fun inputLogSkipsSecretField() {
        val events = mutableListOf<dev.mooma.kanade.core.log.InputEvent>()
        val d = FakeDll.inProcess(loggingHost(events)).apply { hello() }
        d.focus()
        d.field("secret", "com.example")
        d.type("{Henkan}ka{Enter}")
        assertTrue(events.isEmpty(), events.toString())
        // 次の入力欄（focus 1）では、また分からないところから
        d.focus()
        d.field("normal", "com.example")
        d.type("ki{Enter}")
        assertEquals(1, events.count { it.ev == "commit" })
    }

    @Test
    fun inputLogFieldIsPerClient() {
        val events = mutableListOf<dev.mooma.kanade.core.log.InputEvent>()
        val host = loggingHost(events)
        val a = FakeDll.inProcess(host, 1).apply { hello() }
        val b = FakeDll.inProcess(host, 2).apply { hello() }
        a.focus(); a.field("normal", "app.a")
        b.focus(); b.field("secret", "app.b")
        b.type("{Henkan}ka{Enter}")
        assertTrue(events.isEmpty())
        a.type("ki{Enter}")
        assertEquals("app.a", events.single { it.ev == "commit" }.fields["app"])
    }

    @Test
    fun inputLogLimitedAppFromHost() {
        val events = mutableListOf<dev.mooma.kanade.core.log.InputEvent>()
        val host = loggingHost(events)
        val d = FakeDll.inProcess(host).apply { hello() }
        d.focus(); d.field("normal", "org.gnome.Terminal")
        d.type("{Henkan}ka{Enter}")
        val c = events.single { it.ev == "commit" }
        assertEquals(null, c.fields["keys"])
    }

    @Test
    fun inputLogRecordsVoiceOnlyInNormalField() {
        val events = mutableListOf<dev.mooma.kanade.core.log.InputEvent>()
        val host = EngineHost(InputEngine().apply { recorder = { events += it } }, voice = FakeVoice())
        val d = FakeDll.inProcess(host).apply { hello("fcitx5") }
        d.focus()
        d.field("secret", "com.example")
        d.send("voice", "start", "ja")
        d.send("voice", "stop")
        assertTrue(events.isEmpty(), events.toString())
        d.focus()
        d.field("normal", "com.example")
        d.send("voice", "start", "ja")
        d.send("voice", "stop")
        val v = events.single { it.ev == "voice" }
        assertEquals("hold", v.fields["mode"])
        assertEquals("voice", v.fields["src"])
        assertEquals("こんにちは。", v.fields["text"])
    }
}
