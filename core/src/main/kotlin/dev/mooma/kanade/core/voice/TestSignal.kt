package dev.mooma.kanade.core.voice

/**
 * 共通試験（testdata/voice・testdata/golden/host-voice.jsonl）用の決まった音。整数の式だけで作るので、Rust でもビットまで同じ音になる
 * （`sin` や乱数のライブラリは言語で結果が違いうるため使わない）。形は docs/GOLDEN.md「音の作り方（gen）」。
 * 16kHz・モノラル。各標本は 16bit の整数を 32768 で割った float
 */
object TestSignal {
    const val RATE = 16_000

    /** 雑音: xorshift32（13・17・5）で、各標本は (x を符号なしで 133 で割った余り) − 66（−66〜66）。[seed] は 0 でない値 */
    fun noise(ms: Int, seed: Int): FloatArray {
        var x = if (seed == 0) 1 else seed
        return FloatArray((RATE.toLong() * ms / 1000).toInt()) {
            x = x xor (x shl 13)
            x = x xor (x ushr 17)
            x = x xor (x shl 5)
            (Integer.remainderUnsigned(x, 133) - 66) / 32768f
        }
    }

    /** 音: 周期 73 標本（約 219.2Hz）の三角波。ピークは [peak16]（0〜32767）。標本 i の位相 q = i mod 73、tri = q ≤ 36 なら q、違えば 73 − q、値 = (tri×2 − 36) × peak16 / 36（0 へ丸める整数の割り算） */
    fun tone(ms: Int, peak16: Int): FloatArray = FloatArray((RATE.toLong() * ms / 1000).toInt()) { i ->
        val q = i % 73
        val tri = if (q <= 36) q else 73 - q
        (((tri * 2 - 36) * peak16) / 36) / 32768f
    }

    /** `["noise",ms,seed]`・`["tone",ms,peak16]` の列をつなぐ */
    fun gen(parts: List<List<Any>>): FloatArray {
        var out = FloatArray(0)
        for (p in parts) {
            val ms = (p[1] as Number).toInt()
            out += when (p[0]) {
                "noise" -> noise(ms, (p[2] as Number).toInt())
                "tone" -> tone(ms, (p[2] as Number).toInt())
                else -> error("知らない音: ${p[0]}")
            }
        }
        return out
    }

    /** 標本のビット（float の生のビット）の FNV-1a 32bit */
    fun fnv(pcm: FloatArray, from: Int = 0, to: Int = pcm.size): Long {
        var h = 0x811c9dc5.toInt()
        for (i in from until to) {
            val b = java.lang.Float.floatToRawIntBits(pcm[i])
            for (s in intArrayOf(0, 8, 16, 24)) {
                h = h xor ((b ushr s) and 0xff)
                h *= 16777619
            }
        }
        return h.toLong() and 0xffffffffL
    }
}
