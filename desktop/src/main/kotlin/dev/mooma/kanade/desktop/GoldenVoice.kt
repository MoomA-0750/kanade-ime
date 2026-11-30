package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.voice.TestSignal
import dev.mooma.kanade.core.voice.VoiceEarcon
import org.json.JSONArray
import org.json.JSONObject

/**
 * 共通試験の音声の場面（`host-voice.jsonl`。形は docs/GOLDEN.md「音声の場面」、設計は docs/RUST-PHASE3B-DESIGN.md 4.2）。
 * 偽の VoiceService・Scheduler は答えをすぐ返さず、場面の op（`recognized`・`holdText`・`advance`）が後から届ける。
 * 偽物は自分で通し番号を数えて `svc` に書く（VoiceSession の内部の番号は使わない）
 */
object GoldenVoice {
    /** 場面の `voice` 欄。[ui] は画面の文の言語（ja・en）。認識の言語とは別 */
    data class Spec(val ui: String = "ja", val commands: Boolean = true, val idleSeconds: Int = 60) {
        fun toJson(): JSONObject = JSONObject().put("ui", ui).put("commands", commands).put("idleSeconds", idleSeconds)

        companion object {
            fun parse(j: JSONObject) = Spec(j.getString("ui"), j.getBoolean("commands"), j.getInt("idleSeconds"))
        }
    }

    /** 場面のステップの音声の op */
    data class Op(
        val kind: String, val gen: List<List<Any>> = emptyList(), val chunk: Int = 1600, val rec: Int? = null,
        val text: String? = null, val seq: Int = 0, val stop: Int = 0, val ok: Boolean = true,
    ) {
        fun put(o: JSONObject) {
            o.put("op", kind)
            when (kind) {
                "audio" -> {
                    o.put("gen", JSONArray(gen.map { JSONArray(it) })).put("chunk", chunk)
                    rec?.let { o.put("rec", it) }
                }
                "partial" -> {
                    o.put("text", text)
                    rec?.let { o.put("rec", it) }
                }
                "recognized" -> o.put("seq", seq).put("text", text ?: JSONObject.NULL)
                "holdText" -> o.put("stop", stop).put("text", text ?: JSONObject.NULL)
                "mic" -> o.put("ok", ok)
                "advance" -> {}
                else -> error("知らない音声の op: $kind")
            }
        }

        companion object {
            private val KINDS = setOf("audio", "partial", "recognized", "holdText", "advance", "mic")
            fun isVoice(op: String) = op in KINDS

            fun parse(s: JSONObject): Op {
                val text = if (s.has("text") && !s.isNull("text")) s.getString("text") else null
                return when (val kind = s.getString("op")) {
                    "audio" -> Op(kind, s.getJSONArray("gen").let { a -> (0 until a.length()).map { i -> a.getJSONArray(i).let { p -> (0 until p.length()).map { p.get(it) } } } },
                        s.getInt("chunk"), if (s.has("rec")) s.getInt("rec") else null)
                    "partial" -> Op(kind, text = text, rec = if (s.has("rec")) s.getInt("rec") else null)
                    "recognized" -> Op(kind, seq = s.getInt("seq"), text = text)
                    "holdText" -> Op(kind, stop = s.getInt("stop"), text = text)
                    "mic" -> Op(kind, ok = s.getBoolean("ok"))
                    "advance" -> Op(kind)
                    else -> error("知らない音声の op: $kind")
                }
            }
        }
    }

    private class Rec(val onPartial: (String) -> Unit, val onAudio: ((FloatArray) -> Unit)?)
    private class Timer(val id: Int, val due: Long, val block: () -> Unit)

    /** 偽の録音・認識と、偽の予約。呼ばれた順に [svc] に文を書く */
    internal class Fake(private val spec: Spec, private val now: () -> Long) : VoiceService {
        val svc = mutableListOf<String>()
        val earcons = mutableListOf<String>()
        private var micOk = true
        private var startCount = 0
        private var lastStart = 0
        private val recs = HashMap<Int, Rec>()
        private val holds = HashMap<Int, (String?) -> Unit>()
        private var recognizeCount = 0
        private val waiting = HashMap<Int, (String?) -> Unit>()
        private var scheduleCount = 0
        private val timers = mutableListOf<Timer>()

