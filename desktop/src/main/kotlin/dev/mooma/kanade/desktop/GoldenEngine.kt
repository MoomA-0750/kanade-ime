package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.EngineSettings
import dev.mooma.kanade.core.ImeCommand
import dev.mooma.kanade.core.InputEngine
import dev.mooma.kanade.core.KeyInput
import dev.mooma.kanade.core.WidthTarget
import dev.mooma.kanade.core.dict.Snippets
import dev.mooma.kanade.core.log.FieldKind
import dev.mooma.kanade.core.log.InputEvent
import dev.mooma.kanade.core.log.LogField
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.random.Random

/**
 * 共通試験の engine 層（docs/GOLDEN.md の「engine の層」）。1 ステップ = エンジンの呼び出し 1 回（`op`）と、そのとき出た命令（`cmds`）。
 * 記録は 2 通りで作る: host の場面を流して EngineHost がエンジンを呼んだ順（[EngineHost.engineTap]）から作るものと、
 * 言語モデルの答えなどを場面に書いた engine 専用のもの。流し直しは EngineHost を通さず、素の [InputEngine] に op を流す
 */
object GoldenEngine {
    /** エンジンの呼び出し 1 回 */
    sealed interface Op {
        /** `handle`（キー・`select`・`mode`・`toggle`・`replaceLast`） */
        data class Input(val input: KeyInput) : Op
        data class CommitAll(val how: String) : Op
        data object Reset : Op
        data class Ctx(val left: String, val right: String) : Op
        data class Rerank(val id: Long, val ranked: List<String>) : Op
        data class PredRank(val id: Long, val ranked: List<String>) : Op
        data class Settings(val settings: EngineSettings) : Op
        data object ClearRerankCache : Op
        data class SetSnippets(val lines: List<String>) : Op

        // 入力の記録（場面の `record` が true のときだけ意味がある。docs/GOLDEN.md「入力の記録」）
        /** `logField` を入れる（違えば溜めたものを書き出す） */
        data class Field(val field: LogField) : Op
        /** `flushLog` */
        data object Flush : Op
        /** `logSource`（hw・soft・flick・glide・voice） */
        data class Source(val src: String) : Op
        /** `logBy`（`switch` のきっかけ） */
        data class By(val by: String) : Op
        /** `logVoice` */
        data class Voice(val mode: String, val model: String, val text: String, val audioMs: Long) : Op
        /** `logVoiceCommand` */
        data class VoiceCmd(val cmd: String) : Op
        /** `resetDirectTyped` */
        data object ResetDirect : Op

        // 再変換（`dict.reverse` で逆引きの辞書を付けた場面。Rust はフェーズ 3 まで未対応）
        /** `reconvert(text)`。null なら `consumed=false` で命令なし、そうでなければ `consumed=true` と命令 */
        data class Reconvert(val text: String) : Op
        /** `readingOf(text)`。答えは step の `ret`（読み、読めなければ null） */
        data class ReadingOf(val text: String) : Op
    }

    /**
     * `dict`: `none`（辞書なし）か `fake`（[Golden.FakeSource]。`predict` で予測も出す）か `system`（本物の辞書。[GoldenSystem]。
     * `sha256` は辞書のファイルのハッシュ、`now` は日付の候補の時刻、`userDict` はユーザー辞書の行）
     */
    data class Dict(
        val kind: String,
        val predict: Boolean = false,
        val sha256: Map<String, String> = emptyMap(),
        val now: String = "",
        val userDict: List<String> = emptyList(),
        /** 逆引きの辞書（`reverse.kdic`）を付ける（`sha256` にも入る）。Rust はフェーズ 3 まで未対応 */
        val reverse: Boolean = false,
        /** 打ち間違いの直し（`typoCorrection`。フリック専用）を付ける。Rust はフェーズ 3 まで未対応 */
        val typo: Boolean = false,
    )

    class Scene(
        val id: String,
        val spec: String,
        val note: String,
        val dict: Dict,
        val settings: EngineSettings,
        val snippets: List<String>,
        val ops: List<Op>,
        /** host の場面から作ったなら、その場面（`ファイル:id`） */
        val from: String = "",
        /** 入力の記録を取るか（取るなら各ステップに `log` を書く） */
        val record: Boolean = false,
        /** 各 op の時刻（ms。空なら全部 0） */
        val times: List<Long> = emptyList(),
    )

    /** [consumed] は `handle` のときだけ（ほかは null）。[log] は記録を取る場面だけ（取らなければ null） */
    class Step(
        val op: Op, val cmds: List<ImeCommand>, val consumed: Boolean?, val t: Long = 0, val log: List<InputEvent>? = null,
        /** `readingOf` の答え（op が `ReadingOf` のときだけ非 null。中の値が null なら読めない） */
        val ret: Ret? = null,
    )

    class Ret(val value: String?)

    /** エンジンと、時計・記録の受け口 */
    class Box(val engine: InputEngine, val record: Boolean) {
        var now = 0L
        val events = mutableListOf<InputEvent>()

        init {
            engine.clock = { now }
            if (record) engine.recorder = { events += it }
        }
    }

