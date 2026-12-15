package app.caral.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.caral.AppModel
import app.caral.ui.DelayText
import app.caral.ui.Fmt
import app.caral.ui.FontSize
import app.caral.ui.Icon
import app.caral.ui.IconAction
import app.caral.ui.IconBadge
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.InputField
import app.caral.ui.L
import app.caral.ui.LinkButton
import app.caral.ui.NodeFlag
import app.caral.ui.PrimaryButton
import app.caral.ui.Radius
import app.caral.ui.RowDivider
import app.caral.ui.SecondaryButton
import app.caral.ui.Space
import app.caral.ui.Tag
import app.caral.ui.Theme
import app.caral.ui.ToggleRow
import uniffi.caral_ffi.SmartGroupInfo
import uniffi.caral_ffi.SpeedNodeInfo
import uniffi.caral_ffi.SpeedReportInfo
import uniffi.caral_ffi.SpeedStage
import uniffi.caral_ffi.SwitchReason
import kotlin.math.roundToInt

/** 节点页的「智能选路」标签：总开关、找最快节点、候选对比与参数（对应 macOS 版 SmartRoutingView.swift）。 */
@Composable
fun SmartRoutingPane() {
    val m = AppModel
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(Space.l)) {
        Panel {
            ToggleRow(
                IconName.ROUTE, L("smart.title"), if (m.smart.enabled) L("smart.on_hint") else L("smart.off_hint"),
                m.smart.enabled, enabled = !m.savingSmart,
            ) { on -> m.saveSmart(m.smart.copy(enabled = on)) }
            if (m.smart.enabled) {
                RowDivider()
                ToggleRow(IconName.BOLT, L("smart.auto_best"), L("smart.auto_best_hint"), m.smart.autoBest, enabled = !m.savingSmart) { on ->
                    m.saveSmart(m.smart.copy(autoBest = on))
                }
                if (m.smart.autoBest) {
                    RowDivider()
                    ToggleRow(IconName.WIFI, L("smart.remember"), L("smart.remember_hint"), m.smart.remember, enabled = !m.savingSmart) { on ->
                        m.saveSmart(m.smart.copy(remember = on))
                    }
                    if (m.smart.remember && m.smartStatus.networks > 0u) {
                        Row(Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.l), verticalAlignment = Alignment.CenterVertically) {
                            Text(L("smart.remembered", m.smartStatus.networks), fontSize = FontSize.footnote, color = Theme.colors.text2, modifier = Modifier.weight(1f))
                            LinkButton(L("smart.clear")) { m.clearNetworkMemory() }
                        }
                    }
                }
                RowDivider()
                ToggleRow(IconName.SHIELD_CHECK, L("smart.failover"), L("smart.failover_hint"), m.smart.failover, enabled = !m.savingSmart) { on ->
                    m.saveSmart(m.smart.copy(failover = on))
                }
                RowDivider()
                ToggleRow(IconName.LAYERS, L("smart.parallel"), L("smart.parallel_hint"), m.smart.parallel, enabled = !m.savingSmart) { on ->
                    m.saveSmart(m.smart.copy(parallel = on))
                }
                if (m.smart.parallel) ParallelSites()
            }
        }
        CurrentCard()
        Finder()
        m.speedReports.firstOrNull()?.let { ResultCard(it) }
        if (m.smart.enabled) EventsCard()
        Panel {
            SpeedUrlRow()
        }
        Spacer(Modifier.height(Space.xxl))
    }
}

@Composable
private fun Panel(content: @Composable () -> Unit) {
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.card)).background(Theme.colors.surface)) { content() }
}

/** 可能用得上多节点并行的下载网站，点一下添加 */
private val suggestedSites = listOf("githubusercontent.com", "dl.google.com", "gvt1.com", "steamcontent.com", "hf.co")

/** 多节点并行用于哪些网站。 */
@Composable
private fun ParallelSites() {
    val c = Theme.colors
    val m = AppModel
    val sites = m.smart.parallelSites
    var text by remember(sites) { mutableStateOf("") }
    val add = { site: String -> if (site.isNotBlank()) m.saveSmart(m.smart.copy(parallelSites = sites + site.trim())) }
    Column(Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.xl), verticalArrangement = Arrangement.spacedBy(Space.m)) {
        Text(L("smart.parallel_sites"), fontSize = FontSize.footnote, color = c.text2)
        if (sites.isEmpty()) Text(L("smart.parallel_empty"), fontSize = FontSize.footnote, color = c.text3)
        sites.forEach { s ->
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.control)).background(c.inset).padding(start = Space.l),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(s, fontSize = FontSize.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                IconAction(IconName.CLOSE, enabled = !m.savingSmart) { m.saveSmart(m.smart.copy(parallelSites = sites - s)) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            InputField(text, { text = it }, L("smart.parallel_placeholder"), Modifier.weight(1f), onDone = { add(text) })
            SecondaryButton(L("common.add"), enabled = text.isNotBlank() && !m.savingSmart) { add(text) }
        }
        val more = suggestedSites - sites.toSet()
        if (more.isNotEmpty()) {
            Text(L("smart.parallel_suggest"), fontSize = FontSize.footnote, color = c.text2)
            Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Space.s)) {
                more.forEach { s -> Chip("+ $s", null, false, enabled = !m.savingSmart) { add(s) } }
            }
        }
        if (m.smartStatus.parallel.isNotEmpty()) {
            Text(L("smart.parallel_nodes", m.smartStatus.parallel.joinToString(" · ") { NodeFlag.displayName(it) }), fontSize = FontSize.footnote, color = c.accentText)
        }
    }
}

