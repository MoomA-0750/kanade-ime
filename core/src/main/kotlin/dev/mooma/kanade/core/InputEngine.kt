package dev.mooma.kanade.core

import dev.mooma.kanade.core.dict.EmojiShortcodes
import dev.mooma.kanade.core.dict.Snippets
import dev.mooma.kanade.core.log.FieldKind
import dev.mooma.kanade.core.log.InputEvent
import dev.mooma.kanade.core.log.LogField

private val JAPANESE_TEXT = Regex("[\\p{IsHiragana}\\p{IsKatakana}\\p{IsHan}]")

/** かなか漢字を含むか（Space・Ctrl+Shift+R で再変換を始める選択の条件） */
fun hasJapaneseText(text: String): Boolean = JAPANESE_TEXT.containsMatchIn(text)

/** Android のキーイベントから独立した入力。どの物理キーがどれになるかは IME 側が決める */
sealed interface KeyInput {
    /** 印字できる文字（Shift などの修飾はキー配列側で反映済み） */
    data class Text(val char: Char) : KeyInput
    data object Backspace : KeyInput
    data object Enter : KeyInput
    data object Space : KeyInput
    /** Shift+Space。変換中は前の候補へ */
    data object ShiftSpace : KeyInput
    data object Escape : KeyInput
    /** Tab。予測の候補を出しているときは、その中の選択を進める。それ以外は [Other] と同じ */
    data object Tab : KeyInput
    /** 上下の矢印。変換中は候補の選択を動かす */
    data object Up : KeyInput
    data object Down : KeyInput
    /** 左右の矢印。入力中は未確定文字列の中でカーソルを動かし、変換中は文節を移る */
    data object Left : KeyInput
    data object Right : KeyInput
    /** Home・End。入力中は未確定文字列の先頭・末尾へ */
    data object Home : KeyInput
    data object End : KeyInput
    /** Delete（カーソルの後ろの1文字を消す） */
    data object DeleteForward : KeyInput
    /** Shift+左右。文節の区切りを縮める・伸ばす（入力中なら変換を始めてから） */
    data object ShiftLeft : KeyInput
    data object ShiftRight : KeyInput
    /** 候補の帯で指で選んだ（変換中）。数字キーと同じ動き */
    data class SelectCandidate(val index: Int) : KeyInput
    data class SetJapanese(val on: Boolean) : KeyInput
    data object ToggleJapanese : KeyInput
    data class ConvertWidth(val target: WidthTarget) : KeyInput
    /**
     * 入力中の読みの、カーソルの前の [count] 文字を [text] に置き換える（フリック入力のトグル・濁点、グライドの候補の選び直し）。
     * 入力中でなければ使わない（consumed=false）。読みを一度空にしないので、アプリ側の入力中の文字も途切れない
     */
    data class ReplaceLast(val text: String, val count: Int = 1) : KeyInput
    /** 上記以外（Ctrl 併用など）。未確定があれば確定してからアプリへ渡す */
    data object Other : KeyInput
}

/** F6〜F10 に相当する変換先 */
enum class WidthTarget { HIRAGANA, KATAKANA, HALF_KATAKANA, FULL_ALNUM, HALF_ALNUM }

/** IME がアプリへ行う操作 */
sealed interface ImeCommand {
    /**
     * 未確定文字列を置き換える（空文字なら未確定を消す）。
     * 変換中は [segmentLengths] に文節ごとの長さ、[focused] に選んでいる文節が入る（見た目の下線用）
     */
    data class SetComposing(
        val text: String,
        val segmentLengths: List<Int> = emptyList(),
        val focused: Int = -1,
        /** 未確定文字列の中のカーソルの位置（先頭からの文字数）。-1 なら末尾 */
        val cursor: Int = -1,
    ) : ImeCommand
    data class Commit(val text: String) : ImeCommand
    data class ModeChanged(val japanese: Boolean) : ImeCommand
    /** 候補の一覧を出す（変換中）。[selected] は選択中の位置、[anchorOffset] は選んでいる文節が未確定文字列の何文字目からか */
    data class ShowCandidates(
        val candidates: List<String>,
        val selected: Int,
        val anchorOffset: Int = 0,
        /** 候補ごとの説明（「ユーザー辞書」「全角」など）。[candidates] と同じ長さか空 */
        val labels: List<String?> = emptyList(),
        /** 入力中の予測の候補（数字で選べないので番号を付けない。[selected] は -1 なら未選択） */
        val prediction: Boolean = false,
    ) : ImeCommand
    /**
     * 直接入力中のスニペット: カーソルの前が [expected] なら消して [replacement] を入れる。
     * 違っていたら（カーソルを動かしたなど）、打った文字 [typed] をそのまま入れる
     */
    data class ReplaceBeforeCursor(val expected: String, val typed: Char, val replacement: String) : ImeCommand
    data object HideCandidates : ImeCommand
    /**
     * 言語モデルでの並べ替えを頼む。IME は裏で計算し、終わったら [InputEngine.onReranked] に [id] とともに返す。
     * 新しい要求が出たら古いものは捨ててよい（止めてよい）
     */
    data class RequestRerank(
        val id: Long,
        val leftContext: String,
        val reading: String,
        val candidates: List<String>,
        /** カーソルの後ろの文（文の途中で打っているとき） */
        val rightContext: String = "",
        /**
         * 文全体の変換（ライブ変換）の依頼か。文全体なら、1位を Zenzai の方式で直してよい
         * （文節の並べ替えは、前後の文節を付けた文の中から選ぶので直さない）
         */
        val sentence: Boolean = false,
    ) : ImeCommand

    /**
     * 予測の候補（読みと表記の組）を言語モデルで並べ替えてほしい。終わったら [InputEngine.onPredictionsRanked] に
     * [id] とともに表記の並びを返す
     */
    data class RequestPredictionRank(val id: Long, val leftContext: String, val items: List<Pair<String, String>>) : ImeCommand
}

/** [consumed] が false なら、キーを IME で止めずにアプリへ渡す */
data class EngineResult(val commands: List<ImeCommand>, val consumed: Boolean)

data class EngineSettings(
    /** 日本語入力中の数字・記号・大文字を全角にする（MS-IME・Google 日本語入力の既定） */
    val fullWidthSymbols: Boolean = true,
    /** 打鍵ごとに変換結果を未確定文字列に出す（ライブ変換）。切ると Space を押すまでかなのまま */
    val liveConversion: Boolean = true,
    /** 辞書から取る候補の数 */
    val candidateCount: Int = 10,
    /** 句読点（「,」「.」で入るもの）。「、。」「，．」「、．」「，。」 */
    val punctuation: String = "、。",
    /** 開き括弧を打ったら閉じ括弧も入れ、カーソルを中に置く（[Brackets]） */
    val pairBrackets: Boolean = true,
    /** 入力中に、読みの先を予測した候補（「きーぼ」→ キーボード）を候補の窓に出す */
    val prediction: Boolean = false,
    /** 予測の候補の数 */
    val predictionCount: Int = 5,
    /** `:` に続けて英字で絵文字の名前を打つと、合う絵文字を候補に出す（`:rocket` → 🚀。[EmojiShortcodes]） */
    val emojiShortcodes: Boolean = true,
    /** 絵文字の名前の入り口の文字（`:`・`;`・`/` など。名前に使う文字・英数字・空白は使えず、そのときは `:`） */
    val emojiPrefix: Char = ':',
    /** 入り口の文字を2回続けて打ったときだけ始める（`::rocket`。1回だけなら、ふつうの文字） */
    val emojiPrefixTwice: Boolean = false,
) {
    /** 使える入り口の文字（[emojiPrefix] が使えなければ `:`） */
    val emojiLeadChar: Char get() = emojiPrefix.takeIf { isEmojiPrefix(it) } ?: ':'

    companion object {
        /** 入り口に使える文字: ASCII の記号のうち、名前に使う文字（`_` `+` `-`）とローマ字の `'` を除いたもの */
        fun isEmojiPrefix(c: Char) = c in '!'..'~' && !c.isLetterOrDigit() && !EmojiShortcodes.isNameChar(c) && c != '\''
    }
}

/** 文節（読みと、いま選んでいる表記） */
data class Segment(val reading: String, val surface: String)

/**
 * 文全体の変換結果。文節に分けてある。[corrected] は、打ち間違いを直した読みの変換
 * （言語モデルは打ったままの読みで確かめるので、直したものを打ったままに戻してしまう。そのため言語モデルに回さない）
 */
data class Conversion(val segments: List<Segment>, val corrected: Boolean = false) {
    val text: String get() = segments.joinToString("") { it.surface }
}

/** かな漢字変換の候補を出すもの（辞書とラティス）。速いので入力のたびに同期で呼ぶ */
interface CandidateSource {
    /** 文全体の変換の N-best（よい順） */
    fun convert(reading: String, n: Int): List<Conversion>

    /** [reading] を1文節としたときの候補（よい順。ひらがな・カタカナも含める） */
    fun segmentCandidates(reading: String, n: Int): List<String>

    /** [reading] に登録されたユーザー辞書の語。候補の先頭に固定し、言語モデルの並べ替えで下げない */
    fun pinned(reading: String): List<String> = emptyList()

    /** 候補の窓で候補の右に出す説明（「ユーザー辞書」「半角」など）。なければ null */
    fun labelFor(reading: String, candidate: String): String? = null

    /** 文節で、最初に出した候補と違うものを選んで確定した（学習する） */
    fun learn(reading: String, surface: String) {}

    /** 学習しないよう求める入力欄にいるあいだ true にする（その間の [learn] は何も覚えない） */
    var learningPaused: Boolean
        get() = false
        set(_) {}

    /** 入力中の読みの先を予測した候補（よい順） */
    fun predict(reading: String, n: Int): List<String> = emptyList()

