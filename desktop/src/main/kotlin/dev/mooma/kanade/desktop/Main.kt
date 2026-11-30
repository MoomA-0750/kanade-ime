package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.InputEngine
import java.io.BufferedReader
import java.io.File
import java.io.InputStreamReader
import java.net.UnixDomainSocketAddress
import java.nio.channels.Channels
import java.nio.channels.SocketChannel
import java.nio.file.Path
import kotlin.system.exitProcess

fun main(args: Array<String>) {
    val opts = args.toMutableList()
    fun option(name: String): String? {
        val i = opts.indexOf(name)
        if (i < 0 || i + 1 >= opts.size) return null
        return opts[i + 1].also { opts.removeAt(i + 1); opts.removeAt(i) }
    }
    val data = option("--data")?.let(::File) ?: DesktopResources.defaultDataDir()
    val socket = option("--socket")?.let { Path.of(it) } ?: SocketServer.defaultPath()

    when (opts.firstOrNull()) {
        "serve" -> serve(data, socket)
        "type" -> typeLocal(data, opts.drop(1))
        "send" -> sendOverSocket(socket, opts.drop(1))
        "zenz" -> zenzCheck(data, opts.drop(1))
        "voice" -> voiceCheck(data, opts.drop(1))
        // 設定の画面のない Linux 版で、Android 版の設定の書き出し（JSON）を読む。動いているエンジンは 2 秒ほどで読み直す
        "import-android" -> {
            val r = DesktopStore().importAndroid(File(opts.getOrNull(1) ?: error("JSON のファイルを指定してください")))
            println("設定 ${r.settings} 件、ユーザー辞書・スニペット ${r.files} 件を読み込みました")
        }
        else -> {
            println(
                """
                kanade-engine serve [--data DIR] [--socket PATH]   DLL を待つ（常駐するエンジン）
                kanade-engine type [--data DIR] <キー列>...         エンジンを同じプロセスで動かし、キー列を流して結果を出す
                kanade-engine send [--socket PATH] <キー列>...      動いているエンジンへソケット越しにキー列を流す
                kanade-engine zenz [--data DIR] <読み>...           zenz を読み、辞書の候補を並べ替えた結果を出す（ネイティブの確認）
                kanade-engine voice [--data DIR] <wav> | --mic 秒    wav（16kHz モノラル）を文字にする / マイクで録って文字にする（-Dkanade.voiceEnglish=1 で英語）
                kanade-engine voice [--data DIR] --listen <wav>      聞き続けるモードに wav をマイクの代わりに実時間で流し、区切りごとに入った文を出す
                kanade-engine import-android <json>                Android 版の設定の書き出しを読み込む
                キー列: 文字はそのまま、特別なキーは {Space} {Enter} {BS} {Esc} {F7} {Ctrl+Space} {RAlt} {Henkan} など
                """.trimIndent(),
            )
            exitProcess(if (opts.isEmpty()) 0 else 2)
        }
    }
}

/** エンジンの記録: Windows は %LOCALAPPDATA%\Kanade\engine.log、macOS は ~/Library/Logs/Kanade/engine.log、Linux は $XDG_STATE_HOME/kanade/engine.log（ふつうは ~/.local/state/kanade） */
fun logFile(): File {
    System.getenv("LOCALAPPDATA")?.let { return File(it, "Kanade\\engine.log") }
    if (Os.isMac) return File(Os.macLibrary("Logs"), "engine.log")
    val state = System.getenv("XDG_STATE_HOME")?.takeIf { it.isNotEmpty() } ?: (System.getProperty("user.home") + "/.local/state")
    return File(state, "kanade/engine.log")
}

private fun log(s: String) = System.err.println("[kanade] ${java.time.LocalTime.now().withNano(0)} $s")

private class Built(val host: EngineHost, val source: dev.mooma.kanade.core.convert.DictionaryCandidateSource, val voice: DesktopVoice?, val zenz: ZenzReranker?)

private fun newHost(data: File): EngineHost = build(data).host

