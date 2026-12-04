package dev.mooma.kanade.desktop

import org.json.JSONObject
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** resources/strings/engine の en.json と ja.json の鍵・差し込みの名前がそろっている（Rust の kanade-strings の keys_match と同じ） */
class UiStringsTest {
    private fun names(v: Any): Set<String> = when (v) {
        is String -> Regex("\\{([^}]*)\\}").findAll(v).map { it.groupValues[1] }.toSet()
        is JSONObject -> v.keySet().flatMap { names(v.getString(it)) }.toSet()
        else -> error("文でも形の組でもない: $v")
    }

    @Test
    fun keysMatch() {
        assertEquals(Ui.en.keySet(), Ui.ja.keySet(), "鍵が違う")
        for (k in Ui.en.keySet()) {
            val e = Ui.en.get(k)
            val j = Ui.ja.get(k)
            assertEquals(names(e), names(j), "差し込みの名前が違う: $k")
            assertEquals(e is JSONObject, j is JSONObject, "数の形の有無が違う: $k")
            if (e is JSONObject && j is JSONObject) {
                assertTrue(e.has("one") && e.has("other"), "英語に one・other が無い: $k")
                assertTrue(j.has("other"), "日本語に other が無い: $k")
                assertTrue("count" in names(e), "数の形なのに count が無い: $k")
            }
        }
    }

    @Test
    fun pluralAndArgs() {
        assertEquals("Deleted the input log (1 day)", Ui.text(true, "admin.input_log_deleted", "count" to 1))
        assertEquals("Deleted the input log (3 days)", Ui.text(true, "admin.input_log_deleted", "count" to 3))
        assertEquals("入力の記録を削除しました（1 日分）", Ui.text(false, "admin.input_log_deleted", "count" to 1))
        assertEquals("Exported to /a b", Ui.text(true, "admin.export_done", "path" to "/a b"))
        assertEquals("🎤 聞いています", Ui.text(false, "voice.listening"))
    }

    @Test
    fun displayLanguageFollowsKanadeLangThenTheJvm() {
        // Mac の入力ソース・fcitx5 のアドオンは画面と同じ言語を KANADE_LANG で渡す
        kotlin.test.assertEquals("ja", Ui.displayLanguage(env = { if (it == "KANADE_LANG") "ja" else null }, jvm = "en"))
        kotlin.test.assertEquals("en", Ui.displayLanguage(env = { if (it == "KANADE_LANG") "en_US.UTF-8" else null }, jvm = "ja"))
        kotlin.test.assertEquals("ja", Ui.displayLanguage(env = { null }, jvm = "ja"))
        kotlin.test.assertEquals("fr", Ui.displayLanguage(env = { if (it == "KANADE_LANG") " " else null }, jvm = "fr"))
    }
}