    fun newEngine(dict: Dict, settings: EngineSettings, snippets: List<String>): InputEngine {
        val source = when (dict.kind) {
            "none" -> null
            "fake" -> Golden.FakeSource(dict.predict)
            "system" -> GoldenSystem.source(dict)
            else -> error("辞書 ${dict.kind} はまだ流せない")
        }
        return InputEngine(settings, source).apply { if (snippets.isNotEmpty()) this.snippets = Snippets.parse(snippets.joinToString("\n")) }
    }

    /** 時刻 [t] で op を 1 つ流す（出た記録の出来事も拾う） */
    fun apply(box: Box, op: Op, t: Long): Step {
        box.now = t
        box.events.clear()
        val s = apply(box.engine, op)
        return Step(op, s.cmds, s.consumed, t, if (box.record) box.events.toList() else null, s.ret)
    }

    fun apply(engine: InputEngine, op: Op): Step = when (op) {
        is Op.Input -> engine.handle(op.input).let { Step(op, it.commands, it.consumed) }
        is Op.CommitAll -> Step(op, engine.commitAll(op.how), null)
        Op.Reset -> Step(op, emptyList<ImeCommand>().also { engine.reset() }, null)
        is Op.Ctx -> {
            engine.leftContext = op.left
            engine.rightContext = op.right
            Step(op, emptyList(), null)
        }
        is Op.Rerank -> Step(op, engine.onReranked(op.id, op.ranked), null)
        is Op.PredRank -> Step(op, engine.onPredictionsRanked(op.id, op.ranked), null)
        is Op.Settings -> Step(op, emptyList<ImeCommand>().also { engine.settings = op.settings }, null)
        Op.ClearRerankCache -> Step(op, emptyList<ImeCommand>().also { engine.clearRerankCache() }, null)
        is Op.SetSnippets -> Step(op, emptyList<ImeCommand>().also { engine.snippets = Snippets.parse(op.lines.joinToString("\n")) }, null)
        is Op.Field -> Step(op, emptyList<ImeCommand>().also { engine.logField = op.field }, null)
        Op.Flush -> Step(op, emptyList<ImeCommand>().also { engine.flushLog() }, null)
        is Op.Source -> Step(op, emptyList<ImeCommand>().also { engine.logSource = op.src }, null)
        is Op.By -> Step(op, emptyList<ImeCommand>().also { engine.logBy = op.by }, null)
        is Op.Voice -> Step(op, emptyList<ImeCommand>().also { engine.logVoice(op.mode, op.model, op.text, op.audioMs) }, null)
        is Op.VoiceCmd -> Step(op, emptyList<ImeCommand>().also { engine.logVoiceCommand(op.cmd) }, null)
        Op.ResetDirect -> Step(op, emptyList<ImeCommand>().also { engine.resetDirectTyped() }, null)
        is Op.Reconvert -> engine.reconvert(op.text).let { Step(op, it.orEmpty(), it != null) }
        is Op.ReadingOf -> Step(op, emptyList(), null, ret = Ret(engine.readingOf(op.text)))
    }

    /** 素の [InputEngine] に op を流す */
    fun run(scene: Scene): List<Step> {
        val box = Box(newEngine(scene.dict, scene.settings, scene.snippets), scene.record)
        return scene.ops.mapIndexed { i, op -> apply(box, op, scene.times.getOrElse(i) { 0L }) }
    }

    // ---- host の場面から ----

    /** host の場面を流し、EngineHost がエンジンを呼んだ順を engine 層の場面にする（結果も EngineHost の中で出たもの） */
    fun fromHost(file: String, scene: Golden.Scene): Pair<Scene, List<Step>> {
        val (_, calls) = Golden.runWithCalls(scene)
        val steps = calls.map { c ->
            when (c) {
                is EngineCall.Handle -> Step(Op.Input(c.input), c.result.commands, c.result.consumed)
                is EngineCall.Reconvert -> Step(Op.Reconvert(c.text), c.commands.orEmpty(), c.commands != null)
                is EngineCall.CommitAll -> Step(Op.CommitAll(c.how), c.commands, null)
                is EngineCall.Context -> Step(Op.Ctx(c.left, c.right), emptyList(), null)
                EngineCall.Reset -> Step(Op.Reset, emptyList(), null)
                is EngineCall.Reranked -> Step(Op.Rerank(c.id, c.ranked), c.commands, null)
                is EngineCall.PredictionsRanked -> Step(Op.PredRank(c.id, c.ranked), c.commands, null)
            }
        }
        val e = Scene(
            scene.id, scene.spec, scene.note, Dict(scene.dict), scene.settings, scene.snippets.lines().filter { it.isNotEmpty() },
            steps.map { it.op }, "$file:${scene.id}",
        )
        return e to steps
    }

    // ---- engine 専用の場面を作る道具 ----

    /** エンジンを動かしながら op を積む（言語モデルの答えは、出た依頼を見て決める） */
    class Builder(val dict: Dict, val settings: EngineSettings, val snippets: List<String> = emptyList(), val record: Boolean = false) {
        private val box = Box(newEngine(dict, settings, snippets), record)
        val engine get() = box.engine
        val ops = mutableListOf<Op>()
        val times = mutableListOf<Long>()
        val reranks = mutableListOf<ImeCommand.RequestRerank>()
        val preds = mutableListOf<ImeCommand.RequestPredictionRank>()

