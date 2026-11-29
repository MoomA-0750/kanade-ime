package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.EngineSettings
import dev.mooma.kanade.core.KeyInput
import dev.mooma.kanade.core.convert.DateCandidates
import dev.mooma.kanade.core.convert.DictionaryCandidateSource
import dev.mooma.kanade.core.convert.KanaKanjiConverter
import dev.mooma.kanade.core.convert.Segmenter
import dev.mooma.kanade.core.dict.ConnectionMatrix
import dev.mooma.kanade.core.dict.LearningHistory
import dev.mooma.kanade.core.dict.PosTable
import dev.mooma.kanade.core.dict.ReverseDictionary
import dev.mooma.kanade.core.dict.SymbolTable
import dev.mooma.kanade.core.dict.SystemDictionary
import dev.mooma.kanade.core.dict.UserDictionary
import java.io.File
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.nio.file.StandardOpenOption
import java.security.MessageDigest
import java.time.LocalDateTime
import kotlin.random.Random

/**
 * 共通試験の engine 層の、本物の辞書（`dict: system`）の場面（docs/GOLDEN.md）。辞書は `KANADE_DICT_DIR`
 * （`scripts/rust-dict-prepare.sh` で展開したフォルダ）から読む。候補の組み立ては [DictionaryCandidateSource] を
 * デスクトップ版と同じ部品（記号・絵文字・英語の表）で作り、学習は場面の中だけ。打ち間違いの直し（フリック専用）と逆引きは入れない
 */
object GoldenSystem {
    /** 出力に効くファイル（場面の `sha256` に書き、流すときに同じかを確かめる） */
    val FILES = listOf("system.kdic", "connection.kcon", "pos.kpos", "symbol.ksym", "emoji.ksym", "english.ksym")

    /** 日付の候補の時刻（場面の `now`）。今の時刻に左右されないよう固定する */
    const val NOW = "2026-11-30T09:05"

    fun dictDir(): File? = System.getenv("KANADE_DICT_DIR")?.let(::File)?.takeIf { d -> FILES.all { File(d, it).exists() } }

    fun available(): Boolean = dictDir() != null

    /** 逆引きの辞書（再変換の場面だけ要る。`reverse.kdic`） */
    private const val REVERSE = "reverse.kdic"

    private class Loaded(dir: File) {
        val sha = FILES.associateWith { sha256(File(dir, it)) }
        val reverseSha: String? = File(dir, REVERSE).takeIf { it.exists() }?.let(::sha256)
        val reverse = File(dir, REVERSE).takeIf { it.exists() }?.let { ReverseDictionary(SystemDictionary(map(it))) }
        val system = SystemDictionary(map(File(dir, "system.kdic")))
        val connection = ConnectionMatrix(map(File(dir, "connection.kcon")))
        val pos = PosTable.read(map(File(dir, "pos.kpos")))
        val symbols = SymbolTable.parse(File(dir, "symbol.ksym").readText())
        val emoji = SymbolTable.parse(File(dir, "emoji.ksym").readText())
        val english = SymbolTable.parse(File(dir, "english.ksym").readText())
    }

    private var loaded: Pair<File, Loaded>? = null

    @Synchronized
    private fun load(): Loaded {
        val dir = dictDir() ?: error("本物の辞書の場面には KANADE_DICT_DIR（${FILES.joinToString("・")}）が要る")
        loaded?.takeIf { it.first == dir }?.let { return it.second }
        return Loaded(dir).also { loaded = dir to it }
    }

    fun sha256(): Map<String, String> = load().sha

    fun source(dict: GoldenEngine.Dict): DictionaryCandidateSource {
        val l = load()
        val now0 = if (dict.reverse) l.sha + (REVERSE to (l.reverseSha ?: error("再変換の場面には $REVERSE が要る"))) else l.sha
        require(dict.sha256 == now0) { "辞書が記録と違う: 記録 ${dict.sha256}、今 $now0" }
        val now = LocalDateTime.parse(dict.now)
        val s = DictionaryCandidateSource(
            KanaKanjiConverter(l.system, l.connection), Segmenter(l.pos), l.symbols, l.emoji, DateCandidates { now }, l.english,
        )
        s.userDictionary = UserDictionary.parse(dict.userDict.joinToString("\n"))
        s.learning = LearningHistory()
        if (dict.reverse) s.reverse = l.reverse
        s.typoCorrection = dict.typo
        return s
    }

    private fun sha256(f: File): String = MessageDigest.getInstance("SHA-256").digest(f.readBytes()).joinToString("") { "%02x".format(it) }

    private fun map(f: File): ByteBuffer =
        FileChannel.open(f.toPath(), StandardOpenOption.READ).use { it.map(FileChannel.MapMode.READ_ONLY, 0, it.size()) }

    private fun dict(userDict: List<String> = emptyList()) = GoldenEngine.Dict("system", sha256 = sha256(), now = NOW, userDict = userDict)