/** 当前节点：选分组、自动或固定、自动选择的范围，以及 24 小时时间线。 */
@Composable
private fun CurrentCard() {
    val c = Theme.colors
    val m = AppModel
    val group = m.currentGroup
    val leaf = m.leafGroup(group)
    val policy = m.smartGroup(group)
    Panel {
        Column(Modifier.padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.m)) {
            if (m.selectableGroups.size > 1) {
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Space.s)) {
                    m.selectableGroups.forEach { g -> Chip(g.name, null, g.name == group?.name, enabled = !m.findingFastest) { m.selectedGroup = g.name } }
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) {
                    val now = leaf?.now.orEmpty()
                    if (now.isNotEmpty()) NodeName(now, strong = true) else Text(L("smart.current"), fontSize = FontSize.body, color = c.text3)
                }
                SmartTag(policy)
            }
        }
        val regions = regionsOf(leaf)
        if (m.autoBest && leaf != null && policy != null && regions.isNotEmpty()) {
            RowDivider()
            ToggleRow(null, L("smart.group_auto"), L("smart.group_auto_hint"), !policy.pinned) { on -> m.setGroupPolicy(leaf.name, !on, policy.region) }
            if (!policy.pinned && regions.size > 1) {
                Column(Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.l), verticalArrangement = Arrangement.spacedBy(Space.m)) {
                    Text(L("smart.auto_range"), fontSize = FontSize.footnote, color = c.text2)
                    RegionChips(listOf("" to L("region.current"), "*" to L("region.all")), regions, policy.region) { m.setGroupPolicy(leaf.name, false, it) }
                }
            }
        }
        if (m.smart.enabled) {
            RowDivider()
            Timeline()
        }
    }
}

/** 「自动 / 已固定 / 临时使用」角标。 */
@Composable
fun SmartTag(policy: SmartGroupInfo?) {
    val c = Theme.colors
    val m = AppModel
    if (policy == null || !m.smart.enabled) return
    if (policy.temporary && (policy.pinned || !m.smart.autoBest)) Tag(L("smart.tag_temporary"), c.amber, c.amberSoft)
    else if (m.autoBest) if (policy.pinned) Tag(L("smart.tag_pinned")) else Tag(L("smart.tag_auto"), c.accentText, c.accentSoft)
}

/** 最近 24 小时主分组用过的节点：颜色深浅区分相邻的节点，故障或变慢时换上的用琥珀色。 */
@Composable
private fun Timeline() {
    val c = Theme.colors
    val st = AppModel.smartStatus
    Column(Modifier.padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.s)) {
        Row {
            Text(L("smart.timeline"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.weight(1f))
            if (st.timeline.isNotEmpty()) Text(if (st.rescued > 0u) L("smart.rescued", st.rescued) else L("smart.rescued_none"), fontSize = FontSize.footnote, color = c.text3)
        }
        if (st.timeline.isEmpty()) {
            Text(L("smart.timeline_empty"), fontSize = FontSize.footnote, color = c.text3)
            return@Column
        }
        val nodes = st.timeline.map { it.node }.distinct()
        Canvas(Modifier.fillMaxWidth().height(18.dp).clip(RoundedCornerShape(4.dp)).background(c.inset)) {
            val now = System.currentTimeMillis() / 1000
            val from = now - 86_400
            st.timeline.forEachIndexed { i, s ->
                val end = if (i == st.timeline.lastIndex && AppModel.connected) now else s.end
                val x = size.width * ((s.start - from) / 86_400f).coerceIn(0f, 1f)
                val w = (size.width * ((end - s.start) / 86_400f)).coerceAtLeast(2.dp.toPx())
                val color = if (s.rescued) c.amberFill else c.accent.copy(alpha = if (nodes.indexOf(s.node) % 2 == 0) 1f else 0.5f)
                drawRect(color, Offset(x.coerceAtMost(size.width - w), 0f), Size(w, size.height))
            }
        }
        Row {
            Text("-24h", fontSize = FontSize.caption, color = c.text3, modifier = Modifier.weight(1f))
            if (st.timeline.any { it.rescued }) {
                Text("■ ", fontSize = FontSize.caption, color = c.amberFill)
                Text(L("smart.timeline_rescued"), fontSize = FontSize.caption, color = c.text3)
                Spacer(Modifier.weight(1f))
            }
            Text(L("smart.timeline_now"), fontSize = FontSize.caption, color = c.text3)
        }
    }
}

