package dev.mooma.kanade

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RemoteAppsTest {
    private val remote = RemoteApps.DEFAULT_PACKAGES

    @Test
    fun remoteDesktopAppsAreInTheDefaultList() {
        for (p in listOf("com.limelight", "com.microsoft.rdc.androidx", "tv.parsec.client", "com.valvesoftware.steamlink", "com.gaurav.avnc")) {
            assertTrue(p, RemoteApps.contains(remote, listOf(p), p))
        }
        assertFalse(RemoteApps.contains(remote, listOf("com.android.chrome"), "com.android.chrome"))
    }

    @Test
    fun theBoundAppWinsOverAStaleEditorInfo() {
        // 入力欄の情報が前のアプリのまま
        assertFalse(RemoteApps.contains(remote, listOf("com.android.chrome"), "com.limelight"))
        assertTrue(RemoteApps.contains(remote, listOf("com.limelight"), "com.android.chrome"))
    }

    @Test
    fun editorInfoIsUsedWhenTheBindingIsUnknown() {
        assertTrue(RemoteApps.contains(remote, emptyList(), "com.limelight"))
        assertFalse(RemoteApps.contains(remote, emptyList(), null))
    }

    @Test
    fun removedAppsNoLongerPass() {
        assertFalse(RemoteApps.contains(remote - "com.limelight", listOf("com.limelight"), "com.limelight"))
    }
}