    /** 再変換・打ち間違いの場面の辞書（逆引きを付け、[typo] なら打ち間違いの直しも付ける） */
    private fun reconvDict(typo: Boolean) = GoldenEngine.Dict(
        "system", sha256 = sha256() + (REVERSE to (load().reverseSha ?: error("$REVERSE が要る"))), now = NOW, reverse = true, typo = typo,
    )

    /** 再変換する文（辞書の逆引きで読める文。評価セットの正解から） */
    private val RECONV_TEXTS = listOf(
        "今日は良い天気です", "私は日本語を勉強しています", "明日の会議は十時からです", "橋を渡る", "記者の汽車が貴社に帰社した",
        "電話番号を教えてください", "ありがとうございました", "新幹線に乗って東京駅へ", "漢字が読めない", "かな", "カタカナ", "犬犬犬犬",
    )

    /** 打ち間違いのあるローマ字（濁点・小書きの付け忘れ） */
    private val TYPO_INPUTS = listOf("arikatou", "tiyotuto", "hanahi", "tenkika", "hijyutukan", "kakkouheiku", "tahenoyasai", "sakurahanahasaku")

    /** 再変換（逆引き・覚えた文・かなだけ・読めない・できない状態）と、打ち間違いの直しの場面。Rust はフェーズ 3 まで未対応 */
    fun reconvScenes(): List<GoldenEngine.Scene> = buildList {
        fun add(id: String, note: String, typo: Boolean = false, settings: EngineSettings = EngineSettings(), block: GoldenEngine.Builder.() -> Unit) =
            add(GoldenEngine.scene("reconv-$id", "3-1", note, GoldenEngine.build(reconvDict(typo), settings, block = block)))
        for ((i, t) in RECONV_TEXTS.withIndex()) {
            add("dict-%02d".format(i), "覚えていない文の再変換（逆引きの辞書で読みを求め、元の表記の区切りで変換中にする）と readingOf") {
                readingOf(t)
                reconvert(t)
                keys("{SP}{R}{SP}{ENT}")
            }
        }
        add("learned", "確定した文は覚えた読みで再変換できる（readingOf も覚えた表記をつなぐ）") {
            keys("kyouhaiitenkidesu{SP}{ENT}")
            readingOf("今日は")
            reconvert("今日は")
            keys("{SP}{ENT}")
            reconvert("今日は良い天気です")
            keys("{ESC}")
        }
        add("none", "再変換できない: 空・入力中・変換中・日本語オフ・長すぎる・読めない") {
            reconvert("")
            reconvert("☃☃☃")
            readingOf("☃☃☃")
            keys("kyou")
            reconvert("今日")
            keys("{SP}")
            reconvert("今日")
            keys("{ESC}{ESC}")
            input(KeyInput.SetJapanese(false))
            reconvert("今日")
            input(KeyInput.SetJapanese(true))
            reconvert("あ".repeat(300))
            readingOf("あ".repeat(300))
        }
        add("mixed", "漢字とかな・英字・数字が混ざる文") {
            for (t in listOf("今日は2026年11月30日", "Kanadeを使う", "1234円", "東京タワーへ行く")) {
                readingOf(t)
                reconvert(t)
                keys("{ESC}{ESC}")
            }
        }
        for ((i, r) in TYPO_INPUTS.withIndex()) {
            add("typo-%02d".format(i), "打ち間違いを直した候補（フリックの濁点・小書きの付け忘れ）", typo = true) {
                keys(r)
                keys("{SP}{D}{D}{D}{D}{ENT}")
            }
        }
        add("typo-off", "打ち間違いの直しが無いときは直した候補が出ない（同じ入力）", typo = false) {
            for (r in TYPO_INPUTS) {
                keys(r)
                keys("{SP}{D}{D}{D}{D}{ENT}")
            }
        }
    }

    private val USER_DICT = listOf("かなで Kanade", "かなでいめ Kanade IME", "めあど me@example.com")

    /** 打って Space で変換し、文節を動かして選び直して確定する文（ローマ字） */
    private val SENTENCES = listOf(
        "kyouhaiitenkidesune", "watasihanihongowobenkyousiteimasu", "asitanokaigihajuujikaradesu", "kanjigayomenai",
        "korehapenndesu", "toukyoueki", "sinkansennnisette", "denwabangouwoosietekudasai", "konnnitiha", "arigatougozaimasita",
        "kisyanokisyagakisyadekisyasita", "sumomomomomomomonouti", "hasiwowataru", "kawaiinekonosyasin", "1234en",
    )

