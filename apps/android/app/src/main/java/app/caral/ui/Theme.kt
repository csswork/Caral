package app.caral.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

/**
 * 设计规范：夜紫 + 奶油，与 macOS 版 Theme.swift 逐项对应（色值相同）。
 * 薰衣草紫只用于「连接 / 选中 / 主操作」；延迟等状态用薄荷 / 蜜桃 / 玫瑰三色；卡片低对比、细描边、几乎无阴影。
 */
@Immutable
data class CaralColors(
    val bg: Color,
    val sidebar: Color,
    val surface: Color,
    val surfaceHover: Color,
    val inset: Color,
    val insetStrong: Color,
    val stroke: Color,
    val strokeStrong: Color,
    val text: Color,
    val text2: Color,
    val text3: Color,
    val accent: Color,
    val accentText: Color,
    val accentSoft: Color,
    val accentLine: Color,
    val onAccent: Color,
    val mint: Color,
    val mintFill: Color,
    val mintSoft: Color,
    val amber: Color,
    val amberSoft: Color,
    val amberFill: Color,
    val red: Color,
    val redSoft: Color,
    val blue: Color,
    val primary: Color,
    val onPrimary: Color,
    val inverse: Color,
    val onInverse: Color,
    val isDark: Boolean,
) {
    fun delayColor(ms: UInt?): Color = when {
        ms == null -> text3
        ms == 0u -> red
        ms < 150u -> mint
        ms < 300u -> amber
        else -> red
    }

    fun delayFill(ms: UInt?): Color = when {
        ms == null -> strokeStrong
        ms == 0u -> red
        ms < 150u -> mintFill
        ms < 300u -> amber
        else -> red
    }
}

private fun c(hex: Long, alpha: Float = 1f) = Color(0xFF000000 or hex).copy(alpha = alpha)

val LightColors = CaralColors(
    bg = c(0xF6F5FA), sidebar = c(0xECEAF4), surface = c(0xFFFFFF), surfaceHover = c(0xFBFAFE),
    inset = c(0xEFEDF6), insetStrong = c(0xE4E1EF),
    stroke = c(0x1A1630, 0.08f), strokeStrong = c(0x1A1630, 0.16f),
    text = c(0x17151F), text2 = c(0x524E62), text3 = c(0x6B677A),
    accent = c(0x7B6CF0), accentText = c(0x5848D4), accentSoft = c(0x7B6CF0, 0.12f), accentLine = c(0x6D5CE8, 0.5f),
    onAccent = c(0xFFFFFF),
    mint = c(0x12775A), mintFill = c(0x2DBE8A), mintSoft = c(0x2DBE8A, 0.13f),
    amber = c(0xA8531A), amberSoft = c(0xF08A4B, 0.14f), amberFill = c(0xF08A4B),
    red = c(0xC0344C), redSoft = c(0xE5486A, 0.12f), blue = c(0x2F6FD6),
    primary = c(0x6D5CE8), onPrimary = c(0xFFFFFF),
    inverse = c(0x1C1A26), onInverse = c(0xF8F7FC),
    isDark = false,
)

val DarkColors = CaralColors(
    bg = c(0x121118), sidebar = c(0x0D0C12), surface = c(0x1A1922), surfaceHover = c(0x201F29),
    inset = c(0x262530), insetStrong = c(0x302F3B),
    stroke = c(0xFFFFFF, 0.07f), strokeStrong = c(0xFFFFFF, 0.14f),
    text = c(0xF3F1FA), text2 = c(0xADA9BC), text3 = c(0x8C889C),
    accent = c(0xA99BFF), accentText = c(0xBDB2FF), accentSoft = c(0xA99BFF, 0.14f), accentLine = c(0xA99BFF, 0.5f),
    onAccent = c(0x17132B),
    mint = c(0x6EE7B7), mintFill = c(0x6EE7B7), mintSoft = c(0x6EE7B7, 0.12f),
    amber = c(0xFFB38A), amberSoft = c(0xFFB38A, 0.12f), amberFill = c(0xFFB38A),
    red = c(0xFF8597), redSoft = c(0xFF8597, 0.13f), blue = c(0x7CB7FF),
    primary = c(0xB4A8FF), onPrimary = c(0x17132B),
    inverse = c(0xF3F1FA), onInverse = c(0x15131C),
    isDark = true,
)

val LocalColors = staticCompositionLocalOf { LightColors }