private fun build(data: File): Built {
    val started = System.nanoTime()
    val resources = DesktopResources(data)
    val source = resources.candidateSource()
    log("辞書を読んだ ${(System.nanoTime() - started) / 1_000_000}ms")
    val library = ZenzReranker.libraryFile()
    val model = resources.zenzModel
    val reranker = if (library.exists() && model != null) ZenzReranker(library, model, ::log, source) else {
        log("zenz なし（${library.path}、モデル ${model?.path}）")
        null
    }
    // 話している途中の文字（ReazonSpeech）。設定の画面から後で落としても使えるよう、録音を始めるたびに入っているかを見る
    val reazon = ReazonPartial(File(data, "reazonspeech"), ::log)
    // 確定の文のモデルは設定の画面から落として選べるので、いま入っていなくても音声入力は用意しておく
    val voice = DesktopVoice(DesktopVoice.libraryFile(), data, ::log, reazon)
    return Built(EngineHost(InputEngine(candidateSource = source), reranker, voice, earcons = Earcons(::log)).also { it.log = ::log }, source, voice, reranker)
}


private fun serve(data: File, socket: Path) {
    // DLL・fcitx5 のアドオンが起動する（コンソールがない）ので、記録は自分でファイルに書く。1MB を超えたら前のものは捨てる
    run {
        val file = logFile()
        file.parentFile.mkdirs()
        val append = file.length() < 1_000_000
        System.setErr(java.io.PrintStream(java.io.FileOutputStream(file, append), true, Charsets.UTF_8))
    }
    if (SocketServer.isAlive(socket)) {
        log("別のエンジンが動いている: $socket")
        exitProcess(1)
    }
    val built = build(data)
    val host = built.host
    val app = DesktopApp(DesktopStore(), host, built.source, built.voice, ::log, built.zenz)
    app.start()
    host.onMenu = app::handleMenu
    host.onAdmin = app::handleAdmin
    // Windows は admin を別の口で受ける（ふだんの口は隔離されたアプリにも開くため）
    val started = runCatching { SocketServer(socket, host, ::log, adminPath = SocketServer.adminPathFor(socket)).start() }.getOrElse {
        log("待ち受けられない: $it")
        false
    }
    if (!started) {
        log("別のエンジンが動いている: $socket")
        exitProcess(1)
    }
    // 移行のあいだだけ: 前の版の DLL（ソケットを %LOCALAPPDATA%\Kanade に置いていた）を読み込んだままのアプリのために、前の場所でも待つ。
    // インストーラーを作るとき（フェーズ7）に外す
    System.getenv("LOCALAPPDATA")?.let { local ->
        val legacy = Path.of(local, "Kanade", "engine.sock")
        if (legacy != socket) runCatching { SocketServer(legacy, host, ::log, mainTakesAdmin = false).start() }.onFailure { log("前の場所で待てない: $it") }
    }
}

private fun typeLocal(data: File, scripts: List<String>) {
    val dll = FakeDll.inProcess(newHost(data))
    dll.hello()
    for (script in scripts) {
        val started = System.nanoTime()
        dll.type(script)
        println("$script -> $dll  (${(System.nanoTime() - started) / 1_000_000}ms)")
    }
}

private fun sendOverSocket(socket: Path, scripts: List<String>) {
    val ch = SocketChannel.open(UnixDomainSocketAddress.of(socket))
    val out = Channels.newOutputStream(ch)
    val dll = FakeDll { line ->
        synchronized(out) {
            out.write((line + "\n").toByteArray(Charsets.UTF_8))
            out.flush()
        }
    }
    Thread({
        val reader = BufferedReader(InputStreamReader(Channels.newInputStream(ch), Charsets.UTF_8))
        runCatching { while (true) dll.deliver(reader.readLine() ?: break) }
    }, "reader").apply { isDaemon = true }.start()
    dll.hello()
    for (script in scripts) {
        val started = System.nanoTime()
        dll.type(script)
        println("$script -> $dll  (${(System.nanoTime() - started) / 1_000_000}ms)")
    }
    out.write("bye\n".toByteArray())
    ch.close()
}

