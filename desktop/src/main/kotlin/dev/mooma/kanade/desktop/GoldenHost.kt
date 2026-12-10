package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.EngineSettings
import org.json.JSONObject
import java.io.File
import kotlin.random.Random

/**
 * 共通試験の host 層の、新しい場面（`host-special.jsonl`・`host-afuzz.jsonl`。docs/GOLDEN.md「答えのステップ」「入力の記録」）。
 * 今の `seeds`・`fuzz`（[GoldenSeeds]）に無い行（`mode`・`select`・`bye`・`test` など）と、並べ替えの答えのステップ、入力の記録を取る場面。
 * エンジンの出した依頼の id を見て答えを決めるので、場面を作りながら [Golden.Run] で流す
 */
object GoldenHost {
    /** 場面を作りながら流す。`t`（入力の記録を取る場面だけ）は 1 ステップごとに進む */
    class Builder(
        val id: String, val spec: String, val note: String,
        val settings: EngineSettings = EngineSettings(),
        val keyStyle: KeyStyle = KeyStyle.PC,
        val startMode: String = "LAST",
        val toggles: Set<WinToggle> = WinToggle.entries.toSet(),
        val snippets: String = "",
        val predict: Boolean = false,
        val record: Boolean = false,
        val voice: GoldenVoice.Spec? = null,
        val appRules: String = "",
    ) {
        private val uiBefore = Ui.english
        private val run = Golden.Run(Golden.Scene(id, spec, note, "fake", settings, keyStyle, startMode, toggles, snippets, emptyList(), record, predict, voice, appRules))
        private val steps = mutableListOf<Golden.Step>()
        private var now = if (record || voice != null) 1_000_000L else 0L
        private var rawId = 5000
        val reranks = mutableListOf<JSONObject>()
        val preds = mutableListOf<JSONObject>()

        fun later(ms: Long) {
            now += ms
        }

        fun add(s: Golden.Step): Golden.StepResult {
            val step = s.copy(t = now)
            if (record || voice != null) now += 10
            steps += step
            val r = run.step(step)
            for (q in r.req) if (q.getString("kind") == "rerank") reranks += q else preds += q
            return r
        }

        fun send(vararg lines: String, client: Int = 1) = add(Golden.Step(client = client, send = lines.toList()))
        fun keys(script: String, client: Int = 1) = add(Golden.Step(client = client, input = script))

        /** アプリで文字を選ぶ（次の `keys` の再変換を始めうるキーの 8 欄目に付く） */
        fun select(text: String, client: Int = 1) = run.client(client).second.selectText(text)

        /** 新しいフロントの順番: focus 1 → title → field */
        fun enter(app: String, title: String = "") =
            send(Protocol.encode("focus", 1), Protocol.encode("title", title), Protocol.encode("field", "normal", app, ""))
        fun title(title: String, late: Boolean = false) = send(Protocol.encode(listOf("title", title) + if (late) listOf("late") else emptyList()))

        /** `hello`・`focus 1`・`field` の前置き（`field` を送らないなら null） */
        fun prelude(client: Int = 1, kind: String = "fake", field: List<String>? = listOf("normal", "", "")) {
            val lines = mutableListOf(Protocol.encode("hello", 1, 1234 + client, kind), Protocol.encode("focus", 1))
            if (field != null) lines += Protocol.encode(listOf("field") + field)
            send(*lines.toTypedArray(), client = client)
        }

        /** 生の `key`／`test` 行（`key` の id は 5000 から数える。Rust は数え直さない） */
        fun raw(type: String, down: Boolean, vk: Int, char: Int = 0, mods: Int = 0, repeat: Boolean? = null, client: Int = 1) =
            send(Protocol.encode(listOf(type, (rawId++).toString(), if (down) "d" else "u", vk.toString(), char.toString(), mods.toString()) + (repeat?.let { listOf(if (it) "1" else "0") } ?: emptyList())), client = client)

        // ---- 音声の op（voice の場面だけ。GoldenVoice） ----
        private fun vop(op: GoldenVoice.Op) = add(Golden.Step(voice = op))
        fun audio(gen: List<List<Any>>, chunk: Int = 1600, rec: Int? = null) = vop(GoldenVoice.Op("audio", gen = gen, chunk = chunk, rec = rec))
        fun partial(text: String, rec: Int? = null) = vop(GoldenVoice.Op("partial", text = text, rec = rec))
        fun recognized(seq: Int, text: String?) = vop(GoldenVoice.Op("recognized", seq = seq, text = text))
        fun holdText(stop: Int, text: String?) = vop(GoldenVoice.Op("holdText", stop = stop, text = text))
        fun mic(ok: Boolean) = vop(GoldenVoice.Op("mic", ok = ok))

        /** 時計を [ms] 進め、期限が来た予約を起こす */
        fun advance(ms: Long): Golden.StepResult {
            later(ms)
            return vop(GoldenVoice.Op("advance"))
        }

        fun answerRerank(id: Long, ranked: List<String>) = add(Golden.Step(answer = Golden.Answer("rerank", id, ranked)))
        fun answerPred(id: Long, ranked: List<String>) = add(Golden.Step(answer = Golden.Answer("predRank", id, ranked)))
        fun lastRerankId() = reranks.last().getLong("id")
        fun lastRerankCandidates() = reranks.last().getJSONArray("candidates").let { a -> (0 until a.length()).map { a.getString(it) } }
        fun lastPredId() = preds.last().getLong("id")
        fun lastPredSurfaces() = preds.last().getJSONArray("items").let { a -> (0 until a.length()).map { a.getJSONArray(it).getString(1) } }

        fun build(): Golden.Scene {
            run.host.close()
            Ui.english = uiBefore
            return Golden.Scene(id, spec, note, "fake", settings, keyStyle, startMode, toggles, snippets, steps.toList(), record, predict, voice, appRules)
        }
    }