@Composable
private fun EventsCard() {
    val c = Theme.colors
    val m = AppModel
    Panel {
        Column(Modifier.padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.l)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(L("smart.events"), fontSize = FontSize.body, fontWeight = FontWeight.SemiBold, color = c.text, modifier = Modifier.weight(1f))
                if (m.smartStatus.events.isNotEmpty()) LinkButton(L("smart.clear")) { m.clearSmartLog() }
            }
            if (m.smartStatus.events.isEmpty()) Text(L("smart.events_empty"), fontSize = FontSize.footnote, color = c.text3)
            m.smartStatus.events.take(20).forEach { e ->
                val (icon, tint) = when (e.reason) {
                    SwitchReason.FAILED, SwitchReason.SLOW -> IconName.BOLT to c.amber
                    SwitchReason.RECOVERED -> IconName.CHECK_CIRCLE to c.mint
                    else -> IconName.ROUTE to c.accentText
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.l)) {
                    Icon(icon, IconSize.m, tint)
                    Column(Modifier.weight(1f)) {
                        Text(
                            "${NodeFlag.displayName(e.fromNode)} → ${NodeFlag.displayName(e.toNode)}",
                            fontSize = FontSize.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                        Text("${reasonText(e.reason)} · ${e.group} · ${Fmt.relative(e.at)}", fontSize = FontSize.footnote, color = c.text3, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

private fun reasonText(r: SwitchReason) = L(
    when (r) {
        SwitchReason.FAILED -> "smart.reason_failed"
        SwitchReason.SLOW -> "smart.reason_slow"
        SwitchReason.FASTER -> "smart.reason_faster"
        SwitchReason.RECOVERED -> "smart.reason_recovered"
        SwitchReason.REMEMBERED -> "smart.reason_remembered"
        SwitchReason.REGION -> "smart.reason_region"
        SwitchReason.MANUAL -> "smart.reason_manual"
    },
)

@Composable
private fun Finder() {
    val c = Theme.colors
    val m = AppModel
    val group = m.currentGroup
    val regions = regionsOf(m.leafGroup(group))
    // 指定的国家在这个分组里没有时，回到当前地区
    val region = m.smartRegion.takeIf { r -> r == "*" || regions.any { it.first == r } } ?: ""
    Panel {
        Column(Modifier.padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.m)) {
            Text(L("smart.find_title"), fontSize = FontSize.body, fontWeight = FontWeight.SemiBold, color = c.text)
            if (regions.size > 1) {
                Text(L("smart.region"), fontSize = FontSize.footnote, color = c.text2)
                RegionChips(listOf("" to L("region.current"), "*" to L("region.all")), regions, region, enabled = !m.findingFastest) { m.smartRegion = it }
            }
            Text(L("smart.find_hint"), fontSize = FontSize.footnote, color = c.text3)
            if (m.findingFastest) {
                val p = m.speedProgress
                val done = p?.done?.toInt() ?: 0
                val total = p?.total?.toInt() ?: 0
                Bar(if (total == 0) 0f else done.toFloat() / total, Modifier.fillMaxWidth())
                Text(
                    when (p?.stage) {
                        SpeedStage.SCREENING -> L("smart.screening", done, total)
                        SpeedStage.DOWNLOADING -> L("smart.downloading", done + 1, total, NodeFlag.displayName(p.node))
                        else -> L("nodes.testing")
                    },
                    fontSize = FontSize.footnote, color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
                SecondaryButton(L("common.cancel"), Modifier.fillMaxWidth()) { m.cancelFindFastest() }
            } else {
                PrimaryButton(L("smart.find"), Modifier.fillMaxWidth(), icon = IconName.GAUGE, enabled = group != null && !m.savingSmart) {
                    group?.let { m.findFastest(it.name, region) }
                }
            }
        }
    }
}

/** 最近一次测速的候选对比。 */
@Composable
private fun ResultCard(r: SpeedReportInfo) {
    val c = Theme.colors
    val m = AppModel
    val best = r.nodes.firstOrNull()?.speed ?: 0uL
    val now = m.groups.firstOrNull { it.name == r.group }?.now
    Panel {
        Column(Modifier.padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.l)) {
            Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                Text(listOfNotNull(L("smart.result_title"), r.group, r.region.takeIf { it.isNotEmpty() }?.let { regionName(it) }, Fmt.relative(r.testedAt)).joinToString(" · "), fontSize = FontSize.caption, color = c.text3, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(verdict(r), fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold, color = c.text)
            }
            r.nodes.forEach { n -> ResultRow(n, best, inUse = n.name == now) { m.useFastest(r.group, n.name) } }
            val faster = m.speedReports.count { (gain(it) ?: 0.0) >= 0.3 }
            Text(
                (if (r.unstable) L("smart.unstable") + " " else "") + L("smart.result_note", r.screened, Fmt.bytes(r.bytes)) + " " + L("smart.history", m.speedReports.size, faster),
                fontSize = FontSize.footnote, color = c.text3,
            )
        }
    }
}

@Composable
private fun ResultRow(n: SpeedNodeInfo, best: ULong, inUse: Boolean, onUse: () -> Unit) {
    val c = Theme.colors
    val speed = n.speed
    Column(verticalArrangement = Arrangement.spacedBy(Space.s)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { NodeName(n.name, strong = inUse) }
            Spacer(Modifier.width(Space.s))
            if (inUse) Tag(L("smart.in_use"), c.accentText, c.accentSoft)
            else if (speed != null) LinkButton(L("smart.use"), onClick = onUse)
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            Bar(if (best == 0uL || speed == null) 0f else (speed.toDouble() / best.toDouble()).toFloat(), Modifier.weight(1f))
            Text(
                speed?.let { Fmt.speed(it) } ?: L("smart.failed"), fontSize = FontSize.footnote, fontWeight = FontWeight.Medium,
                color = if (speed == null) c.red else c.text, maxLines = 1,
            )
            DelayText(n.delayMs ?: 0u, testing = false)
        }
    }
}

@Composable
private fun NodeName(name: String, strong: Boolean) {
    val c = Theme.colors
    Row(verticalAlignment = Alignment.CenterVertically) {
        NodeFlag.flag(name)?.let {
            Text(it, fontSize = FontSize.body)
            Spacer(Modifier.width(Space.s))
        }
        Text(
            NodeFlag.displayName(name), fontSize = FontSize.body, fontWeight = if (strong) FontWeight.SemiBold else FontWeight.Normal,
            color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
    }
}

/** 速度条 / 进度条。 */
@Composable
private fun Bar(fraction: Float, modifier: Modifier) {
    val c = Theme.colors
    Box(modifier.height(6.dp).clip(RoundedCornerShape(3.dp)).background(c.inset)) {
        Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).height(6.dp).clip(RoundedCornerShape(3.dp)).background(c.accent))
    }
}

/** 测速地址：留空恢复默认。 */
@Composable
private fun SpeedUrlRow() {
    val c = Theme.colors
    val m = AppModel
    var url by remember(m.smart.speedUrl) { mutableStateOf(m.smart.speedUrl) }
    val save = { m.saveSmart(m.smart.copy(speedUrl = url)) }
    Column(Modifier.padding(horizontal = Space.xl, vertical = Space.l), verticalArrangement = Arrangement.spacedBy(Space.l)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBadge(IconName.LINK, c.text2, c.inset)
            Spacer(Modifier.width(Space.l))
            Column(Modifier.weight(1f)) {
                Text(L("smart.speed_url"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                Text(L("smart.speed_url_hint"), fontSize = FontSize.footnote, color = c.text3, modifier = Modifier.padding(top = 2.dp))
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            InputField(url, { url = it }, "https://", Modifier.weight(1f), onDone = save)
            SecondaryButton(L("common.save"), enabled = url != m.smart.speedUrl && !m.savingSmart, onClick = save)
        }
    }
}

/** 最快节点比测速时正在用的节点快多少（0.3 = 快 30%）。没有正在用的节点时为 null；它连不上时为无穷大。 */
private fun gain(r: SpeedReportInfo): Double? {
    val cur = r.nodes.firstOrNull { it.current } ?: return null
    val best = r.nodes.firstOrNull()?.speed ?: return null
    val s = cur.speed?.takeIf { it > 0uL } ?: return Double.POSITIVE_INFINITY
    return best.toDouble() / s.toDouble() - 1
}

@Composable
private fun verdict(r: SpeedReportInfo): String {
    val name = NodeFlag.displayName(r.nodes.firstOrNull()?.name ?: "")
    val g = gain(r) ?: return L("smart.verdict_best", name)
    return when {
        g.isInfinite() -> L("smart.verdict_current_down", name)
        g < 0.15 -> L("smart.verdict_fine") // 差距在波动范围内，不值得换
        else -> L("smart.verdict_faster", name, (g * 100).roundToInt())
    }
}
