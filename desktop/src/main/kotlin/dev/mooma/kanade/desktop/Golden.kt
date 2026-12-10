package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.AppRules
import dev.mooma.kanade.core.CandidateSource
import dev.mooma.kanade.core.Conversion
import dev.mooma.kanade.core.EngineSettings
import dev.mooma.kanade.core.ImeCommand
import dev.mooma.kanade.core.InputEngine
import dev.mooma.kanade.core.Segment
import dev.mooma.kanade.core.dict.LearningHistory
import dev.mooma.kanade.core.dict.Snippets
import org.json.JSONArray
import org.json.JSONObject

/**
 * 共通試験（golden）。形は docs/GOLDEN.md。Kotlin のエンジンに送る行を流し、返った行を記録する。
 * 規範は `send`・`out`・`req`。`in`・`view` は人が読む参考
 */
object Golden {
    const val VERSION = 1

    /** 偽の辞書（docs/GOLDEN.md の決まり）。Rust でも同じものを実装する */
    class FakeSource(private val predict: Boolean = false) : dev.mooma.kanade.core.CandidateSource {
        private val learned = LearningHistory()
        override fun convert(reading: String, n: Int): List<Conversion> = listOf(
            Conversion(reading.chunked(2).map { Segment(it, "{$it}") }),
            Conversion(listOf(Segment(reading, "<$reading>"))),
        )
        override fun segmentCandidates(reading: String, n: Int) = listOf("{$reading}", "<$reading>", reading)
        override fun pinned(reading: String) = listOfNotNull(learned.lookup(reading))
        override fun learn(reading: String, surface: String) {
            learned.learn(reading, surface)
        }
        override fun labelFor(reading: String, candidate: String) = if (candidate == reading) "ひらがな" else null

        /**
         * 予測（`dict` の `predict` が true のときだけ）。読みが「ん」で終われば無し、「う」で終われば読みの分からない組、
         * ほかは「読み＋か・さ・た」の《》の表記と、読みそのもの（ひらがなの表記）。先頭から [n] 件
         */
        override fun predictWithReadings(reading: String, n: Int): List<Pair<String, String>> {
            if (!predict || reading.endsWith("ん")) return emptyList()
            val list = listOf("か", "さ", "た").map { "$reading$it" to "《$reading$it》" } + (reading to reading)
            return (if (reading.endsWith("う")) list.map { "" to it.second } else list).take(n)
        }
    }

    /** 作業のスレッドの並べ替えの答え（答えのステップ。[kind] は `rerank`・`predRank`） */
    data class Answer(val kind: String, val id: Long, val ranked: List<String>)

    /**
     * 1つのステップ。`input`（KeyScript）か `send`（生の行）か [answer]（並べ替えの答えが届いた）のどれかで作る。
     * [t] は入力の記録を取る場面（[Scene.record]）の時刻（ms。正の値）
     */
    data class Step(val client: Int = 1, val input: String? = null, val send: List<String> = emptyList(), val answer: Answer? = null, val t: Long = 0, val voice: GoldenVoice.Op? = null)

    class Scene(
        val id: String,
        val spec: String = "",
        val note: String = "",
        val dict: String = "fake",
        val settings: EngineSettings = EngineSettings(),
        val keyStyle: KeyStyle = KeyStyle.PC,
        val startMode: String = "LAST",
        val toggles: Set<WinToggle> = WinToggle.entries.toSet(),
        val snippets: String = "",
        val steps: List<Step>,
        /** 入力の記録を取るか（取るなら各ステップに `t`・`log` を書く。docs/GOLDEN.md） */
        val record: Boolean = false,
        /** 偽の辞書が予測も出すか（`dict` の `predict`） */
        val predict: Boolean = false,
        /** 音声入力をつけるか（偽の認識・偽の音。docs/GOLDEN.md「音声の場面」） */
        val voice: GoldenVoice.Spec? = null,
        /** アプリごとの打ち始め（設定の app_rules の文字列。`host` の `appRules`。空なら書かない） */
        val appRules: String = "",
    ) {
        fun withVoice(voice: GoldenVoice.Spec?) = Scene(id, spec, note, dict, settings, keyStyle, startMode, toggles, snippets, steps, record, predict, voice, appRules)
        fun withSteps(steps: List<Step>) = Scene(id, spec, note, dict, settings, keyStyle, startMode, toggles, snippets, steps, record, predict, voice, appRules)
    }