    private val JA = "{Ctrl+Space}"

    private fun scene(id: String, spec: String, note: String, block: Builder.() -> Unit): Golden.Scene = Builder(id, spec, note).apply(block).build()

    fun specials(): List<Golden.Scene> = buildList {
        add(scene("host-toggle-keys", "2-1", "日本語のオン/オフのキー（右 Alt・変換・無変換・全角半角）をそれぞれ押して、続けて打つ") {
            prelude()
            keys("a{RAlt}a{RAlt}a{Henkan}ni{Enter}{Muhenkan}a{Zenkaku}ni{Enter}")
        })
        add(scene("host-ralt-combo", "2-1", "右 Alt は、ほかのキーと一緒に押したら切り替えない。離しだけが届いたら切り替える") {
            prelude()
            raw("key", true, VK.RMENU, 0, Mods.ALT)
            raw("key", true, 'X'.code, 'x'.code, Mods.ALT)
            raw("key", false, 'X'.code, 'x'.code, Mods.ALT)
            raw("key", false, VK.RMENU)
            keys("a")
            // 押したことが届かないアプリ（RichEdit など）: 離しだけで切り替える
            raw("key", false, VK.RMENU)
            keys("ni{Enter}")
            // 押して離すだけで 2 回目
            raw("key", true, VK.RMENU, 0, Mods.ALT)
            raw("key", false, VK.RMENU)
            keys("a")
        })
        add(scene("host-test-lines", "2-1", "test 行（OnTestKeyDown の問い合わせ）: 直接入力・日本語・入力中・Esc・離し。repeat の欄の無い前の版の行も") {
            prelude()
            raw("test", true, 'A'.code, 'a'.code)
            raw("test", true, VK.SPACE, 0x20, Mods.CTRL)
            raw("test", true, 'A'.code, 'a'.code, repeat = false)
            raw("test", true, VK.F6)
            raw("test", true, VK.RMENU, 0, Mods.ALT)
            raw("test", false, VK.RMENU)
            raw("test", false, 'A'.code, 'a'.code)
            keys(JA)
            raw("test", true, 'A'.code, 'a'.code)
            raw("test", true, VK.RETURN, 0x0D)
            raw("test", true, VK.ESCAPE, 0x1B)
            raw("test", true, 'S'.code, 's'.code, Mods.CTRL)
            raw("test", true, VK.LEFT)
            keys("ka")
            raw("test", true, VK.RETURN, 0x0D)
            raw("test", true, VK.LEFT)
            raw("test", true, VK.ESCAPE, 0x1B)
            raw("test", true, 'S'.code, 's'.code, Mods.CTRL)
            raw("test", false, VK.ESCAPE)
            raw("test", true, 0x7B, 0, 0, repeat = true)
        })
        add(Builder("host-test-direct-snippet", "6-2", "直接入力中の test: スニペットと絵文字の入り口の文字だけ回す", snippets = "-> →\n").apply {
            prelude()
            raw("test", true, 'A'.code, 'a'.code)
            raw("test", true, 0xBD, '-'.code)
            raw("test", true, ':'.code, ':'.code)
            raw("test", true, VK.BACK, 8)
            keys("-> :smile:")
        }.build())
        add(scene("host-shortcut", "2-3", "入力中のショートカット（Ctrl+S）は確定して、アプリへ通す") {
            prelude()
            keys(JA + "ka{Ctrl+s}ki{Ctrl+z}")
            keys("{Ctrl+c}{Ctrl+v}")
        })
        add(scene("host-width-keys", "3-4", "F7 で全角カナ、Ctrl+T で英字へ戻す") {
            prelude()
            keys(JA + "kana{F7}{Ctrl+t}{Enter}")
        })
        add(scene("host-capital-shift", "3-1", "大文字（Shift 付き）・記号の Shift") {
            prelude()
            keys(JA + "Hello World!?{Enter}")
            keys("{Ctrl+Space}Hello World!?{Enter}")
        })
        add(scene("host-unknown-command", "1-1", "知らない命令・空の行・欄の足りない行があっても、あとの入力は続く") {
            send("nonsense\tx", client = 9)
            send("", client = 9)
            send("hello\tx", client = 9)
            prelude()
            send("nonsense", client = 1)
            keys("ok" + JA + "ni{Enter}")
        })
        add(Builder("host-start-english", "2-4", "入力欄に入るたびに英字へそろえる（始めのモード）", startMode = "ENGLISH").apply {
            prelude()
            keys(JA)
            send(Protocol.encode("focus", 1))
            keys("a")
            send(Protocol.encode("focus", 1))
            send(Protocol.encode("focus", 0))
            keys(JA + "ni{Enter}")
            send(Protocol.encode("focus", 1))
        }.build())
        add(Builder("host-start-last", "2-4", "始めのモードが LAST なら、入力欄に入っても触らない", startMode = "LAST").apply {
            prelude()
            keys(JA)
            send(Protocol.encode("focus", 1))
            keys("ni{Enter}")
            send(Protocol.encode("focus", 0))
            send(Protocol.encode("focus", 1))
        }.build())
        add(scene("host-mode-line", "2-1", "mode 行: 変わるときだけ返事。同じなら何も返らない。別のつなぎから") {
            prelude(1)
            prelude(2)
            send(Protocol.encode("mode", 1), client = 1)
            send(Protocol.encode("mode", 1), client = 1)
            send(Protocol.encode("mode", 0), client = 2)
            send(Protocol.encode("mode", 0), client = 2)
            send(Protocol.encode("mode", 1), client = 1)
            keys("ni", client = 1)
            send(Protocol.encode("mode", 0), client = 2)
            keys("a", client = 2)
        })
        add(scene("host-select", "4-1", "select 行（候補のクリック）: 変換中・変換中でない・別のつなぎ・数でない・範囲外") {
            prelude(1)
            prelude(2)
            keys(JA + "abcdef", client = 1)
            send(Protocol.encode("select", 1), client = 1)
            keys("{Space}", client = 1)
            send(Protocol.encode("select", 1), client = 2)
            send(Protocol.encode("select", "x"), client = 1)
            send(Protocol.encode("select"), client = 1)
            send(Protocol.encode("select", 99), client = 1)
            send(Protocol.encode("select", -1), client = 1)
            send(Protocol.encode("select", 2), client = 1)
            keys("{Enter}", client = 1)
            send(Protocol.encode("select", 1), client = 1)
        })
        add(scene("host-bye", "1-1", "bye（入力中でも前の入力は捨てる）と、相手でないつなぎの bye・reset") {
            prelude(1)
            prelude(2)
            keys(JA + "abcd", client = 1)
            send(Protocol.encode("reset"), client = 2)
            send(Protocol.encode("bye"), client = 2)
            keys("{Space}", client = 1)
            send(Protocol.encode("bye"), client = 1)
            keys("ki{Enter}", client = 2)
            send(Protocol.encode("reset"), client = 2)
            keys("ku", client = 2)
            send(Protocol.encode("reset"), client = 2)
            keys("ke{Enter}", client = 2)
        })
        add(scene("host-ctx", "3-3", "ctx は入力中なら捨てる。切り詰め（40 字）。右は先頭から") {
            prelude()
            send(Protocol.encode("ctx", "あ".repeat(60) + "いうえお", "き".repeat(60)))
            keys(JA + "abcd{Space}")
            keys("{Enter}")
            keys("ni")
            send(Protocol.encode("ctx", "捨てられる", "これも"))
            keys("{Space}")
            keys("{Enter}")
            send(Protocol.encode("ctx"))
            keys("ka{Space}")
            keys("{Esc}")
        })
        add(scene("host-commitall-reset", "3-3", "commitall（別のつなぎの入力中の文字を捨てて確定）と reset") {
            prelude(1)
            prelude(2)
            keys(JA + "abcd", client = 1)
            send(Protocol.encode("commitall", 700), client = 2)
            send(Protocol.encode("commitall", 701), client = 1)
            keys("ni", client = 1)
            send(Protocol.encode("commitall", 702), client = 1)
            send(Protocol.encode("commitall", 703), client = 1)
            keys("ka", client = 1)
            send(Protocol.encode("reset"), client = 1)
            keys("ki{Enter}", client = 1)
        })
        add(scene("host-hello-kinds", "1-1", "hello の種類（fcitx5・macos・windows）: 録音キーの行 voicekeys は fcitx5 と macos だけ。voice 行は音声なしなら何もしない") {
            prelude(1, "fcitx5")
            prelude(2, "macos")
            prelude(3, "windows")
            send(Protocol.encode("voice", "down", "ja"), client = 1)
            send(Protocol.encode("voice", "up"), client = 1)
            send(Protocol.encode("voice", "cancel"), client = 1)
            send(Protocol.encode("hello", 1, 4000, "fcitx5"), client = 1)
            keys(JA + "ni{Enter}", client = 2)
        })
        add(scene("host-field-kinds", "1-4", "field 行の種類（normal・secret・nolearn・知らない種類・欄の足りない行）。打つ動きは同じ") {
            prelude(1, field = null)
            send(Protocol.encode("field", "secret", "com.example", "pw"))
            keys(JA + "ni{Enter}")
            send(Protocol.encode("field", "nolearn", "com.example", ""))
            keys("ka{Enter}")
            send(Protocol.encode("field", "weird", "com.example", ""))
            keys("ki{Enter}")
            send(Protocol.encode("field"))
            keys("ku{Enter}")
            send(Protocol.encode("field", "normal", "org.gnome.Terminal", ""))
            keys("ke{Enter}")
        })

        // ---- 並べ替えの答え（答えのステップ） ----
        add(scene("host-answer-latest", "7-1", "最新の依頼の答え: 文の並べ替え") {
            prelude()
            keys(JA + "abcd")
            keys("{Space}")
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
            keys("{Enter}")
        })
        add(scene("host-answer-stale", "7-1", "古い id の答えはエンジンが捨てる。新しい依頼の答えは届く") {
            prelude()
            keys(JA + "abcd")
            keys("{Space}")
            val first = lastRerankId()
            val firstCands = lastRerankCandidates()
            keys("{Esc}")
            keys("efgh{Space}")
            answerRerank(first, firstCands.reversed())
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
            answerRerank(lastRerankId() + 100, listOf("x"))
            keys("{Enter}")
        })
        add(scene("host-answer-other-client", "7-1", "別のつなぎへ移った後の答え（届け先は今の active）") {
            prelude(1)
            prelude(2)
            keys(JA + "abcd{Space}", client = 1)
            val id = lastRerankId()
            val cands = lastRerankCandidates()
            keys("ki", client = 2)
            answerRerank(id, cands.reversed())
            keys("{Enter}", client = 2)
        })
        add(scene("host-answer-no-active", "7-1", "active が無い（bye の後）と答えは捨てる。次に入力した後の新しい依頼の答えは届く") {
            prelude()
            keys(JA + "abcd{Space}")
            val id = lastRerankId()
            val cands = lastRerankCandidates()
            send(Protocol.encode("bye"))
            answerRerank(id, cands.reversed())
            prelude()
            keys("abcd{Space}")
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
        })
        add(scene("host-answer-segment", "7-2", "文節の並べ替えの答え（文節を動かしたとき）") {
            prelude()
            keys(JA + "abcdefgh{Space}")
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
            keys("{Right}")
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
            keys("{Shift+Right}")
            answerRerank(lastRerankId(), lastRerankCandidates())
            keys("{Left}{Enter}")
        })
        add(scene("host-answer-cached", "7-1", "答えを覚えているので、同じ読みをもう一度打っても依頼は出ない") {
            prelude()
            keys(JA + "abcd{Space}")
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
            keys("{Enter}")
            keys("abcd{Space}")
            keys("{Enter}")
        })
        add(scene("host-answer-malformed", "7-1", "空・候補に無い文字・重ねた答えもエンジンがそのまま扱う") {
            prelude()
            keys(JA + "abcd{Space}")
            answerRerank(lastRerankId(), emptyList())
            keys("{Esc}efgh{Space}")
            answerRerank(lastRerankId(), listOf("ZZ") + lastRerankCandidates())
            keys("{Esc}ijkl{Space}")
            answerRerank(lastRerankId(), lastRerankCandidates() + lastRerankCandidates().reversed())
        })
        add(Builder("host-answer-prediction", "3-5", "予測の並べ替えの答え（dict.predict）: 最新・古い・どの依頼でもない id", settings = EngineSettings(prediction = true), predict = true).apply {
            prelude()
            keys(JA + "kaki")
            val first = lastPredId()
            val firstItems = lastPredSurfaces()
            keys("ku")
            answerPred(first, firstItems.reversed())
            answerPred(lastPredId(), lastPredSurfaces().reversed())
            answerPred(lastPredId() + 100, listOf("x"))
            keys("{Tab}")
            keys("{Esc}")
        }.build())
        add(Builder("host-answer-prediction-switch", "3-5", "予測の答えが、別のつなぎ・bye の後に届く", settings = EngineSettings(prediction = true), predict = true).apply {
            prelude(1)
            prelude(2)
            keys(JA + "kaki", client = 1)
            val id = lastPredId()
            val items = lastPredSurfaces()
            keys("ni", client = 2)
            answerPred(id, items.reversed())
            keys("kuke", client = 2)
            send(Protocol.encode("bye"), client = 2)
            answerPred(lastPredId(), lastPredSurfaces().reversed())
        }.build())

        // ---- 入力の記録（EngineHostTest の inputLog* 4 つ。各ステップに t・log） ----
        add(Builder("host-log-waits-field", "9-1", "field が届くまで記録しない", record = true).apply {
            prelude(field = null)
            keys(JA + "ka{Enter}")
            send(Protocol.encode("field", "normal", "com.example", "email"))
            keys("ki{Enter}")
        }.build())
        add(Builder("host-log-secret", "9-1", "秘密の入力欄は記録しない。次の入力欄（focus 1）はまた分からないところから", record = true).apply {
            prelude(field = listOf("secret", "com.example", ""))
            keys(JA + "ka{Enter}")
            send(Protocol.encode("focus", 1))
            send(Protocol.encode("field", "normal", "com.example", ""))
            keys("ki{Enter}")
        }.build())
        add(Builder("host-log-per-client", "9-1", "入力欄の種類はつなぎごと", record = true).apply {
            prelude(1, field = listOf("normal", "app.a", ""))
            prelude(2, field = listOf("secret", "app.b", ""))
            keys(JA + "ka{Enter}", client = 2)
            keys("ki{Enter}", client = 1)
            keys("ku{Enter}", client = 2)
            keys("ke{Space}", client = 1)
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
            keys("{Enter}", client = 1)
        }.build())
        add(Builder("host-log-limited", "9-1", "限られたアプリ（端末）では確定と切り替えだけ", record = true).apply {
            prelude(field = listOf("normal", "org.gnome.Terminal", ""))
            keys(JA + "ka{Enter}")
            later(300)
            keys("{Ctrl+Space}ls -la {Ctrl+Space}ki{Enter}{BS}")
            send(Protocol.encode("bye"))
        }.build())
        add(Builder("host-log-answer-and-focus", "9-1", "言語モデルの 1 位・入力欄の切り替え・bye での書き出し", record = true).apply {
            prelude(1, field = listOf("normal", "com.example", "a"))
            keys(JA + "abcd{Space}")
            answerRerank(lastRerankId(), lastRerankCandidates().reversed())
            keys("{Enter}")
            later(6000)
            keys("{BS}")
            send(Protocol.encode("focus", 0))
            prelude(2, field = listOf("normal", "com.example", "b"))
            keys("abcd{Space}", client = 2)
            send(Protocol.encode("bye"), client = 2)
            send(Protocol.encode("bye"), client = 1)
        }.build())
        add(Builder("host-ctx-focus", "9-1", "入力欄が替わったら（focus 1）前の欄の左の文脈を捨てる。新しい ctx が届くまで、依頼と確定の記録の ctx に前の欄の文を入れない（同じつなぎ・別のつなぎ）", record = true).apply {
            prelude(1, field = listOf("normal", "com.example.mail", ""))
            send(Protocol.encode("ctx", "前の欄の秘密の文", "右の文"))
            keys(JA + "kana{Space}")
            keys("{Enter}")
            send(Protocol.encode("focus", 0))
            send(Protocol.encode("focus", 1), Protocol.encode("field", "normal", "com.example.chat", ""))
            keys("kana{Space}")
            keys("{Enter}")
            send(Protocol.encode("ctx", "新しい欄", ""))
            keys("ki{Space}")
            keys("{Enter}")
            prelude(2, field = listOf("normal", "com.example.notes", ""))
            keys("ku{Space}", client = 2)
            keys("{Enter}", client = 2)
        }.build())
    }

