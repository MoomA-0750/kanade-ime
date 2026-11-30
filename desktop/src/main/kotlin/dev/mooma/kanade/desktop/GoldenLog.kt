package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.EngineSettings
import dev.mooma.kanade.core.KeyInput
import dev.mooma.kanade.core.WidthTarget
import dev.mooma.kanade.core.log.FieldKind
import dev.mooma.kanade.core.log.LogField
import dev.mooma.kanade.desktop.GoldenEngine.Builder
import dev.mooma.kanade.desktop.GoldenEngine.Dict
import dev.mooma.kanade.desktop.GoldenEngine.Op
import kotlin.random.Random

/**
 * 共通試験の engine 層の、入力の記録の場面（`engine-log.jsonl`。docs/GOLDEN.md「入力の記録」・docs/INPUT-LOG.md）。
 * 各ステップに時刻 `t`（正の値）と、出た出来事 `log` を書く。手書きの場面と、記録の op も混ぜたでたらめな列
 */
object GoldenLog {
    private val NOTES = LogField(FieldKind.NORMAL, "com.example.notes", "text", false)
    private val CHAT = LogField(FieldKind.NORMAL, "com.example.chat", "message", false)
    private val TERMINAL = LogField.of(FieldKind.NORMAL, "org.gnome.Terminal", "")
    private val SECRET = LogField(FieldKind.SECRET, "com.example.notes", "", false)
    private val NOLEARN = LogField(FieldKind.NOLEARN, "com.example.browser", "", false)
    private val PLAIN = LogField(FieldKind.PLAIN, "org.example.app", "", false)

    private fun build(
        dict: Dict = Dict("fake"),
        settings: EngineSettings = EngineSettings(),
        snippets: List<String> = emptyList(),
        field: LogField? = NOTES,
        japanese: Boolean = true,
        block: Builder.() -> Unit,
    ) = Builder(dict, settings, snippets, record = true).apply {
        if (field != null) op(Op.Field(field))
        if (japanese) input(KeyInput.SetJapanese(true))
    }.apply(block)

    private fun scene(id: String, spec: String, note: String, b: Builder) = GoldenEngine.scene(id, spec, note, b)

    fun scenes(): List<GoldenEngine.Scene> = specials() + fuzz()