    class StepResult(
        val client: Int, val input: String?, val send: List<String>, val out: List<String>, val req: List<JSONObject>, val view: JSONObject?,
        val answer: Answer? = null, val t: Long = 0, val log: List<JSONObject>? = null,
        val voice: GoldenVoice.Op? = null, val svc: List<String>? = null, val earcons: List<String>? = null,
    )

    /** 場面1つ分の流す環境 */
    internal class Run(val scene: Scene) {
        val engine = InputEngine(scene.settings, FakeSource(scene.predict)).apply {
            if (scene.snippets.isNotEmpty()) snippets = Snippets.parse(scene.snippets)
        }
        var now = 0L
        val events = mutableListOf<dev.mooma.kanade.core.log.InputEvent>()
        val fake = scene.voice?.let { GoldenVoice.Fake(it) { now } }
        val host = (if (fake == null) EngineHost(engine) else EngineHost(engine, voice = fake, clock = { now }, schedule = fake::schedule)).also {
            it.keyStyle = scene.keyStyle
            it.startMode = scene.startMode
            it.toggles = scene.toggles
            it.appRules = AppRules.parse(scene.appRules)
        }
        val requests = mutableListOf<JSONObject>()
        val out = mutableListOf<String>()
        val clients = HashMap<Int, Pair<Client, FakeDll>>()
        val sent = mutableListOf<String>()

        /** EngineHost がエンジンを呼んだ順（engine 層の記録の元） */
        val calls = mutableListOf<EngineCall>()

        init {
            require(scene.dict == "fake") { "辞書 ${scene.dict} はまだ流せない" }
            if (scene.record) {
                engine.clock = { now }
                engine.recorder = { events += it }
            }
            host.engineTap = { calls += it }
            if (fake != null) {
                host.earconListener = { fake.earcons += it.name }
                host.voiceCommands = scene.voice!!.commands
                host.continuousIdleSeconds = scene.voice.idleSeconds
                Ui.english = scene.voice.ui == "en"
            }
            host.requestListener = { c ->
                requests += when (c) {
                    is ImeCommand.RequestRerank -> JSONObject().put("kind", "rerank").put("id", c.id).put("left", c.leftContext)
                        .put("reading", c.reading).put("candidates", JSONArray(c.candidates)).put("right", c.rightContext)
                    is ImeCommand.RequestPredictionRank -> JSONObject().put("kind", "predRank").put("id", c.id).put("left", c.leftContext)
                        .put("items", JSONArray(c.items.map { JSONArray(listOf(it.first, it.second)) }))
                    else -> error("知らない依頼")
                }
            }
        }

        fun client(id: Int): Pair<Client, FakeDll> = clients.getOrPut(id) {
            lateinit var dll: FakeDll
            val c = object : Client {
                override val id = id
                override fun send(lines: List<String>) = lines.forEach { line ->
                    out += line
                    dll.deliver(line)
                }
            }
            dll = FakeDll { line ->
                sent += line
                host.onLine(c, line)
            }
            c to dll
        }

        fun step(s: Step): StepResult {
            out.clear(); requests.clear(); sent.clear(); events.clear(); fake?.begin()
            now = s.t
            val vop = s.voice
            if (vop != null) {
                fake!!.apply(vop)
                return StepResult(s.client, null, emptyList(), out.toList(), requests.toList(), null, null, s.t, logOf(), vop, fake.svc.toList(), fake.earcons.toList())
            }
            val a = s.answer
            if (a != null) {
                when (a.kind) {
                    "rerank" -> host.deliverReranked(a.id, a.ranked)
                    "predRank" -> host.deliverPredictions(a.id, a.ranked)
                    else -> error("知らない答え: ${a.kind}")
                }
                return StepResult(s.client, null, emptyList(), out.toList(), requests.toList(), null, a, s.t, logOf(), null, fake?.svc?.toList(), fake?.earcons?.toList())
            }
            val (client, dll) = client(s.client)
            if (s.input != null) dll.type(s.input) else s.send.forEach { host.onLine(client, it) }
            val send = if (s.input != null) sent.toList() else s.send
            val view = if (s.input != null) view(dll) else null
            return StepResult(s.client, s.input, send, out.toList(), requests.toList(), view, null, s.t, logOf(), null, fake?.svc?.toList(), fake?.earcons?.toList())
        }