private fun zenzCheck(data: File, readings: List<String>) {
    val resources = DesktopResources(data)
    val source = resources.candidateSource()
    val library = ZenzReranker.libraryFile()
    val model = resources.zenzModel ?: error("zenz.gguf がない")
    log("ネイティブ ${library.path}")
    val reranker = ZenzReranker(library, model, ::log)
    for (reading in readings) {
        val candidates = source.convert(reading, 5).map { it.text }
        val started = System.nanoTime()
        val ranked = reranker.rerank(dev.mooma.kanade.core.ImeCommand.RequestRerank(1, "", reading, candidates))
        println("$reading: 辞書 $candidates -> zenz $ranked (${(System.nanoTime() - started) / 1_000_000}ms)")
        val t = System.nanoTime()
        val corrected = reranker.correct(dev.mooma.kanade.core.ImeCommand.RequestRerank(1, "", reading, candidates)) { prefix ->
            source.convertWithPrefix(reading, prefix)?.text
        }
        println("  確かめて直す -> ${corrected?.firstOrNull()} (${(System.nanoTime() - t) / 1_000_000}ms)")
        val items = source.predictWithReadings(reading.take(3), 6)
        val predicted = reranker.rankPredictions(dev.mooma.kanade.core.ImeCommand.RequestPredictionRank(1, "", items))
        println("  予測（${reading.take(3)}）辞書 ${items.map { it.second }} -> zenz $predicted")
    }
}

private fun voiceCheck(data: File, args: List<String>) {
    val voice = DesktopVoice(DesktopVoice.libraryFile(), data, ::log)
    // -Dkanade.voiceEnglish=1 なら英語のモデル（-Dkanade.voiceFinal=parakeet-en など）で文字にする
    System.getProperty("kanade.voiceFinal")?.let {
        voice.finalModel = VoiceFinal.of(it)
        voice.finalModelEn = VoiceFinal.english(it)
    }
    if (args.firstOrNull() == "--reazon") {
        val reazon = ReazonPartial(File(data, "reazonspeech"), ::log)
        for (wav in args.drop(1)) {
            val bytes = File(wav).readBytes().let { it.copyOfRange(44, it.size) }
            val pcm = FloatArray(bytes.size / 2) { i -> ((bytes[2 * i].toInt() and 0xFF) or (bytes[2 * i + 1].toInt() shl 8)).toShort() / 32768f }
            val started = System.nanoTime()
            println("$wav: ${reazon.recognize(pcm)} (${(System.nanoTime() - started) / 1_000_000}ms)")
        }
        return
    }
    if (args.firstOrNull() == "--listen") {
        // 聞き続けるモードを、声を出さずに通しで確かめる（マイクの代わりに wav を実時間で流す）
        val wav = File(args.getOrNull(1) ?: return println("wav を渡してください"))
        System.setProperty("kanade.voiceStreamWav", wav.absolutePath)
        val host = EngineHost(dev.mooma.kanade.core.InputEngine(), voice = voice)
        val dll = FakeDll.inProcess(host).apply { hello("fcitx5") }
        dll.send("voice", "toggle", "ja")
        Thread.sleep((wav.length() - 44) * 1000 / 32_000 + 2000)
        // 「止めて」・時間切れで終わっていなければ、もう一度押して終える
        if (dll.voiceState == "listen") dll.send("voice", "toggle", "ja")
        // 最後の区切りの認識を待つ
        Thread.sleep(args.getOrNull(2)?.toLongOrNull() ?: 10_000)
        println("入った文: ${dll.document}")
        dll.received.filter { it[0] == "voiceaction" || it[0] == "voicestate" }.forEach { println(it.joinToString(" ")) }
        return
    }
    if (args.firstOrNull() == "--mic") {
        val seconds = args.getOrNull(1)?.toLongOrNull() ?: 3
        if (!voice.start()) return
        Thread.sleep(seconds * 1000)
        val done = java.util.concurrent.CountDownLatch(1)
        voice.stop { println("マイク: ${it ?: "（なし）"}"); done.countDown() }
        done.await()
        return
    }
    for (wav in args) println("$wav: ${voice.transcribeWav(File(wav))}")
}
