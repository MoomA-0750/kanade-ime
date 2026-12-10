package dev.mooma.kanade.desktop

import dev.mooma.kanade.core.AppRule
import dev.mooma.kanade.core.AppRules
import dev.mooma.kanade.core.AppStart
import dev.mooma.kanade.core.hasJapaneseText
import dev.mooma.kanade.core.voice.VoiceEarcon
import dev.mooma.kanade.core.EngineResult
import dev.mooma.kanade.core.ImeCommand
import dev.mooma.kanade.core.InputEngine
import dev.mooma.kanade.core.KeyInput
import dev.mooma.kanade.core.log.FieldKind
import dev.mooma.kanade.core.log.LogField
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

/** つながっている DLL（アプリのプロセスごとに1つ） */
interface Client {
    val id: Int
    /** 1行ずつ送る（改行は送る側が足す） */
    fun send(lines: List<String>)

    /**
     * 設定の画面からの頼みごと（admin。取り込み・書き出しのパスを受ける）を受けてよいつなぎか。ソケットは Windows では
     * 隔離されたアプリにも開くので、admin は権限を足さない別の口からだけ受ける（[SocketServer]）。既定は受ける
     */
    val mayAdmin: Boolean get() = true
}

/** 言語モデルでの並べ替え（zenz）。重いので裏のスレッドから呼ぶ。できなければ null */
fun interface RerankService {
    fun rerank(request: ImeCommand.RequestRerank): List<String>?

    /** 予測の候補（読みと表記の組）を並べ替えた表記。できなければ null */
    fun rankPredictions(request: ImeCommand.RequestPredictionRank): List<String>? = null

    /** 計算中のものを止める（新しい依頼が来たとき。別のスレッドから呼ぶ） */
    fun cancel() {}
}

private val SHELL_APPS = setOf("searchhost", "startmenuexperiencehost", "shellexperiencehost", "shellhost")

/** 元の欄からこれが届いたら、捨てた文字（[EngineHost] の Orphan）は忘れる */
private val ORPHAN_ENDS = setOf("reset", "commitall", "select", "mode", "bye")

/** 相手を取ってから録音を始めるまでがこれより長ければ、別の操作とみなして確定させない */
private const val ORPHAN_MS = 2_000L

/**
 * 1つの [InputEngine] を、すべての DLL で共有して動かす（日本語のオン/オフもアプリをまたいで共通。Android 版の IME と同じ）。
 * 入力中の文字は、いまフォーカスのある DLL（[active]）だけが持つ。別の DLL からキーが来たら、前の入力は捨てる
 * （前のアプリでは、フォーカスが外れたときに TSF が入力中の文字をそのまま確定させている）。
 * ただし、フォーカスを動かさずに相手だけを取る前面（visor の声の入力）では、前の欄に未確定の文字が残る。
 * 移った先がすぐ録音を始めたら、捨てた文字を元の欄に確定させる（[Orphan]）。
 *
 * 命令の形は docs/WINDOWS-PROTOCOL.md。
 */
