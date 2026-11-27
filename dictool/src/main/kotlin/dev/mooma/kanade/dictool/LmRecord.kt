package dev.mooma.kanade.dictool

import dev.mooma.kanade.zenz.ZenzModel
import java.io.File
import kotlin.math.ln

/*
 * Rust 書き直しのフェーズ 2 の段②（docs/RUST-PHASE2-DESIGN.md 4 章・8 章 8）。eval-zenzai・eval-context の方式を流しながら、
 * ネイティブとの境（score・verify・greedy の入力のバイト列と出力）を呼んだ順に testdata/lm/<評価セット>.tsv へ書く。
 * Rust の `kanade-tool lm-check` が、文×方式ごとの列を順に読み、i 番目の入力が同じかを確かめて出力を返し、1位を比べる。
 *
 * 形（1行1つ。タブ区切り。バイト列は小文字の16進、null は `!`、文字列は rcEsc）:
 *   #lm-record  v1  <評価セットの名前>  <zenzai|context>
 *   ln  <ln(1f+i)（i=0..10）の f32 のビット,…>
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
class LmRecorder(name: String, kind: String) : ZenzModel.NativeTap {
    private val out = StringBuilder()

    init {
        out.append("#lm-record\tv1\t").append(name).append('\t').append(kind).append('\n')
        out.append("ln\t").append((0..10).joinToString(",") { bits(ln(1f + it)) }).append('\n')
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

/** `lm-record <辞書> <出力フォルダー> <zenz.gguf> <libkanade_zenz> <評価セット.tsv>…`。context で始まる名前は eval-context の方式 */
fun lmRecord(dictDir: File, outDir: File, model: File, lib: File, tsvs: List<File>) {
    outDir.mkdirs()
    for (tsv in tsvs) {
        val name = tsv.nameWithoutExtension
        val context = name.startsWith("context")
        val rec = LmRecorder(name, if (context) "context" else "zenzai")
        if (context) evaluateContext(dictDir, tsv, model, lib, rec) else evaluateZenzai(dictDir, tsv, model, lib, rec)
        val file = File(outDir, "$name.tsv")
        rec.write(file)
        println("書いた: $file")
    }
}