        /** 次の op の時刻（記録を取る場面は正の値で始め、op ごとに [step] ずつ進める。記録を取らない場面は 0 のまま） */
        var now = if (record) 1_000_000L else 0L
        var step = if (record) 10L else 0L

        /** 時計を [ms] 進める */
        fun later(ms: Long) {
            now += ms
        }

        fun op(o: Op): Step {
            val s = apply(box, o, now)
            ops += o
            times += now
            now += step
            for (c in s.cmds) {
                if (c is ImeCommand.RequestRerank) reranks += c
                if (c is ImeCommand.RequestPredictionRank) preds += c
            }
            return s
        }

        /** キーの並び（`{BS}` などの印と文字。`{{` は `{`） */
        fun keys(script: String) = parseKeys(script).forEach { op(Op.Input(it)) }
        fun input(i: KeyInput) = op(Op.Input(i))
        fun rerank(id: Long, ranked: List<String>) = op(Op.Rerank(id, ranked))
        fun predRank(id: Long, ranked: List<String>) = op(Op.PredRank(id, ranked))
        fun reconvert(text: String) = op(Op.Reconvert(text))
        fun readingOf(text: String) = op(Op.ReadingOf(text))
        val lastRerank get() = reranks.last()
        val lastPred get() = preds.last()

        /** 最後の並べ替えの依頼に、候補を逆の順にして答える */
        fun answerReversed() = rerank(lastRerank.id, lastRerank.candidates.reversed())
    }

    internal fun scene(id: String, spec: String, note: String, b: Builder) =
        Scene(id, spec, note, b.dict, b.settings, b.snippets, b.ops.toList(), record = b.record, times = if (b.record) b.times.toList() else emptyList())

    internal fun build(dict: Dict = Dict("fake"), settings: EngineSettings = EngineSettings(), snippets: List<String> = emptyList(), block: Builder.() -> Unit) =
        Builder(dict, settings, snippets).apply { input(KeyInput.SetJapanese(true)) }.apply(block)

    /** かなの読み（2 文字）を作る綴り。並べ替えの覚え（64 件）を溢れさせるのに使う */
    private val SYLLABLES = listOf(
        "ka", "ki", "ku", "ke", "ko", "sa", "si", "su", "se", "so", "ta", "ti", "tu", "te", "to", "na", "ni", "nu", "ne", "no",
        "ha", "hi", "hu", "he", "ho", "ma", "mi", "mu", "me", "mo", "ya", "yu", "yo", "ra", "ri", "ru", "re", "ro", "wa", "ga",
        "gi", "gu", "ge", "go", "za", "zi", "zu", "ze", "zo", "da", "de", "do", "ba", "bi", "bu", "be", "bo", "pa", "pi", "pu",
        "pe", "po", "ja", "ju", "jo", "fa", "fu", "fo", "va", "vu",
    )

