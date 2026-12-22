package app.caral.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.caral.R

/** 卡片：低对比表面 + 细描边，几乎无阴影。 */
@Composable
fun Card(modifier: Modifier = Modifier, padding: Dp = Space.xl, highlighted: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val c = Theme.colors
    Column(
        modifier
            .clip(RoundedCornerShape(Radius.card))
            .background(if (highlighted) c.accentSoft else c.surface)
            .border(1.dp, if (highlighted) c.accentLine else c.stroke, RoundedCornerShape(Radius.card))
            .padding(padding),
        content = content,
    )
}

@Composable
fun PageHeader(title: String, subtitle: String?, trailing: @Composable RowScope.() -> Unit = {}) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().padding(bottom = Space.xl), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, style = Type.title(), color = c.text)
            if (!subtitle.isNullOrEmpty()) {
                Text(subtitle, fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(top = Space.xs))
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(Space.m), verticalAlignment = Alignment.CenterVertically, content = trailing)
    }
}

@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier, trailing: @Composable RowScope.() -> Unit = {}) {
    Row(modifier.fillMaxWidth().padding(top = Space.xl, bottom = Space.m), verticalAlignment = Alignment.CenterVertically) {
        Text(text, style = Type.label, color = Theme.colors.text2, modifier = Modifier.weight(1f))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.xs), content = trailing)
    }
}

@Composable
fun Tag(text: String, tint: Color = Theme.colors.text2, background: Color = Theme.colors.inset, dot: Boolean = false) {
    Row(
        Modifier.height(ControlHeight.tag).clip(RoundedCornerShape(Radius.tag)).background(background).padding(horizontal = Space.m),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        if (dot) Box(Modifier.size(6.dp).clip(CircleShape).background(tint))
        Text(text, fontSize = FontSize.caption, fontWeight = FontWeight.Medium, color = tint, maxLines = 1)
    }
}

@Composable
fun StatusDot(on: Boolean, size: Dp = 8.dp) {
    val c = Theme.colors
    Box(Modifier.size(size).clip(CircleShape).background(if (on) c.mintFill else c.text3))
}

/** 分段控件：嵌入底色上的选中块用反色（浅色下深底、深色下浅底），与 macOS 版一致。 */
@Composable
fun <T> Segmented(
    options: List<T>,
    selected: T,
    onSelect: (T) -> Unit,
    modifier: Modifier = Modifier,
    label: (T) -> String,
    icon: ((T) -> IconName?)? = null,
    enabled: Boolean = true,
) {
    val c = Theme.colors
    Row(
        modifier.clip(RoundedCornerShape(Radius.control)).background(c.inset).padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        options.forEach { o ->
            val sel = o == selected
            val bg by animateColorAsState(if (sel) c.inverse else Color.Transparent, label = "seg")
            Row(
                Modifier.weight(1f).height(ControlHeight.regular - 6.dp).clip(RoundedCornerShape(Radius.tag)).background(bg)
                    .clickable(enabled = enabled && !sel) { onSelect(o) }.padding(horizontal = Space.s),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
            ) {
                val tint = if (sel) c.onInverse else c.text2
                icon?.invoke(o)?.let {
                    Icon(it, IconSize.s, tint, IconWeight.bold)
                    Spacer(Modifier.width(Space.s))
                }
                Text(label(o), fontSize = FontSize.footnote, fontWeight = if (sel) FontWeight.SemiBold else FontWeight.Medium, color = tint, maxLines = 1)
            }
        }
    }
}

@Composable
fun PrimaryButton(text: String, modifier: Modifier = Modifier, icon: IconName? = null, enabled: Boolean = true, loading: Boolean = false, onClick: () -> Unit) {
    val c = Theme.colors
    Row(
        modifier.height(ControlHeight.regular).clip(RoundedCornerShape(Radius.control))
            .background(if (enabled) c.primary else c.primary.copy(alpha = 0.4f))
            .clickable(enabled = enabled && !loading, onClick = onClick).padding(horizontal = Space.xl),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        if (loading) {
            CircularProgressIndicator(Modifier.size(IconSize.s), color = c.onPrimary, strokeWidth = 2.dp)
            Spacer(Modifier.width(Space.s))
        } else if (icon != null) {
            Icon(icon, IconSize.s, c.onPrimary, IconWeight.bold)
            Spacer(Modifier.width(Space.s))
        }
        Text(text, fontSize = FontSize.footnote, fontWeight = FontWeight.SemiBold, color = c.onPrimary, maxLines = 1)
    }
}

@Composable
fun SecondaryButton(text: String, modifier: Modifier = Modifier, icon: IconName? = null, enabled: Boolean = true, tint: Color = Theme.colors.text, onClick: () -> Unit) {
    val c = Theme.colors
    Row(
        modifier.height(ControlHeight.regular).clip(RoundedCornerShape(Radius.control)).background(c.inset)
            .clickable(enabled = enabled, onClick = onClick).padding(horizontal = Space.l),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        val t = if (enabled) tint else c.text3
        if (icon != null) {
            Icon(icon, IconSize.s, t, IconWeight.bold)
            Spacer(Modifier.width(Space.s))
        }
        Text(text, fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = t, maxLines = 1)
    }
}

