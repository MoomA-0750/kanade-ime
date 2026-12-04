package dev.mooma.kanade.desktop

import org.json.JSONObject
import java.util.Locale

/**
 * 画面に出す文言（resources/strings/engine の en.json・ja.json。Rust の kanade-strings と同じ資源）と表示の言語。
 * 表示の言語は OS の表示言語に従う（日本語なら日本語、ほかは英語）。設定の ui_language は互換のため読み書きするが、表示には使わない。
 * 値は文か、数で形を変える {"one": …, "other": …}（差し込みの count で選ぶ）。差し込みは名前付き（{path} など）
 */
object Ui {
    @Volatile var english: Boolean = isEnglishFor(displayLanguage())

    /**
     * 表示言語の言語コード。Rust の kanade_strings::display_language と同じく、まず環境変数 KANADE_LANG（Mac の入力ソースが
     * 画面と同じ言語を入れて渡す）を見て、無ければ JVM の表示ロケール（Windows は OS の表示言語、Linux は LANG など）
     */
    fun displayLanguage(env: (String) -> String? = System::getenv, jvm: String = Locale.getDefault(Locale.Category.DISPLAY).language): String =
        env("KANADE_LANG")?.takeIf { it.isNotBlank() }?.takeWhile { it.isLetter() }?.lowercase() ?: jvm

    fun isEnglishFor(displayLanguage: String): Boolean = displayLanguage != "ja"

    val en: JSONObject by lazy { load("en") }
    val ja: JSONObject by lazy { load("ja") }

    private fun load(lang: String): JSONObject {
        val stream = Ui::class.java.getResourceAsStream("/strings/engine/$lang.json") ?: error("strings/engine/$lang.json が無い")
        return stream.use { JSONObject(it.readBytes().toString(Charsets.UTF_8)) }
    }

    /** 今の表示の言語の文 */
    fun t(key: String, vararg args: Pair<String, Any>): String = text(english, key, *args)

    /** 指定の言語の文。鍵が無ければ鍵そのもの（試験 UiStringsTest で抜けを見る） */
    fun text(english: Boolean, key: String, vararg args: Pair<String, Any>): String {
        val table = if (english) en else ja
        val template = when (val v = table.opt(key)) {
            is String -> v
            is JSONObject -> {
                val n = args.firstOrNull { it.first == "count" }?.second?.toString()?.toLongOrNull()
                val form = if (english && n == 1L) "one" else "other"
                v.optString(form, null) ?: v.optString("other", key)
            }
            else -> key
        }
        return args.fold(template) { s, (name, value) -> s.replace("{$name}", value.toString()) }
    }
}
