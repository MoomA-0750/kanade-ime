package dev.mooma.kanade

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import dev.mooma.kanade.core.flick.FlickTables
import kotlin.math.abs
import kotlin.math.hypot

/**
 * フリック配列の画面キーボード（12キー、Gboard と同じ考え方）。かな・英字・数字を「あa1」のキーで切り替える。
 * 真ん中の 3×4 が文字のキー（押す・上下左右に払うで5文字。同じキーを続けて押すとトグル入力）、
 * 左の列は ↶（トグルを戻す）・◀・☺（押すと絵文字、左に払うとクリップボード、上に払うと音声入力）・あa1（上に払うと QWERTY へ）、
 * 右の列は ⌫・▶・空白（日本語入力中は変換）・⏎。
 * 広い画面（[ScreenWidth.isWide]）では、設定（[FoldSplit]）に従い Gboard と同じく左右に分ける（[splitsAtCenter]）。
 */
@SuppressLint("ViewConstructor", "ClickableViewAccessibility")
class FlickKeyboardView(
    context: Context,
    private val actions: Actions,
) : View(context) {
    /** キーを押したときに IME にしてもらうこと */
    interface Actions {
        /** 文字を入れる（日本語入力中なら入力中の文字に足す） */
        fun text(s: String)
        /** 直前の1文字を [s] に置き換える（トグル入力・濁点） */
        fun replaceLast(s: String)
        /** 直前の1文字（入力中の文字の最後、なければカーソルの前） */
        fun lastChar(): Char?
        /** 特別なキー（⌫・Tab・矢印・空白・⏎）。[meta] は Ctrl などの修飾（↶ を払ったときの Ctrl+C など） */
        fun key(keyCode: Int, meta: Int = 0)
        /** 日本語入力のオン・オフ（かなはオン、英字・数字はオフ） */
        fun setJapanese(on: Boolean)
        /** 「あa1」を押した: 次の「配列×言語」へ（テンキーの中のかな・英字・数字も、ほかの配列もこれで回る） */
        fun nextSource()
        /** 「あa1」を長押しした: 「配列×言語」の一覧を出す */
        fun sourceMenu()
        fun emoji()
        fun clipboard()
        fun voice(down: Boolean)
        /** 🎤 を押したまま払って離した: 録音を捨てる */
        fun voiceCancel() = voice(false)
        fun switchToQwerty()
        /** 浮かせる・固定に戻す */
        fun toggleFloat()
        /** 設定の画面を開く */
        fun openSettings() = Unit
    }

    enum class Layout(val table: List<FlickTables.Key>) { KANA(FlickTables.KANA), ALPHABET(FlickTables.ALPHABET), NUMBER(FlickTables.NUMBER) }

    var layout = Layout.KANA
        set(value) {
            field = value
            toggleKey = null
            invalidate()
        }

    /** トグル入力（同じキーを続けて押すと次の文字）も使うか。切るとフリックだけ */
    var toggleInput = true

    /** 英字を大文字で入れる（a/A のキー） */
    private var upper = false

    private sealed interface Slot {
        data class Chars(val index: Int) : Slot
        data class Fn(val id: String) : Slot
    }

    /** キー。[rect] は今の位置で、分ける・戻す途中は [from]（ふだんの位置）と [to]（分けた位置）の間 */
    private class Cell(val slot: Slot, val rect: RectF) {
        val from = RectF(rect)
        val to = RectF(rect)
    }

    private val palette = KeyboardPalette.of(context)
    private val density = resources.displayMetrics.density
    private val cells = ArrayList<Cell>()
    private val keyPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        textSize = 20 * resources.displayMetrics.scaledDensity
    }
    private val smallPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        textSize = 11 * resources.displayMetrics.scaledDensity
        color = palette.dim
    }
    private val icons = HashMap<Long, android.graphics.drawable.Drawable>()
    private val handler = Handler(Looper.getMainLooper())

    /** 押したときのピル型への変形（0: ふつうの角、1: ピル型。QWERTY と同じ） */
    private val pill = PressShape<Cell> { invalidate() }

    private fun animatePill(cell: Cell, pressed: Boolean) = pill.animate(cell, pressed)

    /** 高さの倍率（画面キーボードと同じ設定） */
    var heightPercent = 100
        set(value) {
            field = value
            requestLayout()
        }
    var extraBottomDp = 0
        set(value) {
            field = value
            requestLayout()
        }
    private val bottomInset = BottomInsetTracker(this, "flick")
    val bottomSpace: Int get() = if (floating) 0 else bottomInset.value + (extraBottomDp * density).toInt()

    /** 縦の折り目で左右に分けるか（設定） */
    var foldSplit = FoldSplit.FOLDED
        set(value) {
            if (field == value) return
            field = value
            syncFold(animate = drawn && isAttachedToWindow && windowVisibility == VISIBLE)
            requestLayout()
            invalidate()
        }

    /** 浮かせているとき（下の余白を取らない） */
    var floating = false
        set(value) {
            if (field == value) return
            field = value
            syncFold(animate = false)
            requestLayout()
            layoutCells(width)
        }

    /** 日本語入力中か（「あa1」のキーの表示に使う。かなの配列のときだけ意味がある） */
    var japanese = true

    /**
     * 変換中か（IME が変換を始めた・終えたときに入れる）。変換中は Tab のキーを「文節」のキーにする:
     * 左右に払うと文節を縮める・伸ばす、タップと右上で次の文節、左上で前の文節、上下は候補（Shift がなくても文節を直せるように）
     */
    var converting = false
        set(value) {
            if (field == value) return
            field = value
            invalidate()
        }

    /** 聞き続けるモード中（🎤 のキーの色を変える） */
    var voiceActive = false
        set(value) {
            field = value
            invalidate()
        }

    private class Touch(val cell: Cell, val x0: Float, val y0: Float) {
        var dir = FlickTables.Dir.TAP
        /** 最後の指の位置（斜めに払ったときの向きの紛らわしさを見る） */
        var lastX = x0
        var lastY = y0
        /** タップの補いで、押した形を見せるキー（null なら触ったキー） */
        var visual: Cell? = null
        val shown: Cell get() = visual ?: cell
        var repeated = false
        var voiceStarted = false
        /** Tab のキー: 払った方向で決まるキー（QWERTY の Tab と同じ。上下左右が矢印、四隅が Home/End/PgUp/PgDn） */
        var tabCode = KeyEvent.KEYCODE_TAB
    }
    private val touches = HashMap<Int, Touch>()

    /** トグル入力: 最後に押した文字のキーと時刻、入れた文字 */
    private var toggleKey: Int? = null
    private var toggleAt = 0L
    private var toggleChar = ""

    private val normalRowHeight get() = 52 * density * heightPercent / 100

    /** キーの1段の高さ。半開きで折り目が横なら、画面の下から折り目までを埋める（折り曲げる・広げる途中はその間） */
    private val rowHeight: Float
        get() = rowHeightAt(fold.stretch.coerceIn(0f, 1f))

    private fun rowHeightAt(t: Float): Float {
        val fit = fold.lastFit ?: return normalRowHeight
        if (t == 0f) return normalRowHeight
        val h = maxOf((fit - bottomSpace - gap * 2) / 4, normalRowHeight * Hinge.MIN_FIT_ROW_FRACTION)
        return FoldMotion.lerp(normalRowHeight, h, t)
    }

    /** 窓の高さに使う段の高さ（伸ばす・戻す途中は伸ばした高さのまま。[FoldMotion.stretchTall]） */
    private val measureRowHeight: Float get() = rowHeightAt(if (fold.stretchTall) 1f else fold.stretch.coerceIn(0f, 1f))

    /** キーの上に空ける高さ（伸ばす・戻す途中、キーを下に寄せて描く） */
    private val topPad: Float get() = 4 * (measureRowHeight - rowHeight)

    private fun measuredFor(): Int = (4 * measureRowHeight + gap * 2).toInt() + bottomSpace

    /** 最後に確かめた折り目の位置（ビューの中の左右） */
    private var laidOutSplit: Pair<Float, Float>? = null

    /** 折りたたみの折り目（[Hinge]）。半開きで縦なら折り目の左右に分け、横なら折り目まで伸ばす */
    var hinge: Hinge? = null
        set(value) {
            if (field == value) return
            field = value
            syncFold(animate = drawn && isAttachedToWindow && windowVisibility == VISIBLE)
            requestLayout()
            layoutCells(width)
            invalidate()
        }

    /** 分ける・伸ばすの移り変わり */
    private val fold = FoldMotion { stretching ->
        if (stretching && measuredHeight != measuredFor()) requestLayout()
        layoutCells(width)
        invalidate()
    }

    /** 今の窓で一度描いたか（出したばかりのキーボードは動かさずにその並びで出す） */
    private var drawn = false

    private fun syncFold(animate: Boolean) {
        val h = hinge.takeIf { !floating }
        laidOutSplit = h?.splitIn(this, foldSplit)
            ?: centerSplit(width).takeIf { width > 0 && splitsAtCenter(hinge, foldSplit, ScreenWidth.isWide(context, width), twelveKey = true) }
        fold.update(laidOutSplit, h?.heightBelow, animate)
    }
    private val gap = 3 * density
    private val swipe = 18 * density

    init {
        setOnApplyWindowInsetsListener { _, insets ->
            bottomInset.update(insets)
            insets
        }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        bottomInset.refresh()
    }

    override fun onDetachedFromWindow() {
        super.onDetachedFromWindow()
        drawn = false
        fold.cancel()
    }

    override fun onWindowVisibilityChanged(visibility: Int) {
        super.onWindowVisibilityChanged(visibility)
        if (visibility != VISIBLE) drawn = false
    }

    /** 窓の今の余白を読み直す（キーボードを出すたびに呼ぶ） */
    fun refreshInsets() = bottomInset.refresh()

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), measuredFor())
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) = layoutCells(w)

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        // 折り目の位置は画面の上での位置で決まるので、置かれてから確かめる（変わったときだけ並べ直す）
        val before = laidOutSplit
        syncFold(animate = drawn)
        if (laidOutSplit != before) layoutCells(width)
    }

    /**
     * キーの位置を決める。縦の折り目が横切り設定が分けるときは折り目の左右に、広い画面で設定が分けるときは真ん中の左右に分ける
     * （[splitsAtCenter]）。分ける・戻す途中は、ふだんの位置と分けた位置の間に置く。
     * キーの並びが変わらなければ同じ [Cell] の位置だけ動かす（押している指と、押した形の動きを保つ）
     */
    private fun layoutCells(w: Int) {
        val split = fold.lastSplit?.takeIf { fold.splitting }
        val left = listOf("undo", "emoji", "voice", "mode")
        val right = listOf("backspace", "tab", "space", "enter")
        fun block(out: MutableList<Pair<Slot, RectF>>, x0: Float, width: Float, withLeft: Boolean, withRight: Boolean) {
            val cols = 3 + (if (withLeft) 1 else 0) + (if (withRight) 1 else 0)
            val cw = width / cols
            for (r in 0 until 4) {
                var c = 0
                val top = topPad + gap + r * rowHeight
                fun add(slot: Slot) {
                    val x = x0 + c * cw
                    out += slot to RectF(x + gap / 2, top + gap / 2, x + cw - gap / 2, top + rowHeight - gap / 2)
                    c++
                }
                if (withLeft) add(Slot.Fn(left[r]))
                for (i in 0 until 3) add(Slot.Chars(r * 3 + i))
                if (withRight) add(Slot.Fn(right[r]))
            }
        }
        val plain = ArrayList<Pair<Slot, RectF>>()
        block(plain, gap / 2, w - gap, withLeft = true, withRight = true)
        val next: List<Pair<Slot, Pair<RectF, RectF>>> = when {
            split != null -> {
                // 縦の折り目（広い画面では真ん中）の左右に分ける（左手側: 左の列＋文字、右手側: 文字＋右の列）。折り目の上にはキーを置かない
                val margin = Hinge.MARGIN_DP * density
                val half = minOf(split.first - margin - gap, w - gap - (split.second + margin), w * Hinge.MAX_SIDE_FRACTION)
                val parts = ArrayList<Pair<Slot, RectF>>()
                block(parts, gap, half, withLeft = true, withRight = false)
                block(parts, w - half - gap, half, withLeft = false, withRight = true)
                val from = plain.toMap()
                parts.map { (slot, rect) -> slot to ((from[slot] ?: rect) to rect) }
            }
            else -> plain.map { (slot, rect) -> slot to (rect to rect) }
        }
        if (cells.map { it.slot } != next.map { it.first }) {
            pill.clear()
            cells.clear()
            for ((slot, _) in next) cells += Cell(slot, RectF())
        }
        val t = if (split != null) fold.split else 1f
        for ((cell, n) in cells.zip(next)) {
            val (from, to) = n.second
            cell.from.set(from)
            cell.to.set(to)
            cell.rect.set(FoldMotion.lerp(from, to, t))
        }
    }

    override fun onDraw(canvas: Canvas) {
        canvas.drawColor(palette.background)
        for (cell in cells) drawCell(canvas, cell)
        drawn = true
    }

    private fun drawCell(canvas: Canvas, cell: Cell) {
        val touch = touches.values.firstOrNull { it.shown === cell }
        val slot = cell.slot
        val fn = (slot as? Slot.Fn)?.id
        val (fill, ink) = when {
            touch != null -> palette.pressed to palette.text
            fn == "voice" && voiceActive -> palette.voice to palette.onVoice
            fn == "enter" -> palette.accent to palette.onAccent
            fn != null -> palette.functionKey to palette.text
            // 「小゛゜」「a/A」も文字のキーと同じ色（本人の指示。文字を打つキーとして並びに溶け込ませる）
            else -> palette.key to palette.text
        }
        keyPaint.color = fill
        // 押すとピル型に変わり、離すと弾むように戻る（画面キーボードの QWERTY と同じ）
        val base = ImeStyle.KEY_RADIUS_DP * density
        val r = base + (minOf(cell.rect.width(), cell.rect.height()) / 2 - base) * pill[cell].coerceAtLeast(0f)
        canvas.drawRoundRect(cell.rect, r, r, keyPaint)
        val cx = cell.rect.centerX()
        val cy = cell.rect.centerY()
        if (fn != null) {
            // 払っている間は、離すと起きることを真ん中に大きく出す（文字のキーと同じ）
            val swiped = touch?.let { swipedIcon(fn, it) }
            if (swiped != null) {
                drawIcon(canvas, swiped, cx, cy, minOf(22 * density, cell.rect.height() * 0.45f), palette.accent)
                return
            }
            val icon = when (fn) {
                "undo" -> R.drawable.sym_undo
                "tab" -> R.drawable.sym_keyboard_tab
                "emoji" -> R.drawable.sym_mood
                "voice" -> R.drawable.sym_mic
                "backspace" -> R.drawable.sym_backspace
                "space" -> R.drawable.sym_space_bar
                "enter" -> R.drawable.sym_keyboard_return
                else -> null
            }
            if (fn == "tab" && converting) {
                labelPaint.color = ink
                labelPaint.textSize = 15 * resources.displayMetrics.scaledDensity
                drawText(canvas, context.getString(R.string.ime_flick_segment), cx, cy, labelPaint)
                labelPaint.textSize = 20 * resources.displayMetrics.scaledDensity
            } else if (icon != null) {
                drawIcon(canvas, icon, cx, cy, minOf(22 * density, cell.rect.height() * 0.45f), ink)
            } else {
                labelPaint.color = ink
                labelPaint.textSize = 15 * resources.displayMetrics.scaledDensity
                drawText(canvas, modeLabel(), cx, cy, labelPaint)
                labelPaint.textSize = 20 * resources.displayMetrics.scaledDensity
            }
            // 払うと使えるものの小さな目印
            if (fn == "emoji") {
                drawIcon(canvas, R.drawable.sym_content_paste, cell.rect.left + 10 * density, cy, 11 * density, palette.dim)
            }
            if (fn == "undo") {
                drawIcon(canvas, R.drawable.sym_content_copy, cx, cell.rect.top + 10 * density, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_content_paste, cx, cell.rect.bottom - 10 * density, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_select_all, cell.rect.left + 10 * density, cy, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_redo, cell.rect.right - 10 * density, cy, 11 * density, palette.dim)
            }
            if (fn == "tab" && converting) {
                // 左右に縮める・伸ばす、左上・右上に前後の文節、上下に候補
                val dx = cell.rect.width() / 2 - 9 * density
                val dy = cell.rect.height() / 2 - 9 * density
                drawText(canvas, context.getString(R.string.ime_flick_segment_shrink), cx - dx, cy, smallPaint)
                drawText(canvas, context.getString(R.string.ime_flick_segment_extend), cx + dx, cy, smallPaint)
                drawIcon(canvas, R.drawable.sym_arrow_back, cx - dx, cy - dy, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_arrow_forward, cx + dx, cy - dy, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_arrow_upward, cx, cy - dy, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_arrow_downward, cx, cy + dy, 11 * density, palette.dim)
            } else if (fn == "tab") {
                val dx = cell.rect.width() / 2 - 9 * density
                val dy = cell.rect.height() / 2 - 9 * density
                for ((code, d) in TAB_CORNERS) {
                    drawIcon(canvas, arrowIcon(code), cx + d.first * dx, cy + d.second * dy, 11 * density, palette.dim)
                }
            }
            if (fn == "mode") {
                drawIcon(canvas, R.drawable.sym_keyboard, cx, cell.rect.top + 10 * density, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_picture_in_picture_alt, cx, cell.rect.bottom - 10 * density, 11 * density, palette.dim)
                drawIcon(canvas, R.drawable.sym_settings, cell.rect.left + 10 * density, cy, 11 * density, palette.dim)
            }
            return
        }
        val key = layout.table[(slot as Slot.Chars).index]
        // 払っている間は、選んでいる文字を大きく出す
        if (touch != null && touch.dir != FlickTables.Dir.TAP) {
            labelPaint.color = palette.accent
            drawText(canvas, shown(key.char(touch.dir) ?: key.label), cx, cy, labelPaint)
            labelPaint.color = ink
            return
        }
        labelPaint.color = ink
        val label = if (layout == Layout.ALPHABET && upper && key.label.all { it.isLetter() }) key.label else shown(key.label)
        drawText(canvas, label, cx, cy, labelPaint)
        // 押している間は、上下左右の文字を小さく出す（どちらへ払えば何が出るか）
        if (touch != null) {
            val dx = cell.rect.width() * 0.32f
            val dy = cell.rect.height() * 0.32f
            key.char(FlickTables.Dir.LEFT)?.let { drawText(canvas, shown(it), cx - dx, cy, smallPaint) }
            key.char(FlickTables.Dir.UP)?.let { drawText(canvas, shown(it), cx, cy - dy, smallPaint) }
            key.char(FlickTables.Dir.RIGHT)?.let { drawText(canvas, shown(it), cx + dx, cy, smallPaint) }
            key.char(FlickTables.Dir.DOWN)?.let { drawText(canvas, shown(it), cx, cy + dy, smallPaint) }
        }
    }

    private fun swipedIcon(fn: String, t: Touch): Int? {
        if (fn == "tab") return if (t.tabCode == KeyEvent.KEYCODE_TAB || converting) null else arrowIcon(t.tabCode)
        if (t.dir == FlickTables.Dir.TAP) return null
        return when (fn) {
            "undo" -> when (t.dir) {
                FlickTables.Dir.LEFT -> R.drawable.sym_select_all
                FlickTables.Dir.RIGHT -> R.drawable.sym_redo
                FlickTables.Dir.UP -> R.drawable.sym_content_copy
                else -> R.drawable.sym_content_paste
            }
            "emoji" -> R.drawable.sym_content_paste
            "mode" -> when (t.dir) {
                FlickTables.Dir.UP -> R.drawable.sym_keyboard
                FlickTables.Dir.DOWN -> R.drawable.sym_picture_in_picture_alt
                FlickTables.Dir.LEFT -> R.drawable.sym_settings
                else -> null
            }
            // 払って離すと録音を捨てる
            "voice" -> R.drawable.sym_close
            else -> null
        }
    }

    /** 英字の大文字の状態を表示にも反映する */
    private fun shown(s: String) = if (layout == Layout.ALPHABET && upper && s.length == 1 && s[0].isLetter()) s.uppercase() else s

    private fun modeLabel() = when (layout) {
        Layout.KANA -> "あa1"
        Layout.ALPHABET -> "aA1"
        Layout.NUMBER -> "1あa"
    }

    private fun drawText(canvas: Canvas, text: String, x: Float, y: Float, paint: Paint) {
        canvas.drawText(text, x, y - (paint.descent() + paint.ascent()) / 2, paint)
    }

    private fun drawIcon(canvas: Canvas, id: Int, cx: Float, cy: Float, size: Float, tint: Int) {
        val d = icons.getOrPut((id.toLong() shl 32) or (tint.toLong() and 0xFFFFFFFFL)) {
            context.getDrawable(id)!!.mutate().apply { setTint(tint) }
        }
        val half = (size / 2).toInt()
        d.setBounds(cx.toInt() - half, cy.toInt() - half, cx.toInt() + half, cy.toInt() + half)
        d.draw(canvas)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val i = event.actionIndex
        val id = event.getPointerId(i)
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val cell = cells.firstOrNull { it.rect.contains(event.getX(i), event.getY(i)) } ?: return true
                val t = Touch(cell, event.getX(i), event.getY(i))
                touches[id] = t
                // タップの補いで別のキーになりそうなら、押した形はそのキーに出す（離したときに決め直す）
                (cell.slot as? Slot.Chars)?.let { slot ->
                    val (index, _) = correct(t, slot.index)
                    if (index != slot.index) t.visual = charCell(index, near = cell)
                }
                animatePill(t.shown, pressed = true)
                performHapticFeedback(android.view.HapticFeedbackConstants.KEYBOARD_TAP)
                // 🎤 は押している間だけ録音する（短く押したら聞き続けるモード。QWERTY の 🎤 と同じ）
                if ((cell.slot as? Slot.Fn)?.id == "voice") {
                    t.voiceStarted = true
                    actions.voice(true)
                }
                scheduleRepeat(id, t)
                // 「あa1」の長押しで「配列×言語」の一覧
                if ((cell.slot as? Slot.Fn)?.id == "mode") handler.postAtTime({
                    if (touches[id] === t && t.dir == FlickTables.Dir.TAP) {
                        t.repeated = true
                        performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS)
                        actions.sourceMenu()
                    }
                }, id, android.os.SystemClock.uptimeMillis() + 450L)
                invalidate()
            }
            MotionEvent.ACTION_MOVE -> {
                for (p in 0 until event.pointerCount) {
                    val pid = event.getPointerId(p)
                    val t = touches[pid] ?: continue
                    if ((t.cell.slot as? Slot.Fn)?.id == "tab") {
                        // 払う方向が変わったら、長押しの繰り返しもその方向のキーで数え直す
                        val code = tabCode(t, event.getX(p), event.getY(p))
                        if (code != t.tabCode) {
                            t.tabCode = code
                            scheduleRepeat(pid, t)
                            invalidate()
                        }
                    }
                    val dir = direction(t, event.getX(p), event.getY(p))
                    if (dir != t.dir) {
                        t.dir = dir
                        if ((t.cell.slot as? Slot.Fn)?.id != "tab") handler.removeCallbacksAndMessages(pid)
                        invalidate()
                    }
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val t = touches.remove(id) ?: return true
                handler.removeCallbacksAndMessages(id)
                if (touches.values.none { it.shown === t.shown }) animatePill(t.shown, pressed = false)
                t.dir = direction(t, event.getX(i), event.getY(i))
                t.tabCode = tabCode(t, event.getX(i), event.getY(i))
                t.lastX = event.getX(i)
                t.lastY = event.getY(i)
                // 🎤 を押したまま払って離したら、録音を入れずに捨てる
                if (t.voiceStarted) {
                    if (t.dir != FlickTables.Dir.TAP) actions.voiceCancel() else actions.voice(false)
                } else if (!t.repeated) {
                    fire(t)
                }
                invalidate()
            }
            MotionEvent.ACTION_CANCEL -> {
                touches.keys.forEach { handler.removeCallbacksAndMessages(it) }
                if (touches.values.any { it.voiceStarted }) actions.voice(false)
                touches.values.forEach { animatePill(it.shown, pressed = false) }
                touches.clear()
                invalidate()
            }
        }
        return true
    }

    private fun direction(t: Touch, x: Float, y: Float): FlickTables.Dir {
        val dx = x - t.x0
        val dy = y - t.y0
        if (hypot(dx, dy) < swipe) return FlickTables.Dir.TAP
        return if (abs(dx) > abs(dy)) {
            if (dx < 0) FlickTables.Dir.LEFT else FlickTables.Dir.RIGHT
        } else {
            if (dy < 0) FlickTables.Dir.UP else FlickTables.Dir.DOWN
        }
    }

    /**
     * Tab のキーを払った方向のキー（QWERTY の Tab のキーと同じ）。8方向に分け、上下左右が矢印、
     * 左上・右上が Home/End、左下・右下が PgUp/PgDn。払っていなければ Tab
     */
    private fun tabCode(t: Touch, x: Float, y: Float): Int {
        val dx = x - t.x0
        val dy = y - t.y0
        if (hypot(dx, dy) < swipe) return KeyEvent.KEYCODE_TAB
        // 画面の上を 0 度として時計回りに 8 つ
        val angle = (Math.toDegrees(kotlin.math.atan2(dx.toDouble(), -dy.toDouble())) + 360 + 22.5) % 360
        return TAB_DIRS[(angle / 45).toInt() % 8]
    }

    private fun arrowIcon(code: Int) = when (code) {
        KeyEvent.KEYCODE_DPAD_UP -> R.drawable.sym_arrow_upward
        KeyEvent.KEYCODE_DPAD_DOWN -> R.drawable.sym_arrow_downward
        KeyEvent.KEYCODE_DPAD_LEFT -> R.drawable.sym_arrow_back
        KeyEvent.KEYCODE_DPAD_RIGHT -> R.drawable.sym_arrow_forward
        KeyEvent.KEYCODE_MOVE_HOME -> R.drawable.sym_first_page
        KeyEvent.KEYCODE_MOVE_END -> R.drawable.sym_last_page
        KeyEvent.KEYCODE_PAGE_UP -> R.drawable.sym_keyboard_double_arrow_up
        else -> R.drawable.sym_keyboard_double_arrow_down
    }

    /** ⌫ と、Tab のキーを払った矢印・PgUp/PgDn は長押しで繰り返す（QWERTY と同じ） */
    private fun scheduleRepeat(id: Int, t: Touch) {
        handler.removeCallbacksAndMessages(id)
        val fn = (t.cell.slot as? Slot.Fn)?.id ?: return
        val code = when (fn) {
            "backspace" -> KeyEvent.KEYCODE_DEL
            "tab" -> t.tabCode.takeIf { it !in NO_REPEAT } ?: return
            else -> return
        }
        val tick = object : Runnable {
            override fun run() {
                if (touches[id] !== t) return
                if (fn == "tab") {
                    if (t.tabCode != code) return
                } else if (t.dir != FlickTables.Dir.TAP) return
                if (fn == "tab") sendTab(code) else actions.key(code)
                t.repeated = true
                handler.postAtTime(this, id, android.os.SystemClock.uptimeMillis() + KeyRepeat.intervalMs)
            }
        }
        handler.postAtTime(tick, id, android.os.SystemClock.uptimeMillis() + KeyRepeat.delayMs)
    }

    private fun fire(t: Touch) {
        when (val slot = t.cell.slot) {
            is Slot.Fn -> {
                if (slot.id != "undo" || t.dir != FlickTables.Dir.TAP) toggleKey = null
                when (slot.id) {
                    // ↶ は払うと、左で全選択・右でやり直し・上でコピー・下で貼り付け（Ctrl のショートカットで送る）
                    "undo" -> when (t.dir) {
                        FlickTables.Dir.TAP -> undoToggle()
                        FlickTables.Dir.LEFT -> actions.key(KeyEvent.KEYCODE_A, CTRL)
                        FlickTables.Dir.RIGHT -> actions.key(KeyEvent.KEYCODE_Z, CTRL or SHIFT)
                        FlickTables.Dir.UP -> actions.key(KeyEvent.KEYCODE_C, CTRL)
                        FlickTables.Dir.DOWN -> actions.key(KeyEvent.KEYCODE_V, CTRL)
                    }
                    "tab" -> sendTab(t.tabCode)
                    "backspace" -> actions.key(KeyEvent.KEYCODE_DEL)
                    "space" -> actions.key(KeyEvent.KEYCODE_SPACE)
                    "enter" -> actions.key(KeyEvent.KEYCODE_ENTER)
                    // 払うとクリップボード（どの向きでも）
                    "emoji" -> if (t.dir != FlickTables.Dir.TAP) actions.clipboard() else actions.emoji()
                    "mode" -> when (t.dir) {
                        FlickTables.Dir.UP -> actions.switchToQwerty()
                        FlickTables.Dir.DOWN -> actions.toggleFloat()
                        // 左に払うと設定の画面
                        FlickTables.Dir.LEFT -> actions.openSettings()
                        else -> actions.nextSource()
                    }
                }
            }
            is Slot.Chars -> correct(t, slot.index).let { (index, dir) ->
                // 離したときに決めたキーが、押した形を見せていたキーと違えば、入れたキーに押した形を短く出す
                val typed = charCell(index, near = t.cell)
                if (typed != null && typed !== t.shown && touches.values.none { it.shown === typed }) {
                    animatePill(typed, pressed = true)
                    handler.postDelayed({ if (touches.values.none { it.shown === typed }) animatePill(typed, pressed = false) }, 90L)
                }
                typeKey(index, dir)
            }
        }
    }

    /** Tab のキーを払った（[code] は払った向きのキー）。変換中は文節を直すキーに置き換える（[converting]） */
    private fun sendTab(code: Int) {
        if (!converting) {
            actions.key(code)
            return
        }
        when (code) {
            KeyEvent.KEYCODE_DPAD_LEFT -> actions.key(KeyEvent.KEYCODE_DPAD_LEFT, SHIFT)
            KeyEvent.KEYCODE_DPAD_RIGHT -> actions.key(KeyEvent.KEYCODE_DPAD_RIGHT, SHIFT)
            KeyEvent.KEYCODE_MOVE_HOME -> actions.key(KeyEvent.KEYCODE_DPAD_LEFT)
            KeyEvent.KEYCODE_TAB, KeyEvent.KEYCODE_MOVE_END -> actions.key(KeyEvent.KEYCODE_DPAD_RIGHT)
            else -> actions.key(code)
        }
    }

    /** 文字のキー [index] の位置。広い画面では同じキーが左右にあるので、[near]（触ったキー）に近い方 */
    private fun charCell(index: Int, near: Cell): Cell? =
        cells.filter { (it.slot as? Slot.Chars)?.index == index }
            .minByOrNull { hypot(it.rect.centerX() - near.rect.centerX(), it.rect.centerY() - near.rect.centerY()) }

    /**
     * タップの位置の補い（かなの配列）: 隣のキーとの境目を触った・斜めに払って向きがはっきりしないときに、
     * 入力中の読みのあとに来やすいかなを [tapCorrector] に選んでもらう。キーと向きを返す
     */
    var tapCorrector: ((List<dev.mooma.kanade.core.touch.TapCorrection.Option>) -> Int)? = null

    private fun correct(t: Touch, index: Int): Pair<Int, FlickTables.Dir> {
        val keep = index to t.dir
        val corrector = tapCorrector ?: return keep
        if (layout != Layout.KANA) return keep
        // トグル入力で同じキーを続けて押しているところは補わない
        if (toggleInput && t.dir == FlickTables.Dir.TAP && toggleKey == index) return keep
        val key = layout.table[index]
        val base = key.char(t.dir)?.singleOrNull() ?: return keep
        val options = ArrayList<Pair<Pair<Int, FlickTables.Dir>, dev.mooma.kanade.core.touch.TapCorrection.Option>>()
        val rect = t.cell.rect
        fun distance(r: RectF) = hypot((t.x0 - r.centerX()) / r.width(), (t.y0 - r.centerY()) / r.height())
        if (t.dir == FlickTables.Dir.TAP) {
            options += keep to dev.mooma.kanade.core.touch.TapCorrection.Option(base, distance(rect))
            // 近くの文字のキーの、同じ向き（タップ）の文字
            for (cell in cells) {
                val slot = cell.slot as? Slot.Chars ?: continue
                if (slot.index == index) continue
                val c = layout.table[slot.index].char(FlickTables.Dir.TAP)?.singleOrNull() ?: continue
                if (c !in 'ぁ'..'ゖ') continue
                val d = distance(cell.rect)
                if (d <= NEIGHBOR_RADIUS) options += (slot.index to FlickTables.Dir.TAP) to dev.mooma.kanade.core.touch.TapCorrection.Option(c, d)
            }
        } else {
            // 斜めに払ったとき: 横と縦の動きが近いほど、もう一方の向きとも紛らわしい
            val dx = abs(t.lastX - t.x0)
            val dy = abs(t.lastY - t.y0)
            val m = abs(dx - dy) / maxOf(1f, dx + dy)
            val other = when (t.dir) {
                FlickTables.Dir.LEFT, FlickTables.Dir.RIGHT -> if (t.lastY < t.y0) FlickTables.Dir.UP else FlickTables.Dir.DOWN
                else -> if (t.lastX < t.x0) FlickTables.Dir.LEFT else FlickTables.Dir.RIGHT
            }
            options += keep to dev.mooma.kanade.core.touch.TapCorrection.Option(base, 0.5f * (1 - m))
            val alt = key.char(other)?.singleOrNull()
            if (alt != null && alt in 'ぁ'..'ゖ') options += (index to other) to dev.mooma.kanade.core.touch.TapCorrection.Option(alt, 0.5f * (1 + m))
        }
        if (options.size < 2) return keep
        return options.getOrNull(corrector(options.map { it.second }))?.first ?: keep
    }

    /** 言語（JA・EN・NUM）に合わせて、かな・英字・数字の配列にする */
    fun showMode(mode: String) {
        layout = when (mode) {
            "JA" -> Layout.KANA
            "EN" -> Layout.ALPHABET
            else -> Layout.NUMBER
        }
    }

    /** いまの配列の言語（JA・EN・NUM） */
    val mode: String get() = when (layout) {
        Layout.KANA -> "JA"
        Layout.ALPHABET -> "EN"
        Layout.NUMBER -> "NUM"
    }

    /** かなの配列にそろえる（IME が日本語入力をオンにしたとき） */
    fun syncJapanese(on: Boolean) {
        japanese = on
        if (on && layout != Layout.KANA) layout = Layout.KANA
        if (!on && layout == Layout.KANA) layout = Layout.ALPHABET
    }

    private fun typeKey(index: Int, dir: FlickTables.Dir) {
        val key = layout.table[index]
        when (key.label) {
            FlickTables.DAKUTEN -> {
                val last = actions.lastChar() ?: return
                FlickTables.nextDakuten(last)?.let { actions.replaceLast(it.toString()) }
                toggleKey = null
                return
            }
            FlickTables.CASE -> {
                upper = !upper
                toggleKey = null
                invalidate()
                return
            }
        }
        val now = android.os.SystemClock.uptimeMillis()
        if (toggleInput && dir == FlickTables.Dir.TAP && toggleKey == index && now - toggleAt < TOGGLE_MS) {
            // 同じキーを続けて押した: 直前の文字を次の文字に入れ替える（トグル入力）
            val next = FlickTables.toggle(key, toggleChar.lowercase()) ?: return
            actions.replaceLast(shown(next))
            toggleChar = next
            toggleAt = now
            return
        }
        val c = key.char(dir) ?: return
        actions.text(shown(c))
        toggleKey = if (dir == FlickTables.Dir.TAP) index else null
        toggleChar = c
        toggleAt = now
    }

    /** ↶: トグル入力を1つ戻す */
    private fun undoToggle() {
        val index = toggleKey ?: return
        val prev = FlickTables.toggle(layout.table[index], toggleChar, forward = false) ?: return
        actions.replaceLast(shown(prev))
        toggleChar = prev
        toggleAt = android.os.SystemClock.uptimeMillis()
    }

    private companion object {
        const val TOGGLE_MS = 1000L
        /** タップの補いで候補にする近くのキー（中心までの距離。キーの大きさを 1 として） */
        const val NEIGHBOR_RADIUS = 1.1f
        const val CTRL = KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON
        const val SHIFT = KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON
        /** Tab のキーを払った向き（上から時計回り） */
        val TAB_DIRS = intArrayOf(
            KeyEvent.KEYCODE_DPAD_UP, KeyEvent.KEYCODE_MOVE_END, KeyEvent.KEYCODE_DPAD_RIGHT, KeyEvent.KEYCODE_PAGE_DOWN,
            KeyEvent.KEYCODE_DPAD_DOWN, KeyEvent.KEYCODE_PAGE_UP, KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_MOVE_HOME,
        )
        /** Tab のキーの目印の位置（中心からの向き） */
        val TAB_CORNERS = listOf(
            KeyEvent.KEYCODE_DPAD_UP to (0f to -1f), KeyEvent.KEYCODE_MOVE_END to (1f to -1f),
            KeyEvent.KEYCODE_DPAD_RIGHT to (1f to 0f), KeyEvent.KEYCODE_PAGE_DOWN to (1f to 1f),
            KeyEvent.KEYCODE_DPAD_DOWN to (0f to 1f), KeyEvent.KEYCODE_PAGE_UP to (-1f to 1f),
            KeyEvent.KEYCODE_DPAD_LEFT to (-1f to 0f), KeyEvent.KEYCODE_MOVE_HOME to (-1f to -1f),
        )
        /** 長押しで繰り返さないもの（QWERTY と同じ） */
        val NO_REPEAT = setOf(KeyEvent.KEYCODE_TAB, KeyEvent.KEYCODE_MOVE_HOME, KeyEvent.KEYCODE_MOVE_END)
    }
}