    /** 手で書いた場面（本物の辞書の候補の組み立て: 文節の候補・ラベル・学習・ユーザー辞書・予測・英語・記号・絵文字・日付・幅） */
    fun specials(): List<GoldenEngine.Scene> = buildList {
        fun add(id: String, note: String, settings: EngineSettings = EngineSettings(), userDict: List<String> = USER_DICT, block: GoldenEngine.Builder.() -> Unit) =
            add(GoldenEngine.scene("sys-$id", "3-1", note, GoldenEngine.build(dict(userDict), settings, block = block)))
        for ((i, s) in SENTENCES.withIndex()) {
            add("sentence-%02d".format(i), "文を変換し、文節を動かし伸ばし縮めて、候補を選び直して確定", EngineSettings(liveConversion = i % 2 == 0)) {
                keys(s)
                keys("{SP}{R}{SP}{SP}{SL}{D}{SR}{SR}{L}{SP}{ENT}")
            }
        }
        add("learn", "選び直した候補を学習し、次の変換で先に出る（pinned・isLearned）") {
            keys("kanji{SP}{SP}{SP}{ENT}")
            keys("kanji{SP}{ENT}")
            keys("kousei{SP}{D}{D}{ENT}kousei{SP}{D}{ENT}")
            keys("kouseigayoi{SP}{SP}{ENT}")
        }
        add("userdict", "ユーザー辞書の語が先頭・ラベル「ユーザー辞書」・予測にも出る", EngineSettings(prediction = true)) {
            keys("kanade{SP}{D}{ENT}")
            keys("kanadei")
            keys("{TAB}{ENT}")
            keys("meado{SP}{ENT}")
        }
        add("prediction", "予測（辞書の語・文の最後の文節で探し直し）", EngineSettings(prediction = true, predictionCount = 5)) {
            keys("ki-bo")
            input(KeyInput.SelectCandidate(1))
            keys("kyouhaki-bo")
            input(KeyInput.SelectCandidate(0))
            keys("sumaho{BS}{BS}{ESC}")
        }
        add("english", "カタカナの語の英語の表記（表・長音の有る無し・語をつなぐ）とカタカナの 1 文節へのまとめ") {
            keys("wa-rudokappu{SP}{SP}{SP}{ENT}")
            keys("appuru{SP}{SP}{SP}{ENT}")
            keys("konpyu-ta{SP}{SP}{SP}{ENT}")
            keys("appuruwatti{SP}{SP}{SP}{ESC}{ESC}")
        }
        add("symbols", "記号・絵文字・括弧の候補と、全角・半角の組とラベル") {
            keys("yajirusi{SP}{SP}{SP}{SP}{ENT}")
            keys("purasu{SP}{SP}{SP}{SP}{SP}{ENT}")
            keys("egao{SP}{SP}{SP}{SP}{SP}{SP}{ENT}")
            keys("hosi{SP}{SP}{SP}{SP}{SP}{SP}{SP}{SP}{ENT}")
            keys("[{SP}{SP}{SP}{ENT}")
        }
        add("dates", "日付・時刻の候補（時刻は場面の now に固定）") {
            for (r in listOf("kyou", "asita", "kinou", "ototoi", "ima", "kotosi", "rainen", "kongetu", "jikoku")) {
                keys(r)
                keys("{SP}{D}{D}{D}{D}{D}{D}{D}{D}{ENT}")
            }
        }
        add("width", "英数・数字の全角半角と F6〜F10") {
            keys("1234{SP}{SP}{SP}{ENT}")
            keys("nihongo{F7}{F8}{F9}{F10}{F6}{ENT}")
            keys("abc{SP}{SP}{ENT}")
        }
        add("head-variants", "1位が語＋助詞のとき、先頭の語の同じ読みの語に後ろを付けた候補") {
            keys("kanjiga{SP}{D}{D}{D}{D}{D}{ENT}")
            keys("kisyaga{SP}{D}{D}{D}{ENT}")
        }
        add("rerank-answers", "本物の辞書の候補への並べ替えの答え（逆・空）") {
            keys("kisyanokisya")
            if (reranks.isNotEmpty()) answerReversed()
            keys("{SP}")
            if (reranks.isNotEmpty()) rerank(lastRerank.id, emptyList())
            keys("{ENT}")
        }
    }

    /** でたらめな列（本物の辞書。種 20261130、30 場面×40 op） */
    fun fuzz(count: Int = 30, ops: Int = 40, seed: Int = 20261130): List<GoldenEngine.Scene> {
        val rnd = Random(seed)
        val d = dict()
        val out = mutableListOf<GoldenEngine.Scene>()
        while (out.size < count) {
            val s = GoldenEngine.fuzzScene(out.size, rnd, ops, "sysfuzz") { d }
            if (!dev.mooma.kanade.desktop.Golden.hasBrokenSurrogate(GoldenEngine.toJson(s, GoldenEngine.run(s)))) out += s
        }
        return out
    }

    fun scenes(): List<GoldenEngine.Scene> = specials() + fuzz()

    /** 再変換・打ち間違いの場面が使う辞書（`reverse.kdic`）まであるか */
    fun reconvAvailable(): Boolean = available() && File(dictDir()!!, REVERSE).exists()
}