        /** 1 ステップの始め */
        fun begin() {
            svc.clear()
            earcons.clear()
        }

        private fun lang(english: Boolean) = if (english) "en" else "ja"

        override fun start(english: Boolean, onPartial: (String) -> Unit, onAudio: ((FloatArray) -> Unit)?): Boolean {
            val k = ++startCount
            lastStart = k
            if (!micOk) {
                svc += "start ${lang(english)} #$k fail"
                return false
            }
            svc += "start ${lang(english)} #$k"
            recs[k] = Rec(onPartial, onAudio)
            return true
        }

        override fun stop(onText: (String?) -> Unit) {
            svc += "stop #$lastStart"
            holds[lastStart] = onText
        }

        override fun cancel() {
            svc += "cancel"
        }

        override fun halt() {
            svc += "halt"
        }

        override fun trim(keepSamples: Int) {
            svc += "trim $keepSamples"
        }

        override fun recognize(pcm: FloatArray, english: Boolean, onText: (String?) -> Unit) {
            val n = recognizeCount++
            svc += "recognize #$n ${lang(english)} ${pcm.size} fnv=${TestSignal.fnv(pcm)}"
            waiting[n] = onText
        }

        override fun modelName(english: Boolean) = "fake-${lang(english)}"

        fun schedule(ms: Long, block: () -> Unit): () -> Unit {
            val m = ++scheduleCount
            svc += "schedule $ms #$m"
            timers += Timer(m, now() + ms, block)
            return {
                if (timers.removeAll { it.id == m }) svc += "unschedule #$m"
            }
        }

        fun apply(op: Op) {
            when (op.kind) {
                "audio" -> {
                    val target = recs[op.rec ?: lastStart] ?: return
                    val pcm = TestSignal.gen(op.gen)
                    var at = 0
                    while (at < pcm.size) {
                        val end = minOf(pcm.size, at + op.chunk)
                        target.onAudio?.invoke(pcm.copyOfRange(at, end))
                        at = end
                    }
                }
                "partial" -> recs[op.rec ?: lastStart]?.onPartial?.invoke(op.text!!)
                "recognized" -> (waiting.remove(op.seq) ?: error("出していない（または答えた）認識: #${op.seq}")).invoke(op.text)
                "holdText" -> (holds.remove(op.stop) ?: error("出していない（または答えた）stop: #${op.stop}")).invoke(op.text)
                "mic" -> micOk = op.ok
                "advance" -> while (true) {
                    val t = timers.filter { it.due <= now() }.minWithOrNull(compareBy<Timer>({ it.due }, { it.id })) ?: break
                    timers.remove(t)
                    t.block()
                }
            }
        }
    }


    // ---- 場面 ----

    private fun n(ms: Int, seed: Int) = listOf<Any>("noise", ms, seed)
    private fun t(ms: Int, peak: Int = 6000) = listOf<Any>("tone", ms, peak)

    /** 前後に間を置いた、ひと区切りの話（認識の文は場面の `recognized` が決める） */
    private fun utt(seed: Int, ms: Int = 1000, peak: Int = 6000) = listOf(n(500, seed), t(ms, peak), n(1000, seed + 1))

    private val NEW = "{Ctrl+Space}"

    private fun scene(id: String, spec: String, note: String, v: Spec = Spec(), record: Boolean = false, block: GoldenHost.Builder.() -> Unit): Golden.Scene =
        GoldenHost.Builder(id, spec, note, record = record, voice = v).apply(block).build()

    private fun GoldenHost.Builder.pre(kind: String = "fcitx5", client: Int = 1) = prelude(client, kind)

    /** 短く押して離す（聞き続けるモードに入る・終える） */
    private fun GoldenHost.Builder.tap(client: Int = 1) {
        send(Protocol.encode("voice", "down", "ja"), client = client)
        later(100)
        send(Protocol.encode("voice", "up"), client = client)
    }

    /** 長く押して離す前まで（400ms 待って長押しの合図を起こす） */
    private fun GoldenHost.Builder.holdDown(client: Int = 1) {
        send(Protocol.encode("voice", "down", "ja"), client = client)
        advance(400)
    }