/** 当前配色：`Theme.colors.accent`。 */
object Theme {
    val colors: CaralColors
        @Composable @ReadOnlyComposable get() = LocalColors.current
}

/** 间距（4pt 网格，与 macOS 版相同）。 */
object Space {
    val xxs = 2.dp
    val xs = 4.dp
    val s = 6.dp
    val m = 8.dp
    val l = 12.dp
    val xl = 16.dp
    val xxl = 24.dp
    val xxxl = 32.dp
    val huge = 48.dp
}

object Radius {
    val tag = 6.dp
    val control = 10.dp
    val card = 16.dp
    val check = 4.dp
}

/** 字号：在 macOS 的基础上整体放大约 15%，适配手机阅读距离。 */
object FontSize {
    val caption = 12.sp
    val footnote = 13.sp
    val body = 15.sp
    val callout = 17.sp
    val title3 = 22.sp
    val title = 28.sp
    val hero = 32.sp
    val display = 30.sp
    val displaySmall = 24.sp
}

object IconSize {
    val xs = 11.dp
    val s = 14.dp
    val m = 16.dp
    val l = 20.dp
    val xl = 28.dp
    val hero = 44.dp
}

object ControlHeight {
    val tag = 22.dp
    val small = 34.dp
    val regular = 40.dp
    val large = 48.dp
}

object RowHeight {
    val compact = 44.dp
    val single = 52.dp
    val double = 64.dp
}

object Type {
    fun title(size: androidx.compose.ui.unit.TextUnit = FontSize.title) = TextStyle(fontSize = size, fontWeight = FontWeight.SemiBold)
    val mono = TextStyle(fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, fontFamily = FontFamily.Monospace)
    fun number(size: androidx.compose.ui.unit.TextUnit = FontSize.display) =
        TextStyle(fontSize = size, fontWeight = FontWeight.SemiBold, fontFeatureSettings = "tnum")
    val label = TextStyle(fontSize = FontSize.footnote, fontWeight = FontWeight.SemiBold)
}

enum class AppearancePref { SYSTEM, LIGHT, DARK }

@Composable
fun CaralTheme(appearance: AppearancePref, content: @Composable () -> Unit) {
    val dark = when (appearance) {
        AppearancePref.SYSTEM -> isSystemInDarkTheme()
        AppearancePref.LIGHT -> false
        AppearancePref.DARK -> true
    }
    val colors = if (dark) DarkColors else LightColors
    // Material 组件（对话框、开关、输入框）跟着同一套色板走
    val scheme = if (dark) {
        darkColorScheme(
            primary = colors.primary, onPrimary = colors.onPrimary, background = colors.bg, onBackground = colors.text,
            surface = colors.surface, onSurface = colors.text, surfaceVariant = colors.inset, onSurfaceVariant = colors.text2,
            outline = colors.strokeStrong, error = colors.red, surfaceContainerHigh = colors.surface,
            surfaceContainerHighest = colors.inset, secondaryContainer = colors.accentSoft,
        )
    } else {
        lightColorScheme(
            primary = colors.primary, onPrimary = colors.onPrimary, background = colors.bg, onBackground = colors.text,
            surface = colors.surface, onSurface = colors.text, surfaceVariant = colors.inset, onSurfaceVariant = colors.text2,
            outline = colors.strokeStrong, error = colors.red, surfaceContainerHigh = colors.surface,
            surfaceContainerHighest = colors.inset, secondaryContainer = colors.accentSoft,
        )
    }
    // 文字默认样式：系统默认字距、按字号比例的行高（Material 默认的 24sp 行高与 0.5sp 字距在小字号下过于松散）
    val base = TextStyle(fontSize = FontSize.body, lineHeight = 1.4.em, letterSpacing = 0.sp, color = colors.text)
    val typography = androidx.compose.material3.Typography(
        bodyLarge = base, bodyMedium = base.copy(fontSize = FontSize.footnote), bodySmall = base.copy(fontSize = FontSize.caption),
        titleLarge = base.copy(fontSize = FontSize.title3, fontWeight = FontWeight.SemiBold),
        titleMedium = base.copy(fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold),
        labelLarge = base.copy(fontSize = FontSize.footnote, fontWeight = FontWeight.Medium),
        headlineSmall = base.copy(fontSize = FontSize.title3, fontWeight = FontWeight.SemiBold),
    )
    CompositionLocalProvider(LocalColors provides colors) {
        MaterialTheme(colorScheme = scheme, typography = typography) {
            androidx.compose.material3.ProvideTextStyle(base, content)
        }
    }
}
