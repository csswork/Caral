package app.caral.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import app.caral.ui.FontSize
import app.caral.ui.L
import app.caral.ui.Localizer
import app.caral.ui.NodeFlag
import app.caral.ui.Radius
import app.caral.ui.Space
import app.caral.ui.Theme
import uniffi.caral_ffi.ProxyGroup

/** 地区代码的显示名（other = 其他，* = 全部）。语言包里没有的国家直接显示代码。 */
fun regionName(code: String): String = when {
    code == "*" -> L("region.all")
    Localizer.has("region.$code") -> L("region.$code")
    else -> code
}

/** 分组里有哪些地区及节点数：节点多的在前，「其他」在最后。 */
fun regionsOf(group: ProxyGroup?): List<Pair<String, Int>> =
    group?.nodes.orEmpty().filter { it.region.isNotEmpty() }.groupingBy { it.region }.eachCount().toList()
        .sortedWith(compareBy({ it.first == "other" }, { -it.second }, { it.first }))

/** 一排国家 / 地区按钮，可横向滚动。[leading] 是排在最前的固定项（代码 → 文字）。 */
@Composable
fun RegionChips(
    leading: List<Pair<String, String>>,
    regions: List<Pair<String, Int>>,
    selected: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onSelect: (String) -> Unit,
) {
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Space.s)) {
        leading.forEach { (code, text) -> Chip(text, null, code == selected, enabled) { onSelect(code) } }
        regions.forEach { (code, n) ->
            val flag = NodeFlag.flagForCountry(code)?.let { "$it " } ?: ""
            Chip(flag + regionName(code), n, code == selected, enabled) { onSelect(code) }
        }
    }
}

/** 胶囊按钮：文字 + 可选的数量，选中为反色块。 */
@Composable
fun Chip(text: String, count: Int?, selected: Boolean, enabled: Boolean = true, onClick: () -> Unit) {
    val c = Theme.colors
    val tint = if (selected) c.onInverse else c.text2
    Row(
        Modifier.clip(RoundedCornerShape(Radius.control)).background(if (selected) c.inverse else c.inset)
            .clickable(enabled = enabled, onClick = onClick).padding(horizontal = Space.l, vertical = Space.s),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        Text(text, fontSize = FontSize.footnote, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium, color = tint, maxLines = 1)
        if (count != null) Text("$count", fontSize = FontSize.caption, color = tint.copy(alpha = 0.6f), maxLines = 1)
    }
}