    private fun GoldenHost.Builder.f12(down: Boolean, repeat: Boolean = false, client: Int = 1) =
        raw("key", down, VK.F12, 0, 0, repeat = if (down) repeat else null, client = client)

    private fun GoldenHost.Builder.esc(down: Boolean, client: Int = 1) = raw("key", down, VK.ESCAPE, 0x1B, 0, client = client)

    fun scenes(): List<Golden.Scene> = buildList {
        add(scene("voice-tap-listens", "8-3", "短く押すと聞き続けるモード。区切りごとに入り、もう一度押すと終わる") {
            pre(); tap()
            audio(n(1000, 1).let { listOf(it) } + utt(2))
            recognized(0, "こんにちは。")
            audio(utt(4))
            recognized(1, "元気です。")
            tap()
        })
        add(scene("voice-stop-while-speaking", "8-3", "話している途中で終えると、そこまでを文字にして入れる") {
            pre(); tap()
            audio(listOf(n(500, 5), t(800)))
            tap()
            recognized(0, "こんにちは。")
        })
        add(scene("voice-hold", "8-3", "長押しは押している間だけ録音して、離したらまとめて文字にする") {
            pre()
            holdDown()
            partial("こん")
            send(Protocol.encode("voice", "up"))
            holdText(1, "長押しの文。")
        })
        add(scene("voice-hold-empty", "8-3", "長押しの結果が空なら、下がる 2 音") {
            pre()
            holdDown()
            send(Protocol.encode("voice", "up"))
            holdText(1, null)
        })
        add(scene("voice-windows-keys", "8-3", "Windows: F12 と Esc。離しもエンジンが取る", Spec()) {
            pre("windows")
            f12(true); later(100); f12(false)
            audio(utt(6))
            recognized(0, "こんにちは。")
            audio(listOf(n(500, 7), t(800)))
            esc(true); esc(false)
            f12(true); advance(400); f12(false)
            holdText(2, "長押しの文。")
            f12(true, repeat = true)
        })
        add(scene("voice-windows-esc-up", "8-3", "Windows: 録音を取り消した Esc は、離しもアプリへ渡さない") {
            pre("windows")
            f12(true); later(100); f12(false)
            esc(true); esc(false)
            esc(true); esc(false)
        })
        add(scene("voice-order", "8-11", "後の区切りが先に認識できても、話した順に入る") {
            pre(); tap()
            audio(utt(8) + utt(10))
            recognized(1, "元気です。")
            recognized(0, "こんにちは。")
        })
        add(scene("voice-blur-drops", "8-11", "入力欄が替わったら終えて、遅れて届いた結果は入れない") {
            pre(); tap()
            audio(utt(12))
            send(Protocol.encode("voice", "blur"))
            recognized(0, "こんにちは。")
            tap()
            send(Protocol.encode("focus", 1))
        })
        add(scene("voice-blur-after-stop", "8-11", "終えた直後に入力欄を移ったら、まだ届いていない区切りの結果は新しい欄に入れない") {
            pre(); tap()
            audio(listOf(n(500, 13), t(800)))
            tap()
            send(Protocol.encode("voice", "blur"))
            recognized(0, "こんにちは。")
        })
        add(scene("voice-wait-typing", "8-13", "Kanade で打っている途中は、入る文を待たせる") {
            pre(); keys(NEW); tap(); keys("ka")
            audio(utt(14))
            recognized(0, "こんにちは。")
            keys("{Enter}")
        })
        add(scene("voice-pending-order", "8-13", "待たせた文より後の区切りが先に入らない。reset のときも待たせた文を入れる") {
            pre(); keys(NEW); tap(); keys("ka")
            audio(utt(15))
            recognized(0, "こんにちは。")
            send(Protocol.encode("reset"))
            audio(utt(17))
            recognized(1, "元気です。")
        })
        for ((name, line) in listOf<Pair<String, (GoldenHost.Builder) -> Unit>>(
            "commitall" to { b -> b.send(Protocol.encode("commitall", 900)) },
            "select" to { b -> b.send(Protocol.encode("select", 0)) },
            "mode" to { b -> b.send(Protocol.encode("mode", 0)) },
            "key" to { b -> b.keys("{Enter}") },
        )) {
            add(scene("voice-pending-$name", "8-13", "待たせた文は $name の返事で入れる") {
                pre(); keys(NEW); tap(); keys("kaki")
                audio(utt(19))
                recognized(0, "こんにちは。")
                line(this)
            })
        }
        add(scene("voice-escape-typing", "8-13", "打っている途中の Esc は入力中の文字の取り消しに使い、聞き続けるモードは続ける。待たせた文も入る") {
            pre(); keys(NEW); tap(); keys("ka")
            audio(utt(21))
            recognized(0, "こんにちは。")
            send(Protocol.encode("voice", "cancel"))
            send(Protocol.encode("voice", "cancel"))
        })
        add(scene("voice-commands", "8-15", "声のコマンド（送る・取り消す・全部消す・止める）。短い区切りだけ") {
            pre(); tap()
            audio(utt(23) + utt(25, 600, 8000))
            recognized(0, "こんにちは。")
            recognized(1, "送って")
            audio(utt(27) + utt(29, 600, 8000))
            recognized(2, "元気です。")
            recognized(3, "取り消して")
            audio(utt(31, 600, 8000))
            recognized(4, "全部消して")
            audio(utt(33, 600, 8000))
            recognized(5, "止めて")
        })
        add(scene("voice-command-or-text", "8-15", "同じ答え「送って」: 短い区切りはコマンド、2 秒を超える区切りは文") {
            pre(); tap()
            audio(utt(35, 600, 8000))
            recognized(0, "送って")
            audio(utt(37, 2500, 8000))
            recognized(1, "送って")
        })
        add(scene("voice-commands-off", "8-15", "声のコマンドを切ると、「送って」も文", Spec(commands = false)) {
            pre(); tap()
            audio(utt(39, 600, 8000))
            recognized(0, "送って")
        })
        add(scene("voice-idle-stops", "8-13", "話さないまま 30 秒で終える", Spec(idleSeconds = 30)) {
            pre(); tap()
            audio(listOf(n(29_000, 41)))
            audio(listOf(n(2_000, 42)))
        })
        add(scene("voice-idle-never", "8-13", "idleSeconds が 0 なら終えない", Spec(idleSeconds = 0)) {
            pre(); tap()
            audio(listOf(n(200_000, 43)), chunk = 16000)
        })
        add(scene("voice-toggle", "8-15", "押すたびに始める・終えるキー") {
            pre()
            send(Protocol.encode("voice", "toggle", "ja"))
            audio(utt(45))
            send(Protocol.encode("voice", "toggle", "ja"))
            recognized(0, "こんにちは。")
        })
        add(scene("voice-mic-fails-typing", "8-3", "マイクが開けなくても、打っている途中の文字は確定する。フロントへは off を知らせる") {
            pre(); mic(false); keys(NEW + "ka")
            send(Protocol.encode("voice", "down", "ja"))
            send(Protocol.encode("voice", "toggle", "ja"))
        })
        add(scene("voice-mic-fails-windows", "8-3", "Windows の F12 でマイクが開けない") {
            pre("windows"); mic(false); keys(NEW + "ka")
            f12(true); f12(false)
        })
        add(scene("voice-disconnect", "8-3", "つなぎが切れたら録音を止める") {
            pre(); tap()
            send(Protocol.encode("bye"))
        })
        add(scene("voice-legacy-start", "8-3", "古いフロント: voice start・cue・stop") {
            pre()
            send(Protocol.encode("voice", "start", "ja", "tap"))
            send(Protocol.encode("voice", "cue", "hold"))
            send(Protocol.encode("voice", "stop"))
            holdText(1, "古い形の文。")
            send(Protocol.encode("voice", "start", "ja", "none"))
            send(Protocol.encode("voice", "cue", "tap"))
            send(Protocol.encode("voice", "stop"))
            holdText(2, null)
        })
        add(scene("voice-two-holds-reversed", "8-3", "長押しを 2 回続け、答えを逆順で届ける") {
            pre()
            holdDown(); send(Protocol.encode("voice", "up"))
            holdDown(); send(Protocol.encode("voice", "up"))
            holdText(2, "二つ目。")
            holdText(1, "一つ目。")
        })
        add(scene("voice-hold-answer-after-blur", "8-3", "長押しの答えの前に blur・別のつなぎへ移っても、答えは録音を始めたつなぎへ届く") {
            pre(client = 1); pre(client = 2)
            holdDown(1); send(Protocol.encode("voice", "up"), client = 1)
            send(Protocol.encode("voice", "blur"), client = 1)
            keys(NEW + "ka", client = 2)
            holdText(1, "遅れた文。")
        })
        add(scene("voice-hold-answer-after-bye", "8-3", "長押しの答えの前に bye") {
            pre()
            holdDown(); send(Protocol.encode("voice", "up"))
            send(Protocol.encode("bye"))
            holdText(1, "遅れた文。")
        })
        add(scene("voice-pressed-late-up", "8-3", "押してから合図が起きる前に 300ms 以上たって離す") {
            pre()
            send(Protocol.encode("voice", "down", "ja"))
            later(500)
            send(Protocol.encode("voice", "up"))
            holdText(1, "長押しの文。")
            advance(500)
        })
        add(scene("voice-quiet-cancel", "8-3", "押してすぐ Esc（quiet）") {
            pre()
            send(Protocol.encode("voice", "down", "ja"))
            send(Protocol.encode("voice", "cancel", "quiet"))
            send(Protocol.encode("voice", "down", "ja"))
            send(Protocol.encode("voice", "cancel"))
            advance(500)
        })
        add(scene("voice-partial-listen", "8-13", "聞き続けるモードで、話している途中の文字は出る。確定の文が作れなければ使う") {
            pre(); tap()
            partial("ほげ")
            audio(listOf(n(500, 47), t(1000)), chunk = 800)
            partial("こんにち")
            audio(listOf(n(1000, 48)))
            recognized(0, null)
            partial("遅れた")
            tap()
        })
        add(scene("voice-listen-stale-rec", "8-13", "終えた回の音と途中の文字が遅れて届いても捨てる") {
            pre(); tap()
            audio(utt(49))
            tap()
            tap()
            audio(utt(51), rec = 1)
            partial("古い", rec = 1)
            recognized(0, "こんにちは。")
        })
        add(scene("voice-record-hold-and-listen", "9-1", "入力の記録つき: 長押しと聞き続けるモード（voice・voice_cmd の出来事）", record = true) {
            pre()
            send(Protocol.encode("field", "normal", "com.example", ""))
            holdDown(); send(Protocol.encode("voice", "up"))
            holdText(1, "長押しの文。")
            tap()
            audio(utt(53) + utt(55, 600, 8000))
            recognized(0, "こんにちは。")
            recognized(1, "取り消して")
            tap()
            send(Protocol.encode("bye"))
        })
        add(scene("voice-record-legacy", "9-1", "入力の記録つき: 古い形の start の後の stop（所要時間は前の値のまま）", record = true) {
            pre()
            send(Protocol.encode("field", "normal", "com.example", ""))
            holdDown(); send(Protocol.encode("voice", "up"))
            holdText(1, "一つ目。")
            send(Protocol.encode("voice", "start", "ja", "none"))
            send(Protocol.encode("voice", "stop"))
            holdText(2, "二つ目。")
            send(Protocol.encode("bye"))
        })
        add(scene("voice-english-ui", "8-3", "画面の文が英語（ui=en）。録音の言語も en", Spec(ui = "en")) {
            pre()
            send(Protocol.encode("voice", "toggle", "en"))
            audio(utt(57))
            recognized(0, "Hello.")
            send(Protocol.encode("voice", "toggle", "en"))
            send(Protocol.encode("voice", "down", "en"))
            send(Protocol.encode("voice", "cancel"))
            mic(false)
            send(Protocol.encode("voice", "down", "en"))
        })
    }

