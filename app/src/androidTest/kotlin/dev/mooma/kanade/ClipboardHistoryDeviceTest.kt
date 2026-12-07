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
}