@Composable
fun IconAction(icon: IconName, modifier: Modifier = Modifier, tint: Color = Theme.colors.text2, enabled: Boolean = true, loading: Boolean = false, onClick: () -> Unit) {
    Box(
        modifier.size(ControlHeight.regular).clip(RoundedCornerShape(Radius.control)).clickable(enabled = enabled && !loading, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (loading) CircularProgressIndicator(Modifier.size(IconSize.m), color = tint, strokeWidth = 2.dp)
        else Icon(icon, IconSize.m, if (enabled) tint else Theme.colors.text3, IconWeight.bold)
    }
}

/** 输入框：内嵌底色 + 细描边，左侧可带图标。 */
@Composable
fun InputField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    icon: IconName? = null,
    singleLine: Boolean = true,
    onDone: (() -> Unit)? = null,
    textStyle: TextStyle = TextStyle(fontSize = FontSize.body),
    keyboardType: KeyboardType = KeyboardType.Text,
) {
    val c = Theme.colors
    Row(
        modifier.heightIn(min = ControlHeight.large).clip(RoundedCornerShape(Radius.control)).background(c.surface)
            .border(1.dp, c.stroke, RoundedCornerShape(Radius.control)).padding(horizontal = Space.l),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, IconSize.m, c.text3)
            Spacer(Modifier.width(Space.m))
        }
        Box(Modifier.weight(1f).padding(vertical = Space.m)) {
            if (value.isEmpty()) Text(placeholder, fontSize = textStyle.fontSize, color = c.text3, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value, onValueChange, singleLine = singleLine, textStyle = textStyle.copy(color = c.text),
                cursorBrush = SolidColor(c.accent), modifier = Modifier.fillMaxWidth(),
                keyboardOptions = KeyboardOptions(keyboardType = keyboardType, imeAction = if (onDone != null) ImeAction.Done else ImeAction.Default),
                keyboardActions = KeyboardActions(onDone = { onDone?.invoke() }),
            )
        }
    }
}

@Composable
fun ToggleRow(icon: IconName?, title: String, hint: String?, checked: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    val c = Theme.colors
    Row(
        Modifier.fillMaxWidth().clickable(enabled = enabled) { onChange(!checked) }.padding(horizontal = Space.xl, vertical = Space.l),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            IconBadge(icon, c.text2, c.inset)
            Spacer(Modifier.width(Space.l))
        }
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
            if (!hint.isNullOrEmpty()) Text(hint, fontSize = FontSize.footnote, color = c.text3, modifier = Modifier.padding(top = 2.dp))
        }
        Spacer(Modifier.width(Space.l))
        Switch(
            checked = checked, onCheckedChange = onChange, enabled = enabled,
            colors = SwitchDefaults.colors(
                checkedTrackColor = c.primary, checkedThumbColor = c.onPrimary,
                uncheckedTrackColor = c.inset, uncheckedThumbColor = c.text3, uncheckedBorderColor = c.strokeStrong,
            ),
        )
    }
}

@Composable
fun RowDivider(inset: Dp = 0.dp) {
    Box(Modifier.fillMaxWidth().padding(start = inset).height(1.dp).background(Theme.colors.stroke))
}

/** 图标底块：圆形浅底 + 图标（统计卡片、设置项）。 */
@Composable
fun IconBadge(icon: IconName, tint: Color, background: Color, size: Dp = 36.dp) {
    Box(Modifier.size(size).clip(CircleShape).background(background), contentAlignment = Alignment.Center) {
        Icon(icon, IconSize.m, tint, IconWeight.bold)
    }
}

/** 品牌标志：与 macOS 侧栏相同的圆角猫头方块。 */
@Composable
fun LogoMark(size: Dp) {
    Image(painterResource(R.drawable.brand_logo), contentDescription = "Caral", modifier = Modifier.size(size))
}

/** 大数字 + 小单位（Mole 式）。 */
@Composable
fun NumberText(value: String, unit: String?, size: androidx.compose.ui.unit.TextUnit = FontSize.displaySmall, color: Color = Theme.colors.text) {
    Row(verticalAlignment = Alignment.Bottom) {
        Text(value, style = Type.number(size), color = color)
        if (!unit.isNullOrEmpty()) {
            Text(" $unit", fontSize = FontSize.footnote, color = Theme.colors.text3, modifier = Modifier.padding(bottom = 3.dp))
        }
    }
}

/** 统计小卡片：图标底块 + 标签 + 数值。 */
@Composable
fun StatTile(icon: IconName, tint: Color, soft: Color, label: String, value: String, unit: String?, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null) {
    val c = Theme.colors
    Row(
        modifier.clip(RoundedCornerShape(Radius.control + 2.dp)).background(c.inset.copy(alpha = if (c.isDark) 0.55f else 0.6f))
            .let { if (onClick != null) it.clickable(onClick = onClick) else it }.padding(Space.l),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconBadge(icon, tint, soft)
        Spacer(Modifier.width(Space.l))
        Column {
            Text(label, fontSize = FontSize.caption, color = c.text2, maxLines = 1)
            if (value == "—") Text("—", style = Type.number(FontSize.title3), color = c.text) else NumberText(value, unit, FontSize.title3)
        }
    }
}

