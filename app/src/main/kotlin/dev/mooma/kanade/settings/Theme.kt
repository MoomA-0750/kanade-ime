package dev.mooma.kanade.settings

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Typography
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.LineBreak
import kasane.KasaneShapes
import kasane.kasaneDarkColorScheme
import kasane.kasaneLightColorScheme

/**
 * 設定画面のテーマ。Material 3 Expressive（端末の壁紙の色に合わせる）。
 * Android 12 より前は kasane の控えの色（アイコンの色が種）。角丸は kasane（KasaneShapes）
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun KanadeTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val context = LocalContext.current
    val colors = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        dark -> kasaneDarkColorScheme()
        else -> kasaneLightColorScheme()
    }
    MaterialExpressiveTheme(colorScheme = colors, motionScheme = MotionScheme.expressive(), shapes = KasaneShapes, typography = PhraseTypography, content = content)
}

/**
 * 日本語を文節で折り返す（「ライブ変／換」のように語の途中で切らない。Android 13 以降、日本語のときだけ効く）。
 * 見出し・題は行の長さをそろえ、本文は品質の高い折り返しにする
 */
private val PhraseTypography: Typography = Typography().run {
    val heading = LineBreak.Heading.copy(wordBreak = LineBreak.WordBreak.Phrase)
    val paragraph = LineBreak.Paragraph.copy(wordBreak = LineBreak.WordBreak.Phrase)
    fun TextStyle.h() = copy(lineBreak = heading)
    fun TextStyle.p() = copy(lineBreak = paragraph)
    copy(
        displayLarge = displayLarge.h(), displayMedium = displayMedium.h(), displaySmall = displaySmall.h(),
        headlineLarge = headlineLarge.h(), headlineMedium = headlineMedium.h(), headlineSmall = headlineSmall.h(),
        titleLarge = titleLarge.h(), titleMedium = titleMedium.h(), titleSmall = titleSmall.h(),
        bodyLarge = bodyLarge.p(), bodyMedium = bodyMedium.p(), bodySmall = bodySmall.p(),
        labelLarge = labelLarge.h(), labelMedium = labelMedium.h(), labelSmall = labelSmall.h(),
    )
}
