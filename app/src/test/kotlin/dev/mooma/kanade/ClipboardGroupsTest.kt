package dev.mooma.kanade

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** SPEC 7-18: クリップボードのグループの決まり */
class ClipboardGroupsTest {
    private val groups = listOf(ClipGroup("a", "A", listOf("1", "2")), ClipGroup("b", "B", listOf("3")))
    private fun items(g: List<ClipGroup>) = g.map { it.items }

    @Test
    fun anItemBelongsToOneGroupAtMost() {
        assertEquals(listOf(listOf("2"), listOf("1", "3")), items(ClipboardGroups.assign(groups, "1", "b")))
        assertEquals(listOf(listOf("1"), listOf("3")), items(ClipboardGroups.assign(groups, "2", null)))
        // すでに入っているグループへは、順を変えない
        assertEquals(items(groups), items(ClipboardGroups.assign(groups, "2", "a")))
        assertEquals("b", ClipboardGroups.groupOf(groups, "3")?.id)
        assertNull(ClipboardGroups.groupOf(groups, "9"))
    }

    @Test
    fun dropsItemsThatAreGoneOrNoLongerPinned() {
        val twice = listOf(ClipGroup("a", "A", listOf("1", "2")), ClipGroup("b", "B", listOf("1", "3")))
        assertEquals(listOf(listOf("1"), listOf("3")), items(ClipboardGroups.reconcile(twice, setOf("1", "3"))))
    }

    @Test
    fun movesGroupsAndTabs() {
        assertEquals(listOf("b", "a"), ClipboardGroups.move(groups, "b", -1).map { it.id })
        assertEquals(listOf("a", "b"), ClipboardGroups.move(groups, "a", -1).map { it.id })
        assertEquals("a", ClipboardGroups.nextTab(groups, null, 1))
        assertEquals("b", ClipboardGroups.nextTab(groups, null, -1))
        assertNull(ClipboardGroups.nextTab(groups, "b", 1))
        // 消えたグループを指していたら「すべて」から数える
        assertEquals("a", ClipboardGroups.nextTab(groups, "gone", 1))
    }
}
