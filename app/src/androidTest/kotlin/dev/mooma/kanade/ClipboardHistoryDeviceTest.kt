package dev.mooma.kanade

import android.content.ClipData
import android.content.Context
import android.content.ContextWrapper
import android.os.PersistableBundle
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.After
import org.junit.runner.RunWith
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** クリップボードの履歴の保存（端末の上で。使っている履歴には触らず、キャッシュの下に作る） */
@RunWith(AndroidJUnit4::class)
class ClipboardHistoryDeviceTest {
    private val target = InstrumentationRegistry.getInstrumentation().targetContext
    private val root = File(target.cacheDir, "clipboard-test").apply { deleteRecursively(); mkdirs() }
    private val context: Context = object : ContextWrapper(target) {
        override fun getFilesDir(): File = root
    }
    private val history = ClipboardHistory(context)

    @After
    fun cleanUp() {
        root.deleteRecursively()
    }

    private fun clip(text: String, sensitive: Boolean) = ClipData.newPlainText("test", text).apply {
        if (sensitive) description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
    }

    @Test
    fun sensitiveCopiesAreNotKeptOnAnyAndroidVersion() {
        history.capture(clip("secret", sensitive = true))
        history.capture(clip("plain", sensitive = false))
        assertEquals(listOf("plain"), history.all().map { it.text })
    }

    @Test
    fun groupedItemsSurviveTheRecentLimitAndExpiry() {
        val group = history.createGroup("仕事")
        val mine = history.addPinnedText("署名", group.id)
        history.capture(clip("old", sensitive = false))
        repeat(ClipboardHistory.MAX_RECENT + 5) { history.capture(clip("copy $it", sensitive = false)) }
        history.expiryMillis = { 1L }
        Thread.sleep(5)
        assertEquals(listOf("署名"), history.all().map { it.text })
        assertEquals(listOf(mine.id), history.groups().single().items)
    }

    @Test
    fun groupsSurviveReloadAndUnpinningLeavesTheGroup() {
        val a = history.createGroup("A")
        val b = history.createGroup("B")
        val item = history.addPinnedText("x", a.id)
        history.assignGroup(item.id, b.id)
        history.moveGroup(b.id, -1)
        val reloaded = ClipboardHistory(context)
        assertEquals(listOf("B", "A"), reloaded.groups().map { it.name })
        assertEquals(listOf("x"), reloaded.itemsOf(reloaded.groups().first()).map { it.text })
        reloaded.setPinned(item.id, false)
        assertEquals(emptyList(), reloaded.groups().first().items)
        reloaded.deleteGroup(b.id)
        assertEquals(listOf("A"), reloaded.groups().map { it.name })
    }

    @Test
    fun deletingAGroupKeepsItsItemsPinned() {
        val group = history.createGroup("A")
        history.addPinnedText("x", group.id)
        history.deleteGroup(group.id)
        assertEquals(listOf("x" to true), history.all().map { it.text to it.pinned })
    }

    @Test
    fun readsImagesOnlyFromContentUrisOfOtherApps() {
        val file = File(root, "a.png").apply { writeBytes(byteArrayOf(1, 2, 3)) }
        assertNull(ClipboardHistory.readImage(context, android.net.Uri.fromFile(file)))
        assertNull(ClipboardHistory.readImage(context, android.net.Uri.parse("content://${ClipboardImageProvider.authority(target)}/a.png")))
    }
}
