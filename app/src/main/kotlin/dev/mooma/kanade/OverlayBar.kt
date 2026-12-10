package dev.mooma.kanade

import android.content.Context
import android.graphics.PixelFormat
import android.provider.Settings
import android.view.Gravity
import android.view.View
import android.view.WindowManager

/**
 * 候補の帯を、IME の窓ではなく「他のアプリの上に重ねる」窓に出す。
 * IME の窓は表示をシステム（端末の作り）が決めるので、物理キーボードをつないだ Galaxy では出ないことがある。
 * 重ねる窓なら確実に出せ、カーソルの近くにも置ける。権限（SYSTEM_ALERT_WINDOW）が要る。
 *
 * [context] は IME の窓の Context（DeX では IME がいる画面に出すため）。
 */
class OverlayBar(private val context: Context, private val anchor: CursorAnchor, onSelect: (Int) -> Unit) {
    private val wm = context.getSystemService(WindowManager::class.java)
    private val bar = CandidateBar(context, onSelect)
    private var added = false
    private val params = WindowManager.LayoutParams(
        WindowManager.LayoutParams.WRAP_CONTENT,
        WindowManager.LayoutParams.WRAP_CONTENT,
        WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
        // フォーカスは取らず（入力先のアプリのまま）、窓の中の指の操作だけ受ける。外の操作は後ろのアプリへ
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
            WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
            WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
        PixelFormat.TRANSLUCENT,
    ).apply {
        gravity = Gravity.TOP or Gravity.START
        title = "Kanade candidates"
    }

    val isShowing: Boolean get() = added

    /** 出している間の窓の幅と向き。打つたびに伸び縮みや上下の反転をしないよう、閉じるまで広がるだけ・上に出たら上のまま */
    private var keptWidth = 0
    private var keptAbove = false
    private var keptPreviewOnly = false

    /**
     * [anchorOffset] は、帯を合わせる文字が未確定文字列の何文字目か（変換中は選んでいる文節の先頭）。
     * [nearCursor] が false なら、カーソルに合わせず画面の下（画面キーボードがあればそのすぐ上）に出す
     */
    fun show(anchorOffset: Int = 0, nearCursor: Boolean = true, update: (CandidateBar) -> Unit) {
        update(bar)
        bar.measure(
            View.MeasureSpec.makeMeasureSpec(maxWidth(bar.previewOnly), View.MeasureSpec.AT_MOST),
            View.MeasureSpec.makeMeasureSpec(wm.currentWindowMetrics.bounds.height(), View.MeasureSpec.AT_MOST),
        )
        if (!added || keptPreviewOnly != bar.previewOnly) {
            keptWidth = 0
            keptAbove = false
            keptPreviewOnly = bar.previewOnly
        }
        keptWidth = maxOf(keptWidth, bar.measuredWidth).coerceAtMost(maxWidth(bar.previewOnly))
        params.width = keptWidth
        val cursor = if (nearCursor) anchor.rect(anchorOffset) else null
        val (x, y) = anchor.place(context, wm, keptWidth, bar.measuredHeight, cursor, keptAbove)
        if (cursor != null && y < cursor.top) keptAbove = true
        params.x = x
        params.y = y
        if (!added) {
            wm.addView(bar, params)
            added = true
        } else {
            wm.updateViewLayout(bar, params)
        }
    }

    fun hide() {
        if (added) {
            wm.removeViewImmediate(bar)
            added = false
        }
    }

    /** 候補の一覧は 480dp まで。入力中の文字だけ（音声入力の途中の長い文など）は画面の幅近くまで広げる */
    private fun maxWidth(wide: Boolean): Int {
        val screen = wm.currentWindowMetrics.bounds
        val density = context.resources.displayMetrics.density
        return if (wide) minOf(screen.width() - (16 * density).toInt(), (900 * density).toInt())
        else minOf(screen.width(), (480 * density).toInt())
    }

    companion object {
        fun permitted(context: Context) = Settings.canDrawOverlays(context)
    }
}
