package dev.mooma.kanade.desktop

import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DesktopStoreTest {
    private fun store() = DesktopStore(Files.createTempDirectory("kanade-store").toFile())

    @Test
    fun settingsRoundTrip() {
        val s = store()
        s.ensureFiles()
        assertEquals(DesktopSettings(), s.loadSettings())
        val changed = DesktopSettings(fullWidthSymbols = false, punctuation = "，．", voiceSounds = false, toggles = setOf(WinToggle.CTRL_SPACE), keyStyle = KeyStyle.MAC, lastJapanese = true, uiLanguage = "en")
        s.saveSettings(changed)
        assertEquals(changed, s.loadSettings())
        assertTrue(s.read(s.snippetsFile).contains("->"))
    }

    @Test
    fun displayLanguageFollowsOs() {
        // 表示の言語は OS の表示言語だけで決まる。設定の ui_language は読み書きするだけ
        assertFalse(Ui.isEnglishFor("ja"))
        assertTrue(Ui.isEnglishFor("en"))
        assertTrue(Ui.isEnglishFor("de"))
    }

    @Test
    fun importsAndroidBackup() {
        val s = store()
        s.ensureFiles()
        val json = File(s.dir, "backup.json")
        json.writeText(
            """
            {"format":"kanade-settings","version":1,"exportedAt":0,
             "prefs":{
               "live_conversion":{"type":"boolean","value":false},
               "punctuation":{"type":"string","value":"、．"},
               "toggle_triggers":{"type":"stringSet","value":["CTRL_SPACE","RIGHT_ALT_TAP"]},
               "soft_keyboard":{"type":"string","value":"auto"}
             },
             "files":{"user_dictionary.txt":"めーる me@example.com\n","snippets.txt":"@@ me@example.com\n"}}
            """.trimIndent(),
        )
        val result = s.importAndroid(json)
        assertEquals(3, result.settings)
        assertEquals(2, result.files)
        val loaded = s.loadSettings()
        assertFalse(loaded.liveConversion)
        assertEquals("、．", loaded.punctuation)
        assertEquals(setOf(WinToggle.CTRL_SPACE, WinToggle.RIGHT_ALT_TAP), loaded.toggles)
        assertEquals("めーる me@example.com\n", s.read(s.userDictionaryFile))
        // 前の中身は .bak に残る
        assertTrue(File(s.userDictionaryFile.path + ".bak").readText().contains("Kanade"))
    }

    @Test
    fun exportThenImport() {
        val a = store()
        a.ensureFiles()
        a.saveSettings(DesktopSettings(liveConversion = false, punctuation = "，．", pairBrackets = false, emojiShortcodes = false, emojiPrefix = ";", emojiPrefixTwice = true, zenzMode = "RERANK", startMode = "ENGLISH", appRules = "app=a.exe&title=%40claude-code&start=JAPANESE", voiceCommands = false, continuousIdleSeconds = 120, toggles = setOf(WinToggle.F13)))
        a.write(a.userDictionaryFile, "かなで Kanade\nもあ MoomA\n")
        val json = File(a.dir, "out.json")
        a.exportAndroid(json)
        val b = store()
        b.ensureFiles()
        b.importAndroid(json)
        val s = b.loadSettings()
        assertFalse(s.liveConversion)
        assertFalse(s.pairBrackets)
        assertFalse(s.emojiShortcodes)
        assertEquals(";", s.emojiPrefix)
        assertTrue(s.emojiPrefixTwice)
        assertEquals("RERANK", s.zenzMode)
        assertEquals("ENGLISH", s.startMode)
        assertEquals("app=a.exe&title=%40claude-code&start=JAPANESE", s.appRules)
        assertFalse(s.voiceCommands)
        assertEquals(120, s.continuousIdleSeconds)
        assertEquals("，．", s.punctuation)
        assertEquals(setOf(WinToggle.F13), s.toggles)
        assertEquals("かなで Kanade\nもあ MoomA\n", b.read(b.userDictionaryFile))
    }

    /** Windows・Linux・macOS のあいだでは、表示の言語・英語のモデル・録音キーも持ち出せる。Android 版には source=desktop で知らせる */
    @Test
    fun desktopOnlySettingsTravel() {
        val a = store()
        a.ensureFiles()
        a.saveSettings(DesktopSettings(uiLanguage = "en", voiceFinalEn = "whisper-turbo", voiceHoldKeys = "F9,Super_R", voiceToggleKey = ""))
        val json = File(a.dir, "out.json")
        a.exportAndroid(json)
        val root = org.json.JSONObject(json.readText())
        assertEquals("desktop", root.getString("source"))
        assertFalse(root.getJSONObject("prefs").has("voice_hold_keys"))
        val b = store()
        b.ensureFiles()
        b.importAndroid(json)
        val s = b.loadSettings()
        assertEquals("en", s.uiLanguage)
        assertEquals("whisper-turbo", s.voiceFinalEn)
        assertEquals("F9,Super_R", s.voiceHoldKeys)
        assertEquals("", s.voiceToggleKey)
    }

    @Test
    fun rejectsOtherFiles() {
        val s = store()
        val json = File(s.dir, "other.json").apply { writeText("""{"format":"other"}""") }
        assertTrue(runCatching { s.importAndroid(json) }.isFailure)
    }

    @Test
    fun linuxVoiceSettingsRoundTrip() {
        val dir = kotlin.io.path.createTempDirectory("kanade-store").toFile()
        val store = DesktopStore(dir)
        store.ensureFiles()
        val d = store.loadSettings()
        assertEquals("parakeet-en", d.voiceFinalEn)
        assertEquals("F12,Alt_R", d.voiceHoldKeys)
        assertEquals("Control+Alt+space", d.voiceToggleKey)
        store.saveSettings(d.copy(voiceFinalEn = "whisper-turbo", voiceHoldKeys = "F9, Alt_R", voiceToggleKey = ""))
        val back = store.loadSettings()
        assertEquals("whisper-turbo", back.voiceFinalEn)
        assertEquals("F9,Alt_R", back.voiceHoldKeys)
        assertEquals("", back.voiceToggleKey)
        // 日本語だけのモデルは英語には選べない
        store.saveSettings(d.copy(voiceFinalEn = "parakeet"))
        assertEquals("parakeet-en", store.loadSettings().voiceFinalEn)
        dir.deleteRecursively()
    }
}