    fun specials(): List<GoldenEngine.Scene> = buildList {
        add(scene("log-commit-convert", "9-1", "変換して確定（文節・動かした印・辞書の 1 位・キーの並び・かかった時間）", build {
            keys("kanji")
            later(400)
            keys("{SP}{SP}{R}{SP}{ENT}")
            keys("aiu{ENT}") // ライブ変換のまま確定（文節は変換のもの、i は 0）
        }))
        add(scene("log-commit-hows", "9-1", "確定のきっかけ（other・mode・focus・select・snippet・typing）", build(snippets = listOf("ka@ かあっと")) {
            keys("ka{TAB}")
            keys("ki{OTH}")
            keys("ku")
            input(KeyInput.SetJapanese(false))
            input(KeyInput.SetJapanese(true))
            keys("ke")
            op(Op.CommitAll("focus"))
            keys("ko{SP}")
            input(KeyInput.SelectCandidate(1))
            keys("saka@")
            keys("sasi{SP}su{ENT}") // 変換中に打つと typing で確定し、打った文字を次へ持ち越す
            keys("aiueo{SP}2")
            keys("{ENT}")
        }))
        add(scene("log-cancel", "9-1", "Esc で取り消す（変換中の Esc は取り消しにしない）・何もないときの Esc", build {
            keys("kana{ESC}")
            keys("kana{SP}{ESC}{ESC}")
            keys("{ESC}")
            keys("a{BS}{ESC}") // 読みを空にしたあとの Esc
        }))
        add(scene("log-switch-direct", "9-1", "切り替えと英字の語（区切り・鍵に見える一続き・前の文）", build {
            keys("nihongo{ENT}")
            input(KeyInput.ToggleJapanese)
            keys("push to GitHub-cli, it's ok.")
            keys("{BS}")
            keys("x_y{ENT}")
            keys("sk-abcdefgh12 token Ab1!xyzw9 a:b")
            input(KeyInput.ToggleJapanese)
            op(Op.By("focus"))
            input(KeyInput.SetJapanese(false))
            op(Op.By("key"))
            keys("hello world")
            op(Op.ResetDirect)
            keys("again")
            op(Op.Flush)
            op(Op.Flush)
            input(KeyInput.SetJapanese(true))
        }))
        add(scene("log-fix", "9-1", "確定の直後の Backspace を数える（5 秒の窓・書き出す時機）", build {
            keys("kana{ENT}")
            keys("{BS}{BS}")
            later(300)
            keys("{BS}")
            keys("ki{ENT}") // 打ち始めで書き出す
            later(6000)
            keys("{BS}") // 窓の外（数えずにキーの並びへ）
            keys("ku{ENT}{BS}")
            op(Op.Field(CHAT)) // 入力欄が替わると書き出す（前の入力欄の名前で）
            keys("ke{ENT}{BS}")
            op(Op.Voice("hold", "small", "こんにちは", 1200))
            keys("ko{ENT}{BS}")
            input(KeyInput.ToggleJapanese)
            keys("a")
        }))
        add(scene("log-fields", "9-1", "記録しない入力欄（秘密・学習しない・分からない）と、確定と切り替えだけ残す入力欄", build {
            keys("ka{ENT}")
            op(Op.Field(SECRET))
            keys("ki{ENT}ku{ESC}")
            op(Op.Field(NOLEARN))
            keys("ke{ENT}")
            op(Op.Field(LogField()))
            keys("ko{ENT}")
            op(Op.Field(TERMINAL))
            keys("sa{SP}{ENT}si{ESC}")
            input(KeyInput.ToggleJapanese)
            keys("ls -la ")
            input(KeyInput.ToggleJapanese)
            keys("su{ENT}{BS}")
            op(Op.Field(NOTES))
            keys("se{ENT}")
            op(Op.Field(NOTES)) // 同じ入力欄なら何もしない
            keys("so{ENT}")
        }))
        add(scene("log-plain-direct", "9-1", "秘密の印が無いだけの欄（plain）は確定を書き、日本語オフの語（弱い合言葉 hunter22・小文字だけの語も）と前の文は書かない。秘密・分からない欄も書かない。確かめられた欄（normal）では弱い合言葉は残る（鍵に見える語だけ捨てる）", build(field = PLAIN) {
            keys("ka{ENT}")
            input(KeyInput.ToggleJapanese)
            keys("hunter22 correcthorsebattery ")
            keys("hunter22{ENT}")
            input(KeyInput.ToggleJapanese)
            keys("ki{ENT}")
            op(Op.Field(SECRET))
            input(KeyInput.ToggleJapanese)
            keys("hunter22 ")
            input(KeyInput.ToggleJapanese)
            op(Op.Field(LogField()))
            input(KeyInput.ToggleJapanese)
            keys("hunter22 ")
            input(KeyInput.ToggleJapanese)
            op(Op.Field(PLAIN))
            input(KeyInput.ToggleJapanese)
            keys("passw0rd")
            op(Op.Field(NOTES)) // 入力欄が替わっても、前の欄の語は書き出さない
            keys("hunter22 Ab1!xyzw9 ")
            input(KeyInput.ToggleJapanese)
        }))
        add(scene("log-recent", "9-1", "切り替えの「前の文」は入力欄ごと（アプリか種類が替わると忘れる。fld だけなら残る）", build {
            keys("aiueokakikukeko{ENT}")
            input(KeyInput.ToggleJapanese)
            input(KeyInput.ToggleJapanese)
            op(Op.Field(NOTES.copy(fld = "multiline")))
            input(KeyInput.ToggleJapanese)
            op(Op.Field(CHAT))
            input(KeyInput.ToggleJapanese)
            keys("sasisuseso{ENT}tatituteto{ENT}naninuneno{ENT}hahihuheho{ENT}")
            input(KeyInput.ToggleJapanese)
        }))
        add(scene("log-zenz", "9-1", "言語モデルの 1 位（並べ替えた・同じ・無し・古い答え・覚え）", build {
            keys("kaki")
            answerReversed()
            keys("{ENT}")
            keys("kaki")
            keys("{ENT}") // 覚えから入れる
            keys("sasi")
            rerank(lastRerank.id, lastRerank.candidates)
            keys("{ENT}")
            keys("tati{ENT}")
            keys("nani")
            val r = lastRerank
            keys("nu")
            rerank(r.id, r.candidates.reversed())
            keys("{ENT}")
            keys("hahi")
            answerReversed()
            keys("{SP}{ENT}")
        }))
        add(scene("log-resize", "9-1", "文節を縮めた・伸ばした回数", build {
            keys("aiueo{SP}{SL}{SL}{SR}{R}{SL}{ENT}")
            keys("kakiku{SP}{SR}{SR}{SR}{SR}{SR}{ESC}{ESC}")
            keys("sa{SP}{SL}{ENT}")
        }))
        add(scene("log-emoji", "6-5", "絵文字（選んで確定・打ったまま確定・直接入力から）", build {
            keys(":tada:")
            keys(":sm")
            op(Op.CommitAll("focus"))
            keys(":sm{ENT}")
            keys(":sm{ESC}")
            input(KeyInput.ToggleJapanese)
            keys("a :tada:")
            input(KeyInput.ToggleJapanese)
        }))
        add(scene("log-prediction", "3-5", "予測の候補を選んで確定", build(Dict("fake", true), EngineSettings(prediction = true)) {
            keys("kaki{TAB}{TAB}{ENT}")
            keys("ku{TAB}")
            input(KeyInput.SelectCandidate(1))
            keys("ke{ENT}")
        }))
        add(scene("log-voice", "9-1", "音声の結果・声のコマンド・入力のもと", build {
            op(Op.Source("voice"))
            op(Op.Voice("listen", "large-v3", "今日は晴れ", 2500))
            op(Op.Voice("listen", "large-v3", "", 100))
            op(Op.VoiceCmd("send"))
            op(Op.Source("soft"))
            keys("ka{ENT}")
            op(Op.Source("hw"))
            input(KeyInput.ToggleJapanese)
            op(Op.Field(SECRET))
            op(Op.Voice("hold", "small", "秘密", 900))
            op(Op.VoiceCmd("stop"))
        }))
        add(scene("log-keys-tokens", "9-1", "キーの並びの印（{{・候補の番号・F6〜F10・置き換え）", build {
            keys("{{ka")
            input(KeyInput.ReplaceLast("が{", 1))
            input(KeyInput.ConvertWidth(WidthTarget.KATAKANA))
            input(KeyInput.ConvertWidth(WidthTarget.HALF_ALNUM))
            keys("{L}{R}{HOME}{END}{DEL}{U}{D}{SSP}{SP}")
            input(KeyInput.SelectCandidate(-1))
            input(KeyInput.SelectCandidate(0))
            keys("{ENT}")
        }))
        add(scene("log-max-keys", "9-1", "キーの並びは 256 単位で止める（読みと文は全部）", build(Dict("none")) {
            keys("a".repeat(250))
            keys("kyakyu")
            keys("{L}{R}")
            keys("{ENT}")
        }))
        add(scene("log-ctx", "9-1", "前の文（左の文脈の後ろ 32 単位。絵文字を含む）", build {
            op(Op.Ctx("ずっと前から続いている前の文が長いときは後ろの三十二文字だけを残す🚀はい", ""))
            keys("ka{ENT}")
            op(Op.Ctx("", ""))
            keys("ki{ENT}")
        }))
        add(scene("log-none-dict", "9-1", "辞書なしの確定（辞書の 1 位が無い）", build(Dict("none")) {
            keys("nihongo{SP}{ENT}")
            op(Op.Reset)
            keys("a")
            op(Op.Reset)
            keys("{ENT}")
        }))
        add(scene("log-off-start", "9-1", "日本語オフで始まる・入力欄が分からないうちは何も残さない", build(field = null, japanese = false) {
            keys("abc ")
            input(KeyInput.SetJapanese(true))
            keys("ka{ENT}")
            op(Op.Field(NOTES))
            keys("ki{ENT}")
            input(KeyInput.SetJapanese(false))
            keys("word ")
        }))
    }

