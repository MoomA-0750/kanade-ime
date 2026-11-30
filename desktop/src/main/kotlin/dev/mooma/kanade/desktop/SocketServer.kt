package dev.mooma.kanade.desktop

import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.OutputStream
import java.net.StandardProtocolFamily
import java.net.UnixDomainSocketAddress
import java.nio.channels.Channels
import java.nio.channels.ServerSocketChannel
import java.nio.channels.SocketChannel
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.Path
import java.nio.file.attribute.PosixFilePermissions
import java.util.concurrent.atomic.AtomicInteger
import kotlin.io.path.absolutePathString

/**
 * DLL とつなぐ口。AF_UNIX のソケット（Windows 10 1803 以降は Winsock でも使える）にして、Linux でも同じ形で試せるようにする。
 * 名前付きパイプにしないのは、Java だけでは作れず（JNA が要る）、同期の読み書きが同じパイプで直列になるため（docs/WINDOWS-PLAN.md）
 */
class SocketServer(
    private val path: Path,
    private val host: EngineHost,
    private val log: (String) -> Unit = {},
    /** admin だけを受ける口（Windows は [adminPathFor]）。あれば、ふだんの口からの admin は断る */
    private val adminPath: Path? = null,
    /** ふだんの口で admin を受けるか（移行のための前の場所の口は false） */
    private val mainTakesAdmin: Boolean = adminPath == null,
) {
    private val ids = AtomicInteger()

    /** 別のエンジンがもう動いていれば false。置き場のフォルダーが自分専用でなければ（Windows の外）例外 */
    fun start(): Boolean {
        val main = bind(path, appContainers = true) ?: return false
        val admin = adminPath?.let { bind(it, appContainers = false) ?: return false }
        accept(main, mainTakesAdmin, "accept")
        if (admin != null) accept(admin, true, "accept-admin")
        return true
    }

    private fun bind(at: Path, appContainers: Boolean): ServerSocketChannel? {
        if (isWindows) Files.createDirectories(at.parent) else ensurePrivateDir(at.parent)
        if (Files.exists(at)) {
            if (isAlive(at)) return null
            Files.delete(at)
        }
        val server = ServerSocketChannel.open(StandardProtocolFamily.UNIX)
        server.bind(UnixDomainSocketAddress.of(at))
        if (isWindows) {
            if (appContainers) allowAppContainers(at)
        } else {
            Files.setPosixFilePermissions(at, PosixFilePermissions.fromString("rw-------"))
        }
        log("listening ${at.absolutePathString()}")
        return server
    }

    private fun accept(server: ServerSocketChannel, admin: Boolean, name: String) {
        Thread({
            while (true) {
                val ch = runCatching { server.accept() }.getOrElse { break }
                val client = SocketClient(ids.incrementAndGet(), ch, admin)
                Thread({ serve(client) }, "client-${client.id}").apply { isDaemon = true }.start()
            }
        }, name).start()
    }

    /**
     * 隔離されたアプリ（スタートメニューの検索など、AppContainer で整合性が低い）からもつなげるようにする。
     * ソケットへの接続には書き込みの権限が要るので、ALL APPLICATION PACKAGES（S-1-15-2-1・S-1-15-2-2）に許し、整合性を低にする。
     * admin の口には付けない（隔離されたアプリが取り込み・書き出しのパスを指せないように）
     */
    private fun allowAppContainers(path: Path) {
        val result = runCatching {
            fun icacls(vararg args: String): String? {
                val p = ProcessBuilder(listOf("icacls") + args).redirectErrorStream(true).start()
                val out = p.inputStream.readAllBytes()
                return if (p.waitFor() != 0) String(out) else null
            }
            icacls(path.parent.absolutePathString(), "/grant", "*S-1-15-2-1:(RX)", "*S-1-15-2-2:(RX)")
                ?: icacls(path.absolutePathString(), "/grant", "*S-1-15-2-1:(M)", "*S-1-15-2-2:(M)", "/setintegritylevel", "L")
        }.getOrElse { it.toString() }
        if (result != null) log("ソケットの権限を変えられない: $result")
    }

    private fun serve(client: SocketClient) {
        log("client ${client.id} connected")
        try {
            val reader = BufferedReader(InputStreamReader(Channels.newInputStream(client.channel), Charsets.UTF_8))
            while (true) {
                val line = reader.readLine() ?: break
                if (line.isEmpty()) continue
                try {
                    host.onLine(client, line)
                } catch (e: Exception) {
                    // 1つの命令の失敗で DLL との接続を切らない（DLL は返事が来なければ素通しにする）
                    // 行と例外の文はキー・文字を含みうるので、種類名と長さ、例外の型だけ書く
                    log("client ${client.id}: ${Protocol.redact(line)} -> ${e.javaClass.name}")
                }
            }
        } catch (_: Exception) {
        } finally {
            host.disconnected(client)
            runCatching { client.channel.close() }
            log("client ${client.id} closed")
        }
    }

    private class SocketClient(override val id: Int, val channel: SocketChannel, override val mayAdmin: Boolean) : Client {
        private val out: OutputStream = Channels.newOutputStream(channel)

        override fun send(lines: List<String>) {
            val bytes = lines.joinToString("") { it + "\n" }.toByteArray(Charsets.UTF_8)
            synchronized(this) {
                runCatching {
                    out.write(bytes)
                    out.flush()
                }
            }
        }
    }

    companion object {
        /** そのソケットで、ほかのエンジンが待っているか */
        fun isAlive(path: Path): Boolean = Files.exists(path) && runCatching {
            SocketChannel.open(UnixDomainSocketAddress.of(path)).use { true }
        }.getOrDefault(false)

        /**
         * Windows は %USERPROFILE%\.kanade\engine.sock、macOS は ~/Library/Application Support/Kanade/engine.sock、ほかは $XDG_RUNTIME_DIR/kanade-engine.sock。
         * AppData に置かないのは、パッケージ化されたアプリ（Windows Terminal など）では AppData が仮想化され、
         * そこに置いたソケットへの接続が WSAEINVAL（10022）になるため
         */
        fun defaultPath(): Path {
            if (System.getenv("LOCALAPPDATA") != null) return Path.of(System.getProperty("user.home"), ".kanade", "engine.sock")
            // macOS: 入力方式のアプリ（mac/）と同じ場所を見る
            if (Os.isMac) return Os.macSupport().toPath().resolve("engine.sock")
            return runtimeSocketPath(System.getenv("XDG_RUNTIME_DIR"))
        }

        /**
         * Linux などの置き場（Rust の `runtime_socket_path` と同じ）: XDG_RUNTIME_DIR があればその下。無ければ共有の /tmp に直接置かず、
         * 自分専用のフォルダー `<TMPDIR か /tmp>/kanade-<uid>/engine.sock`（[start] が 0700 で作って確かめる）
         */
        fun runtimeSocketPath(xdgRuntimeDir: String?): Path {
            if (!xdgRuntimeDir.isNullOrEmpty()) return Path.of(xdgRuntimeDir, "kanade-engine.sock")
            val tmp = System.getenv("TMPDIR")?.takeIf { it.isNotEmpty() } ?: "/tmp"
            return Path.of(tmp, "kanade-${myUid()}", "engine.sock")
        }

        /** admin だけを受ける口（Windows）。ほかの OS は null（ふだんの口で受ける。置き場が自分専用なので） */
        fun adminPathFor(socket: Path): Path? = if (isWindows) socket.resolveSibling("admin.sock") else null

        private val isWindows = System.getProperty("os.name").startsWith("Windows")

        /** 自分の uid（作った一時ファイルの持ち主。Java に getuid が無いので） */
        private fun myUid(): Int {
            val f = Files.createTempFile("kanade-uid", null)
            try {
                return Files.getAttribute(f, "unix:uid") as Int
            } finally {
                Files.deleteIfExists(f)
            }
        }

        /**
         * ソケットを置くフォルダーを確かめる（Windows の外）。無ければ 0700 で作る。シンボリックリンク・フォルダーでない・自分の持ち物でない・
         * ほかの人（グループ・その他）が書けるフォルダーなら例外（共有の /tmp に置かない・すり替えられない）
         */
        fun ensurePrivateDir(dir: Path) {
            if (!Files.exists(dir, LinkOption.NOFOLLOW_LINKS)) {
                dir.parent?.let { Files.createDirectories(it) }
                runCatching { Files.createDirectory(dir, PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------"))) }
                    .onFailure { if (it !is java.nio.file.FileAlreadyExistsException) throw it }
            }
            val a = Files.readAttributes(dir, "unix:isDirectory,isSymbolicLink,uid,mode", LinkOption.NOFOLLOW_LINKS)
            fun bad(why: String): Nothing = throw java.io.IOException("ソケットを置けない（$why）: $dir")
            if (a["isSymbolicLink"] == true || a["isDirectory"] != true) bad("フォルダーでない・シンボリックリンク")
            if (a["uid"] as Int != myUid()) bad("自分の持ち物でない")
            if ((a["mode"] as Int) and 0b000_010_010 != 0) bad("ほかの人が書ける")
        }
    }
}