        private fun logOf() = if (scene.record) events.map { GoldenEngine.eventJson(it) } else null

        fun view(dll: FakeDll) = JSONObject().put("text", dll.document.toString()).put("comp", dll.composition)
            .put("cands", JSONArray(if (dll.candidates.isEmpty()) emptyList<Any>() else listOf<Any>(dll.selectedCandidate) + dll.candidates))
    }

    /** 場面を流して結果を返す。`input` の手順は FakeDll で送る行にし、`send` の手順は行をそのまま送る */
    fun run(scene: Scene): List<StepResult> = runWithCalls(scene).first

    /** 場面を流して、結果と、EngineHost がエンジンを呼んだ順を返す（engine 層の記録を作る） */
    internal fun runWithCalls(scene: Scene): Pair<List<StepResult>, List<EngineCall>> {
        val english = Ui.english
        val r = Run(scene)
        return try { scene.steps.map { r.step(it) } to r.calls.toList() } finally { r.host.close(); Ui.english = english }
    }

    /** 記録した場面の `send` だけをそのまま流して、`out` と `req` を返す（Rust 版が行うのと同じ流し方） */
    fun replay(scene: Scene): List<StepResult> = run(scene.withSteps(scene.steps.map { Step(it.client, null, it.send, it.answer, it.t, it.voice) }))

    // ---- JSON ----

    internal fun settingsJson(s: EngineSettings) = JSONObject().put("fullWidthSymbols", s.fullWidthSymbols).put("liveConversion", s.liveConversion)
        .put("candidateCount", s.candidateCount).put("punctuation", s.punctuation).put("pairBrackets", s.pairBrackets)
        .put("prediction", s.prediction).put("predictionCount", s.predictionCount).put("emojiShortcodes", s.emojiShortcodes)
        .put("emojiPrefix", s.emojiPrefix.toString()).put("emojiPrefixTwice", s.emojiPrefixTwice)

    internal fun settingsOf(j: JSONObject) = EngineSettings(
        fullWidthSymbols = j.getBoolean("fullWidthSymbols"), liveConversion = j.getBoolean("liveConversion"),
        candidateCount = j.getInt("candidateCount"), punctuation = j.getString("punctuation"), pairBrackets = j.getBoolean("pairBrackets"),
        prediction = j.getBoolean("prediction"), predictionCount = j.getInt("predictionCount"), emojiShortcodes = j.getBoolean("emojiShortcodes"),
        emojiPrefix = j.getString("emojiPrefix")[0], emojiPrefixTwice = j.getBoolean("emojiPrefixTwice"),
    )

    /** 場面と結果を1行の JSON にする（記録） */
    fun toJson(scene: Scene, results: List<StepResult>): String {
        val steps = JSONArray()
        for (r in results) {
            val o = JSONObject()
            val a = r.answer
            val v = r.voice
            if (v != null) {
                v.put(o)
                o.put("out", JSONArray(r.out)).put("req", JSONArray(r.req))
            } else if (a != null) {
                o.put("op", a.kind).put("id", a.id).put("ranked", JSONArray(a.ranked)).put("out", JSONArray(r.out)).put("req", JSONArray(r.req))
            } else {
                if (r.input != null) o.put("in", r.input)
                o.put("client", r.client).put("send", JSONArray(r.send)).put("out", JSONArray(r.out)).put("req", JSONArray(r.req))
                if (r.view != null) o.put("view", r.view)
            }
            if (scene.record || scene.voice != null) o.put("t", r.t)
            if (scene.record) o.put("log", JSONArray(r.log.orEmpty()))
            if (scene.voice != null) o.put("svc", JSONArray(r.svc.orEmpty())).put("earcons", JSONArray(r.earcons.orEmpty()))
            steps.put(o)
        }
        val json = JSONObject().put("v", VERSION).put("id", scene.id).put("spec", scene.spec).put("note", scene.note).put("layer", "host")
            .put("dict", JSONObject().put("kind", scene.dict).also { if (scene.predict) it.put("predict", true) }).put("settings", settingsJson(scene.settings))
            .put("host", JSONObject().put("keyStyle", scene.keyStyle.name).put("startMode", scene.startMode)
                .put("toggles", JSONArray(scene.toggles.map { it.name }.sorted()))
                .also { if (scene.appRules.isNotEmpty()) it.put("appRules", scene.appRules) })
            .put("snippets", JSONArray(scene.snippets.lines().filter { it.isNotEmpty() })).put("userDict", JSONArray())
            .put("steps", steps)
        if (scene.record) json.put("record", true)
        scene.voice?.let { json.put("voice", it.toJson()) }
        return json.toString()
    }