    // ---- でたらめな列（記録の op も混ぜる） ----

    private val FUZZ_KEYS: List<KeyInput> = buildList {
        for (c in "aiueokstnhmyrwgzdbpcj-,.'[]/~1239!@>: AZ_{") add(KeyInput.Text(c))
        addAll(
            listOf(
                KeyInput.Backspace, KeyInput.Backspace, KeyInput.Backspace, KeyInput.DeleteForward, KeyInput.Enter, KeyInput.Enter,
                KeyInput.Space, KeyInput.ShiftSpace, KeyInput.Escape, KeyInput.Up, KeyInput.Down, KeyInput.Left, KeyInput.Right,
                KeyInput.Home, KeyInput.End, KeyInput.ShiftLeft, KeyInput.ShiftRight, KeyInput.Tab, KeyInput.Other,
                KeyInput.ToggleJapanese, KeyInput.ToggleJapanese, KeyInput.SetJapanese(true), KeyInput.SetJapanese(false),
                KeyInput.SelectCandidate(0), KeyInput.SelectCandidate(2), KeyInput.ReplaceLast("が", 1), KeyInput.ReplaceLast("{x", 1),
                KeyInput.ConvertWidth(WidthTarget.KATAKANA),
            ),
        )
    }

    private val FUZZ_FIELDS = listOf(NOTES, NOTES, CHAT, TERMINAL, SECRET, NOLEARN, NOTES.copy(fld = ""), LogField())
    private val FUZZ_WAITS = listOf(0L, 5L, 50L, 900L, 4990L, 5000L, 5001L, 12000L)
    private val FUZZ_DIRECT = listOf("Ab1!xyzw9 ", "ghp_abcdefgh ", "hello ", "it's ", "x-y_z. ")