    private val FUZZ_KEYS = listOf(
        "a", "i", "u", "e", "o", "k", "s", "t", "n", "h", "m", "y", "r", "w", "g", "z", "d", "b", "p", "-", ",", ".", "'", "{Space}", "{Enter}", "{Esc}", "{BS}",
        "{Up}", "{Down}", "{Left}", "{Right}", "{Shift+Left}", "{Shift+Right}", "{Tab}", "{Ctrl+Space}", "{F7}", "{Ctrl+I}", "{RAlt}", "{Henkan}", "{Muhenkan}",
    )

    private val FUZZ_CTX = listOf(Pair("", ""), Pair("今日は", "です"), Pair("abc", ""), Pair("🚀は", "。"))

    /** 答えを混ぜたでたらめな列（2 つのつなぎを行き来する）。種固定。片割れの代用対が出た場面は捨てて作り直す */
    fun fuzz(count: Int = 50, ops: Int = 40, seed: Int = 20261130): List<Golden.Scene> {
        val rnd = Random(seed)
        val out = mutableListOf<Golden.Scene>()
        var n = 0
        while (out.size < count) {
            val s = fuzzScene(n++, rnd, ops)
            if (Golden.run(s).none { r -> (r.send + r.out).any { Golden.hasBrokenSurrogate(it) } }) out += s
        }
        return out
    }