    /** 記録の1行を、`send` だけの場面と、記録した結果に分ける */
    fun parse(line: String): Pair<Scene, List<StepResult>> {
        val j = JSONObject(line)
        require(j.getInt("v") == VERSION) { "版が違う: ${j.getInt("v")}" }
        require(j.getString("layer") == "host") { "層 ${j.getString("layer")} は未対応" }
        val h = j.getJSONObject("host")
        val recorded = mutableListOf<StepResult>()
        val steps = mutableListOf<Step>()
        val arr = j.getJSONArray("steps")
        for (i in 0 until arr.length()) {
            val s = arr.getJSONObject(i)
            val t = s.optLong("t", 0L)
            val log = s.optJSONArray("log")?.objects()
            val svc = s.optJSONArray("svc")?.strings()
            val earcons = s.optJSONArray("earcons")?.strings()
            if (s.has("op") && GoldenVoice.Op.isVoice(s.getString("op"))) {
                val vop = GoldenVoice.Op.parse(s)
                steps += Step(voice = vop, t = t)
                recorded += StepResult(1, null, emptyList(), s.getJSONArray("out").strings(), s.getJSONArray("req").objects(), null, null, t, log, vop, svc, earcons)
                continue
            }
            if (s.has("op")) {
                val a = Answer(s.getString("op"), s.getLong("id"), s.getJSONArray("ranked").strings())
                steps += Step(answer = a, t = t)
                recorded += StepResult(1, null, emptyList(), s.getJSONArray("out").strings(), s.getJSONArray("req").objects(), null, a, t, log, null, svc, earcons)
                continue
            }
            val send = s.getJSONArray("send").strings()
            steps += Step(s.optInt("client", 1), null, send, null, t)
            recorded += StepResult(s.optInt("client", 1), s.optString("in").takeIf { it.isNotEmpty() }, send, s.getJSONArray("out").strings(),
                s.getJSONArray("req").objects(), s.optJSONObject("view"), null, t, log, null, svc, earcons)
        }
        val scene = Scene(
            j.getString("id"), j.optString("spec"), j.optString("note"), j.getJSONObject("dict").getString("kind"), settingsOf(j.getJSONObject("settings")),
            KeyStyle.valueOf(h.getString("keyStyle")), h.getString("startMode"), h.getJSONArray("toggles").strings().map { WinToggle.valueOf(it) }.toSet(),
            j.getJSONArray("snippets").strings().joinToString("\n"), steps, j.optBoolean("record", false), j.getJSONObject("dict").optBoolean("predict", false),
            j.optJSONObject("voice")?.let { GoldenVoice.Spec.parse(it) }, h.optString("appRules"),
        )
        return scene to recorded
    }

    /** 記録のとき、`in` を持つ元の場面（`input` つきの手順）が、記録から再現できるかを確かめるために `in` を取り出す */
    fun inputs(line: String): List<String?> {
        val arr = JSONObject(line).getJSONArray("steps")
        return (0 until arr.length()).map { arr.getJSONObject(it).optString("in").takeIf { s -> s.isNotEmpty() } }
    }

    /** 記録の片割れの代用対（JSON にできない文字）が入っていないか */
    fun hasBrokenSurrogate(s: String): Boolean {
        var i = 0
        while (i < s.length) {
            val c = s[i]
            if (Character.isHighSurrogate(c)) {
                if (i + 1 >= s.length || !Character.isLowSurrogate(s[i + 1])) return true
                i += 2
                continue
            }
            if (Character.isLowSurrogate(c)) return true
            i++
        }
        return false
    }

    private fun JSONArray.strings() = (0 until length()).map { getString(it) }
    private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }
}