    private fun fuzzScene(n: Int, rnd: Random, ops: Int): GoldenEngine.Scene {
        val dict = if (n % 7 == 6) Dict("none") else Dict("fake", predict = n % 4 == 0)
        val settings = EngineSettings(liveConversion = n % 3 != 0, prediction = n % 4 == 0)
        val b = Builder(dict, settings, listOf("-> →", "@@ me@example.com"), record = true)
        b.op(Op.Field(FUZZ_FIELDS[n % FUZZ_FIELDS.size]))
        b.input(KeyInput.SetJapanese(true))
        repeat(ops) {
            b.later(FUZZ_WAITS[rnd.nextInt(FUZZ_WAITS.size)])
            val r = rnd.nextInt(100)
            val requests = b.reranks.size
            when {
                r < 62 || (r < 72 && requests == 0) -> b.input(FUZZ_KEYS[rnd.nextInt(FUZZ_KEYS.size)])
                r < 72 -> {
                    val q = if (rnd.nextInt(10) < 7) b.lastRerank else b.reranks[rnd.nextInt(b.reranks.size)]
                    b.rerank(q.id, if (rnd.nextBoolean()) q.candidates.reversed() else q.candidates)
                }
                r < 76 -> FUZZ_DIRECT[rnd.nextInt(FUZZ_DIRECT.size)].forEach { b.input(KeyInput.Text(it)) }
                r < 80 -> b.op(Op.Field(FUZZ_FIELDS[rnd.nextInt(FUZZ_FIELDS.size)]))
                r < 83 -> b.op(Op.Flush)
                r < 85 -> b.op(Op.ResetDirect)
                r < 87 -> b.op(Op.Voice("listen", "small", if (rnd.nextBoolean()) "声の文" else "", rnd.nextLong(0, 3000)))
                r < 88 -> b.op(Op.VoiceCmd("next"))
                r < 90 -> b.op(Op.Source(if (rnd.nextBoolean()) "soft" else "hw"))
                r < 92 -> b.op(Op.By(if (rnd.nextBoolean()) "focus" else "key"))
                r < 95 -> b.op(Op.CommitAll(if (rnd.nextBoolean()) "focus" else "other"))
                r < 97 -> b.op(Op.Reset)
                else -> b.op(Op.Ctx(listOf("", "今日は", "abc", "🚀は").let { it[rnd.nextInt(it.size)] }, ""))
            }
        }
        return GoldenEngine.scene("logfuzz-%03d".format(n), "", "でたらめな op（記録の op も混ぜる）", b)
    }