class EngineHost(
    val engine: InputEngine,
    private val reranker: RerankService? = null,
    private val voice: VoiceService? = null,
    /** 録音キー（押している間だけ録音）。Android 版と同じ F12 */
    private val voiceKey: Int = VK.F12,
    /** 録音を始めた・終えたときの効果音（試験では null） */
    val earcons: Earcons? = null,
    /** 今の時刻（ms。録音キーの短押しの判定。試験で差し替える） */
    clock: () -> Long = { System.nanoTime() / 1_000_000 },
    /** [ms] 後に動かす（長押しの始めの音。試験で差し替える）。返す関数で取り消す */
    schedule: (Long, () -> Unit) -> (() -> Unit) = ::scheduleLater,
) {
    private val lock = Any()
    private val now = clock

    /** 録音キーの押し方と音声入力の回（長押し・聞き続けるモード） */
    private val voiceSession = voice?.let { VoiceSession(this, it, lock, clock, schedule) }

    /** 記録（エンジンの engine.log） */
    @Volatile var log: (String) -> Unit = {}

    /** エンジンが出した言語モデルへの依頼を、同じスレッドですぐ知らせる（共通試験用。docs/GOLDEN.md） */
    @Volatile internal var requestListener: ((ImeCommand) -> Unit)? = null

    /**
     * エンジンを呼んだこと（状態を変える呼び出し）を、同じスレッドですぐ知らせる（共通試験の engine 層の記録。docs/GOLDEN.md）。
     * ここに漏れた呼び出しがあると、engine 層の記録を素の [InputEngine] で流し直したときに一致しなくなる
     */
    @Volatile internal var engineTap: ((EngineCall) -> Unit)? = null

    /** 鳴らした効果音を知らせる（試験用） */
    @Volatile var earconListener: ((VoiceEarcon.Kind) -> Unit)? = null

    /** 声のコマンドを受け取る（設定の voice_commands） */
    var voiceCommands: Boolean
        get() = voiceSession?.commandsEnabled ?: true
        set(value) = synchronized(lock) { voiceSession?.commandsEnabled = value }

    /** 聞き続けるモードで、これだけ話さなければ終える（秒。0 なら終えない） */
    var continuousIdleSeconds: Int
        get() = voiceSession?.idleSeconds ?: 60
        set(value) = synchronized(lock) { voiceSession?.idleSeconds = value }
    private val mapper = WinKeyMapper()

    /** タスクバーの入力の表示の右クリックのメニューで選んだもの（"settings"・"user-dictionary"・"snippets"・"import-android"・"log"） */
    @Volatile var onMenu: (String) -> Unit = {}

    /** 設定の画面からの頼みごと（"import-android"・"export-android"・"clear-learning"）。成功したかと、出す文を返す */
    @Volatile var onAdmin: (String, String) -> Pair<Boolean, String> = { _, _ -> false to Ui.t("admin.unavailable") }

    /** エンジンのロックの中で動かす（設定の読み直しなど、キーの処理と重ならないように） */
    fun <T> locked(block: () -> T): T = synchronized(lock, block)

    /** 日本語のオン/オフに使うキー */
    var toggles: Set<WinToggle>
        get() = mapper.triggers
        set(value) = synchronized(lock) { mapper.triggers = value }

    /** 入力中の Ctrl のキーの割り当て（PC か macOS か） */
    var keyStyle: KeyStyle
        get() = mapper.keyStyle
        set(value) = synchronized(lock) { mapper.keyStyle = value }
    private var active: Client? = null
    private val rerankExecutor = Executors.newSingleThreadExecutor { r -> Thread(r, "rerank").apply { isDaemon = true } }
    private val latestRerank = AtomicInteger()

    /** DLL から届いた1行を処理する。返事が要るものは [client] に送る */
    fun onLine(client: Client, line: String) {
        val f = Protocol.decode(line)
        // 元の欄が自分で片付けた（reset・commitall）か、打ち続けた・切り替えたら、捨てた文字はもう確定させない
        if (f[0] in ORPHAN_ENDS || (f[0] == "key" && f.getOrNull(2) == "d")) {
            synchronized(lock) { if (orphan?.owner === client) orphan = null }
        }
        when (f[0]) {
            "hello" -> synchronized(lock) {
                client.send(reply(0, listOf(ImeCommand.ModeChanged(engine.japanese)), false))
                // fcitx5 のアドオンと macOS の入力方式には、どの入力方式でも効く録音キーを教える（Windows の DLL は F12 をキーとして送ってくる）
                if (f.getOrNull(3) == "fcitx5") fcitxFronts.add(client)
                if (f.getOrNull(3) == "fcitx5" || f.getOrNull(3) == "macos") {
                    fcitxClients.add(client)
                    client.send(voiceKeysLines())
                }
            }
            "test" -> {
                val key = parseKey(f, 2)
                val relevant = synchronized(lock) { test(client, key) }
                client.send(listOf(Protocol.encode("done", f[1], if (relevant) 1 else 0)))
            }
            "key" -> {
                val key = parseKey(f, 2)
                // 8 欄目（無くてもよい）は、アプリで選んでいる文字（再変換のため）
                client.send(synchronized(lock) { key(client, f[1].toInt(), key, f.getOrNull(7).orEmpty()) })
            }
            "commitall" -> client.send(synchronized(lock) { activate(client); reply(f[1].toInt(), commitAll() + voicePending(client), true) })
            "ctx" -> synchronized(lock) {
                if (!engine.isComposing) {
                    engine.leftContext = f.getOrElse(1) { "" }.takeLast(InputEngine.MAX_CONTEXT)
                    engine.rightContext = f.getOrElse(2) { "" }.take(InputEngine.MAX_CONTEXT)
                    engineTap?.invoke(EngineCall.Context(engine.leftContext, engine.rightContext))
                }
            }
            "reset" -> synchronized(lock) {
                if (active === client) {
                    resetEngine()
                    // 打っている途中だったので待たせていた音声の文を入れる
                    voicePending(client).takeIf { it.isNotEmpty() }?.let { client.send(reply(0, it, false)) }
                }
            }
            // 入力欄の種類（入力の記録のため）。focus 1 のあとと、入力中に変わったと分かったときに送ってくる。
            // 届くまでは「分からない」で、何も記録しない。field <normal|secret|nolearn> <app> <fld>
            "field" -> synchronized(lock) {
                val field = LogField.of(FieldKind.parse(f.getOrNull(1)), f.getOrElse(2) { "" }, f.getOrElse(3) { "" }, inputLogLimitedApps)
                fields[client] = field
                if (active === client) useField(field)
                val app = f.getOrElse(2) { "" }
                sawApp(app)
                // 秘密の欄では場所を動かさない（キーはアプリへ渡るので、そろえても意味が無い）
                if (field.kind != FieldKind.SECRET && client !in fcitxFronts) {
                    val unknown = appNames.put(client, app) == null
                    if (entering.remove(client)) {
                        applyStart(client, placeStart(client, enteringField = true))
                    } else if (unknown && appRules.isNotEmpty() && focused === client) {
                        // field より先にキーが来て、アプリが分からないまま決めていた
                        applyStart(client, placeStart(client, enteringField = false))
                    }
                } else if (entering.remove(client)) {
                    applyStart(client, globalStart())
                }
            }
            // ウィンドウのタイトル（アプリごとの打ち始め。SPEC 2-6）。title <タイトル> [late]。
            // focus 1 のあと field の前と、フォーカスがあるまま変わったときに送ってくる。late はキーを押して初めて変化に気づいた印
            "title" -> synchronized(lock) {
                titles[client] = f.getOrElse(1) { "" }
                // 裏のウィンドウのタイトルの変化（回る記号など）では何もしない。focus 1 の直後は field で決める
                if (focused !== client || client in entering) return@synchronized
                val want = placeStart(client, enteringField = false) ?: return@synchronized
                if (f.getOrNull(2) == "late") lateStart = client to want else applyStart(client, want)
            }
            // fcitx5 のアドオン: 入力欄に入った・タイトルが変わった（どの入力方式でも送る）。enter <app> <タイトル> <focus|title>。
            // Linux の英字は fcitx5 の keyboard-us なので、返事は入力方式の切り替え（startim 1 は Kanade、0 は英字）
            "enter" -> synchronized(lock) {
                val app = f.getOrElse(1) { "" }
                sawApp(app)
                appNames[client] = app
                titles[client] = f.getOrElse(2) { "" }
                val want = placeStart(client, enteringField = f.getOrNull(3) != "title") ?: return@synchronized
                client.send(listOf(Protocol.encode("c", "0", "startim", if (want) 1 else 0), Protocol.encode("done", 0, 0)))
            }
            "focus" -> synchronized(lock) {
                // 入力欄が替わったら、聞き続けるモードは終える
                voiceSession?.blur()
                // 入力欄の種類は、field が届くまで分からない（記録しない）
                fields[client] = LogField()
                if (active === client) useField(LogField()) else engine.flushLog()
                titles.remove(client)
                appNames.remove(client)
                entering.remove(client)
                if (lateStart?.first === client) lateStart = null
                if (f.getOrNull(1) != "1" && focused === client) focused = null
                if (f.getOrNull(1) == "1") {
                    focused = client
                    activate(client)
                    // 入力欄が替わったので、前の欄の左右の文脈を捨てる（新しい ctx が届くまで、変換・確定の記録の ctx は空）
                    if (engine.leftContext.isNotEmpty() || engine.rightContext.isNotEmpty()) {
                        engine.leftContext = ""
                        engine.rightContext = ""
                        engineTap?.invoke(EngineCall.Context("", ""))
                    }
                    // 入力欄に入るたびに、設定の始めのモード（日本語・英字）にそろえる（LAST は前のまま）。
                    // アプリごとの規則があるときは、アプリが分かる field（来なければ最初のキー）で決める。
                    // fcitx5 のアドオンは enter で決める（英字はエンジンの中に無い）
                    val want = if (appRules.isEmpty() && client !in fcitxFronts) globalStart() else null
                    if (appRules.isNotEmpty() && client !in fcitxFronts) entering.add(client)
                    if (want == null || !applyStart(client, want)) {
                        client.send(reply(0, listOf(ImeCommand.ModeChanged(engine.japanese)), false))
                    }
                }
            }
            // 候補の窓で候補をクリックした（数字キーと同じ）。結果はこの DLL へ自分から送る
            "select" -> synchronized(lock) {
                val index = f.getOrNull(1)?.toIntOrNull() ?: return@synchronized
                if (active !== client || !engine.isConverting) return@synchronized
                val commands = run(handle(KeyInput.SelectCandidate(index)).commands) + voicePending(client)
                if (commands.isNotEmpty()) client.send(reply(0, commands, false))
            }
            "mode" -> synchronized(lock) {
                activate(client)
                val on = f.getOrNull(1) == "1"
                if (engine.japanese != on) client.send(reply(0, run(handle(KeyInput.SetJapanese(on)).commands) + voicePending(client), false))
            }
            // 入力方式に関わらない音声入力（fcitx5 のアドオン・macOS の入力方式が、どの入力方式でも録音キーを見て送る）。
            // voice down <ja|en>・voice up・voice toggle <ja|en>・voice cancel・voice blur。結果はこのつなぎへ自分から送る
            "voice" -> synchronized(lock) {
                val session = voiceSession ?: return@synchronized
                val english = f.getOrNull(2) == "en"
                when (f.getOrNull(1)) {
                    // 録音キーを押した・離した（押し方の判定はエンジンが持つ）
                    "down" -> client.send(reply(0, session.down(client, english), false))
                    "up" -> session.up()
                    // 押すたびに聞き続けるモードを始める・終えるキー
                    "toggle" -> client.send(reply(0, session.toggle(client, english), false))
                    // 録音を始めた入力欄から離れた
                    "blur" -> session.blur()
                    "cancel" -> if (!session.cancel(quiet = f.getOrNull(2) == "quiet") && engine.isComposing && active === client) {
                        // 聞き続けるモードで打っている途中の Esc: 入力中の文字のための Esc として扱う
                        client.send(reply(0, run(handle(KeyInput.Escape).commands) + voicePending(client), false))
                    }
                    // 古いフロント: voice start <ja|en> [hold|tap|none]・voice cue <tap|hold>・voice stop（押し方はフロントが決める）
                    "start" -> client.send(reply(0, session.legacyStart(client, english, f.getOrNull(3) ?: "hold"), false))
                    "cue" -> session.legacyCue(f.getOrNull(2) == "tap")
                    "stop" -> session.legacyStop()
                }
            }
            "menu" -> f.getOrNull(1)?.let { action -> Thread({ runCatching { onMenu(action) } }, "menu").start() }
            // 設定の画面（windows/settings）からの頼みごと。時間のかかるものもあるので別のスレッドで
            "admin" -> {
                val id = f.getOrElse(1) { "0" }
                if (!client.mayAdmin) {
                    client.send(listOf(Protocol.encode("admin", id, 0, "この口では受けられない")))
                    return
                }
                Thread({
                    val (ok, message) = runCatching { onAdmin(f.getOrElse(2) { "" }, f.getOrElse(3) { "" }) }
                        .getOrElse { false to (it.message ?: it.toString()) }
                    client.send(listOf(Protocol.encode("admin", id, if (ok) 1 else 0, message)))
                }, "admin").start()
            }
            "bye" -> disconnected(client)
        }
    }

    fun disconnected(client: Client) = synchronized(lock) {
        fcitxClients.remove(client)
        fcitxFronts.remove(client)
        fields.remove(client)
        titles.remove(client)
        appNames.remove(client)
        entering.remove(client)
        if (focused === client) focused = null
        if (lateStart?.first === client) lateStart = null
        voiceSession?.disconnected(client)
        if (orphan?.owner === client || orphan?.taker === client) orphan = null
        if (active === client) {
            resetEngine()
            active = null
        }
    }

    // ---- エンジンの状態を変える呼び出し（[engineTap] に知らせる） ----

    private fun handle(input: KeyInput): EngineResult = engine.handle(input).also { engineTap?.invoke(EngineCall.Handle(input, it)) }

    private fun commitAll(): List<ImeCommand> = engine.commitAll().also { engineTap?.invoke(EngineCall.CommitAll("focus", it)) }

    private fun resetEngine() {
        engine.reset()
        engineTap?.invoke(EngineCall.Reset)
    }

    /** 打っている途中に別の相手（[taker]）へ移って、エンジンから捨てた文字。[owner] の欄には未確定のまま残っているかもしれない */
    private class Orphan(val owner: Client, val taker: Client, val text: String, val at: Long)
    private var orphan: Orphan? = null

    private fun activate(client: Client) {
        if (active !== client) {
            if (engine.isComposing) {
                active?.let { orphan = Orphan(it, client, engine.composingText, now()) }
                resetEngine()
            }
            active = client
            useField(fields[client] ?: LogField())
        }
    }

    // ---- アプリごとの打ち始め（SPEC 2-6。どれも lock の中で使う） ----

    /** アプリごとの打ち始めの規則（設定の app_rules） */
    var appRules: List<AppRule> = emptyList()
        set(value) = synchronized(lock) {
            if (field == value) return
            field = value
            // 場所を忘れて、次にアプリへ入るか、タイトルが変わったときから新しい規則で決める
            place = null
            lateStart = null
            entering.clear()
        }

    /** 使ったアプリの名前を知らせる（設定の画面の「最近使ったアプリ」） */
    @Volatile var onApp: (String) -> Unit = {}

    private val appNames = HashMap<Client, String>()
    private val titles = HashMap<Client, String>()
    private val fcitxFronts = HashSet<Client>()

    /** focus 1 を受けて、まだアプリの分からない相手 */
    private val entering = HashSet<Client>()

    /** フォーカスのある相手 */
    private var focused: Client? = null

    /** 今いる場所（アプリと、当たっている規則）。変わったときだけ規則のモードにそろえ、そのあと本人が切り替えたら触らない */
    private var place: Pair<String, AppRule?>? = null

    /** キーを押して初めて気づいたタイトルの変化。次のキーが切り替えのキーなら捨てる（本人の操作を優先する） */
    private var lateStart: Pair<Client, Boolean>? = null

    private fun sawApp(app: String) {
        if (app.isNotBlank()) onApp(app)
    }

    private fun globalStart(): Boolean? = when (startMode) { "JAPANESE" -> true; "ENGLISH" -> false; else -> null }

    /**
     * [client] の今の場所で、そろえるモード（日本語なら true）。触らないなら null。
     * [enteringField] は入力欄に入ったとき（全体の設定は欄に入るたび、規則は場所が変わったときだけ）
     */
    private fun placeStart(client: Client, enteringField: Boolean): Boolean? {
        val app = appNames[client].orEmpty()
        val title = titles[client].orEmpty()
        val rule = AppRules.match(appRules, app, title)
        // タスクバー・スタート・検索は通り道。アプリを離れたと数えない（タスクバーで切り替えて戻ったときに規則で上書きしない）
        if (rule == null && isShellSurface(AppRules.appKey(app), title)) return if (enteringField) globalStart() else null
        val now = AppRules.appKey(app) to rule
        val moved = now != place
        place = now
        if (moved) lateStart = null
        return when (rule?.start) {
            AppStart.JAPANESE -> if (moved) true else null
            AppStart.ENGLISH -> if (moved) false else null
            else -> if (enteringField) globalStart() else null
        }
    }

    /** Windows のシェルの画面。explorer はタイトルの無い窓（タスクバー）だけで、フォルダーの窓は数える */
    private fun isShellSurface(app: String, title: String) =
        app in SHELL_APPS || (app == "explorer" && title.isBlank())

    /** モードをそろえて相手に知らせる。変えなかったら false */
    private fun applyStart(client: Client, want: Boolean?): Boolean {
        if (want == null) return false
        val commands = switchStart(client, want)
        if (commands.isEmpty()) return false
        client.send(reply(0, commands, false))
        return true
    }

    /** モードをそろえる。入力中の文字があるときは触らない */
    private fun switchStart(client: Client, want: Boolean): List<ImeCommand> {
        if (engine.japanese == want || (active === client && engine.isComposing)) return emptyList()
        activate(client)
        engine.logBy = "focus"
        val switched = try { handle(KeyInput.SetJapanese(want)).commands } finally { engine.logBy = "key" }
        return run(switched)
    }

    /** キーを処理する前に、待たせていた打ち始めを決める。そろえた分の命令を返す */
    private fun startBeforeKey(client: Client, input: KeyInput): List<ImeCommand> {
        if (client in entering) {
            // field を送らない相手（古いフロント）は、ここで決める
            entering.remove(client)
            placeStart(client, enteringField = true)?.let { lateStart = client to it }
        }
        val (target, want) = lateStart ?: return emptyList()
        if (target !== client || input == KeyInput.Other) return emptyList()
        lateStart = null
        // 切り替えのキーは、見えていたモードからの本人の操作として扱う
        if (input is KeyInput.SetJapanese || input == KeyInput.ToggleJapanese) return emptyList()
        return switchStart(client, want)
    }

    /**
     * 今の入力欄の種類をエンジンに入れる。秘密の欄・学習しない欄では、変換の学習をせず、再変換のための読みも覚えない。
     * 種類が分からない間（focus のあと field が届くまで）は、前の欄の扱いのまま
     */
    private fun useField(field: LogField) {
        engine.logField = field
        if (field.kind == FieldKind.UNKNOWN) return
        val learn = field.kind != FieldKind.SECRET && field.kind != FieldKind.NOLEARN
        engine.rememberReadings = learn
        engine.candidateSource?.learningPaused = !learn
    }

    /** DLL ごとの、いまの入力欄の種類（入力の記録。`field` 行で届く） */
    private val fields = HashMap<Client, LogField>()

    /** 入力の記録で、確定と切り替えだけ残すアプリ（設定の input_log_limited_apps。名前に含まれていれば当たる） */
    @Volatile var inputLogLimitedApps: String = LogField.DEFAULT_LIMITED_APPS

    private fun parseKey(f: List<String>, at: Int) = WinKey(
        down = f[at] == "d",
        vk = f[at + 1].toInt(),
        char = f[at + 2].toInt(),
        mods = f[at + 3].toInt(),
        repeat = f.getOrNull(at + 4) == "1",
    )

    /**
     * OnTestKeyDown/Up の答え: このキーを OnKeyDown/Up まで回してほしいか。
     * 回したキーでも、エンジンが使わなければ OnKeyDown で素通しにする（そのときアプリへ届く）ので、多めに答えてよい
     */
    private fun test(client: Client, key: WinKey): Boolean {
        if (voice != null && key.vk == voiceKey) return true
        // 録音中・聞き続けるモード中の Esc はエンジンが取る（取った Esc は離しも取る）
        if (key.vk == VK.ESCAPE && (if (key.down) voiceSession?.active == true && !(voiceSession.state == VoiceSession.State.LISTEN && engine.isComposing) else escTaken)) return true
        if (!key.down) return mapper.onKeyUpWouldToggle(key)
        // 状態（右 Alt と一緒に押したか）は OnKeyDown で同じキーをもう一度通しても同じになるので、ここで進めてよい
        val input = mapper.onKeyDown(key) ?: return false
        return when (input) {
            is KeyInput.SetJapanese, KeyInput.ToggleJapanese -> true
            else -> if (engine.japanese || (active === client && engine.isComposing)) {
                input != KeyInput.Other || (active === client && engine.isComposing)
            } else {
                // 直接入力では、スニペットと絵文字の名前（入り口の文字から）に使う文字だけを回す
                input is KeyInput.Text && (engine.snippets.size > 0 || (input.char == engine.settings.emojiLeadChar && engine.settings.emojiShortcodes))
            }
        }
    }

    private fun key(client: Client, id: Int, key: WinKey, selected: String = ""): List<String> {
        if (voice != null && key.vk == voiceKey) return voiceKey(client, id, key)
        if (key.vk == VK.ESCAPE) {
            if (key.down && voiceSession?.cancel() == true) {
                escTaken = true
                return reply(id, emptyList(), true)
            }
            if (!key.down && escTaken) {
                escTaken = false
                return reply(id, emptyList(), true)
            }
        }
        if (selected.isNotEmpty()) reconvert(client, id, key, selected)?.let { return it }
        val input = if (key.down) mapper.onKeyDown(key) else mapper.onKeyUp(key)
        if (input == null) return reply(id, emptyList(), false)
        val started = if (key.down) startBeforeKey(client, input) else emptyList()
        activate(client)
        val result = handle(input)
        return reply(id, started + run(result.commands) + voicePending(client), result.consumed)
    }

    /**
     * 選んでいる文字の再変換（SPEC 4-9）。始めたら返事を、始めないキー・読めない文字なら null（ふだんのキーの処理へ）。
     * 変換キーと Ctrl+Shift+R（US 配列にもあるキー）は日本語オフでもオンにする。Space・かなキーは日本語オンのときだけ。
     * Space と Ctrl+Shift+R は、アプリのふだんの働き（空白への置き換え・再読み込みなど）を壊さないよう、かなか漢字を含む選択だけ
     */
    private fun reconvert(client: Client, id: Int, key: WinKey, selected: String): List<String>? {
        if (!key.down || key.repeat) return null
        val wanted = when (key.vk) {
            VK.CONVERT -> true
            VK.KANA -> engine.japanese
            VK.SPACE -> engine.japanese && key.mods == 0 && hasJapaneseText(selected)
            VK.R -> key.mods == (Mods.CTRL or Mods.SHIFT) && hasJapaneseText(selected)
            else -> false
        }
        if (!wanted || fields[client]?.kind == FieldKind.SECRET) return null
        // ほかの相手の入力中の文字は activate が捨てる
        if (active === client && engine.isComposing) return null
        if (!engine.canReconvert(selected)) return null
        activate(client)
        val switched = if (engine.japanese) emptyList() else handle(KeyInput.SetJapanese(true)).commands
        val commands = engine.reconvert(selected).also { engineTap?.invoke(EngineCall.Reconvert(selected, it)) }
        // 始められなければ、ふだんのキーの処理へ（変換キーでオンにした分はここで返す）。
        // Ctrl+Shift+R はアプリのショートカットなので、オンにした分を戻してアプリへ渡す
        if (commands == null) {
            if (switched.isEmpty()) return null
            if (key.vk != VK.R) return reply(id, run(switched), true)
            handle(KeyInput.SetJapanese(false))
            return null
        }
        return reply(id, run(switched + commands) + voicePending(client), true)
    }

    /** 録音を取り消した Esc（離しもアプリへ渡さない） */
    private var escTaken = false

    /** 聞き続けるモードで、打っている途中だったので待たせていた文（打ち終えたら入れる） */
    private fun voicePending(client: Client): List<ImeCommand> = voiceSession?.flushPending(client).orEmpty()

    /** fcitx5 のアドオンのつなぎ（録音キーを教える相手） */
    private val fcitxClients = LinkedHashSet<Client>()

    /**
     * どの入力方式でも効く録音キー（fcitx5 のキーの名前。設定の voice_hold_keys・voice_toggle_key）。
     * 押している間だけ録音するキー（カンマ区切り）と、押すたびに録音の開始と終わりを替えるキー
     */
    var voiceKeys: Pair<String, String> = DesktopSettings().let { it.voiceHoldKeys to it.voiceToggleKey }
        set(value) = synchronized(lock) {
            if (field == value) return
            field = value
            fcitxClients.forEach { it.send(voiceKeysLines()) }
        }

    /** 入力欄に入ったときの始めのモード（LAST・JAPANESE・ENGLISH）。設定の start_mode */
    @Volatile var startMode: String = "LAST"

    /** macOS の版: 日本語⇔英字の Control+Space・🌐 を Kanade が取るか（KANADE）、macOS に任せるか（MACOS）。録音キーと一緒に macOS の入力方式へ教える */
    var macSwitchKeys: String = "KANADE"
        set(value) = synchronized(lock) {
            if (field == value) return
            field = value
            fcitxClients.forEach { it.send(voiceKeysLines()) }
        }

    /** macOS の版: キーを素通しにするアプリ（リモートデスクトップなど）の bundle id（カンマ区切り。標準の分に足す）。設定の remote_apps */
    var remoteApps: String = ""
        set(value) = synchronized(lock) {
            if (field == value) return
            field = value
            fcitxClients.forEach { it.send(voiceKeysLines()) }
        }

    private fun voiceKeysLines() = listOf(Protocol.encode("c", "0", "voicekeys", voiceKeys.first, voiceKeys.second, macSwitchKeys, remoteApps), Protocol.encode("done", 0, 0))

    /** 録音キー（Windows の DLL から F12 がキーとして届く）: 長押しは押している間だけ録音、短く押すと聞き続けるモード */
    private fun voiceKey(client: Client, id: Int, key: WinKey): List<String> {
        val session = voiceSession ?: return reply(id, emptyList(), false)
        if (!key.down) {
            session.up()
            return reply(id, emptyList(), true)
        }
        if (key.repeat) return reply(id, emptyList(), true)
        return reply(id, session.down(client, english = false), true)
    }

    // ---- VoiceSession から使うもの（ロックの中で呼ぶ） ----

    internal fun activateClient(client: Client) = activate(client)

    internal fun runCommands(commands: List<ImeCommand>) = run(commands)

    /**
     * 声の結果などを [target] へ入れる前に、打っている途中の文字を打っていた欄に確定させる（SPEC 8-19）。
     * [target] の欄の分は命令として返し、ほかの相手の欄の分はその相手へ送る。
     */
    internal fun commitTyping(target: Client): List<ImeCommand> {
        val left = orphan
        if (left != null && left.taker === target) {
            orphan = null
            if (now() - left.at <= ORPHAN_MS) {
                left.owner.send(reply(0, listOf(ImeCommand.Commit(left.text), ImeCommand.HideCandidates), false))
            }
        }
        if (!engine.isComposing) return emptyList()
        val owner = active
        val commands = run(engine.commitAll())
        if (owner === target) return commands
        owner?.send(reply(0, commands, false))
        return emptyList()
    }

    /** エンジンから自分から送る命令の行 */
    internal fun replyLines(commands: List<ImeCommand>) = reply(0, commands, false)

    internal fun voiceEarcon(kind: VoiceEarcon.Kind) {
        earcons?.play(kind)
        earconListener?.invoke(kind)
    }

    /** 音声入力の様子（off・hold・listen）を fcitx5 と macOS のつなぎへ知らせる（Esc を取るかを決めるため） */
    internal fun publishVoiceState(state: String) {
        val lines = listOf(Protocol.encode("c", "0", "voicestate", state), Protocol.encode("done", 0, 0))
        fcitxClients.forEach { it.send(lines) }
    }

    /** 命令のうち、DLL に送らずエンジンで済ませるもの（候補の窓・並べ替え）を片付け、残りを返す */
    private fun run(commands: List<ImeCommand>): List<ImeCommand> = commands.filter { c ->
        when (c) {
            is ImeCommand.RequestRerank -> {
                requestListener?.invoke(c)
                requestRerank(c)
                false
            }
            is ImeCommand.RequestPredictionRank -> {
                requestListener?.invoke(c)
                requestPredictionRank(c)
                false
            }
            else -> true
        }
    }

    /**
     * 音声入力の様子（「🎤」と話している途中の文字、「認識中」）をカーソルの近くに出す。DLL が窓を描く。
     * [durationMs] が 0 なら消すまで出しておく。null なら消す
     */
    internal fun indicate(text: String?, durationMs: Int = 0) {
        val target = active ?: return
        val command = if (text == null) listOf("hideindicator") else listOf("indicator", text, durationMs.toString())
        target.send(listOf(Protocol.encode(listOf("c", "0") + command), Protocol.encode("done", 0, 0)))
    }

    private fun requestRerank(request: ImeCommand.RequestRerank) {
        val service = reranker ?: return
        val ticket = latestRerank.incrementAndGet()
        service.cancel()
        rerankExecutor.execute {
            if (ticket != latestRerank.get()) return@execute
            val ranked = runCatching { service.rerank(request) }.getOrNull() ?: return@execute
            deliverReranked(request.id, ranked)
        }
    }

    /**
     * 並べ替えの答えを届ける（作業のスレッドと、共通試験の答えのステップが呼ぶ。docs/GOLDEN.md）。
     * いまの [active] へ id 0 で送る。[active] が無ければ捨てる。古い id はエンジンが捨てる
     */
    internal fun deliverReranked(id: Long, ranked: List<String>) {
        synchronized(lock) {
            val target = active ?: return
            val commands = run(engine.onReranked(id, ranked).also { engineTap?.invoke(EngineCall.Reranked(id, ranked, it)) })
            if (commands.isNotEmpty()) target.send(reply(0, commands, false))
        }
    }

    /** 予測の並べ替えの答えを届ける（[deliverReranked] と同じ） */
    internal fun deliverPredictions(id: Long, ranked: List<String>) {
        synchronized(lock) {
            val target = active ?: return
            val commands = run(engine.onPredictionsRanked(id, ranked).also { engineTap?.invoke(EngineCall.PredictionsRanked(id, ranked, it)) })
            if (commands.isNotEmpty()) target.send(reply(0, commands, false))
        }
    }

    private fun requestPredictionRank(request: ImeCommand.RequestPredictionRank) {
        val service = reranker ?: return
        rerankExecutor.execute {
            val ranked = runCatching { service.rankPredictions(request) }.getOrNull() ?: return@execute
            deliverPredictions(request.id, ranked)
        }
    }

    /** 命令の行と、最後に `done`。[id] が 0 なら、エンジンから DLL へ自分から送るもの */
    private fun reply(id: Int, commands: List<ImeCommand>, consumed: Boolean): List<String> =
        commands.mapNotNull { encode(it)?.let { body -> Protocol.encode(listOf("c", id.toString()) + body) } } +
            Protocol.encode("done", id, if (consumed) 1 else 0)

    private fun encode(c: ImeCommand): List<String>? = when (c) {
        is ImeCommand.SetComposing -> listOf("compose", c.text, c.cursor.toString(), c.focused.toString(), c.segmentLengths.joinToString(","))
        is ImeCommand.Commit -> listOf("commit", c.text)
        is ImeCommand.ModeChanged -> listOf("mode", if (c.japanese) "1" else "0")
        is ImeCommand.ReplaceBeforeCursor -> listOf("replace", c.expected, c.typed.toString(), c.replacement)
        // 候補の窓は DLL が描く。選んでいる位置・数・候補と説明（説明がなければ空）を並べる
        is ImeCommand.ShowCandidates -> listOf("cands", c.selected.toString(), c.candidates.size.toString()) +
            c.candidates.flatMapIndexed { i, cand -> listOf(cand, c.labels.getOrNull(i).orEmpty()) }
        ImeCommand.HideCandidates -> listOf("hidecands")
        else -> null
    }

    fun close() {
        rerankExecutor.shutdownNow()
    }
}

