package dev.mooma.kanade.dictool

import dev.mooma.kanade.desktop.GoldenEngine
import java.io.File

/**
 * Rust 書き直しのフェーズ 2 手順 7 の速さの物差し（docs/RUST-PHASE2.md）。共通試験の engine 層の場面
 * （testdata/golden/engine-*.jsonl、偽の辞書）を素の InputEngine に流し、`handle`（キー・select・mode・toggle・replaceLast）
 * 1 回ごとの時間を測る。Rust の `kanade-tool bench-engine` と同じ数え方。最初の 1 周は温め（JIT）として数えない
 */
fun benchEngine(goldenDir: File, rounds: Int) {
    val files = goldenDir.listFiles { f -> f.name.startsWith("engine-") && f.name.endsWith(".jsonl") }!!.sortedBy { it.name }
    val scenes = files.flatMap { f -> f.readLines().filter { it.isNotBlank() }.map { GoldenEngine.parseScene(it) } }
    val times = ArrayList<Long>()
    var total = 0L
    for (r in 0 until rounds) {
        val start = System.nanoTime()
        for (s in scenes) {
            val e = GoldenEngine.newEngine(s.dict, s.settings, s.snippets)
            for (op in s.ops) {
                val t = System.nanoTime()
                GoldenEngine.apply(e, op)
                val d = System.nanoTime() - t
                if (r > 0 && op is GoldenEngine.Op.Input) times += d
            }
        }
        if (r > 0) total += System.nanoTime() - start
    }
    times.sort()
    fun us(ns: Long) = "%.2f".format(ns / 1000.0)
    println("engine 層 ${scenes.size} 場面（${files.joinToString(" ") { it.name }}）、${rounds} 周（最初の 1 周は温め）")
    println("handle ${times.size} 回: 中央値 ${us(times[times.size / 2])}µs、95% ${us(times[times.size * 95 / 100])}µs、" +
        "99% ${us(times[times.size * 99 / 100])}µs、平均 ${us(times.sum() / times.size)}µs、1 周 ${"%.1f".format(total / 1e6 / (rounds - 1))}ms")
}
