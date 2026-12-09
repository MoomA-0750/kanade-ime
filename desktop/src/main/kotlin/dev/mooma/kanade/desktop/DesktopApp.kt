package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.AppRules
import dev.mooma.kanade.core.KeyInput
import dev.mooma.kanade.core.convert.DictionaryCandidateSource
import dev.mooma.kanade.core.dict.LearningHistory
import dev.mooma.kanade.core.dict.Snippets
import dev.mooma.kanade.core.dict.UserDictionary
import dev.mooma.kanade.core.log.InputEvent
import dev.mooma.kanade.core.log.InputLogWriter
import java.io.File
import kotlin.concurrent.thread

/**
 * 設定・ユーザー辞書・スニペット・学習をエンジンに入れ、変わったら読み直し、学習を保存する。タスクバーの入力の表示のメニューも受ける
 */
class DesktopApp(
    private val store: DesktopStore,
    private val host: EngineHost,
    private val source: DictionaryCandidateSource,
    private val voice: DesktopVoice?,
    private val log: (String) -> Unit,
    private val zenz: ZenzReranker? = null,
) {
    private var known = emptyList<Long>()
    @Volatile private var settings = DesktopSettings()

    /** 入力の記録の書き手（設定の input_log がオンのあいだだけ） */
    private var logWriter: InputLogWriter? = null
    private val seenApps = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

    fun start() {
        store.ensureFiles()
        apply(first = true)
        thread(isDaemon = true, name = "store") {
            var tick = 0
            while (true) {
                Thread.sleep(2000)
                runCatching {
                    if (store.version() != known) apply(first = false)
                    if (++tick % 15 == 0) save()
                }.onFailure { log("設定の読み直し・保存: $it") }
            }
        }
        Runtime.getRuntime().addShutdownHook(Thread { runCatching { save() } })
    }

    /** 設定・辞書を読んでエンジンに入れる。学習は最初の1回だけファイルから読む（あとはエンジンが持つものを保存する） */
    private fun apply(first: Boolean) {
        known = store.version()
        val s = store.loadSettings()
        settings = s
        val dictionary = UserDictionary.parse(store.read(store.userDictionaryFile))
        val snippets = Snippets.parse(store.read(store.snippetsFile))
        host.locked {
            host.engine.settings = s.engineSettings()
            source.userDictionary = dictionary
            host.engine.snippets = snippets
            source.learning = when {
                !s.learning -> null
                first || source.learning == null -> LearningHistory.parse(store.read(store.learningFile))
                else -> source.learning
            }
            if (first && s.lastJapanese) host.engine.handle(KeyInput.SetJapanese(true))
        }
        host.toggles = s.toggles
        host.keyStyle = s.keyStyle
        zenz?.correct = s.zenzMode == "CORRECT"
        voice?.spokenPunctuation = s.spokenPunctuation
        host.earcons?.enabled = s.voiceSounds
        voice?.finalModel = VoiceFinal.of(s.voiceFinal)
        voice?.finalModelEn = VoiceFinal.english(s.voiceFinalEn)
        host.startMode = s.startMode
        host.appRules = AppRules.parse(s.appRules)
        // ファイルの読み書きはキーの処理を待たせないように別のスレッドで
        host.onApp = { app -> if (seenApps.add(app)) Thread({ store.addRecentApp(app) }, "recent-apps").start() }
        host.voiceCommands = s.voiceCommands
        host.continuousIdleSeconds = s.continuousIdleSeconds
        host.macSwitchKeys = s.macSwitchKeys
        host.remoteApps = s.remoteApps
        host.voiceKeys = s.voiceHoldKeys to s.voiceToggleKey
        host.inputLogLimitedApps = s.inputLogLimitedApps
        applyInputLog(s)
        log(if (first) "設定を読んだ" else "設定を読み直した")
    }

    /** 設定に合わせて、入力の記録の書き手を付け外しする */
    @Synchronized
    private fun applyInputLog(s: DesktopSettings) {
        if (s.inputLog && logWriter == null) {
            val w = InputLogWriter(store.inputLogDir, { settings.inputLogDays }, { settings.inputLogMaxMb * 1024L * 1024L })
            w.header = {
                val os = if (Os.isWindows) "windows" else if (Os.isMac) "mac" else "linux"
                InputEvent(
                    System.currentTimeMillis(), "start",
                    mapOf(
                        "v" to 1, "os" to os, "front" to "desktop", "build" to (System.getProperty("kanade.build") ?: ""),
                        "zenz" to (zenz != null), "zenz_mode" to settings.zenzMode, "live" to settings.liveConversion,
                    ),
                )
            }
            logWriter = w
            host.locked { host.engine.recorder = w::record }
            log("入力の記録を始めた: ${store.inputLogDir}")
        } else if (!s.inputLog && logWriter != null) {
            stopInputLog()
            log("入力の記録をやめた")
        }
    }

    @Synchronized
    private fun stopInputLog() {
        val w = logWriter ?: return
        host.locked {
            host.engine.flushLog()
            host.engine.recorder = null
        }
        w.close()
        logWriter = null
    }

    /** 学習と、前回の日本語のオン/オフを保存する（変わったときだけ） */
    @Synchronized
    fun save() {
        val (learning, japanese) = host.locked {
            val l = source.learning?.takeIf { source.learningChanged }?.write()
            if (l != null) source.learningChanged = false
            l to host.engine.japanese
        }
        host.locked { host.engine.flushLog() }
        logWriter?.flush()
        if (learning != null) store.write(store.learningFile, learning)
        if (japanese != settings.lastJapanese) {
            settings = settings.copy(lastJapanese = japanese)
            store.saveSettings(settings)
            known = store.version()
        }
    }

    /** タスクバーの入力の表示の右クリックのメニュー（DLL から届く）。設定の画面（WinUI 3）を、選んだものの画面で開く */
    fun handleMenu(action: String) {
        val page = when (action) {
            "settings" -> "input"
            "voice" -> "voice"
            "user-dictionary" -> "dictionary"
            "snippets" -> "snippets"
            "import-android" -> "backup"
            "log" -> {
                open(logFile())
                return
            }
            else -> return
        }
        val exe = System.getProperty("kanade.settings")?.let(::File)
        if (exe != null && exe.exists()) {
            ProcessBuilder(exe.absolutePath, page).start()
        } else {
            // 設定の画面がない（開発中など）ときは、ファイルをメモ帳で開く
            log("設定の画面がない: ${exe?.path}")
            open(
                when (page) {
                    "dictionary" -> store.userDictionaryFile
                    "snippets" -> store.snippetsFile
                    else -> store.settingsFile
                },
            )
        }
    }

    /** 設定の画面からの頼みごと */
    fun handleAdmin(command: String, argument: String): Pair<Boolean, String> = when (command) {
        "import-android" -> {
            val r = store.importAndroid(File(argument))
            apply(first = false)
            true to Ui.t("admin.import_done", "settings" to Ui.t("admin.import_settings", "count" to r.settings), "files" to Ui.t("admin.import_files", "count" to r.files))
        }
        "export-android" -> {
            store.exportAndroid(File(argument))
            true to Ui.t("admin.export_done", "path" to argument)
        }
        "clear-learning" -> {
            host.locked {
                if (source.learning != null) {
                    source.learning = LearningHistory()
                    source.learningChanged = true
                }
            }
            save()
            true to Ui.t("admin.learning_reset")
        }
        "clear-input-log" -> {
            // 書き手が動いていなくても、ファイルは消す
            val n = logWriter?.clearAll() ?: InputLogWriter(store.inputLogDir, startThread = false).clearAll()
            true to Ui.t("admin.input_log_deleted", "count" to n)
        }
        else -> false to Ui.t("admin.unknown_command", "command" to command)
    }

    /** メモ帳で開く（保存するとエンジンが読み直す） */
    private fun open(file: File) {
        if (Os.isWindows) {
            ProcessBuilder("notepad.exe", file.absolutePath).start()
        } else if (Os.isMac) {
            // macOS: テキストエディットなど、ふだんのテキストのエディタで開く
            runCatching { ProcessBuilder("open", "-t", file.absolutePath).start() }.onFailure { log("開けない: ${file.path} $it") }
        } else {
            // Linux: xdg-open で、ふだん使うエディタで開く（java.awt.Desktop は Wayland だけの環境で使えないことがある）
            runCatching { ProcessBuilder("xdg-open", file.absolutePath).start() }.onFailure { log("開けない: ${file.path} $it") }
        }
    }
}