/**
 * [EngineHost] がエンジンを呼んだこと（共通試験の engine 層の記録。docs/GOLDEN.md）。音声（VoiceSession）からの呼び出しは含めない
 */
internal sealed interface EngineCall {
    data class Reconvert(val text: String, val commands: List<ImeCommand>?) : EngineCall
    data class Handle(val input: KeyInput, val result: EngineResult) : EngineCall
    data class CommitAll(val how: String, val commands: List<ImeCommand>) : EngineCall

    /** 入れた文脈（切り詰めた後の値。入力中で入れなかったときは知らせない） */
    data class Context(val left: String, val right: String) : EngineCall
    data object Reset : EngineCall
    data class Reranked(val id: Long, val ranked: List<String>, val commands: List<ImeCommand>) : EngineCall
    data class PredictionsRanked(val id: Long, val ranked: List<String>, val commands: List<ImeCommand>) : EngineCall
}

/** [ms] 後に [block] を動かす（録音キーの長押しの音） */
private val timer = java.util.concurrent.Executors.newSingleThreadScheduledExecutor { Thread(it, "voice-timer").apply { isDaemon = true } }

private fun scheduleLater(ms: Long, block: () -> Unit): () -> Unit {
    val f = timer.schedule(block, ms, java.util.concurrent.TimeUnit.MILLISECONDS)
    return { f.cancel(false) }
}
