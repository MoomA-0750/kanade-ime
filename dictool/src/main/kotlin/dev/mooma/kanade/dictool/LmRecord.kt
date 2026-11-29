package dev.mooma.kanade.dictool

import dev.mooma.kanade.core.convert.Reranker
import dev.mooma.kanade.zenz.ZenzModel
import java.io.File
import kotlin.math.ln

/*
 * Rust 書き直しのフェーズ 2 の段②（docs/RUST-PHASE2-DESIGN.md 4 章・8 章 8）。eval-zenzai・eval-context の方式を流しながら、
 * ネイティブとの境（score・verify・greedy の入力のバイト列と出力）を呼んだ順に testdata/lm/<評価セット>.tsv へ書く。
 * Rust の `kanade-tool lm-check` が、文×方式ごとの列を順に読み、i 番目の入力が同じかを確かめて出力を返し、1位を比べる。
 *
 * 形（1行1つ。タブ区切り。バイト列は小文字の16進、null は `!`、文字列は rcEsc）:
 *   #lm-record  v1  <評価セットの名前>  <zenzai|context|extra>
 *   ln  <ln(1f+i)（i=0..10）の f32 のビット,…>
 *   meta  <dict-system|dict-connection|gguf|llama>  <値>   （辞書・モデル・llama.cpp の版。Rust は同じものを確かめ、違えば失敗にする）
 *   case  <文の番号（特別な列は -1）>  <方式>  <読み>  <左文脈>  <右文脈>
 *   score  <プロンプト>  <候補の数>:<候補>,<候補>…  <出力の f32 のビット,…|!>
 *   verify  <プロンプト>  <候補>  <出力|!>
 *   greedy  <プロンプト>  <最大のトークン数>  <出力|!>
 *   top  <その方式の1位|!>
 */

private val HEX = "0123456789abcdef".toCharArray()

private fun hex(b: ByteArray?): String {
    if (b == null) return "!"
    val out = CharArray(b.size * 2)
    for (i in b.indices) {
        val v = b[i].toInt() and 0xFF
        out[2 * i] = HEX[v ushr 4]
        out[2 * i + 1] = HEX[v and 0xF]
    }
    return String(out)
}

private fun bits(f: Float) = "%08x".format(java.lang.Float.floatToRawIntBits(f))

/** ネイティブとの境の記録（ZenzModel.nativeTap に付ける） */
class LmRecorder(name: String, kind: String, meta: List<Pair<String, String>> = emptyList()) : ZenzModel.NativeTap {
    private val out = StringBuilder()

    init {
        out.append("#lm-record\tv1\t").append(name).append('\t').append(kind).append('\n')
        out.append("ln\t").append((0..10).joinToString(",") { bits(ln(1f + it)) }).append('\n')
        for ((k, v) in meta) out.append("meta\t$k\t$v\n")
    }

    /** 文×方式の列の頭 */
    fun begin(case: Int, mode: String, reading: String, left: String, right: String) {
        out.append("case\t$case\t$mode\t${rcEsc(reading)}\t${rcEsc(left)}\t${rcEsc(right)}\n")
    }

    fun top(text: String?) {
        out.append("top\t").append(text?.let(::rcEsc) ?: "!").append('\n')
    }

    override fun score(prompt: ByteArray, candidates: Array<ByteArray>, out: FloatArray?) {
        this.out.append("score\t").append(hex(prompt)).append('\t').append(candidates.size).append(':')
            .append(candidates.joinToString(",") { hex(it) }).append('\t')
            .append(out?.joinToString(",") { bits(it) } ?: "!").append('\n')
    }

    override fun verify(prompt: ByteArray, candidate: ByteArray, out: ByteArray?) {
        this.out.append("verify\t").append(hex(prompt)).append('\t').append(hex(candidate)).append('\t').append(hex(out)).append('\n')
    }

    override fun greedy(prompt: ByteArray, maxTokens: Int, out: ByteArray?) {
        this.out.append("greedy\t").append(hex(prompt)).append('\t').append(maxTokens).append('\t').append(hex(out)).append('\n')
    }

    fun write(file: File) = file.writeText(out.toString())
}

/** 絵文字で終わり、左文脈の takeLast(40) が先頭の絵文字を割る（後半の片割れが残る）左文脈（42 単位） */
val SPLIT_EMOJI_LEFT = "あ😀" + "い".repeat(37) + "😀"

