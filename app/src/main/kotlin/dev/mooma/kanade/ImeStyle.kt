package dev.mooma.kanade

import android.animation.ValueAnimator
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.dynamicanimation.animation.DynamicAnimation
import androidx.dynamicanimation.animation.FloatValueHolder
import androidx.dynamicanimation.animation.SpringAnimation
import androidx.dynamicanimation.animation.SpringForce

/** 画面キーボード・パネル・浮く窓（素の View）で共通に使う角丸・幕・押した反応（docs/m3e-audit.md の V1〜V10） */
object ImeStyle {
    /** キーと小さな窓の角（dp） */
    const val KEY_RADIUS_DP = 10f
    /** カード・メニュー・浮く窓の角（dp） */
    const val SURFACE_RADIUS_DP = 16f
    /** 中央に重ねる欄（名前の入力）の角（dp） */
    const val DIALOG_RADIUS_DP = 28f
    /** 錠剤形（高さの半分より大きければよい。px） */
    const val PILL_PX = 10_000f
    /** パネルの上に重ねる幕（黒 32%） */
    const val SCRIM = 0x52000000

    fun rounded(color: Int, radiusPx: Float) = GradientDrawable().apply {
        cornerRadius = radiusPx
        setColor(color)
    }

    /** 塗り [color] の面で、押すと波紋が出る */
    fun pressable(palette: KeyboardPalette, color: Int, radiusPx: Float) = RippleDrawable(
        ColorStateList.valueOf(palette.pressed), rounded(color, radiusPx), rounded(Color.WHITE, radiusPx),
    )

    /** 地を塗らず、波紋だけ（foreground にも使う） */
    fun ripple(palette: KeyboardPalette, radiusPx: Float) = RippleDrawable(
        ColorStateList.valueOf(palette.pressed), null, rounded(Color.WHITE, radiusPx),
    )

    /** 影の代わりに、浮く面の境目を示す 1dp の線 */
    fun outline(palette: KeyboardPalette, radiusPx: Float, density: Float) = rounded(Color.TRANSPARENT, radiusPx).apply {
        setStroke(maxOf(1, density.toInt()), palette.outline)
    }

    /** 押したら手応えを返してから [action] */
    fun View.onTap(action: () -> Unit) = setOnClickListener {
        performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        action()
    }
}

/**
 * 押したキーがピル型に変わる動き（0: ふつうの角、1: ピル型）。ばねは Material 3 Expressive の速い空間の動き（硬さ 800・減衰 0.6）。
 * 端末の「アニメーションを削除」では、すぐその形にする
 */
class PressShape<K>(private val onFrame: () -> Unit) {
    private val values = HashMap<K, Float>()
    private val springs = HashMap<K, SpringAnimation>()

    operator fun get(key: K): Float = values[key] ?: 0f

    private fun set(key: K, value: Float) {
        if (value == 0f) values.remove(key) else values[key] = value
    }

    fun animate(key: K, pressed: Boolean) {
        val to = if (pressed) 1f else 0f
        val running = springs[key]
        if (running == null && get(key) == to) return
        if (!ValueAnimator.areAnimatorsEnabled()) {
            running?.cancel()
            springs.remove(key)
            set(key, to)
            onFrame()
            return
        }
        val spring = running ?: SpringAnimation(FloatValueHolder(get(key))).also { a ->
            a.spring = SpringForce(to).setStiffness(STIFFNESS).setDampingRatio(DAMPING)
            a.minimumVisibleChange = DynamicAnimation.MIN_VISIBLE_CHANGE_SCALE
            a.addUpdateListener { _, value, _ ->
                set(key, value)
                onFrame()
            }
            a.addEndListener { _, canceled, value, _ ->
                if (!canceled) {
                    springs.remove(key)
                    set(key, value)
                    onFrame()
                }
            }
            springs[key] = a
        }
        spring.animateToFinalPosition(to)
    }

    fun clear() {
        springs.values.toList().forEach { it.cancel() }
        springs.clear()
        values.clear()
    }

    private companion object {
        const val STIFFNESS = 800f
        const val DAMPING = 0.6f
    }
}