    /** engine 専用の場面（言語モデルの答え・覚え・予測・辞書なし・ReplaceLast など） */
    fun specials(): List<Scene> = buildList {
        add(scene("lm-delayed-and-stale", "3-3", "並べ替えの答えが遅れて届く・古い id で届く・空で届く", build {
            keys("ai")
            val first = lastRerank
            keys("u")
            rerank(first.id, first.candidates.reversed()) // 古い id は捨てる
            rerank(lastRerank.id, emptyList()) // 空の答えは捨てる
            answerReversed()
            answerReversed() // 同じ id の 2 回目（待っている依頼はもう無い）
            keys("{BS}")
            answerReversed()
            keys("{ENT}")
        }))
        add(scene("lm-reorder", "3-3", "答えの順が入れ替わる（新しい依頼の答えが先、古いものが後）", build {
            keys("ka")
            val a = lastRerank
            keys("ki")
            val b = lastRerank
            rerank(b.id, listOf("ZZ") + b.candidates) // 候補に無い文字が 1 位
            rerank(a.id, a.candidates.reversed())
            keys("{SP}")
            keys("{ENT}")
        }))
        add(scene("lm-editing-inside", "3-3", "カーソルを途中に動かしているあいだの答えは見た目を変えない", build {
            keys("kana")
            keys("{L}")
            answerReversed()
            keys("{END}")
            answerReversed()
            keys("{ENT}")
        }))
        add(scene("lm-cache-64", "3-8", "並べ替えの覚えは 64 件。引くと新しい側へ動き、溢れたら一番古いものを捨てる", build {
            val words = SYLLABLES.take(66).map { "a$it" }
            for (w in words.take(64)) {
                keys(w)
                answerReversed()
                keys("{ESC}")
            }
            keys(words[0]) // 覚えにある（新しい側へ動く）
            keys("{ESC}")
            keys(words[64]) // 新しい読み。溢れて words[1] を捨てる
            answerReversed()
            keys("{ESC}")
            keys(words[1]) // 捨てたので依頼が出る
            keys("{ESC}")
            keys(words[0]) // まだ覚えている
            keys("{ESC}")
            keys(words[2])
            keys("{ESC}")
        }))
        add(scene("lm-cache-cleared", "3-8", "設定を替える・覚えを捨てると、同じ読みでも依頼が出る", build {
            keys("aka")
            answerReversed()
            keys("{ESC}aka{ESC}")
            op(Op.Settings(settings))
            keys("aka")
            answerReversed()
            keys("{ESC}")
            op(Op.ClearRerankCache)
            keys("aka{ESC}")
            op(Op.Ctx("前の文", ""))
            keys("aka{ESC}")
        }))
        add(scene("lm-segment", "4-2", "文節の並べ替え（前後の文節を付けた文）。合わない答え・古い答え・覚え", build {
            keys("aiueo{SP}")
            val s0 = lastRerank
            rerank(s0.id, listOf("X" + s0.candidates[0])) // 前が合わない
            rerank(s0.id, s0.candidates.reversed())
            keys("{R}")
            val s1 = lastRerank
            keys("{L}") // 並べ替え済みの文節へ戻る（古い文節の依頼が残る）
            rerank(s1.id, s1.candidates.reversed()) // 焦点の外の文節に入る
            keys("{R}{SR}")
            val s2 = lastRerank
            keys("{SP}")
            rerank(s2.id, s2.candidates.reversed()) // 選び直した後の答え
            keys("{ESC}{SP}") // やめてもう一度。覚えから入れる
            keys("{D}{D}{ENT}")
        }))
        add(scene("lm-during-convert", "4-1", "変換中に、入力中の文全体の依頼の答えが届いても使わない", build {
            keys("kaki")
            val sentence = lastRerank
            keys("{SP}")
            rerank(sentence.id, sentence.candidates.reversed())
            keys("{ENT}")
        }))
        add(scene("lm-emoji-after-empty", "6-5", "Backspace で読みを空にしたあと、絵文字の名前を打っている最中に古い答えが届く", build {
            keys("a")
            val r = lastRerank
            keys("{BS}:r")
            rerank(r.id, r.candidates.reversed())
            keys("{ESC}")
        }))
        add(scene("lm-mode-off-after-empty", "2-1", "Backspace で読みを空にしてから日本語を切ったあとに、古い答えが届く", build {
            keys("a")
            val r = lastRerank
            keys("{BS}")
            input(KeyInput.SetJapanese(false))
            rerank(r.id, r.candidates.reversed())
            keys("a")
        }))
        add(scene("replace-last", "3-1", "ReplaceLast（フリックのトグル・濁点）。入力中でない・変換中・直接入力", build {
            input(KeyInput.ReplaceLast("が", 1))
            keys("ka")
            input(KeyInput.ReplaceLast("が", 1))
            input(KeyInput.ReplaceLast("kya", 2))
            input(KeyInput.ReplaceLast("ぱ", 0))
            keys("k")
            input(KeyInput.ReplaceLast("ti", 1))
            keys("{SP}")
            input(KeyInput.ReplaceLast("x", 1))
            keys("{ENT}")
            input(KeyInput.SetJapanese(false))
            input(KeyInput.ReplaceLast("y", 1))
        }))
        add(scene("prediction-rank", "3-5", "予測の候補の並べ替え（答え・古い答え・Tab の後・覚え）", build(Dict("fake", true), EngineSettings(prediction = true)) {
            keys("kaki")
            val p1 = lastPred
            keys("ku")
            predRank(p1.id, p1.items.map { it.second }.reversed()) // 古い
            predRank(lastPred.id, emptyList())
            predRank(lastPred.id, lastPred.items.map { it.second }.reversed())
            keys("{BS}ku") // 同じ組なので覚えから（依頼しない）
            keys("ke")
            val p4 = lastPred
            keys("{TAB}")
            predRank(p4.id, p4.items.map { it.second }.reversed()) // Tab で選び始めた後は並びを変えない
            keys("{TAB}{TAB}{ENT}")
            keys("kau") // 読みの分からない組は依頼しない
            keys("{ESC}kann{ESC}") // 「ん」で終わると予測が無い
            keys("kaki")
            val p5 = lastPred
            keys("{SP}")
            predRank(p5.id, p5.items.map { it.second }.reversed()) // 変換中は覚えるだけ
            keys("{ESC}{ESC}")
            input(KeyInput.SelectCandidate(1))
            keys("kaki")
            input(KeyInput.SelectCandidate(2))
        }))
        add(scene("prediction-live-off", "3-5", "ライブ変換を切った予測（読みと同じ表記は出さない）", build(Dict("fake", true), EngineSettings(prediction = true, liveConversion = false, predictionCount = 2)) {
            keys("kaki")
            predRank(lastPred.id, listOf("《かきか》"))
            keys("{SP}{ENT}")
        }))
        add(scene("dict-none", "3-1", "辞書なし（変換できない。Space は何もしない）", build(Dict("none")) {
            keys("nihongo{SP}{SSP}{SR}{F7}{ENT}")
            keys("[{SP}{ENT}")
            keys(":tada:")
            keys("abc{L}{BS}{ESC}")
        }))
        add(scene("dict-none-prediction", "3-5", "辞書なしで予測を有効にしても何も出ない", build(Dict("none"), EngineSettings(prediction = true)) {
            keys("kakiku{ENT}")
        }))
        add(scene("ops-settings-snippets", "6-2", "設定・スニペットの差し替え", build(snippets = listOf("-> →")) {
            keys("a->")
            op(Op.SetSnippets(listOf("@@ me@example.com", "ka カ")))
            keys("a->{ENT}ka@@")
            op(Op.Settings(EngineSettings(fullWidthSymbols = false, punctuation = "，．", pairBrackets = false)))
            keys("a,b.[1]{ENT}")
            op(Op.Settings(EngineSettings(emojiPrefix = ';', emojiPrefixTwice = true)))
            keys(";;tada;{ENT}")
        }))
        add(scene("commit-all-hows", "3-3", "commitAll のきっかけの種類と、何もないときの commitAll", build {
            op(Op.CommitAll("focus"))
            keys("ka")
            op(Op.CommitAll("other"))
            keys("ki{SP}")
            op(Op.CommitAll("focus"))
            keys(":sm")
            op(Op.CommitAll("focus"))
            op(Op.Reset)
            op(Op.Reset)
        }))
    }

