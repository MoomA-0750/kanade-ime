package dev.mooma.kanade.core.voice

import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Random
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * 音声の部品の見本（testdata/voice。形は docs/GOLDEN.md「音声の部品の見本」）。Rust の kanade-voice が同じ入力から同じ結果を出すことの正本。
 * 録り直すときは `:core:recordVectors`（ふだんは照らすだけ。記録が無ければ失敗）。
 * 見本の行は 1 行 1 件の JSON。実数は Java の `Double.toString`、文字は ASCII 以外を `\uXXXX`（UTF-16 の単位）で書く
 */
class VoiceVectorsTest {
    private val repo = generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "testdata").isDirectory }
    private val dir = File(repo, "testdata/voice")
    /** 録り直しは専用のタスク（`./gradlew :core:recordVectors`）だけが `kanade.record` を付けて行う */
    private val record = System.getProperty("kanade.record") == "1"

    /** ふだんの試験で KANADE_RECORD が残っていたら失敗（前は見本を書き直して合格していた） */
    private fun noStrayRecord() {
        if (!record) assertTrue(System.getenv("KANADE_RECORD") == null, "KANADE_RECORD が設定されている。録り直しは ./gradlew :core:recordVectors で行う")
    }

    // ---- JSON の書き方 ----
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
        is Double -> v.toString()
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
            assertTrue(file.exists(), "見本が無い: ${file.path}（:core:recordVectors で録る）")
            val old = file.readLines().filter { it.isNotEmpty() }
            assertEquals(old.size, lines.size, "$name の行数")
            for ((i, p) in old.zip(lines).withIndex()) assertEquals(p.first, p.second, "$name ${i + 1} 行目")
        }
    }

    private fun wavSample(): FloatArray {
        val b = File(repo, "eval/voice-sample-ja.wav").readBytes()
        val bb = ByteBuffer.wrap(b).order(ByteOrder.LITTLE_ENDIAN)
        assertEquals(16000, bb.getInt(24))
        // RIFF の部品をたどって data を探す
        var at = 12
        while (String(b, at, 4) != "data") at += 8 + bb.getInt(at + 4)
        val n = bb.getInt(at + 4) / 2
        val base = at + 8
        return FloatArray(n) { bb.getShort(base + it * 2) / 32768f }
    }

    /** 音の指定: gen の列。`["wav"]` は eval/voice-sample-ja.wav */
    private fun audio(parts: List<List<Any>>): FloatArray {
        var out = FloatArray(0)
        for (p in parts) out += if (p[0] == "wav") wavSample() else TestSignal.gen(listOf(p))
        return out
    }

    private fun noise(ms: Int, seed: Int) = listOf<Any>("noise", ms, seed)
    private fun tone(ms: Int, peak: Int) = listOf<Any>("tone", ms, peak)

    private val audios: List<Pair<String, List<List<Any>>>> = listOf(
        "silence" to listOf(noise(3000, 1)),
        "one-tone" to listOf(noise(1000, 2), tone(1000, 6000), noise(1500, 3)),
        "two-tones" to listOf(noise(600, 4), tone(800, 6500), noise(1200, 5), tone(900, 9800), noise(1500, 6)),
        "short-gap" to listOf(noise(500, 7), tone(700, 6000), noise(300, 8), tone(700, 6000), noise(1500, 9)),
        "command-like" to listOf(noise(800, 10), tone(600, 8000), noise(900, 11)),
        "long" to listOf(noise(500, 12), tone(3000, 6000), noise(1500, 13)),
        "cough" to listOf(noise(800, 14), tone(100, 9000), noise(800, 15)),
        "quiet-tone" to listOf(noise(500, 16), tone(1000, 600), noise(1500, 17)),
        "no-tail" to listOf(noise(500, 18), tone(1000, 6000)),
        "wav" to listOf(listOf("wav"), noise(1500, 19)),
        "wav-only" to listOf(listOf("wav")),
        "empty" to emptyList(),
    )

    private fun genJson(parts: List<List<Any>>) = parts

    // ---- endpointer ----
    @Test
    fun endpointer() {
        val cases = mutableListOf<Pair<List<Int>, List<Pair<Double, Int>>>>()
        val default = listOf(700, 150, 20_000)
        fun seq(vararg v: Pair<Double, Int>) = v.toList()
        fun rep(n: Int, v: Double, ms: Int = 100) = List(n) { v to ms }
        // VoiceTest の列
        cases += default to (rep(10, 0.002) + rep(1, 0.05) + rep(1, 0.05) + rep(3, 0.002) + rep(1, 0.05) + rep(6, 0.002) + rep(1, 0.002) + rep(2, 0.006))
        cases += listOf(700, 150, 1000) to (rep(5, 0.002) + rep(1, 0.05) + rep(1, 0.05) + rep(10, 0.05))
        // 細かい境目（しきい値 0.01 の上下・雑音の床の追い方）
        cases += default to (rep(5, 0.0) + rep(3, 0.01) + rep(3, 0.0100001) + rep(2, 0.011) + rep(20, 0.0))
        cases += default to (rep(30, 0.02) + rep(3, 0.2) + rep(10, 0.02))
        cases += default to seq(0.2 to 100, 0.2 to 100, 0.0 to 700, 0.0 to 100)
        cases += listOf(700, 150, 20_000) to (rep(4, 0.004, 20) + rep(8, 0.05, 20) + rep(40, 0.001, 20))
        cases += listOf(300, 50, 500) to (rep(3, 0.001, 50) + rep(30, 0.08, 50))
        val rnd = Random(20261201)
        val pool = doubleArrayOf(0.0, 0.001, 0.002, 0.006, 0.009, 0.01, 0.011, 0.03, 0.05, 0.2, 1.0)
        val mss = intArrayOf(20, 50, 100, 100, 100, 200)
        val cfgs = listOf(default, listOf(700, 150, 1000), listOf(300, 50, 500), listOf(1000, 300, 20_000))
        repeat(40) { n ->
            cases += cfgs[n % cfgs.size] to List(60 + rnd.nextInt(60)) { pool[rnd.nextInt(pool.size)] to mss[rnd.nextInt(mss.size)] }
        }
        val lines = cases.map { (cfg, input) ->
            val e = VoiceEndpointer(cfg[0], cfg[1], cfg[2])
            val out = StringBuilder()
            val speech = StringBuilder()
            for ((rms, ms) in input) {
                out.append(when (e.feed(rms, ms)) { VoiceEndpointer.Event.START -> 'S'; VoiceEndpointer.Event.END -> 'E'; null -> '.' })
                speech.append(if (e.inSpeech) '1' else '0')
            }
            obj("cfg" to cfg, "in" to input.map { listOf(it.first, it.second) }, "out" to out.toString(), "speech" to speech.toString())
        }
        check("endpointer.jsonl", lines)
    }

    // ---- segmenter ----
    @Test
    fun segmenter() {
        val lines = mutableListOf<String>()
        val configs = mutableListOf<Triple<String, Int, Long>>() // 音の名前・塊の大きさ・idleMs
        for ((name, _) in audios) {
            for (chunk in listOf(1600, 160)) for (idle in listOf(0L, 1000L, 30_000L)) configs += Triple(name, chunk, idle)
        }
        // 7 サンプルずつは短い音だけ（記録が大きくならないように）
        for (name in listOf("cough", "empty")) configs += Triple(name, 7, 1000L)
        for ((name, chunk, idle) in configs) {
            val parts = audios.first { it.first == name }.second
            val pcm = audio(parts)
            val seg = ContinuousSegmenter(16_000, idle)
            val events = mutableListOf<List<Any>>()
            val buffered = mutableListOf<Int>()
            var fed = 0
            var at = 0
            while (at < pcm.size) {
                val end = minOf(pcm.size, at + chunk)
                for (ev in seg.feed(pcm.copyOfRange(at, end))) {
                    events += when (ev) {
                        ContinuousSegmenter.Event.Start -> listOf<Any>("start", end)
                        is ContinuousSegmenter.Event.Segment -> listOf<Any>("seg", end, ev.pcm.size, TestSignal.fnv(ev.pcm))
                        ContinuousSegmenter.Event.Idle -> listOf<Any>("idle", end)
                    }
                }
                buffered += seg.bufferedSamples()
                fed += end - at
                at = end
            }
            val flushed = seg.flush()
            lines += obj(
                "audio" to name, "gen" to genJson(parts.map { it.map { x -> x } }), "chunk" to chunk, "idleMs" to idle,
                "events" to events, "buffered" to buffered, "flush" to flushed?.let { listOf(it.size, TestSignal.fnv(it)) },
            )
        }
        check("segmenter.jsonl", lines)
    }

    // ---- pauses ----
    @Test
    fun pauses() {
        val lines = mutableListOf<String>()
        for ((name, parts) in audios) {
            val pcm = audio(parts)
            for ((pause, speech) in listOf(600 to 250, 600 to 120, 300 to 120, 100 to 60, 1000 to 250)) {
                val spans = PauseSplitter.split(pcm, 16_000, pause, speech)
                lines += obj(
                    "audio" to name, "gen" to parts, "minPauseMs" to pause, "minSpeechMs" to speech,
                    "spans" to spans.map { listOf(it.start, it.end) },
                )
            }
            lines += obj("audio" to name, "gen" to parts, "candidate" to VoiceCommand.isCandidate(pcm, 16_000))
        }
        check("pauses.jsonl", lines)
    }

    // ---- 文の変換 ----
    @Test
    fun commands() {
        val texts = mutableListOf<String>()
        for (c in VoiceCommand.entries) for (w in c.words) {
            texts += w
            texts += "$w。"
            texts += "、$w、"
            texts += "${w}ください"
            texts += "${w}お願いします"
            texts += "「$w」 "
            texts += "${w}です"
            texts += "えーと$w"
        }
        texts += listOf("", "。", "ください", "お願いします", "送信してください下さい", "あ".repeat(12), "あ".repeat(13), "送信して" + "ください".repeat(3), "今日は送信してください", "送信してお願いします。", "　送　信　", "STOP", "ストップ!")
        check("commands.jsonl", texts.map { obj("in" to it, "out" to VoiceCommand.match(it)?.name) })
    }

    private fun fragments(table: String) = SpokenPunctuation.parse(table).map { it.first.removePrefix("|") } +
        listOf("今日は晴れ", "です", "ます", "でした", "ね", "よ", "。", "、", "，", ".", ",", "？", "！", "?", "!", " ", "　", "100", "９", "日本", "丸い月", "てんぷら", "かっこいい車", "かっこよく", "点数", "あ", "🚀", "\n")

    @Test
    fun spoken() {
        val rnd = Random(20261202)
        val lines = mutableListOf<String>()
        val defaultText = SpokenPunctuation.DEFAULT_TEXT
        val custom = "ばなな 🍌\n|ぱ P\n# コメント\nあいう \\n\n"
        val frags = fragments(defaultText)
        val customFrags = fragments(custom) + listOf("ばななぱ", "ぱぱ", "あいうえお")
        // VoiceTest の例
        val fixed = listOf(
            "今日は晴れ句点", "今日は晴れ、句点。明日は雨読点", "はい改行いいえ", "かぎかっここんにちはかぎかっことじと言った", "本当はてなマーク", "括弧注括弧閉じ", "かっこいい車", "今日は晴れです。",
            "今日は晴れですまる。明日は雨", "今日は晴れですまる", "丸い月", "100点。", "てんぷら", "今日は晴れですてん", "今日は晴れです九点", "",
        )
        for (t in fixed) for (auto in listOf(true, false)) lines += obj("table" to "default", "text" to t, "auto" to auto, "out" to SpokenPunctuation.DEFAULT.apply(t, auto))
        repeat(150) {
            val t = (0 until 2 + rnd.nextInt(5)).joinToString("") { frags[rnd.nextInt(frags.size)] }
            val auto = rnd.nextBoolean()
            lines += obj("table" to "default", "text" to t, "auto" to auto, "out" to SpokenPunctuation.DEFAULT.apply(t, auto))
        }
        val table = SpokenPunctuation(SpokenPunctuation.parse(custom))
        repeat(40) {
            val t = (0 until 2 + rnd.nextInt(4)).joinToString("") { customFrags[rnd.nextInt(customFrags.size)] }
            val auto = rnd.nextBoolean()
            lines += obj("table" to custom, "text" to t, "auto" to auto, "out" to table.apply(t, auto))
        }
        check("spoken.jsonl", lines)
    }

    @Test
    fun fillers() {
        val rnd = Random(20261203)
        val frags = listOf("えーっと", "えーと", "ええと", "えっと", "あのー", "あのぉ", "うーんと", "うーん", "エーット", "エート", "アノー", "ウーン", "えー", "エー", "んー", "えと", "エト",
            "あの人", "ええ", "はい", "今日は", "天気が", "、", "。", " ", "　", ",", "!", "？", "\n", "あの", "えええ", "ー")
        val texts = frags + List(150) { (0 until 1 + rnd.nextInt(6)).joinToString("") { frags[rnd.nextInt(frags.size)] } }
        check("fillers.jsonl", texts.map { obj("in" to it, "out" to Fillers.remove(it)) })
    }

    // ---- 効果音 ----
    @Test
    fun earcons() {
        noStrayRecord()
        for (kind in VoiceEarcon.Kind.entries) {
            val pcm = VoiceEarcon.pcm(kind)
            val bytes = ByteBuffer.allocate(pcm.size * 2).order(ByteOrder.LITTLE_ENDIAN).also { b -> pcm.forEach { b.putShort(it) } }.array()
            val file = File(dir, "earcon-${kind.name.lowercase()}.s16")
            if (record) {
                dir.mkdirs()
                file.writeBytes(bytes)
            } else {
                assertTrue(file.exists(), "見本が無い: ${file.path}（:core:recordVectors で録る）")
                // Java の Math.sin と Rust の libm はビットまで同じとは限らないので、全標本の差が 1 以内で合格にする（Rust 側）。Kotlin は自分の出力が同じ（再現）ことを確かめる
                assertTrue(file.readBytes().contentEquals(bytes), "${file.name} が変わった")
            }
        }
    }

    // ---- 音の作り方 ----
    @Test
    fun testSignalIsStable() {
        val lines = listOf(
            obj("gen" to listOf(noise(10, 1)), "len" to 160, "fnv" to TestSignal.fnv(TestSignal.noise(10, 1)), "first" to TestSignal.noise(10, 1).take(4).map { (it * 32768f).toInt() }),
            obj("gen" to listOf(tone(10, 6000)), "len" to 160, "fnv" to TestSignal.fnv(TestSignal.tone(10, 6000)), "first" to TestSignal.tone(10, 6000).take(80).map { (it * 32768f).toInt() }),
            obj("gen" to listOf(noise(1000, 7), tone(500, 32767)), "len" to 24000, "fnv" to TestSignal.fnv(audio(listOf(noise(1000, 7), tone(500, 32767)))), "first" to emptyList<Int>()),
            obj("wav" to "eval/voice-sample-ja.wav", "len" to wavSample().size, "fnv" to TestSignal.fnv(wavSample())),
        )
        check("signal.jsonl", lines)
    }
}
