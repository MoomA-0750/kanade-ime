package dev.mooma.kanade

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextUtils
import android.text.style.ForegroundColorSpan
import android.text.style.UnderlineSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView

/**
 * クリップボードの新しいグループの名前を入れる小さな欄。画面を移らず、キーボードの上（物理キーボードでは重ねる窓の上）に出す。
 * 入力先のアプリにフォーカスを残すので EditText は使わず、IME が打った結果をこの欄へ回す（絵文字の検索と同じ。[InlineInput]）。
 * カーソルは末尾だけ
 */
@SuppressLint("ViewConstructor")
class GroupNameView(
    context: Context,
    private val onCreate: () -> Unit,
    private val onCancel: () -> Unit,
    private val onCandidate: (Int) -> Unit,
) : LinearLayout(context), InlineInput {
    private val palette = KeyboardPalette.of(context)
    private val density = resources.displayMetrics.density
    private fun dp(v: Int) = (v * density).toInt()

    private var committed = ""
    private var composing = ""

    /** 確定した名前（入力中の文字は含まない） */
    val name: String get() = committed

    private val title = TextView(context).apply {
        setTextColor(palette.text)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        gravity = Gravity.CENTER
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }
    private val field = TextView(context).apply {
        setTextColor(palette.text)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 18f)
        gravity = Gravity.CENTER_VERTICAL
        maxLines = 1
        // 長い名前は、打っている末尾が見えるように頭を省く
        ellipsize = TextUtils.TruncateAt.START
        setPadding(dp(16), 0, dp(16), 0)
        background = rounded(palette.key, 16)
    }
    private val mode = TextView(context).apply {
        setTextColor(palette.dim)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        gravity = Gravity.CENTER
    }
    private val candidates = LinearLayout(context).apply { orientation = HORIZONTAL }
    private val candidateScroll = HorizontalScrollView(context).apply {
        isHorizontalScrollBarEnabled = false
        addView(candidates)
    }
    private val create = button(context.getString(R.string.ime_clipboard_create), filled = true) { onCreate() }

    init {
        orientation = VERTICAL
        setPadding(dp(8), dp(4), dp(8), dp(4))
        isClickable = true
        addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(button(context.getString(R.string.ime_clipboard_cancel), filled = false) { onCancel() }, LayoutParams(LayoutParams.WRAP_CONTENT, dp(40)))
            addView(title, LayoutParams(0, LayoutParams.WRAP_CONTENT, 1f))
            addView(create, LayoutParams(LayoutParams.WRAP_CONTENT, dp(40)))
        }, LayoutParams(LayoutParams.MATCH_PARENT, dp(48)))
        addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(field, LayoutParams(0, dp(44), 1f))
            addView(mode, LayoutParams(dp(40), dp(44)))
        }, LayoutParams(LayoutParams.MATCH_PARENT, dp(44)))
        // 候補が無いときも高さは変えない（キーボードの位置が打つたびに動かないように）
        addView(candidateScroll, LayoutParams(LayoutParams.MATCH_PARENT, dp(40)).apply { topMargin = dp(4) })
    }

    /** 空の欄にして出し直す */
    fun start(titleText: String, japanese: Boolean) {
        title.text = titleText
        committed = ""
        composing = ""
        hideCandidates()
        setJapanese(japanese)
        render()
    }

    override fun type(c: Char) = commit(c.toString())

    override fun backspace() {
        if (committed.isEmpty()) return
        committed = committed.dropLast(if (committed.length >= 2 && committed.last().isLowSurrogate()) 2 else 1)
        render()
    }

    override fun setComposing(text: String) {
        composing = text
        render()
    }

    override fun commit(text: String) {
        committed = (committed + text.filterNot { it.isISOControl() }).take(MAX_NAME)
        composing = ""
        hideCandidates()
        render()
    }

    override fun showCandidates(list: List<String>, selected: Int) {
        candidates.removeAllViews()
        var current: View? = null
        list.forEachIndexed { i, word ->
            val on = i == selected
            val view = TextView(context).apply {
                text = word
                setTextColor(if (on) palette.onAccent else palette.text)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
                gravity = Gravity.CENTER
                setPadding(dp(14), 0, dp(14), 0)
                minWidth = dp(48)
                background = pressable(if (on) palette.accent else 0)
                setOnClickListener { onCandidate(i) }
            }
            candidates.addView(view, LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.MATCH_PARENT).apply { marginEnd = dp(4) })
            if (on) current = view
        }
        val shown = current
        if (shown == null) candidateScroll.scrollTo(0, 0)
        else candidateScroll.post { candidateScroll.requestChildRectangleOnScreen(candidates, android.graphics.Rect(shown.left, 0, shown.right, shown.height), true) }
    }

    override fun hideCandidates() = candidates.removeAllViews()

    fun setJapanese(japanese: Boolean) {
        mode.text = if (japanese) "あ" else "A"
    }

    private fun render() {
        val text = SpannableStringBuilder(committed)
        if (composing.isNotEmpty()) {
            text.append(composing)
            text.setSpan(UnderlineSpan(), committed.length, text.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        if (text.isEmpty()) {
            text.append(context.getString(R.string.ime_clipboard_group_name))
            text.setSpan(ForegroundColorSpan(palette.dim), 0, text.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        } else {
            val at = text.length
            text.append("|")
            text.setSpan(ForegroundColorSpan(palette.accent), at, text.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        field.text = text
        val ready = (committed + composing).isNotBlank()
        create.isEnabled = ready
        create.alpha = if (ready) 1f else 0.38f
    }

    private fun rounded(color: Int, radius: Int) = GradientDrawable().apply {
        cornerRadius = dp(radius).toFloat()
        setColor(color)
    }

    private fun pressable(color: Int) = RippleDrawable(ColorStateList.valueOf(palette.pressed), rounded(color, 20), rounded(-1, 20))

    private fun button(label: String, filled: Boolean, onClick: () -> Unit) = TextView(context).apply {
        text = label
        setTextColor(if (filled) palette.onAccent else palette.accent)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
        gravity = Gravity.CENTER
        setPadding(dp(18), 0, dp(18), 0)
        background = pressable(if (filled) palette.accent else 0)
        setOnClickListener {
            performHapticFeedback(android.view.HapticFeedbackConstants.KEYBOARD_TAP)
            onClick()
        }
    }

    private companion object {
        const val MAX_NAME = 60
    }
}
