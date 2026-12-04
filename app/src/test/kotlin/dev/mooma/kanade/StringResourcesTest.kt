package dev.mooma.kanade

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import org.w3c.dom.Element

/**
 * SPEC 1-3: 画面の文言は英語（values）と日本語（values-ja）の両方にある。
 * 鍵の抜けと、%1$s などの差し込みの食い違いを見る（翻訳しない文言は translatable="false"）
 */
class StringResourcesTest {
    private val res = listOf(File("src/main/res"), File("app/src/main/res")).first { it.isDirectory }

    /** 鍵 → 差し込みの集合（plurals は全部の item を合わせる） */
    private fun load(dir: String): Map<String, Set<String>> {
        val out = HashMap<String, MutableSet<String>>()
        val files = File(res, dir).listFiles { f -> f.name.startsWith("strings") && f.name.endsWith(".xml") }.orEmpty()
        for (f in files) {
            val doc = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(f)
            for (tag in listOf("string", "plurals")) {
                val nodes = doc.getElementsByTagName(tag)
                for (i in 0 until nodes.length) {
                    val e = nodes.item(i) as Element
                    if (e.getAttribute("translatable") == "false") continue
                    val key = "$tag:${e.getAttribute("name")}"
                    out.getOrPut(key) { HashSet() } += ARG.findAll(e.textContent).map { it.value }
                }
            }
        }
        return out
    }

    @Test
    fun englishAndJapaneseHaveTheSameKeysAndArguments() {
        val en = load("values")
        val ja = load("values-ja")
        assertTrue(en.size > 300, "values の文言が読めていない（${en.size}）")
        assertEquals(emptySet(), en.keys - ja.keys, "日本語の訳が無い鍵")
        assertEquals(emptySet(), ja.keys - en.keys, "英語に無い鍵")
        val mismatched = en.keys.filter { en[it] != ja[it] }.map { "$it en=${en[it]} ja=${ja[it]}" }
        assertEquals(emptyList(), mismatched, "差し込みが食い違う")
    }

    private companion object {
        val ARG = Regex("%\\d+\\$[sd]")
    }
}
