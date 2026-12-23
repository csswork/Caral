package app.caral.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import app.caral.AppModel
import app.caral.ui.EmptyState
import app.caral.ui.FontSize
import app.caral.ui.Fmt
import app.caral.ui.IconAction
import app.caral.ui.IconName
import app.caral.ui.InputField
import app.caral.ui.L
import app.caral.ui.PageHeader
import app.caral.ui.RowDivider
import app.caral.ui.SecondaryButton
import app.caral.ui.Segmented
import app.caral.ui.Space
import app.caral.ui.StatusDot
import app.caral.ui.Theme
import app.caral.ui.Type
import uniffi.caral_ffi.ConnectionInfo
import uniffi.caral_ffi.ConnectionState

private enum class ConnFilter { ALL, ACTIVE, CLOSED, FAILED }

@Composable
fun ConnectionsScreen() {
    val c = Theme.colors
    val m = AppModel
    LaunchedEffect(Unit) { m.refreshConnections() }
    var query by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableStateOf(ConnFilter.ALL) }
    var picked by remember { mutableStateOf<ConnectionInfo?>(null) }
    var ruleFor by remember { mutableStateOf<String?>(null) }

    val all = m.connections
    val active = all.count { it.state == ConnectionState.ACTIVE }
    val closed = all.count { it.state == ConnectionState.CLOSED }
    val failed = all.count { it.state == ConnectionState.FAILED }
    val q = query.trim().lowercase()
    val shown = all.filter {
        when (filter) {
            ConnFilter.ALL -> true
            ConnFilter.ACTIVE -> it.state == ConnectionState.ACTIVE
            ConnFilter.CLOSED -> it.state == ConnectionState.CLOSED
            ConnFilter.FAILED -> it.state == ConnectionState.FAILED
        } && (q.isEmpty() || it.host.lowercase().contains(q) || it.rule.lowercase().contains(q) || it.chain.any { n -> n.lowercase().contains(q) })
    }

    LazyColumn(Modifier.fillMaxSize().padding(horizontal = Space.xl), contentPadding = PaddingValues(top = Space.xl, bottom = Space.huge)) {
        item {
            PageHeader(L("conns.title"), if (m.connected) L("conns.subtitle", active, closed, failed) else L("conns.subtitle_idle")) {
                IconAction(IconName.TRASH) { m.clearConnectionHistory() }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                InputField(query, { query = it }, L("conns.search"), Modifier.weight(1f), icon = IconName.SEARCH)
                SecondaryButton(L("conns.close_all"), icon = IconName.CLOSE, enabled = active > 0) { m.closeAllConnections() }
            }
            Spacer(Modifier.height(Space.m))
            Segmented(
                ConnFilter.entries, filter, { filter = it },
                label = {
                    when (it) {
                        ConnFilter.ALL -> L("conns.filter_all"); ConnFilter.ACTIVE -> L("conns.filter_active")
                        ConnFilter.CLOSED -> L("conns.filter_closed"); ConnFilter.FAILED -> L("conns.filter_failed")
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(Space.m))
        }
        if (all.isEmpty()) {
            item { EmptyState(IconName.ACTIVITY, if (m.connected) L("conns.waiting") else L("conns.empty")) }
        } else if (shown.isEmpty()) {
            item { EmptyState(IconName.SEARCH, L("conns.no_match")) }
        }
        items(shown.take(300), key = { it.id }) { conn ->
            ConnRow(conn) { picked = conn }
            RowDivider()
        }
        if (shown.size > 300) {
            item { Text(L("conns.more", shown.size - 300), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(Space.l)) }
        }
    }

    val clipboard = LocalClipboardManager.current
    picked?.let { conn ->
        AlertDialog(
            onDismissRequest = { picked = null },
            title = { Text(conn.host.ifEmpty { "—" }, style = Type.mono) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                    Text(ruleName(conn) + if (conn.rulePayload.isNotEmpty()) " · ${conn.rulePayload}" else "", fontSize = FontSize.footnote, color = c.text2)
                    Text(conn.chain.reversed().joinToString(" → "), fontSize = FontSize.footnote, color = c.text2)
                    conn.error?.let { Text(it, fontSize = FontSize.footnote, color = c.red) }
                    if (conn.rule.equals("Match", true)) Text(L("conns.match_hint"), fontSize = FontSize.caption, color = c.text3)
                }
            },
            confirmButton = {
                Row {
                    TextButton(onClick = { clipboard.setText(AnnotatedString(conn.host)); picked = null }) { Text(L("conns.copy_host")) }
                    TextButton(onClick = { ruleFor = conn.host; picked = null }) { Text(L("conns.add_rule")) }
                }
            },
            dismissButton = {
                if (conn.state == ConnectionState.ACTIVE) TextButton(onClick = { m.closeConnection(conn.id); picked = null }) { Text(L("conns.close"), color = c.red) }
            },
        )
    }
    ruleFor?.let { host ->
        AddRuleDialog(host, onDismiss = { ruleFor = null }) { t -> m.addRule(host, t); ruleFor = null }
    }
}

@Composable
private fun ConnRow(conn: ConnectionInfo, onClick: () -> Unit) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = Space.m), verticalAlignment = Alignment.CenterVertically) {
        when (conn.state) {
            ConnectionState.ACTIVE -> StatusDot(true)
            ConnectionState.CLOSED -> StatusDot(false)
            ConnectionState.FAILED -> Box(Modifier.size(8.dp).clip(CircleShape).background(c.red))
        }
        Spacer(Modifier.width(Space.m))
        Column(Modifier.weight(1f)) {
            Text(
                conn.host.ifEmpty { "—" } + if (conn.port.isNotEmpty()) ":${conn.port}" else "",
                fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            val route = conn.chain.reversed().joinToString(" → ")
            Text(
                listOf(ruleName(conn), route).filter { it.isNotEmpty() }.joinToString(" · "),
                fontSize = FontSize.caption, color = if (conn.state == ConnectionState.FAILED) c.red else c.text3, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(Space.m))
        Column(horizontalAlignment = Alignment.End) {
            Text(Fmt.bytes(conn.download + conn.upload), fontSize = FontSize.caption, color = c.text2, style = Type.mono)
            val end = conn.end ?: (System.currentTimeMillis() / 1000)
            Text(Fmt.shortDuration((end - conn.start).coerceAtLeast(0)), fontSize = FontSize.caption, color = c.text3)
        }
    }
}

/** 被「拦截广告」拒绝的连接，核心统一标为 ADS。 */
private fun ruleName(conn: ConnectionInfo) = if (conn.rule == "ADS") L("ads.title") else conn.rule
