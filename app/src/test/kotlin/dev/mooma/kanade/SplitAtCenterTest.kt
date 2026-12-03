package dev.mooma.kanade

import android.graphics.Rect
import kotlin.test.Test
import kotlin.test.assertEquals

/** SPEC 7-14: 縦の折り目で分けないとき、真ん中で分けるか（[splitsAtCenter]） */
class SplitAtCenterTest {
    private val flatVertical = Hinge(Rect(), vertical = true, halfOpened = false, windowBottom = 0)
    private val flatHorizontal = Hinge(Rect(), vertical = false, halfOpened = false, windowBottom = 0)
    private val laptop = Hinge(Rect(), vertical = false, halfOpened = true, windowBottom = 0)

    @Test
    fun alwaysSplitsWideScreensEvenOnAFoldHeldSideways() {
        // 本人の報告（2026-12-03）: Fold を横にして平らに開くと折り目が横になり、「平らでも」でも1つの横長のテンキーだった
        for (twelveKey in listOf(true, false)) {
            assertEquals(true, splitsAtCenter(flatHorizontal, FoldSplit.ALWAYS, wide = true, twelveKey = twelveKey))
            assertEquals(true, splitsAtCenter(laptop, FoldSplit.ALWAYS, wide = true, twelveKey = twelveKey))
            assertEquals(true, splitsAtCenter(null, FoldSplit.ALWAYS, wide = true, twelveKey = twelveKey))
            assertEquals(false, splitsAtCenter(flatHorizontal, FoldSplit.ALWAYS, wide = false, twelveKey = twelveKey))
        }
    }

    @Test
    fun foldedSplitsOnlyTheTwelveKeyOnNonFoldableWideScreens() {
        assertEquals(true, splitsAtCenter(null, FoldSplit.FOLDED, wide = true, twelveKey = true))
        assertEquals(false, splitsAtCenter(null, FoldSplit.FOLDED, wide = true, twelveKey = false))
        assertEquals(false, splitsAtCenter(null, FoldSplit.FOLDED, wide = false, twelveKey = true))
        // 折りたたみの平らに開いた内側の画面は1枚の板として使う
        assertEquals(false, splitsAtCenter(flatHorizontal, FoldSplit.FOLDED, wide = true, twelveKey = true))
        assertEquals(false, splitsAtCenter(flatVertical, FoldSplit.FOLDED, wide = true, twelveKey = true))
    }

    @Test
    fun neverSplits() {
        for (h in listOf(null, flatVertical, flatHorizontal, laptop)) {
            assertEquals(false, splitsAtCenter(h, FoldSplit.NEVER, wide = true, twelveKey = true))
        }
    }

    @Test
    fun centerSplitIsTheMiddleOfTheView() {
        assertEquals(1000f to 1000f, centerSplit(2000))
    }
}