    /** でたらめな列。片割れの代用対が出た場面は捨てて、同じ乱数の続きで作り直す */
    fun fuzz(count: Int = 60, ops: Int = 60, seed: Int = 20261130): List<GoldenEngine.Scene> {
        val rnd = Random(seed)
        val out = mutableListOf<GoldenEngine.Scene>()
        while (out.size < count) {
            val s = fuzzScene(out.size, rnd, ops)
            if (!Golden.hasBrokenSurrogate(GoldenEngine.toJson(s, GoldenEngine.run(s)))) out += s
        }
        return out
    }

    /**
     * 手書きの出来事（`JsonLine` の逃がし方の確かめ: U+2028・U+2029・制御文字・タブ・改行・引用符・バックスラッシュ・DEL・絵文字・片割れの代用対）。
     * 値の型は文字列・整数（Int・Long。負も）・真偽・null・入れ子の Map と List だけ（Rust の書き手は数を i64 だけで持つ）
     */
    private fun handWritten(): List<dev.mooma.kanade.core.log.InputEvent> = listOf(
        dev.mooma.kanade.core.log.InputEvent(1_700_000_000_000L, "commit", linkedMapOf("seq" to 1L, "text" to "a\u2028b\u2029c", "app" to "x\ty\nz\r")),
        dev.mooma.kanade.core.log.InputEvent(-5L, "ctl", linkedMapOf("text" to (0..0x1f).map { it.toChar() }.joinToString("") + "\u007f\"\\/", "empty" to "")),
        dev.mooma.kanade.core.log.InputEvent(0L, "emoji", linkedMapOf("text" to "🚀は\uD83D", "lone" to "\uDE80x", "mixed" to "\uD83Dあ")),
        dev.mooma.kanade.core.log.InputEvent(9L, "types", linkedMapOf("n" to 0, "big" to Long.MAX_VALUE, "neg" to Long.MIN_VALUE, "i" to -7, "yes" to true, "no" to false, "nil" to null)),
        dev.mooma.kanade.core.log.InputEvent(10L, "nest", linkedMapOf("map" to linkedMapOf("k\"1" to listOf(1, "二", null, listOf<Any?>(), linkedMapOf<String, Any?>())), "list" to listOf(true, linkedMapOf("a" to 1L)))),
    )

    /** 入力の記録の JSON の書き出し（`log-json.txt`）。上の記録の場面の全出来事と手書きの出来事を `InputEvent.toJson()` にした行（UTF-8 にしたときの片割れの代用対は `?`） */
    fun jsonLines(): List<String> {
        val events = scenes().flatMap { s -> GoldenEngine.run(s).flatMap { it.log.orEmpty() } } + handWritten()
        return events.map { String(it.toJson().toByteArray(Charsets.UTF_8), Charsets.UTF_8) }
    }

    fun record(dir: java.io.File) {
        java.io.File(dir, "log-json.txt").writeText(jsonLines().joinToString("\n", postfix = "\n"))
    }
}