    private val FUZZ_KEYS = listOf("a", "i", "u", "k", "s", "n", "{Space}", "{Enter}", "{Esc}", "{BS}", "{Ctrl+Space}", "{Left}", "{Right}")
    private val FUZZ_TEXTS = listOf("こんにちは。", "元気です。", "送って", "取り消して", "全部消して", "止めて", "次へ", "", null)
    private val FUZZ_AUDIO = listOf(
        utt(60), utt(62, 600, 8000), utt(64, 2500, 8000), listOf(n(500, 66), t(800)), listOf(n(1500, 67)), listOf(n(300, 68), t(150, 9000), n(300, 69)),
    )

    /** 2 つのつなぎを行き来し、キー・音声の行・音・答えの順の入れ替え・時計を混ぜたでたらめな列。種固定 */
    fun fuzz(count: Int = 50, ops: Int = 40, seed: Int = 20261201): List<Golden.Scene> {
        val rnd = kotlin.random.Random(seed)
        val out = mutableListOf<Golden.Scene>()
        var n = 0
        while (out.size < count) {
            val s = fuzzScene(n++, rnd, ops)
            if (Golden.run(s).none { r -> (r.send + r.out).any { Golden.hasBrokenSurrogate(it) } }) out += s
        }
        return out
    }

    private fun fuzzScene(n: Int, rnd: kotlin.random.Random, ops: Int): Golden.Scene {
        val spec = Spec(commands = n % 5 != 0, idleSeconds = if (n % 7 == 0) 3 else 60)
        val b = GoldenHost.Builder("voice-fuzz-%03d".format(n), "", "でたらめな列（音声の行・音・答え・時計。2 つのつなぎ）", voice = spec)
        b.prelude(1, "fcitx5")
        b.prelude(2, if (n % 3 == 0) "windows" else "fcitx5")
        var cur = 1
        val seqs = mutableListOf<Int>() // 出していて、まだ答えていない認識
        val stops = mutableListOf<Int>()
        var starts = 0
        fun track(r: Golden.StepResult) {
            for (line in r.svc.orEmpty()) {
                val w = line.split(" ")
                when (w[0]) {
                    "recognize" -> seqs += w[1].removePrefix("#").toInt()
                    "stop" -> stops += w[1].removePrefix("#").toInt()
                    "start" -> starts = w[2].removePrefix("#").toInt()
                }
            }
        }
        repeat(ops) {
            if (rnd.nextInt(10) == 0) cur = 3 - cur
            val r = rnd.nextInt(100)
            val res = when {
                r < 20 -> b.send(Protocol.encode("voice", listOf("down", "up", "toggle", "cancel", "blur", "down", "up")[rnd.nextInt(7)], "ja"), client = cur)
                r < 25 -> if (rnd.nextBoolean()) b.f12(rnd.nextBoolean(), client = cur) else b.esc(rnd.nextBoolean(), client = cur)
                r < 45 -> b.keys(FUZZ_KEYS[rnd.nextInt(FUZZ_KEYS.size)], cur)
                r < 60 -> b.audio(FUZZ_AUDIO[rnd.nextInt(FUZZ_AUDIO.size)], chunk = listOf(1600, 800, 3200)[rnd.nextInt(3)], rec = if (starts > 1 && rnd.nextInt(4) == 0) rnd.nextInt(1, starts + 1) else null)
                r < 75 && seqs.isNotEmpty() -> b.recognized(seqs.removeAt(rnd.nextInt(seqs.size)), FUZZ_TEXTS[rnd.nextInt(FUZZ_TEXTS.size)])
                r < 80 && stops.isNotEmpty() -> b.holdText(stops.removeAt(rnd.nextInt(stops.size)), FUZZ_TEXTS[rnd.nextInt(FUZZ_TEXTS.size)])
                r < 85 -> b.advance(listOf(50L, 100L, 350L, 1000L, 31_000L)[rnd.nextInt(5)])
                r < 88 -> b.partial("途中", null)
                r < 90 -> b.mic(rnd.nextInt(3) != 0)
                r < 93 -> b.send(Protocol.encode("focus", rnd.nextInt(2)), client = cur)
                r < 95 -> b.send(Protocol.encode("reset"), client = cur)
                r < 97 -> b.send(Protocol.encode("commitall", 800 + it), client = cur)
                else -> b.send(Protocol.encode("bye"), client = cur).also { track(it); b.prelude(cur, "fcitx5") }
            }
            track(res)
        }
        return b.build()
    }

    fun recordAll(): List<String> = GoldenSeeds.recordLines(scenes()) + GoldenSeeds.recordLines(fuzz())
}