    // ---- でたらめな列（答えも混ぜる） ----

    private val FUZZ_KEYS: List<KeyInput> = buildList {
        for (c in "aiueokstnhmyrwgzdbpcjfvlxq-,.'[]/~1239!@>:") add(KeyInput.Text(c))
        addAll(
            listOf(
                KeyInput.Backspace, KeyInput.DeleteForward, KeyInput.Enter, KeyInput.Space, KeyInput.ShiftSpace, KeyInput.Escape,
                KeyInput.Up, KeyInput.Down, KeyInput.Left, KeyInput.Right, KeyInput.Home, KeyInput.End, KeyInput.ShiftLeft,
                KeyInput.ShiftRight, KeyInput.Tab, KeyInput.Other, KeyInput.ToggleJapanese, KeyInput.SetJapanese(true), KeyInput.SetJapanese(false),
                KeyInput.SelectCandidate(-1), KeyInput.SelectCandidate(0), KeyInput.SelectCandidate(2), KeyInput.SelectCandidate(7),
                KeyInput.SelectCandidate(12), KeyInput.ReplaceLast("が", 1), KeyInput.ReplaceLast("ぱ", 1), KeyInput.ReplaceLast("kya", 2),
                KeyInput.ReplaceLast("", 1), KeyInput.ReplaceLast("x", 0),
            ),
        )
        for (t in WidthTarget.entries) add(KeyInput.ConvertWidth(t))
    }

    private val FUZZ_LEFT = listOf("", "今日は", "abc", "ですが、", "🚀は")
    private val FUZZ_RIGHT = listOf("", "です", "。")

    /** 答えの変え方: 混ぜる・逆・空・候補に無い文字・前後が合わない（文節）・重ね */
    internal fun fuzzRanked(rnd: Random, cands: List<String>): List<String> = when (rnd.nextInt(6)) {
        0 -> cands.shuffled(rnd)
        1 -> cands.reversed()
        2 -> emptyList()
        3 -> listOf("ZZ" + cands.firstOrNull().orEmpty()) + cands.shuffled(rnd)
        4 -> cands.map { it.drop(1) }.shuffled(rnd)
        else -> cands + cands.reversed()
    }

    internal fun fuzzScene(n: Int, rnd: Random, ops: Int, idPrefix: String = "efuzz", dictOf: (Int) -> Dict = ::fuzzDict): Scene {
        val dict = dictOf(n)
        val settings = EngineSettings(
            liveConversion = n % 3 != 0, prediction = n % 4 == 0 || n % 10 == 9, emojiPrefixTwice = n % 9 == 8,
            predictionCount = if (n % 8 == 0) 2 else 5,
        )
        val b = Builder(dict, settings, listOf("-> →", "@@ me@example.com")).apply { input(KeyInput.SetJapanese(true)) }
        repeat(ops) {
            val r = rnd.nextInt(100)
            val requests = b.reranks.size + b.preds.size
            when {
                r < 60 || (r < 85 && requests == 0) -> b.input(FUZZ_KEYS[rnd.nextInt(FUZZ_KEYS.size)])
                r < 85 -> {
                    val usePred = b.preds.isNotEmpty() && (b.reranks.isEmpty() || rnd.nextInt(3) == 0)
                    // 最新の依頼が多め、ほかは古い依頼か、どの依頼でもない id
                    fun <T> pick(list: List<T>): T = if (rnd.nextInt(10) < 6) list.last() else list[rnd.nextInt(list.size)]
                    if (usePred) {
                        val p = pick(b.preds)
                        val id = if (rnd.nextInt(20) == 0) p.id + 100 else p.id
                        b.predRank(id, fuzzRanked(rnd, p.items.map { it.second }))
                    } else {
                        val q = pick(b.reranks)
                        val id = if (rnd.nextInt(20) == 0) q.id + 100 else q.id
                        b.rerank(id, fuzzRanked(rnd, q.candidates))
                    }
                }
                r < 90 -> b.op(Op.CommitAll(if (rnd.nextBoolean()) "focus" else "other"))
                r < 94 -> b.op(Op.Reset)
                r < 97 -> b.op(Op.Ctx(FUZZ_LEFT[rnd.nextInt(FUZZ_LEFT.size)], FUZZ_RIGHT[rnd.nextInt(FUZZ_RIGHT.size)]))
                rnd.nextBoolean() -> b.op(Op.ClearRerankCache)
                else -> b.op(Op.Settings(b.engine.settings.copy(liveConversion = !b.engine.settings.liveConversion)))
            }
        }
        return Scene("$idPrefix-%03d".format(n), "", "でたらめな op（答えも混ぜる）", b.dict, b.settings, b.snippets, b.ops.toList())
    }