    /** [predict] と同じ候補を、予測した読みとの組で（言語モデルで並べ替えるため）。読みが分からなければ空の読み */
    fun predictWithReadings(reading: String, n: Int): List<Pair<String, String>> = predict(reading, n).map { "" to it }

    /** 表記が [prefix] で始まる変換のうち一番よいもの（Zenzai の探し直し）。なければ null */
    fun convertWithPrefix(reading: String, prefix: String): Conversion? = null

    /** [reading] を表記 [text] にする変換の辞書のコスト（小さいほど辞書が推す）。分からなければ null */
    fun cost(reading: String, text: String): Int? = null

    /** 漢字の入った文の読み（表記→読みの逆引きの辞書で）。読めなければ null */
    fun reverseReading(text: String): String? = null

    /** [surface] は、利用者が [reading] の候補から選び直して学習したものか */
    fun isLearned(reading: String, surface: String): Boolean = false
}

/**
 * 入力エンジン。ローマ字→かな、未確定文字列、ライブ変換、文節に分けた変換と候補選択を持つ。
 * Android には依存せず、言語モデルの並べ替えは [ImeCommand.RequestRerank] で外に頼み、結果を [onReranked] で受ける。
 */
class InputEngine(
    settings: EngineSettings = EngineSettings(),
    var candidateSource: CandidateSource? = null,
) {
    /** 設定。変えたら並べ替えの覚えを捨てる（言語モデルの設定が変わっているかもしれないため） */
    var settings: EngineSettings = settings
        set(value) {
            field = value
            clearRerankCache()
        }

    /**
     * 並べ替えの結果の覚え（依頼の中身→結果）。Backspace で前の読みに戻ったときや、同じ文節を選び直したときは、
     * 言語モデルに頼まずにすぐ使う。結果は依頼の中身だけで決まるので、辞書や学習が変わっても候補の並びが変われば別の鍵になる
     */
    private val rerankCache = object : LinkedHashMap<RerankKey, List<String>>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<RerankKey, List<String>>?) = size > RERANK_CACHE_SIZE
    }

    private data class RerankKey(val leftContext: String, val reading: String, val candidates: List<String>, val rightContext: String)

    /** 結果を待っている依頼（id と鍵）。届いたら覚えに入れる */
    private var pendingRerank: Pair<Long, RerankKey>? = null

    /** 言語モデルの設定（プロフィールなど）を変えたときに、IME が呼ぶ */
    fun clearRerankCache() {
        rerankCache.clear()
        predictionRankCache.clear()
    }

    private fun rerankRequest(leftContext: String, reading: String, candidates: List<String>, sentence: Boolean): ImeCommand.RequestRerank {
        val request = ImeCommand.RequestRerank(requestId, leftContext, reading, candidates, rightContext, sentence)
        pendingRerank = requestId to RerankKey(leftContext, reading, candidates, rightContext)
        return request
    }
    var japanese: Boolean = false
        private set

    /** 未確定の直前にある確定済みの文（言語モデルの文脈）。IME が入力の始まりに入れ、確定のたびにこちらでも足す */
    var leftContext: String = ""

    /** 未確定の直後にある文（文の途中で打っているとき）。IME が入力の始まりに入れる */
    var rightContext: String = ""

    /** スニペット（打った文字の末尾がキーになった瞬間に置き換える） */
    var snippets: Snippets = Snippets.EMPTY

    /** 絵文字の短い名前の表。null なら core に入れてある表（試験で差し替える） */
    var emojiTable: EmojiShortcodes? = null
    private val emoji: EmojiShortcodes get() = emojiTable ?: EmojiShortcodes.default

    /** 入り口の文字の後ろに打っている絵文字の名前。null なら絵文字の名前を打っていない */
    private var emojiQuery: String? = null

    /** 打った入り口の文字（`:` か、2回打つ設定なら `::`。2回目を待っているあいだは1文字） */
    private var emojiLead = ""

    /** 入り口の文字を打ち終えたか（2回打つ設定で1回目だけのときは false） */
    private val emojiLeadDone: Boolean get() = emojiLead.length >= (if (settings.emojiPrefixTwice) 2 else 1)
    private var emojiMatches: List<EmojiShortcodes.Match> = emptyList()
    private var emojiSelected = 0

    /** 最近選んだ絵文字（新しい順）。名前が合う候補の中で先に出す */
    private val emojiRecent = ArrayList<String>()

    /** 直接入力（日本語オフ）で続けて打った文字。スニペットのキーを見るため。文字以外のキーで捨てる */
    private val directTyped = StringBuilder()

    private val romaji = RomajiConverter()
    private val units = mutableListOf<KanaUnit>()

    /** 未確定文字列の中のカーソル（その前にある単位の数）。綴りの途中（romaji.pending）はここにある */
    private var caret = 0

    /** カーソルが未確定文字列の途中にある（そのあいだはライブ変換せず、かなで出す） */
    private val caretInside: Boolean get() = caret < units.size

    /**
     * カーソルの後ろに、自動で入れた閉じ括弧より後ろの文字がある（途中を直している）。
     * 後ろが自動の閉じ括弧だけなら、末尾で打っているのと同じに扱い、ライブ変換も続ける
     */
    private val editingInside: Boolean get() = caret < units.size && units.drop(caret).any { !it.autoClose }

    /** 後ろに残している自動の閉じ括弧 */
    private val trailingClosers: String get() = if (editingInside) "" else units.drop(caret).joinToString("") { it.text }

    /** 空の括弧の対で Space を押して括弧を替えているとき、[Brackets.PAIRS] の位置。していなければ -1 */
    private var bracketChoice = -1

    /** ライブ変換の候補（文全体。[candidatesFor] の読みに対するもの）。並べ替えが届いたら差し替わる */
    private var conversions: List<Conversion> = emptyList()

    /** ユーザー辞書・スニペットで固定する候補（[candidates] の先頭にいる） */
    private var pinned: List<String> = emptyList()
    private var candidates: List<String> = emptyList()
    private var candidatesFor: String? = null
    private var requestId = 0L

    /** 変換中の文節。空なら変換中ではない */
    private class Seg(val reading: String, var candidates: List<String>, val pinned: List<String> = emptyList()) {
        /**
         * 利用者が候補を動かしたか（Space・矢印・数字・指）。動かして1位以外を選んで確定したときだけ学習する
         * （zenz の並べ替えで1位が替わっただけのものを学習すると、並べ替えの結果が固まっていくため）
         */
        var userChosen = false
        var selected = 0
        var reranked = false
        val surface: String get() = candidates[selected]
    }

    private val segs = mutableListOf<Seg>()
    private var focus = 0

    /** 予測の候補（入力中に候補の窓に出しているもの）と、Tab で選んでいる位置（-1 なら未選択） */
    private var predictions: List<String> = emptyList()
    private var predictionSelected = -1
    private var predictionsFor: String? = null

    /**
     * 予測の窓を出しているか。入力を取り消すと [reset] が予測の候補を消すので、窓を隠す知らせを出すためにこちらで覚える
     */
    private var predictionWindowShown = false

    /** 予測の候補の並べ替えの依頼（id と、頼んだ組）。覚えは左の文脈と組をまとめた鍵で引く */
    private var predictionRequestId = 0L
    private var pendingPrediction: Pair<Long, Pair<String, List<Pair<String, String>>>>? = null
    private val predictionRankCache = object : LinkedHashMap<Pair<String, List<Pair<String, String>>>, List<String>>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Pair<String, List<Pair<String, String>>>, List<String>>?) =
            size > RERANK_CACHE_SIZE
    }

    /** 再変換のときの、選んでいた元の文字。変換中に Esc を押すと元に戻す */
    private var reconvertOriginal: String? = null

    /** 確定した表記→読み（再変換で、選んだ文字の読みを引く）。文全体と文節に分けて、新しいものを後ろに置く */
    private val committedReadings = LinkedHashMap<String, String>()
    private val segmentReadings = LinkedHashMap<String, String>()

    /** 文節の候補の並べ替えの依頼（文全体として採点し、前後を外して戻す） */
    private class SegRerank(val id: Long, val index: Int, val prefix: String, val suffix: String)

    private var segRerank: SegRerank? = null

    /** Esc・Backspace で変換をやめたあとや F6〜F10 のあとは、次に打つまでかなのまま出す */
    private var showReading = false

    /**
     * F6〜F10 の元（最初に押したときのかなと、打った文字）。続けて押したときも、変換した結果ではなくここから作り直す
     * （半角カナや英字にしたあとでも、ひらがな・カタカナ・英字に行き来できるように）。入力を変えたら捨てる
     */
    private var widthBase: Pair<String, String>? = null

    /** 直前の F6〜F10 の変換先（英字のときの F8 を半角英字にするため） */
    private var lastWidth: WidthTarget? = null

    val isComposing: Boolean get() = units.isNotEmpty() || romaji.pending.isNotEmpty() || emojiQuery != null
    val isConverting: Boolean get() = segs.isNotEmpty()

    /** 確定済みのかな（読み）。綴りの途中は含まない */
    private val reading: String get() = units.joinToString("") { it.text }

    /** 入力中の読み（ライブ変換の結果ではなく、かなのまま。変換中でも読み） */
    val composingReading: String get() = reading + romaji.pending

    /** 入力中の読みの、カーソルの前を打ったローマ字（タップの補いで「次に来やすい文字」を見るのに使う） */
    val composingRomaji: String get() = units.take(caret).joinToString("") { it.raw } + romaji.pending

    /** 未確定文字列として出すもの */
    /**
     * 入力中の読みの、カーソルの前の最後の1文字（変換中は null）。フリック入力の濁点・トグル入力で使う
     * （[composingText] はライブ変換の結果を返すので、読みはこちらで見る）
     */
    val lastTypedChar: Char?
        get() = when {
            isConverting -> null
            romaji.pending.isNotEmpty() && !editingInside -> romaji.pending.last()
            else -> units.take(caret).lastOrNull()?.text?.lastOrNull()
        }

    val composingText: String
        get() {
            emojiQuery?.let { return emojiLead + it }
            if (isConverting) return segs.joinToString("") { it.surface }
            if (editingInside) return textBeforeCaret() + units.drop(caret).joinToString("") { it.text }
            val closers = trailingClosers
            if (showReading || !settings.liveConversion || !liveLongEnough) return textBeforeCaret() + closers
            // 自動の閉じ括弧は変換の結果の末尾にも残る（残らなければ、かなで出す）
            val best = bestFor(reading) ?: reading
            if (!best.endsWith(closers)) return textBeforeCaret() + closers
            return best.dropLast(closers.length) + romaji.pending + closers
        }

    /**
     * ライブ変換をするだけの長さがあるか。読み（綴りの途中と自動の閉じ括弧を除く）が [LIVE_MIN_CHARS] 文字に
     * 満たない間は、かなのまま出す（1文字だけ打ったところで漢字にしない。本人の指示 2026-12-03）
     */
    private val liveLongEnough: Boolean get() = reading.length - trailingClosers.length >= LIVE_MIN_CHARS

    /** 未確定文字列の中のカーソルの位置（文字数）。末尾なら -1（自動の閉じ括弧の手前にいるなら、その手前） */
    private val composingCursor: Int get() = when {
        isConverting || !caretInside -> -1
        editingInside -> textBeforeCaret().length
        else -> composingText.length - trailingClosers.length
    }

    private fun textBeforeCaret() = units.take(caret).joinToString("") { it.text } + romaji.pending

    fun handle(input: KeyInput): EngineResult {
        if (recording) logInput(input)
        val result = when {
            input is KeyInput.SetJapanese -> setMode(input.on)
            input == KeyInput.ToggleJapanese -> setMode(!japanese)
            emojiQuery != null -> handleEmoji(input)
            japanese -> handleJapanese(input)
            else -> handleDirect(input)
        }
        return result.copy(commands = result.commands + predictionView())
    }

    /**
     * 予測の候補の窓を、いまの入力に合わせて出す・隠す。変換中・括弧を選んでいる間は変換の候補の窓に任せる
     */
    private fun predictionView(): List<ImeCommand> {
        if (isConverting || bracketChoice >= 0) {
            predictions = emptyList()
            predictionsFor = null
            predictionSelected = -1
            // 窓は変換の候補・括弧の一覧に替わった
            predictionWindowShown = false
            return emptyList()
        }
        val r = reading
        val active = settings.prediction && isComposing && !caretInside && r.length >= 2
        if (!active) {
            val wasShown = predictions.isNotEmpty() || predictionWindowShown
            predictions = emptyList()
            predictionsFor = null
            predictionSelected = -1
            predictionWindowShown = false
            return if (wasShown) listOf(ImeCommand.HideCandidates) else emptyList()
        }
        if (r == predictionsFor) return emptyList()
        predictionsFor = r
        predictionSelected = -1
        val wasShown = predictions.isNotEmpty()
        val now = composingText
        // 言語モデルで並べ替えるため、出す数より多めに引く（辞書の順は長さとコストだけなので、並びがおかしいことがある）
        val items = candidateSource?.predictWithReadings(r, settings.predictionCount * PREDICTION_POOL).orEmpty()
            .filter { it.second != now }
        val key = leftContext to items
        val cached = predictionRankCache[key]
        predictions = (cached ?: items.map { it.second }).take(settings.predictionCount)
        predictionRequestId++
        pendingPrediction = null
        val commands = mutableListOf<ImeCommand>()
        commands += if (predictions.isEmpty()) {
            if (wasShown || predictionWindowShown) ImeCommand.HideCandidates else return emptyList()
        } else {
            ImeCommand.ShowCandidates(predictions, -1, prediction = true)
        }
        predictionWindowShown = predictions.isNotEmpty()
        if (cached == null && items.size >= 2 && items.all { it.first.isNotEmpty() }) {
            pendingPrediction = predictionRequestId to key
            commands += ImeCommand.RequestPredictionRank(predictionRequestId, leftContext, items)
        }
        return commands
    }

    /** 予測の候補の並べ替えの結果。古い依頼の結果や、もう Tab で選び始めていたら並びを変えない */
    fun onPredictionsRanked(id: Long, ranked: List<String>): List<ImeCommand> {
        val pending = pendingPrediction ?: return emptyList()
        if (pending.first != id || ranked.isEmpty()) return emptyList()
        pendingPrediction = null
        predictionRankCache[pending.second] = ranked
        if (predictions.isEmpty() || predictionSelected >= 0 || isConverting) return emptyList()
        val next = ranked.take(settings.predictionCount)
        if (next == predictions) return emptyList()
        predictions = next
        return listOf(ImeCommand.ShowCandidates(predictions, -1, prediction = true))
    }

    /** 予測の候補を確定する */
    private fun commitPrediction(index: Int): EngineResult {
        val text = predictions[index]
        logCommit(text, "prediction", composingReading, null)
        reset()
        leftContext = (leftContext + text).takeLast(MAX_CONTEXT)
        return EngineResult(listOf(ImeCommand.Commit(text), ImeCommand.HideCandidates), consumed = true)
    }

    /**
     * 確定済みの文字（アプリで選んだもの）を変換し直す。読みが分からなければ null（何もしない）。
     * アプリ側は、選んでいる範囲を未確定文字列が置き換える（setComposingText は選択範囲を置き換える）
     */
    fun reconvert(selected: String): List<ImeCommand>? {
        if (!japanese || isComposing || !fitsReconversion(selected)) return null
        val source = candidateSource ?: return null
        val pieces = piecesOf(selected) ?: return reconvertByDictionary(selected, source)
        val r = pieces.joinToString("") { it.reading }
        units.clear()
        r.forEach { units += KanaUnit(it.toString(), rawOf(it.toString())) }
        caret = units.size
        if (pieces.none { it.known }) {
            // かなだけ: ふつうに変換を始める
            val commands = startConversion()
            if (!isConverting) {
                reset()
                return null
            }
            reconvertOriginal = selected
            return commands + conversionView()
        }
        // 確定したときの文節の区切りと表記のまま始める（元の表記が各文節の最初の候補。Space で次へ）
        segs.clear()
        for (p in pieces) {
            if (p.known) {
                val pinned = source.pinned(p.reading)
                segs += Seg(p.reading, (listOf(p.surface) + pinned + source.segmentCandidates(p.reading, settings.candidateCount)).distinct(), pinned)
                    .apply { reranked = true }
            } else {
                val conv = source.convert(p.reading, 1).firstOrNull() ?: Conversion(listOf(Segment(p.reading, p.surface)))
                for (s in conv.segments) segs += newSeg(s.reading, s.surface, source)
            }
        }
        focus = 0
        showReading = false
        reconvertOriginal = selected
        return conversionView()
    }

    /**
     * 確定したときに覚えていない文（ほかのキーボードや音声で入れた文）の再変換。逆引きの辞書で読みを求め、
     * 元の表記で始まる経路を辞書で探して、元の文節の区切りと表記のまま変換中にする（見つからなければ、ふつうに変換を始める）
     */
    private fun reconvertByDictionary(selected: String, source: CandidateSource): List<ImeCommand>? {
        val r = source.reverseReading(selected)?.takeIf { it.isNotEmpty() } ?: return null
        units.clear()
        r.forEach { units += KanaUnit(it.toString(), rawOf(it.toString())) }
        caret = units.size
        val conv = source.convertWithPrefix(r, selected)?.takeIf { it.text == selected }
        if (conv == null) {
            val commands = startConversion()
            if (!isConverting) {
                reset()
                return null
            }
            reconvertOriginal = selected
            return commands + conversionView()
        }
        segs.clear()
        for (s in conv.segments) {
            val pinned = source.pinned(s.reading)
            segs += Seg(s.reading, (listOf(s.surface) + pinned + source.segmentCandidates(s.reading, settings.candidateCount)).distinct(), pinned)
                .apply { reranked = true }
        }
        focus = 0
        showReading = false
        reconvertOriginal = selected
        return conversionView()
    }

    /** [selected] を再変換できるか（長さが [MAX_CONTEXT] まで・1行で、読みが分かる）。日本語オン・入力中かは見ない */
    fun canReconvert(selected: String): Boolean = candidateSource != null && fitsReconversion(selected) && readingOf(selected) != null

    private fun fitsReconversion(selected: String) =
        selected.isNotEmpty() && selected.length <= MAX_CONTEXT && selected.none { it.isISOControl() }

    /** 再変換で読みを決めた区切り。[known] は確定したときに覚えた文節（でなければ、かななどをそのまま読みにしたもの） */
    private class Piece(val surface: String, val reading: String, val known: Boolean)

    /**
     * [text] を、確定したときに覚えた文節と、かな・記号など字から読めるものに分ける（区切りの少ない分け方）。
     * 分けられなければ、文全体として覚えたものを使う。漢字などで覚えていない文字があれば null
     */
    private fun piecesOf(text: String): List<Piece>? {
        val best = arrayOfNulls<List<Piece>>(text.length + 1)
        best[0] = emptyList()
        fun offer(end: Int, list: List<Piece>) {
            val cur = best[end]
            if (cur == null || cur.size > list.size) best[end] = list
        }
        for (i in text.indices) {
            val so = best[i] ?: continue
            val c = text[i]
            if (!CharWidth.isIdeographic(c)) {
                val r = CharWidth.toHiragana(c.toString())
                val last = so.lastOrNull()
                offer(i + 1, if (last != null && !last.known) so.dropLast(1) + Piece(last.surface + c, last.reading + r, false) else so + Piece(c.toString(), r, false))
            }
            for ((surface, r) in segmentReadings) {
                if (surface.isEmpty() || !text.startsWith(surface, i)) continue
                offer(i + surface.length, so + Piece(surface, r, true))
            }
        }
        best[text.length]?.let { return it }
        return committedReadings[text]?.let { listOf(Piece(text, it, true)) }
    }

    /**
     * [text] の読み。確定したときに覚えた表記（文節か文全体）をつないで作る。かな・記号などはそのまま読みにする。
     * 漢字などで覚えていない文字があれば null
     */
    fun readingOf(text: String): String? = piecesOf(text)?.joinToString("") { it.reading } ?: candidateSource?.reverseReading(text)

    /** 確定した表記の読みを覚えるか（学習しないよう求める入力欄では false） */
    var rememberReadings = true

    // ---- 入力の記録（docs/INPUT-LOG.md）。[recorder] が無いか、入力欄が [FieldKind.NORMAL]・[FieldKind.PLAIN] でなければ何もしない ----

    /** 出来事の受け口（`InputLogWriter.record`）。null なら記録しない */
    var recorder: ((InputEvent) -> Unit)? = null

    /** 今の入力欄の種類とアプリ。フロントが知らせるまで [FieldKind.UNKNOWN]（記録しない） */
    var logField: LogField = LogField()
        set(value) {
            if (value != field) {
                flushLog()
                if (value.app != field.app || value.kind != field.kind) logRecent.clear()
            }
            field = value
        }

    /** 入力のもと: hw・soft・flick・glide・voice */
    var logSource: String = "hw"

    /** 日本語⇔英字の切り替えのきっかけ（`switch` の `by`） */
    var logBy: String = "key"

    /** 今の時刻（ms。試験で差し替える） */
    var clock: () -> Long = System::currentTimeMillis

    private val recording: Boolean get() = recorder != null && (logField.kind == FieldKind.NORMAL || logField.kind == FieldKind.PLAIN)

    /** 日本語オフで打った語を書くか（秘密でないと確かめられた欄だけ。ターミナルなどの制限するアプリでは書かない） */
    private val recordingDirect: Boolean get() = recording && logField.kind == FieldKind.NORMAL && !logField.limited

    private var logSeq = 0L
    private val logKeys = StringBuilder()
    private var logLastToken = ""
    private var logCarry = ""
    private var logStart = 0L
    private var logResize = 0

    /** この入力欄で直前に入れた文（確定・直接入力・音声。`switch` の `before`） */
    private val logRecent = StringBuilder()
    private val directWord = StringBuilder()
    private val directRun = StringBuilder()
    private val directWords = mutableListOf<Pair<String, String>>()

    /** 確定の直後に Backspace で消した数を数える対象の `commit` の seq（なければ -1）と、確定の時刻・最後の Backspace の時刻 */
    private var fixRef = -1L
    private var fixCommitT = 0L
    private var fixLastT = 0L
    private var fixBs = 0

    private var zenzTop: String? = null
    private var zenzReading = ""

    private fun emit(ev: String, fields: Map<String, Any?>) {
        val r = recorder ?: return
        val m = LinkedHashMap<String, Any?>()
        m["seq"] = ++logSeq
        m["app"] = logField.app
        m["src"] = logSource
        if (logField.fld.isNotEmpty()) m["fld"] = logField.fld
        m.putAll(fields)
        r(InputEvent(clock(), ev, m))
    }

    private fun keyToken(input: KeyInput): String? = when (input) {
        is KeyInput.Text -> if (input.char == '{') "{{" else input.char.toString()
        KeyInput.Backspace -> "{BS}"
        KeyInput.Enter -> "{ENT}"
        KeyInput.Space -> "{SP}"
        KeyInput.ShiftSpace -> "{SSP}"
        KeyInput.Escape -> "{ESC}"
        KeyInput.Tab -> "{TAB}"
        KeyInput.Up -> "{U}"
        KeyInput.Down -> "{D}"
        KeyInput.Left -> "{L}"
        KeyInput.Right -> "{R}"
        KeyInput.Home -> "{HOME}"
        KeyInput.End -> "{END}"
        KeyInput.DeleteForward -> "{DEL}"
        KeyInput.ShiftLeft -> "{SL}"
        KeyInput.ShiftRight -> "{SR}"
        is KeyInput.SelectCandidate -> "{#${input.index}}"
        is KeyInput.ConvertWidth -> "{F${6 + input.target.ordinal}}"
        is KeyInput.ReplaceLast -> input.text.replace("{", "{{")
        KeyInput.Other -> "{OTH}"
        is KeyInput.SetJapanese, KeyInput.ToggleJapanese -> null
    }

    /** 1つのキーを記録の用意に入れる（打鍵の経路でするのは、キーの並びに印を足すことだけ） */
    private fun logInput(input: KeyInput) {
        // 確定の直後の Backspace（入力中でなければ、確定した文を消している）を数える
        if (input == KeyInput.Backspace && fixRef >= 0 && !isComposing && emojiQuery == null) {
            val now = clock()
            if (now - fixCommitT <= FIX_WINDOW_MS) {
                fixBs++
                fixLastT = now
                return
            }
        }
        flushFix()
        if (!japanese || logField.limited) return
        val token = keyToken(input) ?: return
        if (logKeys.isEmpty()) logStart = clock()
        if (logKeys.length < MAX_KEYS) logKeys.append(token)
        logLastToken = token
    }

    private fun flushFix() {
        if (fixBs > 0) emit("fix", mapOf("ref" to fixRef, "bs" to fixBs, "ms" to fixLastT - fixCommitT))
        fixRef = -1
        fixBs = 0
    }

    /** 溜めているもの（直接入力の語・確定の直後の Backspace）を書き出す（入力欄が替わる・閉じるとき） */
    fun flushLog() {
        if (recorder == null) return
        flushDirectWord("flush")
        flushFix()
    }

    private fun clearLogInput() {
        logKeys.setLength(0)
        logStart = 0
        logResize = 0
        zenzTop = null
        if (logCarry.isNotEmpty()) {
            logKeys.append(logCarry)
            logStart = clock()
            logCarry = ""
        }
    }

    private fun remember32(text: String) {
        logRecent.append(text)
        if (logRecent.length > 64) logRecent.delete(0, logRecent.length - 64)
    }

    /**
     * 日本語を確定した出来事。[how] はきっかけ、[reading] は読み、[liveConv] はライブ変換の文節（変換中なら null で、いまの [segs] を使う）。
     * 入力中の状態は、このあと呼び出し側が捨てる前に呼ぶこと
     */
    private fun logCommit(text: String, how: String, reading: String, liveConv: Conversion?) {
        if (!recording || text.isEmpty()) return
        val limited = logField.limited
        val typedLast = how == "typing"
        var keys = logKeys.toString()
        if (how == "typing" || how == "other" || how == "mode") keys = keys.removeSuffix(logLastToken)
        if (typedLast) logCarry = logLastToken
        val f = LinkedHashMap<String, Any?>()
        f["how"] = how
        f["text"] = text
        if (reading.isNotEmpty()) f["reading"] = reading
        if (!limited && keys.isNotEmpty()) f["keys"] = keys
        f["ctx"] = leftContext.takeLast(CTX_LEN)
        f["conv"] = segs.isNotEmpty()
        val list: List<Map<String, Any?>>? = when {
            segs.isNotEmpty() -> segs.map { mapOf("r" to it.reading, "s" to it.surface, "i" to it.selected, "moved" to it.userChosen) }
            liveConv != null -> liveConv.segments.map { mapOf("r" to it.reading, "s" to it.surface, "i" to 0, "moved" to false) }
            else -> null
        }
        if (list != null) f["segs"] = list
        val dictTop = conversions.firstOrNull()?.text
        if (dictTop != null) f["dict_top"] = dictTop
        val zt = zenzTop?.takeIf { zenzReading == reading }
        if (zt != null) f["zenz_top"] = zt
        f["zenz"] = if (zt == null) "none" else if (zt == dictTop) "same" else "reranked"
        f["resize"] = logResize
        if (logStart > 0) f["ms"] = clock() - logStart
        emit("commit", f)
        remember32(text)
        fixRef = logSeq
        fixCommitT = clock()
        fixBs = 0
    }

    private fun logCancel(how: String) {
        if (!recording || logField.limited || !isComposing) return
        val f = LinkedHashMap<String, Any?>()
        f["reading"] = composingReading
        if (logKeys.isNotEmpty()) f["keys"] = logKeys.toString()
        f["how"] = how
        emit("cancel", f)
    }

    private fun logSwitch(toJapanese: Boolean) {
        if (!recording) return
        emit("switch", mapOf("to" to if (toJapanese) "ja" else "en", "by" to logBy, "before" to logRecent.toString().takeLast(CTX_LEN)))
    }

    /** 直接入力（日本語オフ）で打った1文字。空白・句読点は語の区切り。空白までの一続きが鍵に見えたら、その中の語は全部捨てる */
    private fun logDirectChar(c: Char) {
        if (!recording || logField.limited) return
        flushFix()
        // 印の無い欄は、語も「前の文」（switch の before）も溜めない
        if (!recordingDirect) return
        when {
            c.isWhitespace() -> {
                flushDirectWord("space")
                remember32(c.toString())
            }
            c.isLetterOrDigit() || c == '_' || c == '-' || c == '\'' -> {
                directWord.append(c)
                if (directWord.length > MAX_KEYS) directWord.setLength(MAX_KEYS)
                if (directRun.length < MAX_KEYS) directRun.append(c)
            }
            else -> {
                closeDirectWord("punct")
                if (directRun.length < MAX_KEYS) directRun.append(c)
            }
        }
    }

    private fun closeDirectWord(end: String) {
        if (directWord.isEmpty()) return
        if (directWords.size < 64) directWords += directWord.toString() to end
        directWord.setLength(0)
    }

    /**
     * 溜めた語を書き出す。空白までの一続き全体が鍵に見えるときは捨てる。
     * 一続きは、鍵に見える語を含まないときだけ「前の文」（switch の before）に足す（捨てた語が before から漏れないように）
     */
    private fun flushDirectWord(end: String) {
        closeDirectWord(end)
        val words = directWords.toList()
        val run = directRun.toString()
        val secret = FieldKind.looksLikeSecret(run)
        directWords.clear()
        directRun.setLength(0)
        if (!recordingDirect) return
        if (!secret && words.none { FieldKind.looksLikeSecret(it.first) }) remember32(run)
        if (words.isEmpty() || secret) return
        for ((w, e) in words) if (!FieldKind.looksLikeSecret(w)) emit("direct", mapOf("text" to w, "end" to e))
    }

    /** 音声入力の結果（デスクトップは VoiceSession、Android は commitVoice から呼ぶ） */
    fun logVoice(mode: String, model: String, text: String, audioMs: Long) {
        if (!recording || text.isEmpty()) return
        flushFix()
        emit("voice", mapOf("src" to "voice", "mode" to mode, "model" to model, "text" to text, "audio_ms" to audioMs))
        remember32(text)
    }

    /** 声のコマンド（送って・次へ・全部消して・止めて・取り消して） */
    fun logVoiceCommand(cmd: String) {
        if (!recording) return
        emit("voice_cmd", mapOf("cmd" to cmd))
    }

    private fun remember(surface: String, r: String, map: LinkedHashMap<String, String> = committedReadings) {
        if (!rememberReadings || surface.isEmpty() || r.isEmpty() || surface == r) return
        map.remove(surface)
        map[surface] = r
        while (map.size > MAX_REMEMBERED) map.remove(map.keys.first())
    }


    /** 入力欄が変わったなど、直接入力の打鍵の並びが途切れたとき */
    fun resetDirectTyped() {
        flushDirectWord("field")
        directTyped.clear()
    }

    /** 日本語オフ: キーはアプリへそのまま渡し、スニペットのキーが打ち終わったときだけ置き換える */
    private fun handleDirect(input: KeyInput): EngineResult {
        if (input !is KeyInput.Text) {
            flushDirectWord("key")
            directTyped.clear()
            return pass()
        }
        logDirectChar(input.char)
        val prev = directTyped.lastOrNull()
        directTyped.append(input.char)
        if (directTyped.length > MAX_TYPED) directTyped.delete(0, directTyped.length - MAX_TYPED)
        val (key, output) = snippets.matchSuffix(directTyped)
            ?: return if (startsEmoji(input.char, prev)) startEmoji() else pass()
        directTyped.clear()
        return EngineResult(listOf(ImeCommand.ReplaceBeforeCursor(key.dropLast(1), input.char, output)), consumed = true)
    }

    /** 並べ替えの結果。古い要求の結果なら何もしない */
    fun onReranked(id: Long, ranked: List<String>): List<ImeCommand> {
        if (id != requestId || ranked.isEmpty()) return emptyList()
        pendingRerank?.let { (pid, key) -> if (pid == id) rerankCache[key] = ranked }
        pendingRerank = null
        val sr = segRerank
        if (isConverting && sr != null && sr.id == id) {
            return if (applySegmentRanking(sr, ranked)) conversionView() else emptyList()
        }
        if (isConverting) return emptyList()
        zenzReading = reading
        zenzTop = ranked.firstOrNull()
        candidates = (pinned + ranked).distinct()
        // カーソルが未確定文字列の途中にあるあいだは、かなで出しているので見た目は変わらない
        if (editingInside) return emptyList()
        return listOf(ImeCommand.SetComposing(composingText, cursor = composingCursor))
    }

    /** 文節の並べ替えの結果（前後の文節を付けた文）を、その文節の候補に戻して入れる。入れたら true */
    private fun applySegmentRanking(sr: SegRerank, ranked: List<String>): Boolean {
        val seg = segs.getOrNull(sr.index) ?: return false
        val mapped = ranked.filter { it.startsWith(sr.prefix) && it.endsWith(sr.suffix) && it.length > sr.prefix.length + sr.suffix.length }
            .map { it.substring(sr.prefix.length, it.length - sr.suffix.length) }
        if (mapped.isEmpty()) return false
        val current = seg.surface
        val moved = seg.selected != 0
        seg.candidates = (seg.pinned + mapped + seg.candidates).distinct()
        seg.selected = if (moved) seg.candidates.indexOf(current).coerceAtLeast(0) else 0
        seg.reranked = true
        return true
    }

    /**
     * いまの読みの文全体の変換のうち、表記が [text] のもの。並べ替え・Zenzai の直しで N-best の外の文が1位になったときは、
     * その表記で辞書を探し直して文節に分ける
     */
    private fun conversionOf(text: String): Conversion? =
        conversions.firstOrNull { it.text == text }
            ?: candidateSource?.convertWithPrefix(reading, text)?.takeIf { it.text == text }

    /** アプリ側の事情（入力欄の切り替えなど）や Enter で、いま出しているものを確定させる */
    fun commitAll(how: String = "focus"): List<ImeCommand> {
        if (emojiQuery != null) {
            // 見えているとおり（`:` と打った名前）を確定する
            val text = composingText
            val shown = emojiMatches.isNotEmpty()
            logCommit(text, how, "", null)
            clearLogInput()
            endEmoji()
            leftContext = (leftContext + text).takeLast(MAX_CONTEXT)
            return listOfNotNull(ImeCommand.Commit(text), ImeCommand.HideCandidates.takeIf { shown })
        }
        if (!isComposing) return emptyList()
        flushPending()
        // 末尾の「n」が「ん」になるなどで読みが変わったら、辞書の1位を取り直す（並べ替えの依頼は捨てる）
        if (!isConverting && !showReading && settings.liveConversion) refreshCandidates()
        val text = composingText
        val wasConverting = isConverting
        val wasPredicting = predictions.isNotEmpty()
        var liveConv: Conversion? = null
        if (wasConverting) {
            val source = candidateSource
            for (seg in segs) if (seg.userChosen && seg.selected != 0) source?.learn(seg.reading, seg.surface)
            for (seg in segs) remember(seg.surface, seg.reading, segmentReadings)
        } else {
            // ライブ変換のまま確定したときは、その変換の文節を覚える
            liveConv = conversionOf(text)
            liveConv?.segments?.forEach { remember(it.surface, it.reading, segmentReadings) }
        }
        remember(text, reading)
        logCommit(text, how, reading, if (wasConverting) null else liveConv)
        reset()
        leftContext = (leftContext + text).takeLast(MAX_CONTEXT)
        return listOfNotNull(ImeCommand.Commit(text), ImeCommand.HideCandidates.takeIf { wasConverting || wasPredicting })
    }

    /** 未確定を捨てる（入力欄が閉じられたとき） */
    fun reset() {
        units.clear()
        caret = 0
        widthBase = null
        romaji.clear()
        conversions = emptyList()
        pinned = emptyList()
        candidates = emptyList()
        candidatesFor = null
        segs.clear()
        focus = 0
        segRerank = null
        pendingRerank = null
        pendingPrediction = null
        showReading = false
        bracketChoice = -1
        predictions = emptyList()
        predictionsFor = null
        predictionSelected = -1
        reconvertOriginal = null
        endEmoji()
        requestId++
        clearLogInput()
    }

    private fun setMode(on: Boolean): EngineResult {
        val commands = mutableListOf<ImeCommand>()
        if (!on || emojiQuery != null) commands += commitAll("mode")
        if (japanese != on) {
            flushDirectWord("switch")
            logSwitch(on)
            japanese = on
            commands += ImeCommand.ModeChanged(on)
        }
        return EngineResult(commands, consumed = true)
    }

    private fun handleJapanese(input: KeyInput): EngineResult {
        if (!isComposing && input is KeyInput.Text && startsEmoji(input.char, leftContext.lastOrNull())) return startEmoji()
        if (!isComposing) {
            // 未確定がないときは、文字以外はアプリの通常動作に任せる
            if (input !is KeyInput.Text) return pass()
        }
        if (isConverting) return handleConverting(input)

        val commands = mutableListOf<ImeCommand>()
        // 空の括弧の対で Space（↓）・Shift+Space（↑）を押すと、別の括弧の対に替える。候補の窓からも選べる
        val pair = emptyAutoPair()
        if (pair >= 0 && (input == KeyInput.Space || input == KeyInput.Down || input == KeyInput.ShiftSpace || input == KeyInput.Up)) {
            val step = if (input == KeyInput.ShiftSpace || input == KeyInput.Up) -1 else 1
            bracketChoice = (pair + step + Brackets.PAIRS.size) % Brackets.PAIRS.size
            setPair(bracketChoice)
            return EngineResult(
                listOf(ImeCommand.SetComposing(composingText, cursor = composingCursor), ImeCommand.ShowCandidates(Brackets.PAIRS, bracketChoice)),
                consumed = true,
            )
        }
        if (bracketChoice >= 0) {
            if (input is KeyInput.SelectCandidate && pair >= 0 && input.index in Brackets.PAIRS.indices) {
                setPair(input.index)
                bracketChoice = -1
                return EngineResult(listOf(ImeCommand.SetComposing(composingText, cursor = composingCursor), ImeCommand.HideCandidates), consumed = true)
            }
            // ほかのキーで、いまの括弧に決めて、そのキーをふつうに処理する（候補の窓は閉じる）
            bracketChoice = -1
            val rest = handleJapanese(input)
            return rest.copy(commands = listOf(ImeCommand.HideCandidates) + rest.commands)
        }
        when (input) {
            is KeyInput.Text -> {
                showReading = false
                widthBase = null
                typeChar(input.char)
                if (!caretInside) expandSnippet()?.let { return EngineResult(it, consumed = true) }
            }
            KeyInput.Backspace -> {
                showReading = false
                widthBase = null
                deleteLast()
            }
            is KeyInput.ReplaceLast -> {
                // 消してから打ち直すと、入力中の文字が一瞬空になってアプリとずれるので、読みの中で置き換える
                showReading = false
                widthBase = null
                flushPending()
                repeat(input.count) { deleteLast() }
                input.text.forEach { typeChar(it) }
            }
            KeyInput.DeleteForward -> {
                widthBase = null
                deleteForward()
            }
            KeyInput.Left, KeyInput.Right, KeyInput.Home, KeyInput.End -> {
                widthBase = null
                moveCaret(input)
                showReading = false
            }
            KeyInput.Enter -> {
                if (predictionSelected in predictions.indices) return commitPrediction(predictionSelected)
                return EngineResult(commitAll("enter"), consumed = true)
            }
            KeyInput.Tab -> {
                if (predictions.isEmpty()) return EngineResult(commitAll("other"), consumed = false)
                predictionSelected = (predictionSelected + 1) % predictions.size
                return EngineResult(listOf(ImeCommand.ShowCandidates(predictions, predictionSelected, prediction = true)), consumed = true)
            }
            KeyInput.Escape -> {
                logCancel("esc")
                reset()
                return EngineResult(listOf(ImeCommand.SetComposing("")), consumed = true)
            }
            KeyInput.Space, KeyInput.Down, KeyInput.ShiftSpace, KeyInput.Up -> {
                commands += startConversion()
                if (input == KeyInput.ShiftSpace || input == KeyInput.Up) segs.firstOrNull()?.let { it.selected = it.candidates.lastIndex }
                return EngineResult(commands + conversionView(), consumed = true)
            }
            KeyInput.ShiftLeft, KeyInput.ShiftRight -> {
                commands += startConversion()
                if (isConverting) commands += resize(if (input == KeyInput.ShiftLeft) -1 else +1)
                return EngineResult(commands + conversionView(), consumed = true)
            }
            is KeyInput.ConvertWidth -> convertWidth(input.target)
            is KeyInput.SelectCandidate -> {
                if (input.index in predictions.indices) return commitPrediction(input.index)
                return EngineResult(emptyList(), consumed = true)
            }
            KeyInput.Other -> return EngineResult(commitAll("other"), consumed = false)
            is KeyInput.SetJapanese, KeyInput.ToggleJapanese -> error("handled above")
        }
        if (!isComposing) {
            commands += ImeCommand.SetComposing("")
            return EngineResult(commands, consumed = true)
        }
        // ライブ変換を切っているときは、打つたびに候補を作らない（Space を押したときに作る）
        if (!showReading && !editingInside && settings.liveConversion) commands += refreshCandidates()
        commands += ImeCommand.SetComposing(composingText, cursor = composingCursor)
        return EngineResult(commands, consumed = true)
    }

    /** 入力中のカーソル移動。綴りの途中は確定させ、単位を1文字ずつに分けて文字単位で動かす */
    private fun moveCaret(input: KeyInput) {
        flushPending()
        splitUnits()
        caret = when (input) {
            KeyInput.Left -> caret - 1
            KeyInput.Right -> caret + 1
            KeyInput.Home -> 0
            else -> units.size
        }.coerceIn(0, units.size)
    }

    /** 「きゃ」のような複数文字の単位を1文字ずつに分ける（綴りは逆引きで作り直す） */
    private fun splitUnits() {
        if (units.all { it.text.length <= 1 }) return
        val before = units.take(caret).sumOf { it.text.length }
        val split = units.flatMap { u ->
            if (u.text.length <= 1) listOf(u) else u.text.map { KanaUnit(it.toString(), rawOf(it.toString())) }
        }
        units.clear()
        units += split
        caret = before
    }

    private fun deleteForward() {
        if (romaji.pending.isNotEmpty() || caret >= units.size) return
        val u = units[caret]
        if (u.text.length > 1) {
            val rest = u.text.drop(1)
            units[caret] = KanaUnit(rest, rawOf(rest))
        } else {
            units.removeAt(caret)
        }
    }

    private fun handleConverting(input: KeyInput): EngineResult {
        val commands = mutableListOf<ImeCommand>()
        val seg = segs[focus]
        /** 候補を選んで次の文節へ進む（文節が1つなら確定）。数字キーと指で選んだとき */
        fun choose(index: Int): EngineResult? {
            seg.selected = index
            seg.userChosen = true
            if (segs.size == 1) return EngineResult(commitAll("select"), consumed = true)
            if (focus < segs.lastIndex) {
                focus++
                commands += requestSegmentRerank()
            }
            return null
        }
        when (input) {
            is KeyInput.SelectCandidate -> {
                if (input.index in seg.candidates.indices) choose(input.index)?.let { return it }
            }
            is KeyInput.Text -> {
                // 1〜9 は、いま見えている頁（9件ずつ）の中の番号
                val digit = input.char - '1'
                val index = seg.selected / PAGE * PAGE + digit
                if (digit in 0 until PAGE && index < seg.candidates.size) {
                    choose(index)?.let { return it }
                } else if (digit in 0 until PAGE) {
                    // 候補のない番号は無視する（確定して数字を入れない）
                    return EngineResult(emptyList(), consumed = true)
                } else {
                    // 変換中に文字を打ったら、いまの変換を確定して次の入力を始める
                    commands += commitAll("typing")
                    typeChar(input.char)
                    expandSnippet()?.let { return EngineResult(commands + it, consumed = true) }
                    commands += refreshCandidates()
                    commands += ImeCommand.SetComposing(composingText)
                    return EngineResult(commands, consumed = true)
                }
            }
            KeyInput.Space, KeyInput.Down -> {
                seg.selected = (seg.selected + 1).mod(seg.candidates.size)
                seg.userChosen = true
            }
            KeyInput.ShiftSpace, KeyInput.Up -> {
                seg.selected = (seg.selected - 1).mod(seg.candidates.size)
                seg.userChosen = true
            }
            KeyInput.Left, KeyInput.Right -> {
                val next = (focus + if (input == KeyInput.Left) -1 else 1).coerceIn(0, segs.lastIndex)
                if (next != focus) {
                    focus = next
                    commands += requestSegmentRerank()
                }
            }
            KeyInput.ShiftLeft -> commands += resize(-1)
            KeyInput.ShiftRight -> commands += resize(+1)
            // 変換中の Home・End・Delete は何もしない
            KeyInput.Home, KeyInput.End, KeyInput.DeleteForward -> {}
            KeyInput.Enter -> return EngineResult(commitAll("enter"), consumed = true)
            KeyInput.Escape -> reconvertOriginal?.let { original ->
                // 再変換をやめたら、元の文字に戻す
                reset()
                return EngineResult(listOf(ImeCommand.Commit(original), ImeCommand.HideCandidates), consumed = true)
            } ?: run {
                stopConverting(commands)
                commands += ImeCommand.SetComposing(composingText)
                return EngineResult(commands, consumed = true)
            }
            KeyInput.Backspace -> {
                stopConverting(commands)
                commands += ImeCommand.SetComposing(composingText)
                return EngineResult(commands, consumed = true)
            }
            is KeyInput.ConvertWidth -> {
                stopConverting(commands)
                convertWidth(input.target)
                commands += ImeCommand.SetComposing(composingText)
                return EngineResult(commands, consumed = true)
            }
            KeyInput.Other, KeyInput.Tab -> return EngineResult(commitAll("other"), consumed = false)
            // 変換中は置き換えない（確定してから、ふつうに打ち直してもらう）
            is KeyInput.ReplaceLast -> return EngineResult(emptyList(), consumed = true)
            is KeyInput.SetJapanese, KeyInput.ToggleJapanese -> error("handled above")
        }
        return EngineResult(commands + conversionView(), consumed = true)
    }

    /** 変換中の未確定文字列と候補の帯 */
    private fun conversionView(): List<ImeCommand> {
        if (!isConverting) return emptyList()
        val seg = segs[focus]
        return listOf(
            ImeCommand.SetComposing(composingText, segs.map { it.surface.length }, focus),
            ImeCommand.ShowCandidates(
                seg.candidates, seg.selected, segs.take(focus).sumOf { it.surface.length },
                candidateSource?.let { src -> seg.candidates.map { src.labelFor(seg.reading, it) } }
                    ?.takeIf { labels -> labels.any { it != null } }.orEmpty(),
            ),
        )
    }

    /** 変換を始める。ライブ変換の1位（並べ替え済みならその結果）の文節分けをそのまま使う */
    private fun startConversion(): List<ImeCommand> {
        flushPending()
        val commands = refreshCandidates().toMutableList()
        val source = candidateSource ?: return commands
        val top = candidates.firstOrNull() ?: return commands
        val conv = conversionOf(top) ?: Conversion(listOf(Segment(reading, top)))
        segs.clear()
        for (s in conv.segments) segs += newSeg(s.reading, s.surface, source)
        focus = 0
        // 変換をやめて戻ったときは末尾から
        caret = units.size
        showReading = false
        commands += requestSegmentRerank()
        return commands
    }

    /** 選んでいる文節を縮める・伸ばす。後ろの文節は引き直す */
    private fun resize(delta: Int): List<ImeCommand> {
        val source = candidateSource ?: return emptyList()
        val all = reading
        val start = segs.take(focus).sumOf { it.reading.length }
        val oldLen = segs[focus].reading.length
        val newLen = (oldLen + delta).coerceIn(1, all.length - start)
        if (newLen == oldLen) return emptyList()
        logResize++
        val head = all.substring(start, start + newLen)
        val rest = all.substring(start + newLen)
        while (segs.size > focus) segs.removeAt(segs.lastIndex)
        val headPinned = source.pinned(head)
        segs += Seg(head, (headPinned + source.segmentCandidates(head, settings.candidateCount)).distinct().ifEmpty { listOf(head) }, headPinned)
        if (rest.isNotEmpty()) {
            val conv = source.convert(rest, 1).firstOrNull() ?: Conversion(listOf(Segment(rest, rest)))
            for (s in conv.segments) segs += newSeg(s.reading, s.surface, source)
        }
        return requestSegmentRerank()
    }

    private fun newSeg(reading: String, surface: String, source: CandidateSource): Seg {
        val pinned = source.pinned(reading)
        return Seg(reading, (pinned + surface + source.segmentCandidates(reading, settings.candidateCount)).distinct(), pinned)
    }

    /** 選んでいる文節の候補を、前後の文節を付けた文として言語モデルに並べ替えてもらう */
    private fun requestSegmentRerank(): List<ImeCommand> {
        val seg = segs[focus]
        if (seg.reranked || seg.candidates.size < 2) return emptyList()
        val prefix = segs.take(focus).joinToString("") { it.surface }
        val suffix = segs.drop(focus + 1).joinToString("") { it.surface }
        requestId++
        val sr = SegRerank(requestId, focus, prefix, suffix)
        val sentences = seg.candidates.take(settings.candidateCount).map { prefix + it + suffix }
        rerankCache[RerankKey(leftContext, reading, sentences, rightContext)]?.let { cached ->
            segRerank = null
            pendingRerank = null
            applySegmentRanking(sr, cached)
            return emptyList()
        }
        segRerank = sr
        return listOf(rerankRequest(leftContext, reading, sentences, sentence = false))
    }

    private fun stopConverting(commands: MutableList<ImeCommand>) {
        segs.clear()
        focus = 0
        segRerank = null
        showReading = true
        requestId++
        commands += ImeCommand.HideCandidates
    }

    /** 読みが変わっていたら辞書で候補を取り直し、並べ替えを頼む */
    private fun refreshCandidates(): List<ImeCommand> {
        val source = candidateSource ?: return emptyList()
        val r = reading
        if (r == candidatesFor) return emptyList()
        candidatesFor = r
        zenzTop = null
        conversions = if (r.isEmpty()) emptyList() else source.convert(r, settings.candidateCount)
        pinned = if (r.isEmpty()) emptyList() else source.pinned(r)
        val fromDictionary = conversions.map { it.text }.ifEmpty { if (r.isEmpty()) emptyList() else listOf(r) }
        candidates = (pinned + fromDictionary).distinct()
        requestId++
        pendingRerank = null
        if (fromDictionary.size < 2) return emptyList()
        // 1位に、利用者が選び直して覚えた語（2文字以上の読み）が入っていれば、言語モデルで動かさない
        // （azooKey で、直しても Zenzai が元の変換へ戻すのが一番の不満だったため）
        val top = conversions.firstOrNull()
        if (top != null && top.segments.any { it.reading.length >= 2 && source.isLearned(it.reading, it.surface) }) return emptyList()
        // 1位が打ち間違いを直した変換なら、言語モデルに回さない（打ったままの読みで確かめると、打ち間違いのほうへ戻すため）
        if (top != null && top.corrected) return emptyList()
        rerankCache[RerankKey(leftContext, r, fromDictionary, rightContext)]?.let { cached ->
            candidates = (pinned + cached).distinct()
            zenzReading = r
            zenzTop = cached.firstOrNull()
            return emptyList()
        }
        return listOf(rerankRequest(leftContext, r, fromDictionary, sentence = true))
    }

    /** 絵文字の名前を打ち始めない間（打ち直しの途中）。true のあいだは `:` をふつうの文字にする */
    private var replayingEmoji = false

    /**
     * [c] で絵文字の名前を打ち始めるか。`:` を、英数字の直後でないところで打ったとき（`10:30`・`http://` では始めない）
     */
    private fun startsEmoji(c: Char, before: Char?): Boolean =
        c == settings.emojiLeadChar && settings.emojiShortcodes && !replayingEmoji && emoji.size > 0 &&
            (before == null || !(before.code < 0x80 && before.isLetterOrDigit()))

    private fun startEmoji(): EngineResult {
        emojiQuery = ""
        emojiLead = settings.emojiLeadChar.toString()
        emojiMatches = emptyList()
        emojiSelected = 0
        return EngineResult(listOf(ImeCommand.SetComposing(emojiLead)), consumed = true)
    }

    private fun endEmoji() {
        emojiQuery = null
        emojiLead = ""
        emojiMatches = emptyList()
        emojiSelected = 0
    }

    /** いまの名前に合う絵文字を出す。合うものがなければ、絵文字の名前ではなかったとして打ち直す */
    private fun emojiView(): EngineResult {
        val q = emojiQuery.orEmpty()
        val wasShown = emojiMatches.isNotEmpty()
        emojiMatches = emoji.search(q, emojiRecent)
        emojiSelected = 0
        if (q.isNotEmpty() && emojiMatches.isEmpty()) return EngineResult(replayEmoji(wasShown), consumed = true)
        val commands = mutableListOf<ImeCommand>(ImeCommand.SetComposing(composingText))
        commands += if (emojiMatches.isEmpty()) {
            if (wasShown) ImeCommand.HideCandidates else return EngineResult(commands, consumed = true)
        } else {
            emojiCandidates()
        }
        return EngineResult(commands, consumed = true)
    }

    private fun emojiCandidates() =
        ImeCommand.ShowCandidates(emojiMatches.map { it.emoji }, emojiSelected, labels = emojiMatches.map { "$emojiLead${it.name}${settings.emojiLeadChar}" })

    private fun commitEmoji(e: String): EngineResult {
        endEmoji()
        emojiRecent.remove(e)
        emojiRecent.add(0, e)
        while (emojiRecent.size > MAX_RECENT_EMOJI) emojiRecent.removeAt(emojiRecent.lastIndex)
        leftContext = (leftContext + e).takeLast(MAX_CONTEXT)
        logCommit(e, "emoji", "", null)
        clearLogInput()
        directTyped.clear()
        return EngineResult(listOf(ImeCommand.Commit(e), ImeCommand.HideCandidates), consumed = true)
    }

    /**
     * 絵文字の名前ではなかった: `:` から打った文字を、ふつうに打ったのと同じに入れ直す
     * （日本語入力中はかなの入力に、直接入力ではそのまま確定）
     */
    private fun replayEmoji(shown: Boolean = emojiMatches.isNotEmpty()): List<ImeCommand> {
        val text = composingText
        endEmoji()
        val commands = mutableListOf<ImeCommand>()
        if (shown) commands += ImeCommand.HideCandidates
        if (japanese) {
            replayingEmoji = true
            try {
                for (c in text) commands += handleJapanese(KeyInput.Text(c)).commands
            } finally {
                replayingEmoji = false
            }
        } else {
            commands += ImeCommand.Commit(text)
            directTyped.clear()
            directTyped.append(text)
        }
        return squash(commands)
    }

    /**
     * 打ち直しで1文字ずつ出た操作を、最後の形だけにする（入力中の文字の書き換えと並べ替えの依頼は、最後のものだけが要る。
     * アプリに何度も書き換えを送ると、カーソルの知らせが遅れて届いて入力が途切れることがある）
     */
    private fun squash(commands: List<ImeCommand>): List<ImeCommand> {
        val lastCompose = commands.indexOfLast { it is ImeCommand.SetComposing }
        val lastRerank = commands.indexOfLast { it is ImeCommand.RequestRerank }
        return commands.filterIndexed { i, c ->
            (c !is ImeCommand.SetComposing || i == lastCompose) && (c !is ImeCommand.RequestRerank || i == lastRerank)
        }
    }

    /** 打ち直してから、[input] をふつうに扱う */
    private fun replayThen(input: KeyInput): EngineResult {
        val before = replayEmoji()
        val rest = if (japanese) handleJapanese(input) else handleDirect(input)
        return rest.copy(commands = squash(before + rest.commands))
    }

    /**
     * `:` から絵文字の名前を打っているときのキー。名前の文字（英小文字・数字・`_` `+` `-`）で絞り込み、
     * Space・↑↓・Tab で選び、Enter・数字・閉じの `:` で入れる。Esc やほかの文字では、ふつうに打ったのと同じに戻す
     */
    private fun handleEmoji(input: KeyInput): EngineResult {
        val q = emojiQuery.orEmpty()
        val has = emojiMatches.isNotEmpty()
        fun move(step: Int): EngineResult {
            emojiSelected = (emojiSelected + step).mod(emojiMatches.size)
            return EngineResult(listOf(emojiCandidates()), consumed = true)
        }
        return when (input) {
            is KeyInput.Text -> {
                val c = input.char
                val lead = settings.emojiLeadChar
                val typed = "$emojiLead$q$c"
                // スニペットのキーを先に見る（`:)` などを登録していれば、そちら）
                snippets.matchSuffix(typed)?.let { (key, output) ->
                    val shown = has
                    endEmoji()
                    val head = typed.dropLast(key.length)
                    leftContext = (leftContext + head + output).takeLast(MAX_CONTEXT)
                    return EngineResult(
                        listOfNotNull(
                            ImeCommand.Commit(head).takeIf { head.isNotEmpty() }, ImeCommand.Commit(output), ImeCommand.HideCandidates.takeIf { shown },
                            ImeCommand.SetComposing("").takeIf { head.isEmpty() },
                        ),
                        consumed = true,
                    )
                }
                when {
                    // 2回打つ設定の、2回目の入り口の文字。ほかの文字なら、ふつうの文字として打ち直す
                    !emojiLeadDone -> if (c == lead) {
                        emojiLead += c
                        EngineResult(listOf(ImeCommand.SetComposing(composingText)), consumed = true)
                    } else {
                        replayThen(input)
                    }
                    // 名前の続きにならない数字は、候補の番号（いま見えている頁の中）
                    c in '1'..'9' && has && !emoji.hasNameStartingWith(q + c) -> {
                        val index = emojiSelected / PAGE * PAGE + (c - '1')
                        if (index < emojiMatches.size) commitEmoji(emojiMatches[index].emoji) else EngineResult(emptyList(), consumed = true)
                    }
                    EmojiShortcodes.isNameChar(c) -> {
                        emojiQuery = q + c
                        emojiView()
                    }
                    c == lead && q.isNotEmpty() -> {
                        val e = emoji.exact(q) ?: emojiMatches.getOrNull(emojiSelected)?.emoji
                        if (e != null) commitEmoji(e) else replayThen(input)
                    }
                    else -> replayThen(input)
                }
            }
            KeyInput.Backspace -> if (q.isEmpty() && emojiLead.length > 1) {
                emojiLead = emojiLead.dropLast(1)
                EngineResult(listOf(ImeCommand.SetComposing(composingText)), consumed = true)
            } else if (q.isEmpty()) {
                endEmoji()
                EngineResult(listOf(ImeCommand.SetComposing("")), consumed = true)
            } else {
                emojiQuery = q.dropLast(1)
                emojiView()
            }
            KeyInput.Enter -> if (has) commitEmoji(emojiMatches[emojiSelected].emoji) else replayThen(input)
            // 直接入力の Space は、絵文字にせず空白を入れる（`:p ` のような顔文字のため）
            KeyInput.Space -> if (has && japanese) move(1) else replayThen(input)
            KeyInput.Down, KeyInput.Tab -> if (has) move(1) else replayThen(input)
            KeyInput.ShiftSpace, KeyInput.Up -> if (has) move(-1) else replayThen(input)
            is KeyInput.SelectCandidate -> if (input.index in emojiMatches.indices) {
                commitEmoji(emojiMatches[input.index].emoji)
            } else {
                EngineResult(emptyList(), consumed = true)
            }
            KeyInput.Escape -> {
                val commands = replayEmoji()
                EngineResult(commands.ifEmpty { listOf(ImeCommand.SetComposing("")) }, consumed = true)
            }
            KeyInput.Other -> EngineResult(commitAll("other"), consumed = false)
            else -> replayThen(input)
        }
    }

    /**
     * 打った文字（綴りの途中を含む）の末尾がスニペットのキーなら、キーの分を未確定から外し、
     * それより前の未確定を（いま見えている形で）確定してから出力を確定する。置き換えたら操作の列を返す
     */
    private fun expandSnippet(): List<ImeCommand>? {
        if (snippets.size == 0) return null
        val typed = units.joinToString("") { it.raw } + romaji.pending
        val (key, output) = snippets.matchSuffix(typed) ?: return null
        // キーの文字が、綴りの途中と末尾の単位にちょうど収まるか確かめる（単位の途中で切れるなら置き換えない）
        var rest = key.length
        val fromPending = minOf(rest, romaji.pending.length)
        rest -= fromPending
        var unitCount = 0
        while (rest > 0) {
            val u = units.getOrNull(units.size - 1 - unitCount) ?: return null
            if (u.raw.length > rest) return null
            rest -= u.raw.length
            unitCount++
        }
        romaji.dropLast(fromPending)
        repeat(unitCount) { units.removeAt(units.lastIndex) }
        caret = units.size
        val commands = mutableListOf<ImeCommand>()
        candidatesFor = null
        if (isComposing) commands += commitAll("snippet") else reset()
        commands += ImeCommand.Commit(output)
        leftContext = (leftContext + output).takeLast(MAX_CONTEXT)
        return commands
    }

    private fun bestFor(r: String): String? = if (r == candidatesFor) candidates.firstOrNull() else null

    /** 単位をカーソルの位置に入れ、カーソルをその後ろへ */
    private fun insertUnits(list: List<KanaUnit>) {
        units.addAll(caret, list)
        caret += list.size
    }

    private fun flushPending() {
        insertUnits(romaji.flush())
    }

    private fun typeChar(c: Char) {
        val romajiInput = c in 'a'..'z' || (c == '\'' && romaji.pending == "n")
        if (romajiInput) {
            insertUnits(romaji.feed(c))
            return
        }
        flushPending()
        val text = when (c) {
            ',' -> settings.punctuation.getOrElse(0) { '、' }.toString()
            '.' -> settings.punctuation.getOrElse(1) { '。' }.toString()
            else -> PUNCTUATION[c]
        } ?: if (settings.fullWidthSymbols) CharWidth.toFullWidthAscii(c.toString()) else c.toString()
        // 自動で入れた閉じ括弧と同じものを打ったら、入れずにその後ろへ進む
        if (caret < units.size && units[caret].autoClose && units[caret].text == text) {
            units[caret] = units[caret].copy(autoClose = false)
            caret++
            return
        }
        insertUnits(listOf(KanaUnit(text, c.toString())))
        // 開き括弧なら閉じ括弧も入れ、カーソルを中に置く
        if (settings.pairBrackets) Brackets.closerOf(text)?.let { closer ->
            units.add(caret, KanaUnit(closer, rawOf(closer), autoClose = true))
        }
    }

    /** 入力中の読みが、自動で入れた空の括弧の対だけなら、その [Brackets.PAIRS] の位置。そうでなければ -1 */
    private fun emptyAutoPair(): Int {
        if (units.size != 2 || caret != 1 || romaji.pending.isNotEmpty() || !units[1].autoClose) return -1
        return Brackets.pairIndex(units[0].text + units[1].text)
    }

    /** 空の括弧の対を、[Brackets.PAIRS] の [index] 番目に替える */
    private fun setPair(index: Int) {
        val p = Brackets.PAIRS[index]
        units[0] = KanaUnit(p[0].toString(), rawOf(p[0].toString()))
        units[1] = KanaUnit(p[1].toString(), rawOf(p[1].toString()), autoClose = true)
    }

    /** カーソルの前の1文字（綴りの途中なら1字）を消す */
    private fun deleteLast() {
        if (romaji.deleteLast()) return
        if (caret == 0) return
        // 開き括弧を消すとき、すぐ後ろが自動で入れた閉じ括弧なら一緒に消す
        if (caret < units.size && units[caret].autoClose && Brackets.closerOf(units[caret - 1].text) == units[caret].text) {
            units.removeAt(caret)
        }
        val last = units.removeAt(caret - 1)
        caret--
        if (last.text.length > 1) {
            // 「きゃ」の「ゃ」だけ消したときなど。残りの綴りは逆引きで作り直す
            val rest = last.text.dropLast(1)
            insertUnits(listOf(KanaUnit(rest, rawOf(rest))))
        }
    }

    private fun convertWidth(target: WidthTarget) {
        flushPending()
        val base = widthBase ?: (reading to units.joinToString("") { it.raw })
        if (widthBase == null) lastWidth = null
        widthBase = base
        val (kana, raw) = base
        // MS-IME と同じく、英字（全角・半角）にしたあとの F8（Ctrl+O）は半角カナではなく半角英字
        val target = if (target == WidthTarget.HALF_KATAKANA && (lastWidth == WidthTarget.FULL_ALNUM || lastWidth == WidthTarget.HALF_ALNUM)) {
            WidthTarget.HALF_ALNUM
        } else {
            target
        }
        lastWidth = target
        val text = when (target) {
            WidthTarget.HIRAGANA -> CharWidth.toHiragana(kana)
            WidthTarget.KATAKANA -> CharWidth.toKatakana(kana)
            WidthTarget.HALF_KATAKANA -> CharWidth.toHalfWidthKatakana(kana)
            WidthTarget.FULL_ALNUM -> CharWidth.toFullWidthAscii(raw)
            WidthTarget.HALF_ALNUM -> raw
        }
        units.clear()
        units += KanaUnit(text, raw)
        caret = units.size
        showReading = true
    }

    /**
     * 単位を分けたり一部を消したりしたときに、綴り（F9・F10 の元）を作り直す。
     * 全角英数は半角に、カタカナはひらがなに戻してからローマ字を引く（F7・F9 のあとでも F10 で英字に戻るように）
     */
    private fun rawOf(text: String): String = buildString {
        for (c in text) {
            val half = CharWidth.toHalfWidthAscii(c.toString())
            if (half.length == 1 && half[0] in '!'..'~') {
                append(half)
                continue
            }
            val hira = CharWidth.toHiragana(c.toString())
            append(RomajiTable.reverse[hira] ?: c.toString())
        }
    }

    private fun pass() = EngineResult(emptyList(), consumed = false)

    companion object {
        /** 言語モデルに渡す左文脈の長さ（azooKey と同じ） */
        const val MAX_CONTEXT = 40

        /** ライブ変換を始める読みの長さ（文字）。これより短い間はかなのまま出す */
        const val LIVE_MIN_CHARS = 2

        /** 候補を数字で選ぶときの1頁の件数 */
        const val PAGE = 9

        /** 並べ替えの結果を覚えておく数 */
        private const val RERANK_CACHE_SIZE = 64

        /** 予測の候補を、出す数の何倍引いて言語モデルに並べ替えさせるか */
        private const val PREDICTION_POOL = 2

        /** 再変換のために覚えておく、確定した表記の数 */
        private const val MAX_REMEMBERED = 300

        /** 先に出す、最近選んだ絵文字の数 */
        private const val MAX_RECENT_EMOJI = 30

        /** 直接入力で覚えておく打鍵の数（スニペットのキーの長さの上限） */
        private const val MAX_TYPED = 64

        /** 入力の記録: キーの並びの上限・カーソルの前の文の長さ・確定の直後の Backspace を `fix` とみなす時間 */
        private const val MAX_KEYS = 256
        private const val CTX_LEN = 32
        private const val FIX_WINDOW_MS = 5000L

        private val PUNCTUATION = mapOf(
            '-' to "ー", ',' to "、", '.' to "。", '[' to "「", ']' to "」", '/' to "・", '~' to "〜",
        )
    }
}
