package app.caral.screens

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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.caral.AppModel
import app.caral.ui.DelayText
import app.caral.ui.EmptyState
import app.caral.ui.FontSize
import app.caral.ui.Fmt
import app.caral.ui.Icon
import app.caral.ui.IconAction
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.IconWeight
import app.caral.ui.InputField
import app.caral.ui.L
import app.caral.ui.NodeFlag
import app.caral.ui.PageHeader
import app.caral.ui.PrimaryButton
import app.caral.ui.Radius
import app.caral.ui.Segmented
import app.caral.ui.Space
import app.caral.ui.Theme
import uniffi.caral_ffi.ProxyNode

private enum class NodeSort { DEFAULT, DELAY }

@Composable
fun NodesScreen() {
    val c = Theme.colors
    val m = AppModel
    val group = m.currentGroup
    var query by rememberSaveable { mutableStateOf("") }
    var sort by rememberSaveable { mutableStateOf(NodeSort.DEFAULT) }

    Column(Modifier.fillMaxSize().padding(start = Space.xl, end = Space.xl, top = Space.xl)) {
        PageHeader(
            L("nodes.title"),
            group?.let { L("nodes.subtitle", it.nodes.size) + if (!m.connected) " · " + L("nodes.connect_to_test") else "" },
        ) {
            if (group != null) PrimaryButton(if (m.testing) L("nodes.testing") else L("nodes.test_all"), icon = IconName.GAUGE, loading = m.testing, enabled = m.connected) { m.testCurrentGroup() }
        }
        if (group == null) {
            EmptyState(IconName.GLOBE, L("nodes.no_group"))
            return@Column
        }
        if (m.selectableGroups.size > 1) {
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(bottom = Space.m), horizontalArrangement = Arrangement.spacedBy(Space.s)) {
                m.selectableGroups.forEach { g ->
                    val sel = g.name == group.name
                    Text(
                        g.name, fontSize = FontSize.footnote, fontWeight = if (sel) FontWeight.SemiBold else FontWeight.Medium,
                        color = if (sel) c.onInverse else c.text2, maxLines = 1,
                        modifier = Modifier.clip(RoundedCornerShape(Radius.control)).background(if (sel) c.inverse else c.inset)
                            .clickable { m.selectedGroup = g.name }.padding(horizontal = Space.l, vertical = Space.s),
                    )
                }
            }
        }
        InputField(query, { query = it }, L("nodes.search"), Modifier.fillMaxWidth(), icon = IconName.SEARCH)
        Spacer(Modifier.height(Space.m))
        Segmented(
            listOf(NodeSort.DEFAULT, NodeSort.DELAY), sort, { sort = it },
            label = { if (it == NodeSort.DEFAULT) L("nodes.sort_default") else L("nodes.sort_delay") },
            icon = { if (it == NodeSort.DELAY) IconName.SIGNAL else null },
            modifier = Modifier.fillMaxWidth(),
        )
        Spacer(Modifier.height(Space.m))

        val q = query.trim().lowercase()
        var nodes = group.nodes.filter { q.isEmpty() || it.name.lowercase().contains(q) || it.kind.lowercase().contains(q) }
        if (sort == NodeSort.DELAY) {
            // 当前选中的节点固定在最前，其余按延迟从低到高（超时、未测的排在最后）
            nodes = nodes.sortedWith(
                compareBy<ProxyNode> { it.name != group.now }
                    .thenBy { n -> n.delayMs?.let { if (it == 0u) UInt.MAX_VALUE - 1u else it } ?: UInt.MAX_VALUE },
            )
        }
        if (nodes.isEmpty()) {
            EmptyState(IconName.SEARCH, L("nodes.no_match"))
            return@Column
        }
        Box(
            Modifier.weight(1f).clip(RoundedCornerShape(topStart = Radius.card, topEnd = Radius.card)).background(c.surface),
        ) {
            LazyColumn(Modifier.fillMaxSize()) {
                items(nodes, key = { it.name }) { n ->
                    NodeRow(n, selected = n.name == group.now, testing = n.name in m.testingNodes || m.testing) {
                        m.select(group.name, n.name)
                    }
                }
                item { Spacer(Modifier.height(Space.xxl)) }
            }
        }
    }
}

@Composable
private fun NodeRow(n: ProxyNode, selected: Boolean, testing: Boolean, onSelect: () -> Unit) {
    val c = Theme.colors
    Row(
        Modifier.fillMaxWidth().padding(horizontal = Space.xs, vertical = 2.dp).clip(RoundedCornerShape(Radius.control))
            .background(if (selected) c.accentSoft else androidx.compose.ui.graphics.Color.Transparent)
            .clickable(onClick = onSelect).padding(horizontal = Space.m, vertical = Space.l),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // 左侧色条：延迟状态（选中时为紫色）
        Box(Modifier.width(3.dp).height(20.dp).clip(RoundedCornerShape(2.dp)).background(if (selected) c.accent else c.delayFill(n.delayMs).copy(alpha = if (n.delayMs == null) 0.6f else 1f)))
        Spacer(Modifier.width(Space.m))
        val flag = NodeFlag.flag(n.name)
        Box(Modifier.width(26.dp), contentAlignment = Alignment.Center) {
            if (flag != null) Text(flag, fontSize = FontSize.body) else Icon(IconName.GLOBE, IconSize.s, c.text3)
        }
        Spacer(Modifier.width(Space.s))
        Column(Modifier.weight(1f)) {
            Text(
                NodeFlag.displayName(n.name), fontSize = FontSize.body, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            Text(Fmt.nodeKind(n.kind), fontSize = FontSize.caption, color = c.text3, maxLines = 1)
        }
        Spacer(Modifier.width(Space.s))
        DelayText(n.delayMs, testing)
        IconAction(IconName.GAUGE, enabled = AppModel.connected && !testing) { AppModel.testNode(n.name) }
        Box(Modifier.size(22.dp), contentAlignment = Alignment.Center) {
            if (selected) {
                Box(Modifier.size(22.dp).clip(CircleShape).background(c.accent), contentAlignment = Alignment.Center) {
                    Icon(IconName.CHECK, IconSize.xs, c.onAccent, IconWeight.heavy)
                }
            } else {
                Box(Modifier.size(20.dp).clip(CircleShape).background(c.inset))
            }
        }
    }
}
