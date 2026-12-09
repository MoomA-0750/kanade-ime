package dev.mooma.kanade.core

/** アプリごとの打ち始めの言語。NONE（指定なし）は、全体の設定（入力欄に入ったときのモード）に従う */
enum class AppStart { ENGLISH, JAPANESE, NONE }

/**
 * アプリごとの打ち始めの規則 1 件（SPEC 2-6）。
 * [app] はアプリの名前（Windows は exe 名、macOS は bundle id、Linux はプログラム名、Android はパッケージ名。空はどのアプリでも）。
 * [title] はウィンドウのタイトルの条件（空は条件なし、[AppRules.CLAUDE_CODE] はターミナルの中の Claude Code、ほかはその文字を含む）
 */
data class AppRule(val app: String, val title: String, val start: AppStart)

/**
 * 規則の読み書きと当てはめ。保存の形は、規則を `;` で区切り、中を `app=…&title=…&start=…`、
 * 値は英数字と `-._~` 以外を UTF-8 の %XX にする（Java の Properties が解釈する字を書かないため）。
 * 4 つの設定の画面も同じ形で読み書きする
 */
object AppRules {
    /** タイトルの条件「Claude Code」 */
    const val CLAUDE_CODE = "@claude-code"

    // Claude Code が端末のタイトルの頭に付ける記号（待ちは ✳、作業中は回る記号）。名前は自由に付くので記号で見分ける
    private val CLAUDE_MARK = Regex("(^|[\\s:|\\[(])[✳✻✽✶✢◐◓◑◒⠂⠐]\\uFE0F?\\s")

    fun isClaudeCodeTitle(title: String): Boolean =
        title.contains("Claude Code", ignoreCase = true) || CLAUDE_MARK.containsMatchIn(title)

    /** 名前を比べる形（大文字小文字と、Windows の .exe を無視する） */
    fun appKey(app: String): String = app.trim().lowercase().removeSuffix(".exe")

    /**
     * 当たる規則。詳しい方が勝つ（アプリとタイトルの両方 → タイトルだけ → アプリだけ。同じ段では先に書いた方）。
     * こうすると「ターミナルは英字、その中の Claude Code は日本語」が、書いた順によらず両立する
     */
    fun match(rules: List<AppRule>, app: String, title: String): AppRule? {
        val key = appKey(app)
        var best: AppRule? = null
        var bestRank = 0
        for (r in rules) {
            val wantApp = appKey(r.app)
            if (wantApp.isNotEmpty() && wantApp != key) continue
            val titled = r.title.isNotEmpty()
            if (titled && !titleMatches(r.title, title)) continue
            val rank = when {
                wantApp.isNotEmpty() && titled -> 3
                titled -> 2
                wantApp.isNotEmpty() -> 1
                else -> 0
            }
            if (rank > bestRank) {
                best = r
                bestRank = rank
            }
        }
        return best
    }

    private fun titleMatches(want: String, title: String): Boolean =
        if (want == CLAUDE_CODE) isClaudeCodeTitle(title) else title.contains(want, ignoreCase = true)

    /** 読めない規則（アプリもタイトルも無い・start が分からない）は捨てる */
    fun parse(text: String): List<AppRule> = text.split(';').mapNotNull { item ->
        val fields = item.trim().split('&').mapNotNull { pair ->
            val at = pair.indexOf('=')
            if (at < 0) null else pair.substring(0, at) to decode(pair.substring(at + 1))
        }.toMap()
        val start = AppStart.entries.find { it.name == fields["start"] } ?: return@mapNotNull null
        val app = fields["app"].orEmpty().trim()
        val title = fields["title"].orEmpty()
        if (app.isEmpty() && title.isEmpty()) null else AppRule(app, title, start)
    }

    fun format(rules: List<AppRule>): String = rules.joinToString(";") { r ->
        "app=${encode(r.app)}&title=${encode(r.title)}&start=${r.start.name}"
    }

    private fun encode(value: String): String = buildString {
        for (b in value.toByteArray(Charsets.UTF_8)) {
            val c = (b.toInt() and 0xff).toChar()
            if (c in 'a'..'z' || c in 'A'..'Z' || c in '0'..'9' || c in "-._~") append(c)
            else append('%').append("%02X".format(b.toInt() and 0xff))
        }
    }

    private fun decode(value: String): String {
        val out = java.io.ByteArrayOutputStream()
        var i = 0
        while (i < value.length) {
            val hex = if (value[i] == '%' && i + 2 < value.length) value.substring(i + 1, i + 3).toIntOrNull(16) else null
            if (hex != null) {
                out.write(hex)
                i += 3
            } else {
                val next = value.offsetByCodePoints(i, 1)
                out.write(value.substring(i, next).toByteArray(Charsets.UTF_8))
                i = next
            }
        }
        return out.toString("UTF-8")
    }
}