/** 記録の頭の版（辞書の2つ・gguf・llama.cpp の commit） */
fun lmMeta(dictDir: File, model: File): List<Pair<String, String>> {
    fun sha(f: File): String {
        val d = java.security.MessageDigest.getInstance("SHA-256")
        f.inputStream().use { s -> val buf = ByteArray(1 shl 16); while (true) { val n = s.read(buf); if (n < 0) break; d.update(buf, 0, n) } }
        return d.digest().joinToString("") { "%02x".format(it) }
    }
    val llama = ProcessBuilder("git", "-C", findRepoRoot().resolve("third_party/llama.cpp").path, "rev-parse", "HEAD")
        .redirectErrorStream(true).start().let { p -> p.inputStream.bufferedReader().readText().trim().also { p.waitFor() } }
    return listOf("dict-system" to sha(File(dictDir, "system.kdic")), "dict-connection" to sha(File(dictDir, "connection.kcon")), "gguf" to sha(model), "llama" to llama)
}

private fun findRepoRoot(): File {
    var d: File? = File("").absoluteFile
    while (d != null && !File(d, "third_party/llama.cpp").exists()) d = d.parentFile
    return d ?: error("リポジトリのルートが見つからない")
}

/** 段②の extra の方式の名前（Rust の kanade-tool の `EXTRA_MODES` と同じ） */
val EXTRA_MODE_CODES = listOf("gen-rerank10", "predict", "profile-rerank10", "profile-correct3", "profile-long-rerank10")
const val EXTRA_PROFILE = "  東京在住の会社員、30代  "
val EXTRA_PROFILE_LONG = "関西出身で京都在住の研究者です。".repeat(4)
/** extra の予測の並べ替えの左文脈 */
const val EXTRA_PREDICT_LEFT = "今日は"
/** extra に使う文の数（評価セットの先頭から） */
const val EXTRA_CASES = 30

/** `lm-record <辞書> <出力フォルダー> <zenz.gguf> <libkanade_zenz> <評価セット.tsv>…`。context で始まる名前は eval-context の方式。daily2 があれば extra（並べ替え＋生成・予測の並べ替え・プロフィール）も書く */
fun lmRecord(dictDir: File, outDir: File, model: File, lib: File, tsvs: List<File>) {
    outDir.mkdirs()
    val meta = lmMeta(dictDir, model)
    for (tsv in tsvs) {
        val name = tsv.nameWithoutExtension
        val context = name.startsWith("context")
        val rec = LmRecorder(name, if (context) "context" else "zenzai", meta)
        if (context) evaluateContext(dictDir, tsv, model, lib, rec) else evaluateZenzai(dictDir, tsv, model, lib, rec)
        val file = File(outDir, "$name.tsv")
        rec.write(file)
        println("書いた: $file")
    }
    tsvs.firstOrNull { it.nameWithoutExtension == "daily2" }?.let { tsv ->
        val rec = LmRecorder("extra", "extra", meta)
        recordExtra(dictDir, tsv, model, lib, rec)
        val file = File(outDir, "extra.tsv")
        rec.write(file)
        println("書いた: $file")
    }
}

/** 並べ替え＋生成・予測の並べ替え・プロフィール（eval-zenzai の方式が使わない口）を、評価セットの先頭 [EXTRA_CASES] 文で流す */
fun recordExtra(outDir: File, tsv: File, model: File, lib: File, rec: LmRecorder) {
    val converter = loadConverter(outDir)
    val cases = loadCases(tsv).take(EXTRA_CASES)
    openZenz(model, lib).use { zenz ->
        zenz.nativeTap = rec
        val reranker = Reranker(zenz)
        for ((ci, c) in cases.withIndex()) {
            val dict = converter.convert(c.input, 10).map { it.text }
            val constrained = { prefix: String -> converter.convertWithPrefix(c.input, prefix)?.text }
            fun run(mode: String, left: String, f: () -> String?) {
                rec.begin(ci, mode, c.input, left, "")
                rec.top(f())
            }
            run("gen-rerank10", "") { reranker.rerank("", c.input, dict, useGeneration = true)!!.candidates.firstOrNull() }
            run("predict", EXTRA_PREDICT_LEFT) { reranker.rankPredictions(EXTRA_PREDICT_LEFT, dict.map { c.input to it })?.firstOrNull() }
            zenz.profile = EXTRA_PROFILE
            run("profile-rerank10", "") { reranker.rerank("", c.input, dict)!!.candidates.firstOrNull() }
            run("profile-correct3", "") { reranker.correct("", c.input, dict.first(), 3, constrained = constrained) }
            zenz.profile = EXTRA_PROFILE_LONG
            run("profile-long-rerank10", "") { reranker.rerank("", c.input, dict)!!.candidates.firstOrNull() }
            zenz.profile = ""
        }
    }
}