    private fun fuzzScene(n: Int, rnd: Random, ops: Int): Golden.Scene {
        val settings = EngineSettings(liveConversion = n % 3 != 0, prediction = n % 4 == 0, predictionCount = if (n % 8 == 0) 2 else 5)
        val b = Builder("host-afuzz-%03d".format(n), "", "でたらめな列（答えも混ぜる。2 つのつなぎ）", settings = settings, snippets = "->\t→\n", predict = n % 4 == 0)
        b.prelude(1)
        b.prelude(2)
        b.keys(JA, 1)
        var cur = 1
        repeat(ops) {
            val r = rnd.nextInt(100)
            if (rnd.nextInt(10) == 0) cur = 3 - cur
            val requests = b.reranks.size + b.preds.size
            when {
                r < 55 || (r < 80 && requests == 0) -> b.keys(FUZZ_KEYS[rnd.nextInt(FUZZ_KEYS.size)], cur)
                r < 80 -> {
                    val usePred = b.preds.isNotEmpty() && (b.reranks.isEmpty() || rnd.nextInt(3) == 0)
                    fun pick(list: List<JSONObject>): JSONObject = if (rnd.nextInt(10) < 6) list.last() else list[rnd.nextInt(list.size)]
                    if (usePred) {
                        val p = pick(b.preds)
                        val id = if (rnd.nextInt(20) == 0) p.getLong("id") + 100 else p.getLong("id")
                        val items = p.getJSONArray("items").let { a -> (0 until a.length()).map { a.getJSONArray(it).getString(1) } }
                        b.answerPred(id, GoldenEngine.fuzzRanked(rnd, items))
                    } else {
                        val q = pick(b.reranks)
                        val id = if (rnd.nextInt(20) == 0) q.getLong("id") + 100 else q.getLong("id")
                        val cands = q.getJSONArray("candidates").let { a -> (0 until a.length()).map { a.getString(it) } }
                        b.answerRerank(id, GoldenEngine.fuzzRanked(rnd, cands))
                    }
                }
                r < 84 -> b.send(Protocol.encode("commitall", 800 + it), client = cur)
                r < 88 -> b.send(Protocol.encode("reset"), client = cur)
                r < 91 -> FUZZ_CTX[rnd.nextInt(FUZZ_CTX.size)].let { (l, rt) -> b.send(Protocol.encode("ctx", l, rt), client = cur) }
                r < 94 -> b.send(Protocol.encode("select", rnd.nextInt(-1, 4)), client = cur)
                r < 96 -> b.send(Protocol.encode("mode", rnd.nextInt(2)), client = cur)
                r < 98 -> b.send(Protocol.encode("focus", rnd.nextInt(2)), client = cur)
                else -> {
                    b.send(Protocol.encode("bye"), client = cur)
                    b.prelude(cur)
                }
            }
        }
        return b.build()
    }