/** 流量曲线：下载（薰衣草紫）与上传（琥珀）两条线 + 虚线网格。 */
@Composable
fun TrafficChart(down: List<Double>, up: List<Double>, modifier: Modifier = Modifier) {
    val c = Theme.colors
    Canvas(modifier) {
        val n = down.size.coerceAtLeast(2)
        val max = (down + up).maxOrNull()?.coerceAtLeast(16.0 * 1024) ?: (16.0 * 1024)
        val grid = PathEffect.dashPathEffect(floatArrayOf(6f, 8f))
        for (i in 0..3) {
            val y = size.height * i / 3f
            drawLine(c.stroke, Offset(0f, y), Offset(size.width, y), 1.dp.toPx(), pathEffect = if (i == 3) null else grid)
        }
        fun line(values: List<Double>, color: Color) {
            if (values.size < 2) return
            val p = Path()
            values.forEachIndexed { i, v ->
                val x = size.width * i / (n - 1)
                val y = size.height - (v / max * size.height).toFloat()
                if (i == 0) p.moveTo(x, y) else p.lineTo(x, y)
            }
            drawPath(p, color, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        line(up, c.amberFill)
        line(down, c.accent)
    }
}

/** 延迟指示：颜色随延迟变化（薄荷 / 蜜桃 / 玫瑰）。 */
@Composable
fun DelayText(ms: UInt?, testing: Boolean) {
    val c = Theme.colors
    if (testing) {
        CircularProgressIndicator(Modifier.size(IconSize.s), color = c.accent, strokeWidth = 2.dp)
    } else {
        Text(Fmt.delay(ms), fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = c.delayColor(ms), style = Type.mono)
    }
}

/** 底部提示条（错误或结果），点击关闭。 */
@Composable
fun MessageBanner(text: String, onDismiss: () -> Unit, modifier: Modifier = Modifier, action: Pair<String, () -> Unit>? = null) {
    val c = Theme.colors
    Row(
        modifier.clip(RoundedCornerShape(Radius.card)).background(c.inverse).clickable(onClick = onDismiss)
            .padding(horizontal = Space.xl, vertical = Space.l),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, fontSize = FontSize.footnote, color = c.onInverse, modifier = Modifier.weight(1f))
        Spacer(Modifier.width(Space.m))
        if (action != null) {
            Text(
                action.first, fontSize = FontSize.footnote, fontWeight = FontWeight.Bold, color = c.onInverse,
                modifier = Modifier.clip(RoundedCornerShape(Radius.tag)).clickable(onClick = action.second).padding(horizontal = Space.m, vertical = Space.s),
            )
        }
        Icon(IconName.CLOSE, IconSize.s, c.onInverse.copy(alpha = 0.7f), IconWeight.bold)
    }
}

/** 空状态：居中图标 + 说明。 */
@Composable
fun EmptyState(icon: IconName, text: String, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().padding(vertical = Space.huge), horizontalAlignment = Alignment.CenterHorizontally) {
        Icon(icon, IconSize.xl, Theme.colors.text3)
        Spacer(Modifier.height(Space.l))
        Text(text, fontSize = FontSize.footnote, color = Theme.colors.text2, modifier = Modifier.padding(horizontal = Space.xxl))
    }
}

/** 文字按钮（卡片右上角的小操作）。 */
@Composable
fun LinkButton(text: String, color: Color = Theme.colors.accentText, onClick: () -> Unit) {
    Text(
        text, fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = color,
        modifier = Modifier.clip(RoundedCornerShape(Radius.tag)).clickable(onClick = onClick).padding(horizontal = Space.s, vertical = Space.xs),
    )
}

/** 字母头像（订阅卡片）：按名称挑一个固定的底色。 */
@Composable
fun LetterAvatar(name: String, size: Dp = 44.dp) {
    val palette = listOf(0xFF6D5CE8, 0xFF2DBE8A, 0xFFF08A4B, 0xFF2F6FD6, 0xFFE5486A, 0xFF9D7CF0)
    val color = Color(palette[(name.hashCode() and 0x7fffffff) % palette.size])
    Box(
        Modifier.size(size).clip(RoundedCornerShape(Radius.control + 2.dp)).background(color.copy(alpha = 0.85f)),
        contentAlignment = Alignment.Center,
    ) {
        Text(name.trim().take(1).uppercase(), fontSize = FontSize.callout, fontWeight = FontWeight.Bold, color = Color.White)
    }
}

/** 无点击波纹的可点击（用于整卡点击）。 */
fun Modifier.plainClickable(enabled: Boolean = true, onClick: () -> Unit): Modifier =
    this.clickable(interactionSource = MutableInteractionSource(), indication = null, enabled = enabled, onClick = onClick)

val ScreenPadding = PaddingValues(start = Space.xl, end = Space.xl, top = Space.xl, bottom = Space.huge)

@Suppress("unused")
private val unusedBorder = BorderStroke(1.dp, Color.Transparent)
