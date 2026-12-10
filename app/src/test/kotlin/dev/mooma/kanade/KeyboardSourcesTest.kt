package dev.mooma.kanade

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** 打ち始めの言語（SPEC 2-4・2-6）にそろえるときの、画面キーボードの配列の選び方 */
class KeyboardSourcesTest {
    private fun source(layout: String, mode: String) = KeyboardSource(layout, mode)

    @Test fun keepsTheLayoutThatUsesTheLanguage() {
        val all = listOf(source("GLIDE", "JA"), source("GLIDE", "EN"), source("FLICK", "JA"), source("FLICK", "EN"))
        assertEquals(source("FLICK", "EN"), KeyboardSources.pick(all, "FLICK", "EN"))
        assertEquals(source("GLIDE", "JA"), KeyboardSources.pick(all, "GLIDE", "JA"))
    }

    @Test fun movesToTheLayoutThatUsesTheLanguage() {
        // テンキーは日本語だけ、グライドは英字だけの設定
        val all = listOf(source("GLIDE", "EN"), source("FLICK", "JA"))
        assertEquals(source("GLIDE", "EN"), KeyboardSources.pick(all, "FLICK", "EN"))
        assertEquals(source("FLICK", "JA"), KeyboardSources.pick(all, "GLIDE", "JA"))
    }

    @Test fun nothingWhenNoLayoutUsesTheLanguage() {
        assertNull(KeyboardSources.pick(listOf(source("GLIDE", "JA")), "GLIDE", "EN"))
    }
}
