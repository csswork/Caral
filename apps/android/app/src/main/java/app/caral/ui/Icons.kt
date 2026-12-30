package app.caral.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp

/**
 * 界面图标：24×24 网格、1.5 描边、圆头圆角。路径数据由 macOS 版 Icons.swift 原样转换而来
 * （改动图标时两边一起改）。
 */
enum class IconName { POWER, GLOBE, LAYERS, SLIDERS, ARROW_DOWN, ARROW_UP, ARROW_RIGHT, SPLIT, MONITOR, ROUTE, CHIP, CHEVRON_RIGHT, CHECK, CHECK_CIRCLE, CIRCLE, GAUGE, SEARCH, LINK, CLIPBOARD, REFRESH, MORE, SERVER, CLOCK, SYNC, DRIVE, DOWNLOAD, INFO, CLOSE, TERMINAL, FOLDER, HASH, WIFI, BOLT, SHIELD, SHIELD_CHECK, KEY, TRASH, LOCK, MENUBAR, WINDOW, SUN, MOON, CONTRAST, PLUS, ACTIVITY, SIGNAL, LIST_ROWS, GRID, FILTER, SPARKLES, EYE, EYE_OFF, SEND, FILE, IMAGE }

private class IconPart(val d: String, val fill: Boolean = false)

private fun p(d: String, fill: Boolean = false) = IconPart(d, fill)

private fun circle(cx: Number, cy: Number, r: Number, fill: Boolean = false): IconPart {
    val x = cx.toDouble(); val y = cy.toDouble(); val rr = r.toDouble()
    return IconPart("M${x - rr} ${y}a$rr $rr 0 1 0 ${rr * 2} 0a$rr $rr 0 1 0 ${-rr * 2} 0z", fill)
}

private fun rrect(x: Number, y: Number, w: Number, h: Number, r: Number): IconPart {
    val xx = x.toDouble(); val yy = y.toDouble(); val ww = w.toDouble(); val hh = h.toDouble(); val rr = r.toDouble()
    return IconPart(
        "M${xx + rr} ${yy}h${ww - 2 * rr}a$rr $rr 0 0 1 $rr ${rr}v${hh - 2 * rr}a$rr $rr 0 0 1 ${-rr} ${rr}" +
            "h${-(ww - 2 * rr)}a$rr $rr 0 0 1 ${-rr} ${-rr}v${-(hh - 2 * rr)}a$rr $rr 0 0 1 $rr ${-rr}z"
    )
}