    private fun fuzzDict(n: Int) = if (n % 10 == 9) Dict("none") else Dict("fake", predict = n % 4 == 0)

    /** でたらめな列。片割れの代用対が出た場面は捨てて、同じ乱数の続きで作り直す（件数は [count] にそろえる） */
    fun fuzz(count: Int = 100, ops: Int = 40, seed: Int = 20261127): List<Scene> {
        val rnd = Random(seed)
        val out = mutableListOf<Scene>()
        while (out.size < count) {
            val s = fuzzScene(out.size, rnd, ops)
            if (!Golden.hasBrokenSurrogate(toJson(s, run(s)))) out += s
        }
        return out
    }

    // ---- キーの印 ----

    private val TOKENS: Map<String, KeyInput> = mapOf(
        "{BS}" to KeyInput.Backspace, "{ENT}" to KeyInput.Enter, "{SP}" to KeyInput.Space, "{SSP}" to KeyInput.ShiftSpace,
        "{ESC}" to KeyInput.Escape, "{TAB}" to KeyInput.Tab, "{U}" to KeyInput.Up, "{D}" to KeyInput.Down, "{L}" to KeyInput.Left,
        "{R}" to KeyInput.Right, "{HOME}" to KeyInput.Home, "{END}" to KeyInput.End, "{DEL}" to KeyInput.DeleteForward,
        "{SL}" to KeyInput.ShiftLeft, "{SR}" to KeyInput.ShiftRight, "{OTH}" to KeyInput.Other,
    ) + WidthTarget.entries.associate { "{F${6 + it.ordinal}}" to KeyInput.ConvertWidth(it) }
    private val TOKEN_OF: Map<KeyInput, String> = TOKENS.entries.associate { it.value to it.key }

    fun parseKeys(script: String): List<KeyInput> {
        val out = mutableListOf<KeyInput>()
        var i = 0
        while (i < script.length) {
            if (script[i] == '{' && script.startsWith("{{", i)) {
                out += KeyInput.Text('{')
                i += 2
                continue
            }
            if (script[i] == '{') {
                val end = script.indexOf('}', i)
                out += TOKENS[script.substring(i, end + 1)] ?: error("知らない印: ${script.substring(i, end + 1)}")
                i = end + 1
                continue
            }
            out += KeyInput.Text(script[i])
            i++
        }
        return out
    }

    // ---- JSON ----

    fun cmdJson(c: ImeCommand): JSONObject = when (c) {
        is ImeCommand.SetComposing -> JSONObject().put("c", "compose").put("text", c.text).put("segs", JSONArray(c.segmentLengths))
            .put("focus", c.focused).put("cursor", c.cursor)
        is ImeCommand.Commit -> JSONObject().put("c", "commit").put("text", c.text)
        is ImeCommand.ModeChanged -> JSONObject().put("c", "mode").put("on", c.japanese)
        is ImeCommand.ShowCandidates -> JSONObject().put("c", "cands").put("candidates", JSONArray(c.candidates)).put("selected", c.selected)
            .put("anchor", c.anchorOffset).put("labels", JSONArray().also { a -> c.labels.forEach { a.put(it ?: JSONObject.NULL) } })
            .put("prediction", c.prediction)
        is ImeCommand.ReplaceBeforeCursor -> JSONObject().put("c", "replace").put("expected", c.expected).put("typed", c.typed.toString())
            .put("replacement", c.replacement)
        ImeCommand.HideCandidates -> JSONObject().put("c", "hidecands")
        is ImeCommand.RequestRerank -> JSONObject().put("c", "rerank").put("id", c.id).put("left", c.leftContext).put("reading", c.reading)
            .put("candidates", JSONArray(c.candidates)).put("right", c.rightContext).put("sentence", c.sentence)
        is ImeCommand.RequestPredictionRank -> JSONObject().put("c", "predRank").put("id", c.id).put("left", c.leftContext)
            .put("items", JSONArray(c.items.map { JSONArray(listOf(it.first, it.second)) }))
    }

    private fun inputJson(i: KeyInput): JSONObject = when (i) {
        is KeyInput.Text -> JSONObject().put("op", "key").put("k", i.char.toString())
        is KeyInput.SelectCandidate -> JSONObject().put("op", "select").put("index", i.index)
        is KeyInput.SetJapanese -> JSONObject().put("op", "mode").put("on", i.on)
        KeyInput.ToggleJapanese -> JSONObject().put("op", "toggle")
        is KeyInput.ReplaceLast -> JSONObject().put("op", "replaceLast").put("text", i.text).put("count", i.count)
        else -> JSONObject().put("op", "key").put("k", TOKEN_OF[i] ?: error("印の無いキー: $i"))
    }

