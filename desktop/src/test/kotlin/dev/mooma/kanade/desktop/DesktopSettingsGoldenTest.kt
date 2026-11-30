package dev.mooma.kanade.desktop

import org.json.JSONObject
import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * 設定の見本（testdata/settings）。Rust の kanade-settings が同じ入力から同じ結果を出すことの正本。
 * `props/` の .properties を読んだ結果、`import/` の .json を取り込んだ結果とその後の書き出しを `.expected` に録る。
 * 録り直すときは `:desktop:recordVectors`（ふだんは照らすだけ。記録が無ければ失敗）
 */
class DesktopSettingsGoldenTest {
    private val dir = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, "testdata/settings") }.first { it.isDirectory }
    /** 録り直しは専用のタスク（`./gradlew :desktop:recordVectors`）だけが `kanade.record` を付けて行う */
    private val record = System.getProperty("kanade.record") == "1"

    /** ふだんの試験で KANADE_RECORD が残っていたら失敗（前は見本を書き直して合格していた） */
    private fun noStrayRecord() {
        if (!record) assertTrue(System.getenv("KANADE_RECORD") == null, "KANADE_RECORD が設定されている。録り直しは ./gradlew :desktop:recordVectors で行う")
    }

    private fun esc(s: String) = s.replace("\\", "\\\\").replace("\n", "\\n").replace("\r", "\\r").replace("\t", "\\t")

    private fun dump(s: DesktopSettings): String = buildString {
        fun l(k: String, v: Any) = append(k).append('\t').append(v).append('\n')
        l(DesktopStore.KEY_FULL_WIDTH, s.fullWidthSymbols)
        l(DesktopStore.KEY_LIVE, s.liveConversion)
        l(DesktopStore.KEY_PUNCTUATION, s.punctuation)
        l(DesktopStore.KEY_PAIR_BRACKETS, s.pairBrackets)
        l(DesktopStore.KEY_EMOJI, s.emojiShortcodes)
        l(DesktopStore.KEY_EMOJI_PREFIX, s.emojiPrefix)
        l(DesktopStore.KEY_EMOJI_TWICE, s.emojiPrefixTwice)
        l(DesktopStore.KEY_ZENZ_MODE, s.zenzMode)
        l(DesktopStore.KEY_START_MODE, s.startMode)
        l(DesktopStore.KEY_MAC_SWITCH_KEYS, s.macSwitchKeys)
        l(DesktopStore.KEY_REMOTE_APPS, s.remoteApps)
        l(DesktopStore.KEY_TRIGGERS, s.toggles.map { it.name }.sorted().joinToString(","))
        l(DesktopStore.KEY_KEY_STYLE, s.keyStyle.name)
        l(DesktopStore.KEY_SPOKEN_PUNCT, s.spokenPunctuation)
        l(DesktopStore.KEY_VOICE_SOUNDS, s.voiceSounds)
        l(DesktopStore.KEY_VOICE_COMMANDS, s.voiceCommands)
        l(DesktopStore.KEY_CONTINUOUS_IDLE, s.continuousIdleSeconds)
        l(DesktopStore.KEY_LEARNING, s.learning)
        l(DesktopStore.KEY_LAST_MODE, s.lastJapanese)
        l(DesktopStore.KEY_VOICE_FINAL, s.voiceFinal)
        l(DesktopStore.KEY_UI_LANGUAGE, s.uiLanguage)
        l(DesktopStore.KEY_VOICE_FINAL_EN, s.voiceFinalEn)
        l(DesktopStore.KEY_VOICE_HOLD, s.voiceHoldKeys)
        l(DesktopStore.KEY_VOICE_TOGGLE, s.voiceToggleKey)
        l(DesktopStore.KEY_INPUT_LOG, s.inputLog)
        l(DesktopStore.KEY_INPUT_LOG_DAYS, s.inputLogDays)
        l(DesktopStore.KEY_INPUT_LOG_MAX_MB, s.inputLogMaxMb)
        l(DesktopStore.KEY_INPUT_LOG_LIMITED, s.inputLogLimitedApps)
    }

    private fun check(file: File, actual: String) {
        noStrayRecord()
        if (record) {
            file.writeText(actual)
        } else {
            assertTrue(file.exists(), "記録が無い: ${file.path}（:desktop:recordVectors で録る）")
            assertEquals(file.readText(), actual, file.path)
        }
    }

    @Test
    fun propertiesLoad() {
        val files = File(dir, "props").listFiles { f -> f.name.endsWith(".properties") }!!.sortedBy { it.name }
        assertTrue(files.size >= 15)
        for (f in files) {
            val store = DesktopStore(Files.createTempDirectory("kanade-golden").toFile())
            f.copyTo(store.settingsFile, overwrite = true)
            val out = runCatching { dump(store.loadSettings()) }.getOrElse { "ERROR\n" }
            check(File(f.path.removeSuffix(".properties") + ".expected"), out)
            store.dir.deleteRecursively()
        }
    }

    @Test
    fun androidImport() {
        val files = File(dir, "import").listFiles { f -> f.name.endsWith(".json") && !f.name.endsWith(".export.json") }!!.sortedBy { it.name }
        assertTrue(files.size >= 8)
        for (f in files) {
            val store = DesktopStore(Files.createTempDirectory("kanade-golden").toFile())
            store.ensureFiles()
            val r = runCatching { store.importAndroid(f) }
            val out = buildString {
                append(r.fold({ "result\t${it.settings}\t${it.files}\n" }, { "result\tERROR\n" }))
                append(dump(store.loadSettings()))
                append("file\tuser_dictionary.txt\t").append(esc(store.read(store.userDictionaryFile))).append('\n')
                append("file\tsnippets.txt\t").append(esc(store.read(store.snippetsFile))).append('\n')
                append("bak\tuser_dictionary.txt\t").append(File(store.userDictionaryFile.path + ".bak").exists()).append('\n')
                append("bak\tsnippets.txt\t").append(File(store.snippetsFile.path + ".bak").exists()).append('\n')
            }
            check(File(f.path.removeSuffix(".json") + ".expected"), out)
            if (r.isSuccess) {
                val exp = File(store.dir, "export.json")
                store.exportAndroid(exp)
                val j = JSONObject(exp.readText()).put("exportedAt", 0)
                // キーの順は org.json では決まらないので、並べ直して録る
                check(File(f.path.removeSuffix(".json") + ".export.json"), sorted(j) + "\n")
            }
            store.dir.deleteRecursively()
        }
    }

    private fun sorted(v: Any?, indent: Int = 0): String {
        val pad = "  ".repeat(indent + 1)
        val end = "  ".repeat(indent)
        return when (v) {
            is JSONObject -> if (v.length() == 0) "{}" else v.keySet().sorted().joinToString(",\n", "{\n", "\n$end}") { "$pad${JSONObject.quote(it)}: ${sorted(v.get(it), indent + 1)}" }
            is org.json.JSONArray -> if (v.length() == 0) "[]" else (0 until v.length()).joinToString(",\n", "[\n", "\n$end]") { pad + sorted(v.get(it), indent + 1) }
            is String -> JSONObject.quote(v)
            else -> v.toString()
        }
    }

    /** 設定を保存した文面（コメント付き）が、既定のとき Rust と同じ */
    @Test
    fun savedDefaultText() {
        val store = DesktopStore(Files.createTempDirectory("kanade-golden").toFile())
        store.saveSettings(DesktopSettings(keyStyle = KeyStyle.PC, voiceFinal = "parakeet"))
        check(File(dir, "saved-default.properties.expected"), store.settingsFile.readText())
        store.dir.deleteRecursively()
    }
}
