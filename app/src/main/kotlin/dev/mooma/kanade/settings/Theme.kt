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
 * 見出しも本文も、行を埋めてから折り返す（行の長さをそろえる Heading は、カードの見出しが幅の途中で折れて見えたのでやめた）
 */
private val PhraseTypography: Typography = Typography().run {
    val phrase = LineBreak.Paragraph.copy(wordBreak = LineBreak.WordBreak.Phrase)
    fun TextStyle.p() = copy(lineBreak = phrase)
    copy(
        displayLarge = displayLarge.p(), displayMedium = displayMedium.p(), displaySmall = displaySmall.p(),
        headlineLarge = headlineLarge.p(), headlineMedium = headlineMedium.p(), headlineSmall = headlineSmall.p(),
        titleLarge = titleLarge.p(), titleMedium = titleMedium.p(), titleSmall = titleSmall.p(),
        bodyLarge = bodyLarge.p(), bodyMedium = bodyMedium.p(), bodySmall = bodySmall.p(),
        labelLarge = labelLarge.p(), labelMedium = labelMedium.p(), labelSmall = labelSmall.p(),
    )
}
