package dev.mooma.kanade.zenz

import dev.mooma.kanade.core.CharWidth
import dev.mooma.kanade.core.convert.LanguageModel
import java.io.Closeable

/**
 * zenz v3 系（v3.2 なら右文脈にも対応するが、まだ使わない）。プロンプトは
 * `<左文脈> <読み（カタカナ）> <出力></s>`（azooKey の ZenzPromptBuilder と同じ）。
 * llama.cpp の文脈は1つなので、[score]・[generate]・[close] は錠で順番にする（IME の裏のスレッドと設定画面の計測が
 * 同じモデルを同時に使って落ちたことがある）。[cancel] だけは錠を取らずに呼べる。
 */
class ZenzModel private constructor(private var handle: Long) : LanguageModel, Closeable {
    private val lock = Any()

    /** ネイティブとの境の入出力を受け取る口（Rust との比較の記録 `dictool lm-record` 用。普段は null） */
    @Volatile var nativeTap: NativeTap? = null

    /** ネイティブ（ZenzNative）の呼び出しに使った時間の合計（ナノ秒）。速さの物差し「全体 − ネイティブ」用（dictool の eval-zenzai）。錠の中でだけ足す */
    @Volatile var nativeNanos: Long = 0L

    private inline fun <T> native(f: () -> T): T {
        val t = System.nanoTime()
        try {
            return f()
        } finally {
            nativeNanos += System.nanoTime() - t
        }
    }

    /** 変換のプロフィール（「プログラマ。技術の話が多い」など。v3 から。空なら付けない）。プロンプトの先頭に置く */
    @Volatile var profile: String = ""

    /** 推論に使うスレッドの数 */
    fun setThreads(threads: Int) = synchronized(lock) {
        if (handle != 0L) ZenzNative.setThreads(handle, threads)
    }

    override fun score(leftContext: String, reading: String, candidates: List<String>, rightContext: String): FloatArray? = synchronized(lock) {
        if (handle == 0L) return null
        val prompt = prompt(leftContext, reading, rightContext, profile).encodeToByteArray()
        return nativeScore(prompt, candidates.map { normalize(it).encodeToByteArray() }.toTypedArray())
    }

    override fun generate(leftContext: String, reading: String, rightContext: String): String? = synchronized(lock) {
        if (handle == 0L) return null
        val prompt = prompt(leftContext, reading, rightContext, profile).encodeToByteArray()
        // 出力はおおむね読みより短い。ずれても打ち切れるよう読みの長さ＋余裕を上限にする
        val maxTokens = reading.length + 8
        val bytes = native { ZenzNative.greedy(handle, prompt, maxTokens) }.also { nativeTap?.greedy(prompt, maxTokens, it) } ?: return null
        return bytes.decodeToString().takeIf { it.isNotEmpty() && '�' !in it }
    }

    override fun scoreReadings(leftContext: String, items: List<Pair<String, String>>): FloatArray? = synchronized(lock) {
        if (handle == 0L) return null
        // プロンプトは左文脈と読みの始まりの印まで。読み・変換の始まりの印・変換を候補として続ける
        val left = normalize(leftContext).takeLast(MAX_LEFT_CONTEXT)
        val prompt = (profilePart(profile) + (if (left.isEmpty()) "" else "\uEE02$left") + "\uEE00").encodeToByteArray()
        return nativeScore(
            prompt,
            items.map { (reading, output) -> (CharWidth.toKatakana(normalize(reading)) + "\uEE01" + normalize(output)).encodeToByteArray() }.toTypedArray(),
        )
    }

    override fun verify(leftContext: String, reading: String, candidate: String, rightContext: String): String? = synchronized(lock) {
        if (handle == 0L) return null
        val prompt = prompt(leftContext, reading, rightContext, profile).encodeToByteArray()
        val cand = normalize(candidate).encodeToByteArray()
        val bytes = native { ZenzNative.verify(handle, prompt, cand) }.also { nativeTap?.verify(prompt, cand, it) } ?: return null
        if (bytes.isEmpty() || bytes[0].toInt() == 0) return ""
        // トークンがバイトの途中で切れていたら（UTF-8 として読めなければ）、直す手がかりにしない
        return bytes.copyOfRange(1, bytes.size).decodeToString().takeIf { '\uFFFD' !in it } ?: ""
    }

    private fun nativeScore(prompt: ByteArray, candidates: Array<ByteArray>): FloatArray? =
        native { ZenzNative.score(handle, prompt, candidates) }.also { nativeTap?.score(prompt, candidates, it) }

    /** ネイティブ（ZenzNative）の呼び出しごとに、入力のバイト列と出力（中断・失敗は null）を受け取る */
    interface NativeTap {
        fun score(prompt: ByteArray, candidates: Array<ByteArray>, out: FloatArray?)
        fun verify(prompt: ByteArray, candidate: ByteArray, out: ByteArray?)
        fun greedy(prompt: ByteArray, maxTokens: Int, out: ByteArray?)
    }

    override fun cancel() {
        if (handle != 0L) ZenzNative.cancel(handle)
    }

    override fun close() = synchronized(lock) {
        if (handle != 0L) ZenzNative.free(handle)
        handle = 0L
    }

    companion object {
        const val MAX_LEFT_CONTEXT = 40

        /** プロフィールの長さの上限（azooKey の ZenzPromptBuilder と同じ） */
        const val MAX_PROFILE = 25

        /** [modelPath] の GGUF を読む。ネイティブライブラリは読み込み済みであること */
        fun open(modelPath: String, threads: Int = 4, nCtx: Int = 512): ZenzModel? {
            val h = ZenzNative.init(modelPath.encodeToByteArray(), threads, nCtx)
            return if (h == 0L) null else ZenzModel(h)
        }

        /** 右の文脈（カーソルの後ろの文）は v3.2 から。左の文脈のあとに置く（azooKey の ZenzPromptBuilder と同じ並び） */
        fun prompt(leftContext: String, reading: String, rightContext: String = "", profile: String = ""): String {
            val left = normalize(leftContext).takeLast(MAX_LEFT_CONTEXT)
            val right = normalize(rightContext).take(MAX_LEFT_CONTEXT)
            val context = (if (left.isEmpty()) "" else "$left") + (if (right.isEmpty()) "" else "$right")
            return profilePart(profile) + context + "" + CharWidth.toKatakana(normalize(reading)) + ""
        }

        /** プロフィールは左文脈より前に置く（v3 の並び: プロフィール・話題・文体・設定・左文脈・右文脈・入力） */
        fun profilePart(profile: String): String = normalize(profile.trim()).take(MAX_PROFILE).let { if (it.isEmpty()) "" else "\uEE03$it" }

        /** トークナイザは半角スペースと改行を [UNK] にするので、全角スペースに替え、改行は消す */
        fun normalize(text: String) = text.replace(' ', '　').replace("\n", "").replace("\r", "")
    }
}