private fun parts(name: IconName): List<IconPart> = when (name) {
        IconName.POWER -> listOf(p("M12 3.5V12"), p("M6.41 8A7.5 7.5 0 1 0 17.59 8"))
        IconName.GLOBE -> listOf(circle(12, 12, 8.75), p("M3.5 12h17"), p("M12 3.25c2.4 2.4 3.6 5.3 3.6 8.75s-1.2 6.35-3.6 8.75c-2.4-2.4-3.6-5.3-3.6-8.75S9.6 5.65 12 3.25z"))
        IconName.LAYERS -> listOf(p("M12 3.75 3.75 8 12 12.25 20.25 8z"), p("M3.75 12 12 16.25 20.25 12"), p("M3.75 16 12 20.25 20.25 16"))
        IconName.SLIDERS -> listOf(p("M4 7.5h8.5"), p("M18.5 7.5H20"), circle(15.5, 7.5, 2.25), p("M4 16.5h1.5"), p("M11.5 16.5H20"), circle(8.5, 16.5, 2.25))
        IconName.ARROW_DOWN -> listOf(p("M12 4.5v15"), p("M6.5 14 12 19.5 17.5 14"))
        IconName.ARROW_UP -> listOf(p("M12 19.5v-15"), p("M6.5 10 12 4.5 17.5 10"))
        IconName.ARROW_RIGHT -> listOf(p("M4.5 12h15"), p("M14 6.5 19.5 12 14 17.5"))
        IconName.SPLIT -> listOf(p("M12 20.5V13L6.5 7.5"), p("M12 13l5.5-5.5"), p("M6.5 11.5v-4h4"), p("M17.5 11.5v-4h-4"))
        IconName.MONITOR -> listOf(rrect(3, 4.5, 18, 12, 2.5), p("M9 20h6"), p("M12 16.5V20"))
        IconName.ROUTE -> listOf(circle(6, 6, 2.25), circle(18, 6, 2.25), circle(12, 18, 2.25), p("M8.25 6h7.5"), p("M7 8l4 8"), p("M17 8l-4 8"))
        IconName.CHIP -> listOf(rrect(6, 6, 12, 12, 2.5), rrect(9.5, 9.5, 5, 5, 1), p("M10 3v3M14 3v3M10 18v3M14 18v3M3 10h3M3 14h3M18 10h3M18 14h3"))
        IconName.CHEVRON_RIGHT -> listOf(p("M9.5 6l6 6-6 6"))
        IconName.CHECK -> listOf(p("M5.5 12.5l4 4 9-9"))
        IconName.CHECK_CIRCLE -> listOf(circle(12, 12, 8.75), p("M8.5 12.25l2.4 2.4 4.6-4.9"))
        IconName.CIRCLE -> listOf(circle(12, 12, 8.75))
        IconName.GAUGE -> listOf(p("M4.5 17.5A8.5 8.5 0 1 1 19.5 17.5"), p("M12 13.5l3.75-3.75"), circle(12, 13.5, 1.4, fill = true))
        IconName.SEARCH -> listOf(circle(10.75, 10.75, 6.5), p("M15.5 15.5 20 20"))
        IconName.LINK -> listOf(p("M10 13.5a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1"), p("M14 10.5a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"))
        IconName.CLIPBOARD -> listOf(p("M9 4.75H7.5a2 2 0 0 0-2 2v12.5a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V6.75a2 2 0 0 0-2-2H15"), rrect(9, 3, 6, 3.5, 1.25))
        IconName.REFRESH -> listOf(p("M19.5 12A7.5 7.5 0 1 1 17.3 6.7"), p("M18 3v4h-4"))
        IconName.MORE -> listOf(circle(6, 12, 1.5, fill = true), circle(12, 12, 1.5, fill = true), circle(18, 12, 1.5, fill = true))
        IconName.SERVER -> listOf(rrect(3.5, 4, 17, 6.5, 2), rrect(3.5, 13.5, 17, 6.5, 2), circle(7.5, 7.25, 1, fill = true), circle(7.5, 16.75, 1, fill = true))
        IconName.CLOCK -> listOf(circle(12, 12, 8.75), p("M12 7.5V12l3 2"))
        IconName.SYNC -> listOf(p("M4.6 10.8A7.5 7.5 0 0 1 17.9 7.4"), p("M18.25 3.5v4h-4"), p("M19.4 13.2A7.5 7.5 0 0 1 6.1 16.6"), p("M5.75 20.5v-4h4"))
        IconName.DRIVE -> listOf(p("M3.75 13.5l2.4-6.6A2 2 0 0 1 8.03 5.5h7.94a2 2 0 0 1 1.88 1.4l2.4 6.6"), rrect(3.5, 13.5, 17, 6, 2), circle(16.5, 16.5, 1, fill = true))
        IconName.DOWNLOAD -> listOf(p("M12 4v11"), p("M7.5 10.5 12 15l4.5-4.5"), p("M4.5 15.5V18a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-2.5"))
        IconName.INFO -> listOf(circle(12, 12, 8.75), p("M12 11v5"), circle(12, 7.9, 1.1, fill = true))
        IconName.CLOSE -> listOf(p("M6.5 6.5l11 11"), p("M17.5 6.5l-11 11"))
        IconName.TERMINAL -> listOf(rrect(3, 4.5, 18, 15, 2.5), p("M7.5 9.5 10 12l-2.5 2.5"), p("M12.5 15h4"))
        IconName.FOLDER -> listOf(p("M3.5 7.5a2 2 0 0 1 2-2h3.55a2 2 0 0 1 1.45.62l1.25 1.38h6.75a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"))
        IconName.HASH -> listOf(p("M10 4 8 20"), p("M16 4l-2 16"), p("M4.5 9h15.5"), p("M4 15h15.5"))
        IconName.WIFI -> listOf(p("M3 9.5a12.7 12.7 0 0 1 18 0"), p("M6 12.75a8.5 8.5 0 0 1 12 0"), p("M9 15.9a4.25 4.25 0 0 1 6 0"), circle(12, 19, 1.2, fill = true))
        IconName.BOLT -> listOf(p("M13 3 5 13.5h6.5L11 21l8-10.5h-6.5z"))
        IconName.SHIELD -> listOf(p("M12 3.5 5 6.25v5.25c0 4.3 2.9 7.6 7 9 4.1-1.4 7-4.7 7-9V6.25z"))
        IconName.SHIELD_CHECK -> listOf(p("M12 3.5 5 6.25v5.25c0 4.3 2.9 7.6 7 9 4.1-1.4 7-4.7 7-9V6.25z"), p("M9 12.1l2.1 2.1L15 10.3"))
        IconName.KEY -> listOf(circle(8, 15.5, 4), p("M10.85 12.65 19 4.5"), p("M16 7.5l2.5 2.5"), p("M13.75 9.75l1.75 1.75"))
        IconName.TRASH -> listOf(p("M4.5 7h15"), p("M9.5 7V5.25c0-.97.78-1.75 1.75-1.75h1.5c.97 0 1.75.78 1.75 1.75V7"), p("M6.5 7l.8 11.15A2 2 0 0 0 9.3 20h5.4a2 2 0 0 0 2-1.85L17.5 7"), p("M10 11v5"), p("M14 11v5"))
        IconName.EYE -> listOf(p("M2.75 12S6 5.75 12 5.75 21.25 12 21.25 12 18 18.25 12 18.25 2.75 12 2.75 12z"), circle(12, 12, 3))
        IconName.EYE_OFF -> listOf(p("M9.9 6.05A9.6 9.6 0 0 1 12 5.75c6 0 9.25 6.25 9.25 6.25a16 16 0 0 1-2.6 3.35"), p("M14.1 14.2A3 3 0 0 1 9.8 9.9"), p("M6.6 7.6C4.15 9.3 2.75 12 2.75 12S6 18.25 12 18.25c1.95 0 3.6-.65 4.95-1.55"), p("M3.5 3.5l17 17"))
        IconName.LOCK -> listOf(p("M7.5 10.5V8a4.5 4.5 0 0 1 9 0v2.5"), rrect(4.5, 10.5, 15, 10, 2.5), p("M12 14.5v2"))
        IconName.MENUBAR -> listOf(rrect(3, 4.5, 18, 15, 2.5), p("M3 8.5h18"), rrect(13, 11, 5, 5, 1.25))
        IconName.WINDOW -> listOf(rrect(3, 4.5, 18, 15, 2.5), p("M3 8.75h18"), circle(6, 6.6, 0.8, fill = true), circle(8.5, 6.6, 0.8, fill = true))
        IconName.SUN -> listOf(circle(12, 12, 3.75), p("M12 3v1.75M12 19.25V21M3 12h1.75M19.25 12H21M5.64 5.64l1.24 1.24M17.12 17.12l1.24 1.24M5.64 18.36l1.24-1.24M17.12 6.88l1.24-1.24"))
        IconName.MOON -> listOf(p("M19.5 14.6A8 8 0 0 1 9.4 4.5a8 8 0 1 0 10.1 10.1z"))
        IconName.CONTRAST -> listOf(circle(12, 12, 8.75), p("M12 3.25a8.75 8.75 0 0 1 0 17.5z", fill = true))
        IconName.SEND -> listOf(p("M20.25 3.75 10.5 13.5"), p("M20.25 3.75 14.25 20.25 10.5 13.5 3.75 9.75z"))
        IconName.FILE -> listOf(p("M13.5 3.5H7.5a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V8.5z"), p("M13.5 3.5v5h5"))
        IconName.IMAGE -> listOf(rrect(3.5, 4.5, 17, 15, 2.5), circle(8.75, 9.5, 1.5), p("M4 17l4.5-4 3.5 3 3-2.5 5 4"))
        IconName.PLUS -> listOf(p("M12 5v14"), p("M5 12h14"))
        IconName.ACTIVITY -> listOf(p("M3.5 12h3.25l2.5-6 5.5 12 2.5-6h3.25"))
        IconName.LIST_ROWS -> listOf(circle(5, 6.5, 1.25, fill = true), circle(5, 12, 1.25, fill = true), circle(5, 17.5, 1.25, fill = true), p("M9 6.5h11M9 12h11M9 17.5h11"))
        IconName.GRID -> listOf(rrect(4, 4, 7, 7, 2), rrect(13, 4, 7, 7, 2), rrect(4, 13, 7, 7, 2), rrect(13, 13, 7, 7, 2))
        IconName.SPARKLES -> listOf(p("M11 4.5l1.55 4.45 4.45 1.55-4.45 1.55L11 16.5l-1.55-4.45L5 10.5l4.45-1.55z"), p("M17.5 14.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z"))
        IconName.FILTER -> listOf(p("M4.5 5.5a1 1 0 0 1 .8-1.6h13.4a1 1 0 0 1 .8 1.6L14 12.5v5.2a1 1 0 0 1-.55.9l-2.5 1.25A.6.6 0 0 1 10 19.3v-6.8z"))
        IconName.SIGNAL -> listOf(p("M5 19v-3"), p("M10 19v-6.5"), p("M15 19V9"), p("M20 19V5"))
}

private val cache = HashMap<IconName, List<Pair<Path, Boolean>>>()

private fun paths(name: IconName): List<Pair<Path, Boolean>> = cache.getOrPut(name) {
    parts(name).map { PathParser().parsePathString(it.d).toPath() to it.fill }
}

/** 线宽（24 网格下的数值），与 macOS 版 IconWeight 相同。 */
object IconWeight {
    const val regular = 1.5f
    const val bold = 1.8f
    const val heavy = 2.4f
}

/** 矢量图标。尺寸与线宽和 macOS 版一样统一放大 15%、加粗 30%，避免显得细小。 */
@Composable
fun Icon(name: IconName, size: Dp = IconSize.l, color: Color = Theme.colors.text, weight: Float = IconWeight.regular, modifier: Modifier = Modifier) {
    val list = paths(name)
    Canvas(modifier.size(size * 1.15f)) {
        val s = this.size.width / 24f
        scale(s, s, pivot = androidx.compose.ui.geometry.Offset.Zero) {
            for ((path, fill) in list) {
                if (fill) drawPath(path, color, style = Fill)
                else drawPath(path, color, style = Stroke(width = weight * 1.3f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
    }
}
