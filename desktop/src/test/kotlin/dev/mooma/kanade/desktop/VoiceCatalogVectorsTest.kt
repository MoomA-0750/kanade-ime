package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.voice.TestSignal
import dev.mooma.kanade.whisper.WhisperModel
import java.io.File
import java.util.Random
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * 音声のモデルまわりの見本（testdata/voice の `tidy.jsonl`・`silent.jsonl`・`catalog.jsonl`。形は docs/GOLDEN.md）。
 * Rust の kanade-voice の `catalog`（`tidy`・`is_silent`・幻聴の表・モデルの一覧）が同じ結果を出すことの正本。
 * 録り直すときは `:desktop:recordVectors`
 */
class VoiceCatalogVectorsTest {
    private val dir = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, "testdata/voice") }.first { it.parentFile.isDirectory }
    /** 録り直しは専用のタスク（`./gradlew :desktop:recordVectors`）だけが `kanade.record` を付けて行う */
    private val record = System.getProperty("kanade.record") == "1"

    /** ふだんの試験で KANADE_RECORD が残っていたら失敗（前は見本を書き直して合格していた） */
    private fun noStrayRecord() {
        if (!record) assertTrue(System.getenv("KANADE_RECORD") == null, "KANADE_RECORD が設定されている。録り直しは ./gradlew :desktop:recordVectors で行う")
    }

    private fun q(s: String) = buildString {
        append('"')
        for (c in s) when {
            c == '"' -> append("\\\"")
            c == '\\' -> append("\\\\")
            c.code < 0x20 || c.code > 0x7e -> append("\\u%04x".format(c.code))
            else -> append(c)
        }
        append('"')
    }

    private fun j(v: Any?): String = when (v) {
        null -> "null"
        is String -> q(v)
        is Boolean, is Int, is Long -> v.toString()
        is List<*> -> v.joinToString(",", "[", "]") { j(it) }
        else -> error("書けない: $v")
    }

    private fun obj(vararg kv: Pair<String, Any?>) = kv.joinToString(",", "{", "}") { "${q(it.first)}:${j(it.second)}" }

    private fun check(name: String, lines: List<String>) {
        noStrayRecord()
        val file = File(dir, name)
        val text = lines.joinToString("\n", postfix = "\n")
        if (record) {
            dir.mkdirs()
            file.writeText(text)
        } else {
            assertTrue(file.exists(), "見本が無い: ${file.path}（:desktop:recordVectors で録る）")
            val old = file.readLines().filter { it.isNotEmpty() }
            assertEquals(old.size, lines.size, "$name の行数")
            for ((i, p) in old.zip(lines).withIndex()) assertEquals(p.first, p.second, "$name ${i + 1} 行目")
        }
    }

    @Test
    fun tidy() {
        val rnd = Random(20261204)
        val frags = listOf("今日は", "晴れ", "です", " ", "  ", "　", "hello", "world", "OK", "?", "!", "？", "！", "。", "、", "a", "1", "あ", "ア", "漢字", "\t", "\n", "e-mail", "A B", "日本 語")
        val texts = frags + List(200) { (0 until 1 + rnd.nextInt(7)).joinToString("") { frags[rnd.nextInt(frags.size)] } } +
            listOf("", " ", "  hello  world  ", "こんにちは ? はい ! hello ? yes !", "a ? b", "あ ?", "? あ", "日本語 の 文 です ?")
        check("tidy.jsonl", texts.map { obj("in" to it, "out" to SherpaFinal.tidy(it)) })
    }

    @Test
    fun silentAndHallucination() {
        val lines = mutableListOf<String>()
        fun add(name: String, pcm: FloatArray) { lines += obj("name" to name, "len" to pcm.size, "fnv" to TestSignal.fnv(pcm), "silent" to WhisperModel.isSilent(pcm)) }
        add("empty", FloatArray(0))
        add("zeros", FloatArray(1600))
        for (seed in listOf(1, 2, 3)) add("noise-$seed", TestSignal.noise(500, seed))
        for (peak in listOf(50, 100, 150, 200, 300, 400, 600, 650, 655, 656, 700, 1000, 6000, 32767)) add("tone-$peak", TestSignal.tone(500, peak))
        add("noise-then-tone", TestSignal.noise(1000, 4) + TestSignal.tone(100, 700) + TestSignal.noise(1000, 5))
        add("one-spike", FloatArray(16000).also { it[8000] = 0.5f })
        add("peak-just-below", FloatArray(16000) { if (it % 2 == 0) 0.0199f else 0.0f })
        add("peak-at", FloatArray(16000).also { it[0] = 0.02f })
        add("flat-rms", FloatArray(16000) { 0.003f })
        add("flat-below", FloatArray(16000) { 0.0029f })
        val halluc = WhisperModel.HALLUCINATIONS.toList().sorted()
        val texts = halluc + halluc.map { "$it。" } + halluc.map { "$it!!" } + halluc.map { "$it！。" } + halluc.map { "$it." } +
            listOf("", "。", "ありがとうございました。今日は", "今日はありがとうございました", "ありがとうございました!", "thank you for watching", "Thank you for watching.")
        // 「捨てるか」は WhisperModel.transcribe の決まり（trim した文が空、または末尾の 。 . ! ！ を外した文が表にあれば捨てる）
        for (t in texts) lines += obj("text" to t, "drop" to !(t.trim().let { it.isNotEmpty() && it.trimEnd('。', '.', '!', '！') !in WhisperModel.HALLUCINATIONS }))
        check("silent.jsonl", lines)
    }

    @Test
    fun catalog() {
        val lines = mutableListOf<String>()
        for (m in VoiceFinal.entries) {
            lines += obj("id" to m.id, "path" to m.path, "files" to m.files, "kind" to m.kind.name, "english" to m.english, "japanese" to m.japanese)
        }
        for (id in listOf("parakeet", "reazon", "sensevoice", "whisper-small", "whisper-kotoba", "whisper-turbo", "parakeet-en", "", "unknown")) {
            lines += obj("of" to id, "out" to VoiceFinal.of(id).id, "english" to VoiceFinal.english(id).id)
        }
        check("catalog.jsonl", lines)
    }
}
