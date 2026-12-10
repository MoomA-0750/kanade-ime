package dev.mooma.kanade

import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewTreeObserver
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * 候補の窓。変換中は候補を縦に並べ（MS-IME と同じ形）、選んでいる候補が見えるように自動でスクロールする。
 * 指でスクロールでき、触った候補を選べる。未確定文字列を出せないアプリでは、上の行に入力中の文字を出す。
 */
class CandidateBar(context: Context, private val onSelect: (Int) -> Unit = {}) : LinearLayout(context) {
    private val density = context.resources.displayMetrics.density
    private val palette = KeyboardPalette.of(context)
    private val fg = palette.text
    private val dim = palette.dim
    private val selectedBg = palette.modOnce
    private val selectedFg = palette.onModOnce

    private val preview = TextView(context).apply {
        setTextColor(fg)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
        setTypeface(typeface, Typeface.BOLD)
        isSingleLine = true
        ellipsize = TextUtils.TruncateAt.START
        setPadding(dp(12), dp(6), dp(12), dp(6))
        visibility = View.GONE
    }
    private val list = LinearLayout(context).apply { orientation = VERTICAL }
    private val scroll = object : ScrollView(context) {
        // 9行ぶんより高くしない（それより多い候補はスクロールで見る）
        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
            val max = rowHeight() * VISIBLE_ROWS
            super.onMeasure(widthMeasureSpec, MeasureSpec.makeMeasureSpec(max, MeasureSpec.AT_MOST))
        }
    }.apply {
        isVerticalScrollBarEnabled = true
        addView(list)
    }
    private val footer = TextView(context).apply {
        setTextColor(dim)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
        gravity = Gravity.END
        setPadding(dp(12), dp(2), dp(12), dp(4))
    }

    private var shown: List<String> = emptyList()
    private val rows = ArrayList<LinearLayout>()
    private val texts = ArrayList<TextView>()
    private val labelViews = ArrayList<TextView>()

    init {
        orientation = VERTICAL
        background = ImeStyle.rounded(palette.key, ImeStyle.KEY_RADIUS_DP * density).apply { setStroke(dp(1), palette.outline) }
        clipToOutline = true
        minimumWidth = dp(160)
        addView(preview, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        addView(scroll, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        addView(footer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
    }

    /**
     * 候補の一覧。数字は選んでいる候補がいる頁（9件ずつ）にだけ付ける（数字キーで選べるもの）。
     * [numbered] が false（入力中の予測の候補。数字キーは文字として打つ）なら、数字も「n/全体」も出さない
     */
    fun showCandidates(
        candidates: List<String>, selected: Int, preview: String? = null, labels: List<String?> = emptyList(), numbered: Boolean = true,
    ) {
        previewOnly = false
        this.preview.isSingleLine = true
        this.preview.ellipsize = TextUtils.TruncateAt.START
        showPreviewLine(preview)
        if (candidates != shown) rebuild(candidates)
        val pageStart = selected / PAGE * PAGE
        for ((i, row) in rows.withIndex()) {
            val n = i - pageStart
            val number = if (n in 0 until PAGE) "${n + 1}" else " "
            texts[i].text = if (numbered) "$number  ${candidates[i]}" else candidates[i]
            // 太字にすると文字の幅が変わり、選び直すたびに窓の幅が動くので、地と文字の色だけで示す
            texts[i].setTextColor(if (i == selected) selectedFg else fg)
            labelViews[i].setTextColor(if (i == selected) selectedFg else dim)
            val label = labels.getOrNull(i)
            labelViews[i].text = label?.let(::localizeLabel).orEmpty()
            labelViews[i].visibility = if (label == null) View.GONE else View.VISIBLE
            row.setBackgroundColor(if (i == selected) selectedBg else Color.TRANSPARENT)
        }
        scroll.visibility = View.VISIBLE
        footer.visibility = if (numbered) View.VISIBLE else View.GONE
        footer.text = "${selected + 1}/${candidates.size}"
        // 選んでいる候補が見える位置までスクロールする（描く前に合わせる。後からだと古い位置が一瞬見える）
        scrollTarget = selected
        if (!scrollPending) {
            scrollPending = true
            scroll.viewTreeObserver.addOnPreDrawListener(keepSelectedVisible)
        }
    }

    // 描く前に窓が外れると、聞き手は捨てられた窓に残って呼ばれない。次の窓で付け直せるように戻す
    override fun onDetachedFromWindow() {
        if (scrollPending) {
            scroll.viewTreeObserver.removeOnPreDrawListener(keepSelectedVisible)
            scrollPending = false
        }
        super.onDetachedFromWindow()
    }

    private var scrollTarget = 0
    private var scrollPending = false
    private val keepSelectedVisible = object : ViewTreeObserver.OnPreDrawListener {
        override fun onPreDraw(): Boolean {
            scroll.viewTreeObserver.removeOnPreDrawListener(this)
            scrollPending = false
            val row = rows.getOrNull(scrollTarget) ?: return true
            if (row.top < scroll.scrollY) scroll.scrollTo(0, row.top)
            else if (row.bottom > scroll.scrollY + scroll.height) scroll.scrollTo(0, row.bottom - scroll.height)
            return true
        }
    }

    /** 未確定文字列の代わりに、入力中の文字だけを出す。[cursor] が文字列の途中ならそこに縦線を入れる */
    fun showPreview(text: String, cursor: Int = -1) {
        val t = if (cursor in 0 until text.length) text.substring(0, cursor) + "│" + text.substring(cursor) else text
        // 長い文（音声入力の途中など）は折り返して全部出す。それでも長すぎれば頭を省く
        previewOnly = true
        preview.isSingleLine = false
        preview.maxLines = PREVIEW_MAX_LINES
        preview.ellipsize = null
        showPreviewLine(if (t.length > PREVIEW_MAX_CHARS) "…" + t.takeLast(PREVIEW_MAX_CHARS) else t)
        scroll.visibility = View.GONE
        footer.visibility = View.GONE
    }

    /** 入力中の文字だけを出しているか（候補の一覧は出していない）。そのときは窓を広く取る */
    var previewOnly = false
        private set

    private fun showPreviewLine(text: String?) {
        preview.visibility = if (text == null) View.GONE else View.VISIBLE
        if (text != null) preview.text = text
    }

    private fun rebuild(candidates: List<String>) {
        shown = candidates
        list.removeAllViews()
        rows.clear()
        texts.clear()
        labelViews.clear()
        for (i in candidates.indices) {
            val text = TextView(context).apply {
                setTextColor(fg)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
                isSingleLine = true
                ellipsize = TextUtils.TruncateAt.END
            }
            // 候補の説明（「ユーザー辞書」「全角」など）は右に小さく出す
            val label = TextView(context).apply {
                setTextColor(dim)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
                isSingleLine = true
                setPadding(dp(16), 0, 0, 0)
            }
            val row = LinearLayout(context).apply {
                orientation = HORIZONTAL
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(12), dp(5), dp(12), dp(5))
                minimumHeight = rowHeight()
                foreground = ImeStyle.ripple(palette, 0f)
                setOnClickListener {
                    performHapticFeedback(android.view.HapticFeedbackConstants.KEYBOARD_TAP)
                    onSelect(i)
                }
                addView(text, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
                addView(label, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT))
            }
            rows += row
            texts += text
            labelViews += label
            list.addView(row, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
        }
    }

    /** エンジン（core）が返す日本語の説明を、端末の言語の文字に置き換える。知らない説明はそのまま出す */
    private fun localizeLabel(label: String): String =
        LABEL_RESOURCES[label]?.let { context.getString(it) } ?: label

    private fun rowHeight() = dp(36)

    private fun dp(v: Int) = (v * density).toInt()

    companion object {
        /** 数字キーで選べる数（エンジンと同じ） */
        const val PAGE = dev.mooma.kanade.core.InputEngine.PAGE
        const val VISIBLE_ROWS = 9
        const val PREVIEW_MAX_LINES = 6
        const val PREVIEW_MAX_CHARS = 300

        /** core の DictionaryCandidateSource.labelFor が返す説明と、その文字の資源 */
        private val LABEL_RESOURCES = mapOf(
            "ユーザー辞書" to R.string.ime_candidate_label_user_dictionary,
            "ひらがな" to R.string.ime_candidate_label_hiragana,
            "カタカナ" to R.string.ime_candidate_label_katakana,
            "時刻" to R.string.ime_candidate_label_time,
            "日付" to R.string.ime_candidate_label_date,
            "絵文字" to R.string.ime_candidate_label_emoji,
            "英語" to R.string.ime_candidate_label_english,
            "記号・半角" to R.string.ime_candidate_label_symbol_half_width,
            "記号・全角" to R.string.ime_candidate_label_symbol_full_width,
            "記号" to R.string.ime_candidate_label_symbol,
            "全角" to R.string.ime_candidate_label_full_width,
            "半角" to R.string.ime_candidate_label_half_width,
        )
    }
}