    private fun stepJson(s: Step): JSONObject {
        val o = when (val op = s.op) {
            is Op.Input -> inputJson(op.input)
            is Op.CommitAll -> JSONObject().put("op", "commitAll").put("how", op.how)
            Op.Reset -> JSONObject().put("op", "reset")
            is Op.Ctx -> JSONObject().put("op", "ctx").put("left", op.left).put("right", op.right)
            is Op.Rerank -> JSONObject().put("op", "rerank").put("id", op.id).put("ranked", JSONArray(op.ranked))
            is Op.PredRank -> JSONObject().put("op", "predRank").put("id", op.id).put("ranked", JSONArray(op.ranked))
            is Op.Settings -> JSONObject().put("op", "settings").put("settings", Golden.settingsJson(op.settings))
            Op.ClearRerankCache -> JSONObject().put("op", "clearRerankCache")
            is Op.SetSnippets -> JSONObject().put("op", "snippets").put("snippets", JSONArray(op.lines))
            is Op.Field -> JSONObject().put("op", "field").put("kind", op.field.kind.name.lowercase()).put("app", op.field.app)
                .put("fld", op.field.fld).put("limited", op.field.limited)
            Op.Flush -> JSONObject().put("op", "flush")
            is Op.Source -> JSONObject().put("op", "source").put("src", op.src)
            is Op.By -> JSONObject().put("op", "by").put("by", op.by)
            is Op.Voice -> JSONObject().put("op", "voice").put("mode", op.mode).put("model", op.model).put("text", op.text).put("audioMs", op.audioMs)
            is Op.VoiceCmd -> JSONObject().put("op", "voiceCmd").put("cmd", op.cmd)
            Op.ResetDirect -> JSONObject().put("op", "resetDirect")
            is Op.Reconvert -> JSONObject().put("op", "reconvert").put("text", op.text)
            is Op.ReadingOf -> JSONObject().put("op", "readingOf").put("text", op.text)
        }
        if (s.t != 0L) o.put("t", s.t)
        o.put("cmds", JSONArray(s.cmds.map { cmdJson(it) }))
        if (s.consumed != null) o.put("consumed", s.consumed)
        if (s.ret != null) o.put("ret", s.ret.value ?: JSONObject.NULL)
        if (s.log != null) o.put("log", JSONArray(s.log.map { eventJson(it) }))
        return o
    }

    /** 入力の記録の出来事（`t` と `seq` を除く。docs/GOLDEN.md） */
    fun eventJson(e: InputEvent): JSONObject {
        val o = JSONObject().put("ev", e.ev)
        for ((k, v) in e.fields) if (k != "seq") o.put(k, logValue(v))
        return o
    }

    private fun logValue(v: Any?): Any = when (v) {
        null -> JSONObject.NULL
        is Map<*, *> -> JSONObject().also { o -> v.forEach { (k, x) -> o.put(k as String, logValue(x)) } }
        is List<*> -> JSONArray(v.map { logValue(it) })
        else -> v
    }

    fun toJson(scene: Scene, steps: List<Step>): String {
        val dict = JSONObject().put("kind", scene.dict.kind)
        if (scene.dict.kind == "fake") dict.put("predict", scene.dict.predict)
        if (scene.dict.kind == "system") {
            dict.put("sha256", JSONObject(scene.dict.sha256.toSortedMap())).put("now", scene.dict.now).put("userDict", JSONArray(scene.dict.userDict))
            if (scene.dict.reverse) dict.put("reverse", true)
            if (scene.dict.typo) dict.put("typo", true)
        }
        val o = JSONObject().put("v", Golden.VERSION).put("id", scene.id).put("spec", scene.spec).put("note", scene.note).put("layer", "engine")
            .put("dict", dict).put("settings", Golden.settingsJson(scene.settings)).put("snippets", JSONArray(scene.snippets))
            .put("userDict", JSONArray()).put("steps", JSONArray(steps.map { stepJson(it) }))
        if (scene.from.isNotEmpty()) o.put("from", scene.from)
        if (scene.record) o.put("record", true)
        return o.toString()
    }

    private fun dictOf(d: JSONObject): Dict {
        val sha = d.optJSONObject("sha256")
        return Dict(
            d.getString("kind"), d.optBoolean("predict", false), sha?.keySet()?.associateWith { sha.getString(it) }.orEmpty(),
            d.optString("now"), d.optJSONArray("userDict")?.strings().orEmpty(), d.optBoolean("reverse", false), d.optBoolean("typo", false),
        )
    }

    private fun JSONArray.strings() = (0 until length()).map { getString(it) }