    private const val RULES = "app=WindowsTerminal.exe&title=&start=ENGLISH;app=&title=%40claude-code&start=JAPANESE;app=claude.exe&title=&start=JAPANESE"
    private const val TERM = "WindowsTerminal.exe"

    private fun front(id: String, spec: String, note: String, rules: String = "", startMode: String = "LAST", block: Builder.() -> Unit): Golden.Scene =
        Builder(id, spec, note, startMode = startMode, appRules = rules).apply(block).build()

    /** 偽の辞書の「かな」の変換（確定すると、再変換のための読みを覚える） */
    private fun Builder.selectedWord() {
        prelude()
        keys("{Henkan}kana{Space}{Enter}")
        select("{かな}")
    }

    /** 再変換とアプリごとの打ち始め（`host-front.jsonl`。EngineHostTest の同じ名前の試験の流れ） */
    fun fronts(): List<Golden.Scene> = buildList {
        add(front("host-reconv-space", "4-9", "Space で選んだ文字を変換し直し、Esc で戻す") {
            selectedWord()
            keys("{Space}{Space}{Esc}")
        })
        add(front("host-reconv-henkan", "4-9", "変換キーは日本語オフでもオンにして始める") {
            selectedWord()
            keys("{Muhenkan}{Henkan}{Enter}")
        })
        add(front("host-reconv-ctrl-shift-r", "4-9", "Ctrl+Shift+R は日本語オン・オフのどちらからでも始める") {
            selectedWord()
            keys("{Ctrl+Shift+R}{Esc}{Muhenkan}")
            select("{かな}")
            keys("{Ctrl+Shift+R}{Esc}")
        })
        add(front("host-reconv-left-to-app", "4-9", "英数字だけの選択・秘密の欄・日本語オフの Space では始めない（日本語もオンにしない）") {
            selectedWord()
            keys("{Muhenkan}")
            select("abc")
            keys("{Ctrl+Shift+R}{Space}{Henkan}")
            select("abc")
            keys("{Space}")
            send(Protocol.encode("field", "secret", "", ""))
            select("{かな}")
            keys("{Henkan}{Muhenkan}{Ctrl+Shift+R}")
        })
        add(front("host-reconv-unreadable", "4-9", "読めない漢字は何もしない。変換キーは日本語オンにするだけ") {
            prelude()
            keys("{Henkan}")
            select("漢字")
            keys("{Space}{Muhenkan}")
            select("漢字")
            keys("{Ctrl+Shift+R}{Henkan}")
        })
        add(front("host-apps-enter", "2-6", "規則はアプリに入ったときだけ。同じ場所では本人の切り替えを保つ", RULES) {
            prelude(field = null)
            enter("claude.exe")
            enter(TERM, "PowerShell")
            keys("{Ctrl+Space}")
            send(Protocol.encode("focus", 0))
            enter(TERM, "PowerShell")
            enter("notepad.exe")
            enter(TERM, "PowerShell")
            send("bye")
        })
        add(front("host-apps-shell", "2-6", "タスクバー・検索はアプリを離れたと数えない。フォルダーの窓は数える", RULES) {
            prelude(field = null)
            enter("windowsterminal.exe", "PowerShell")
            keys("{Ctrl+Space}")
            enter("explorer.exe")
            enter("searchhost.exe", "検索")
            enter("windowsterminal.exe", "PowerShell")
            enter("explorer.exe", "ダウンロード")
            enter("windowsterminal.exe", "PowerShell")
        })
        add(front("host-apps-title", "2-6", "端末の中のタイトルの変化でそろえる。裏のウィンドウは見ない", RULES) {
            prelude(field = null)
            enter(TERM, "PowerShell")
            title("✳ Claude Code")
            keys("{Ctrl+Space}")
            title("◐ kanade-ime")
            title("◑ kanade-ime")
            title("PowerShell")
            title("✳ kanade-ime")
            title("PowerShell")
            send(Protocol.encode("focus", 0))
            title("✳ kanade-ime")
        })
        add(front("host-apps-late-title", "2-6", "キーで気づいたタイトルの変化は、次が切り替えのキーなら捨てる", RULES) {
            prelude(field = null)
            enter(TERM, "PowerShell")
            title("✳ x", late = true)
            keys("{Ctrl+Space}")
            enter("notepad.exe")
            enter(TERM, "PowerShell")
            title("✳ x", late = true)
            keys("ka")
        })
        add(front("host-apps-global", "2-6", "規則の無いアプリは全体の設定。秘密の欄は場所を動かさない。field の無いフロントは最初のキーで決める", RULES, "ENGLISH") {
            prelude(field = null)
            enter("notepad.exe")
            keys("{Ctrl+Space}")
            enter("notepad.exe")
            enter("claude.exe")
            keys("{Ctrl+Space}")
            send(Protocol.encode("focus", 1), Protocol.encode("field", "secret", "msedge.exe", ""))
            enter("claude.exe")
            keys("{Ctrl+Space}")
            send(Protocol.encode("focus", 1))
            keys("a")
        })
        add(front("host-apps-field-after-key", "2-6", "field より先にキーが来たら、アプリが分かった field でそろえ直す", RULES) {
            prelude(field = null)
            send(Protocol.encode("focus", 1))
            keys("a")
            send(Protocol.encode("field", "normal", "claude.exe", ""))
        })
        add(front("host-apps-fcitx", "2-6", "fcitx5 は enter で入力方式の切り替えを返す", RULES) {
            prelude(kind = "fcitx5", field = null)
            fun enterIm(app: String, title: String, why: String) = send(Protocol.encode("enter", app, title, why))
            send(Protocol.encode("focus", 1), Protocol.encode("field", "normal", "claude.exe", ""))
            enterIm("claude.exe", "", "focus")
            enterIm("claude.exe", "", "focus")
            enterIm(TERM, "zsh", "focus")
            enterIm(TERM, "✳ x", "title")
        })
        add(front("host-apps-fcitx-global", "2-6", "全体の「英字」は、規則の無いアプリで入力方式を英字にする", RULES, "ENGLISH") {
            prelude(kind = "fcitx5", field = null)
            send(Protocol.encode("enter", "gedit", "", "focus"))
            send(Protocol.encode("enter", "gedit", "b", "title"))
        })
    }

    fun record(dir: File) {
        File(dir, "host-front.jsonl").writeText(GoldenSeeds.recordLines(fronts()).joinToString("\n", postfix = "\n"))
        File(dir, "host-special.jsonl").writeText(GoldenSeeds.recordLines(specials()).joinToString("\n", postfix = "\n"))
        File(dir, "host-afuzz.jsonl").writeText(GoldenSeeds.recordLines(fuzz()).joinToString("\n", postfix = "\n"))
        File(dir, "host-voice.jsonl").writeText(GoldenVoice.recordAll().joinToString("\n", postfix = "\n"))
    }

    fun recordAll(): List<String> = GoldenSeeds.recordLines(fronts()) + GoldenSeeds.recordLines(specials()) + GoldenSeeds.recordLines(fuzz()) + GoldenVoice.recordAll()
}
