package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.InputEngine
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.StandardProtocolFamily
import java.net.UnixDomainSocketAddress
import java.nio.channels.Channels
import java.nio.channels.SocketChannel
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.PosixFilePermissions
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

/** ソケットの口（Rust の kanade-server/tests/socket.rs の admin・置き場の試験と同じ規則） */
class SocketServerTest {
    private fun ask(path: Path, line: String): String = SocketChannel.open(StandardProtocolFamily.UNIX).use { ch ->
        ch.connect(UnixDomainSocketAddress.of(path))
        Channels.newOutputStream(ch).apply { write((line + "\n").toByteArray()); flush() }
        BufferedReader(InputStreamReader(Channels.newInputStream(ch), Charsets.UTF_8)).readLine()
    }

    private fun host() = EngineHost(InputEngine()).apply { onAdmin = { c, a -> true to "did $c $a" } }

    @Test
    fun adminOnlyOnAdminSocketWhenConfigured() {
        val dir = Files.createTempDirectory("kanade-sock")
        val main = dir.resolve("e.sock")
        val admin = dir.resolve("admin.sock")
        assertTrue(SocketServer(main, host(), adminPath = admin).start())
        assertEquals("admin\t7\t0\tこの口では受けられない", ask(main, "admin\t7\texport-android\t/x/y.json"))
        assertEquals("admin\t8\t1\tdid export-android /x/y.json", ask(admin, "admin\t8\texport-android\t/x/y.json"))
        // 移行のための前の場所の口（mainTakesAdmin = false）も断る
        val legacy = dir.resolve("legacy.sock")
        assertTrue(SocketServer(legacy, host(), mainTakesAdmin = false).start())
        assertEquals("admin\t9\t0\tこの口では受けられない", ask(legacy, "admin\t9\tclear-learning\t"))
        // admin の口が無ければ、ふだんの口で受ける（Windows の外）
        val plain = dir.resolve("plain.sock")
        assertTrue(SocketServer(plain, host()).start())
        assertEquals("admin\t1\t1\tdid clear-learning ", ask(plain, "admin\t1\tclear-learning\t"))
    }

    @Test
    fun socketDirMustBePrivate() {
        val root = Files.createTempDirectory("kanade-private")
        val sub = root.resolve("run").resolve("kanade-1")
        val path = sub.resolve("engine.sock")
        assertTrue(SocketServer(path, host()).start())
        assertEquals("rwx------", PosixFilePermissions.toString(Files.getPosixFilePermissions(sub)))
        assertEquals("rw-------", PosixFilePermissions.toString(Files.getPosixFilePermissions(path)))
        // ほかの人が書けるフォルダー（共有の /tmp と同じ）には置かない
        val shared = Files.createDirectory(root.resolve("shared"))
        Files.setPosixFilePermissions(shared, PosixFilePermissions.fromString("rwxrwxrwx"))
        val e = assertFailsWith<java.io.IOException> { SocketServer(shared.resolve("e.sock"), host()).start() }
        assertTrue(e.message!!.contains("ほかの人が書ける"), e.message)
        assertTrue(!Files.exists(shared.resolve("e.sock")))
        // シンボリックリンクのフォルダーも断る
        val link = Files.createSymbolicLink(root.resolve("link"), sub)
        val e2 = assertFailsWith<java.io.IOException> { SocketServer(link.resolve("e.sock"), host()).start() }
        assertTrue(e2.message!!.contains("シンボリックリンク"), e2.message)
    }

    @Test
    fun runtimeSocketPathWithoutXdgIsPrivate() {
        assertEquals(Path.of("/run/user/5/kanade-engine.sock"), SocketServer.runtimeSocketPath("/run/user/5"))
        for (none in listOf(null, "")) {
            val p = SocketServer.runtimeSocketPath(none)
            val tmp = Path.of(System.getenv("TMPDIR")?.takeIf { it.isNotEmpty() } ?: "/tmp")
            assertNotEquals(tmp, p.parent, "共有の一時フォルダーに直接置かない: $p")
            assertEquals(tmp, p.parent.parent)
            assertTrue(p.parent.fileName.toString().matches(Regex("kanade-\\d+")), p.toString())
        }
    }

    @Test
    fun redactKeepsOnlyTheKindAndLength() {
        // Rust の protocol::redact と同じ
        assertEquals("key（12 文字）", Protocol.redact("key\t1\t65\t0\t0"))
        assertEquals("admin（38 文字）", Protocol.redact("admin\t1\texport-android\t/home/a/秘密.json"))
        assertEquals("?（5 文字）", Protocol.redact("あいう\tx"))
        assertEquals("?（0 文字）", Protocol.redact(""))
    }
}