    private fun opOf(s: JSONObject): Op = when (val op = s.getString("op")) {
        "key" -> Op.Input(s.getString("k").let { k -> if (k.length == 1) KeyInput.Text(k[0]) else TOKENS[k] ?: error("知らない印: $k") })
        "select" -> Op.Input(KeyInput.SelectCandidate(s.getInt("index")))
        "mode" -> Op.Input(KeyInput.SetJapanese(s.getBoolean("on")))
        "toggle" -> Op.Input(KeyInput.ToggleJapanese)
        "replaceLast" -> Op.Input(KeyInput.ReplaceLast(s.getString("text"), s.getInt("count")))
        "commitAll" -> Op.CommitAll(s.getString("how"))
        "reset" -> Op.Reset
        "ctx" -> Op.Ctx(s.getString("left"), s.getString("right"))
        "rerank" -> Op.Rerank(s.getLong("id"), s.getJSONArray("ranked").strings())
        "predRank" -> Op.PredRank(s.getLong("id"), s.getJSONArray("ranked").strings())
        "settings" -> Op.Settings(Golden.settingsOf(s.getJSONObject("settings")))
        "clearRerankCache" -> Op.ClearRerankCache
        "snippets" -> Op.SetSnippets(s.getJSONArray("snippets").strings())
        "field" -> Op.Field(LogField(FieldKind.valueOf(s.getString("kind").uppercase()), s.getString("app"), s.getString("fld"), s.getBoolean("limited")))
        "flush" -> Op.Flush
        "source" -> Op.Source(s.getString("src"))
        "by" -> Op.By(s.getString("by"))
        "voice" -> Op.Voice(s.getString("mode"), s.getString("model"), s.getString("text"), s.getLong("audioMs"))
        "voiceCmd" -> Op.VoiceCmd(s.getString("cmd"))
        "resetDirect" -> Op.ResetDirect
        "reconvert" -> Op.Reconvert(s.getString("text"))
        "readingOf" -> Op.ReadingOf(s.getString("text"))
        else -> error("知らない op: $op")
    }

    /** 記録の 1 行の場面だけ（dictool の bench-engine 用。org.json の型を外へ出さない） */
    fun parseScene(line: String): Scene = parse(line).first

    /** 記録したステップ（`cmds`・`log` は JSON のまま。`log` は記録を取る場面だけ） */
    class Recorded(val cmds: List<JSONObject>, val consumed: Boolean?, val log: List<JSONObject>?, val ret: Ret? = null)

    /** 記録の 1 行を、場面と、記録したステップに分ける */
    fun parse(line: String): Pair<Scene, List<Recorded>> {
        val j = JSONObject(line)
        require(j.getInt("v") == Golden.VERSION) { "版が違う: ${j.getInt("v")}" }
        require(j.getString("layer") == "engine") { "層 ${j.getString("layer")} は engine ではない" }
        val d = j.getJSONObject("dict")
        val arr = j.getJSONArray("steps")
        val ops = mutableListOf<Op>()
        val times = mutableListOf<Long>()
        val recorded = mutableListOf<Recorded>()
        for (i in 0 until arr.length()) {
            val s = arr.getJSONObject(i)
            ops += opOf(s)
            times += s.optLong("t", 0L)
            val cmds = s.getJSONArray("cmds")
            val log = s.optJSONArray("log")?.let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
            recorded += Recorded((0 until cmds.length()).map { cmds.getJSONObject(it) }, if (s.has("consumed")) s.getBoolean("consumed") else null, log,
                if (s.has("ret")) Ret(if (s.isNull("ret")) null else s.getString("ret")) else null)
        }
        val record = j.optBoolean("record", false)
        val scene = Scene(
            j.getString("id"), j.optString("spec"), j.optString("note"), dictOf(d),
            Golden.settingsOf(j.getJSONObject("settings")), j.getJSONArray("snippets").strings(), ops, j.optString("from"),
            record, if (times.any { it != 0L }) times else emptyList(),
        )
        return scene to recorded
    }

    // ---- 記録 ----

    internal fun check(id: String, json: String): String {
        require(!Golden.hasBrokenSurrogate(json)) { "$id: 片割れの代用対が入った" }
        return json
    }

    fun recordFromHost(file: String, scenes: List<Golden.Scene>): List<String> =
        scenes.map { s -> fromHost(file, s).let { (e, steps) -> check(e.id, toJson(e, steps)) } }

    fun recordScenes(scenes: List<Scene>): List<String> = scenes.map { check(it.id, toJson(it, run(it))) }

    fun record(dir: File) {
        dir.mkdirs()
        fun write(name: String, lines: List<String>) = File(dir, name).writeText(lines.joinToString("\n", postfix = "\n"))
        write("engine-seeds.jsonl", recordFromHost("seeds.jsonl", GoldenSeeds.seeds()))
        write("engine-fuzz.jsonl", recordFromHost("fuzz.jsonl", GoldenSeeds.fuzz()))
        write("engine-special.jsonl", recordScenes(specials()))
        write("engine-efuzz.jsonl", recordScenes(fuzz()))
        write("engine-log.jsonl", recordScenes(GoldenLog.scenes()))
        // 本物の辞書の場面は、辞書があるとき（KANADE_DICT_DIR）だけ作り直す。無ければ前の記録を残す
        if (GoldenSystem.available()) write("engine-system.jsonl", recordScenes(GoldenSystem.scenes()))
        if (GoldenSystem.reconvAvailable()) write("engine-reconv.jsonl", recordScenes(GoldenSystem.reconvScenes()))
    }

    /** 記録を作り直したときの行（毎回同じになるかを確かめる） */
    fun recordAll(): List<String> = recordFromHost("seeds.jsonl", GoldenSeeds.seeds()) + recordFromHost("fuzz.jsonl", GoldenSeeds.fuzz()) +
        recordScenes(specials()) + recordScenes(fuzz()) + recordScenes(GoldenLog.scenes())
}
