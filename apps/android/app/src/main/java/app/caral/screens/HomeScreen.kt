package app.caral.screens

import app.caral.ui.RowDivider
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Switch
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.caral.AppModel
import app.caral.SiteResult
import app.caral.Tab
import app.caral.TestSite
import app.caral.ui.Card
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
import app.caral.ui.Radius
import app.caral.ui.ScreenPadding
import app.caral.ui.Segmented
import app.caral.ui.Space
import app.caral.ui.StatTile
import app.caral.ui.Tag
import app.caral.ui.Theme
import app.caral.ui.TrafficChart
import app.caral.ui.Type
import uniffi.caral_ffi.ProxyMode

@Composable
fun HomeScreen(onConnect: () -> Unit) {
    val m = AppModel
    val on = m.connected
    var showAds by rememberSaveable { mutableStateOf(false) }
    if (showAds) {
        AdsScreen { showAds = false }
        return
    }
    LaunchedEffect(Unit) { m.refreshFakeIp() }
    AdsRefresher(5)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(ScreenPadding)) {
        PageHeader(
            title = when {
                m.busy && !on -> L("home.connecting")
                m.busy && on -> L("home.disconnecting")
                on -> L("home.connected")
                else -> L("home.disconnected")
            },
            subtitle = if (on) L("home.subtitle_running", Fmt.uptime(m.status?.uptimeSecs ?: 0u)) else L("home.subtitle_idle"),
        ) {
            IconAction(IconName.SEND) { m.tab = Tab.SHARE }
            m.currentProfile?.let { p -> ProfileChip(p.name + (m.activeProfiles.size - 1).let { if (it > 0) " +$it" else "" }) { m.tab = Tab.SUBSCRIPTIONS } }
        }
        ConnectCard(onConnect) { showAds = true }
        Spacer(Modifier.height(Space.l))
        TrafficCard()
        Spacer(Modifier.height(Space.l))
        SiteTestCard()
        Spacer(Modifier.height(Space.l))
        IpCard()
    }
}

@Composable
private fun ProfileChip(name: String, onClick: () -> Unit) {
    val c = Theme.colors
    Row(
        Modifier.clip(RoundedCornerShape(Radius.control)).background(c.inset).clickable(onClick = onClick)
            .padding(horizontal = Space.l, vertical = Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(IconName.LAYERS, IconSize.s, c.text2, IconWeight.bold)
        Spacer(Modifier.width(Space.s))
        Text(name, fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.width(96.dp))
    }
}

/** 连接卡：大开关 + 当前节点 + 代理模式。 */
@Composable
private fun ConnectCard(onConnect: () -> Unit, openAds: () -> Unit) {
    val c = Theme.colors
    val m = AppModel
    val on = m.connected
    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            PowerButton(on, m.busy, onConnect)
            Spacer(Modifier.width(Space.xl))
            Column(Modifier.weight(1f).clip(RoundedCornerShape(Radius.control)).clickable { m.tab = Tab.NODES }.padding(Space.xs)) {
                Text(L("home.current_node"), fontSize = FontSize.caption, color = c.text3)
                Spacer(Modifier.height(Space.xs))
                val node = m.currentNode
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val name = node?.name ?: "—"
                    m.nodeFlag(name)?.let { Text(it, fontSize = FontSize.callout); Spacer(Modifier.width(Space.s)) }
                    Text(
                        NodeFlag.displayName(name), fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold, color = c.text,
                        maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false),
                    )
                    Spacer(Modifier.width(Space.xs))
                    Icon(IconName.CHEVRON_RIGHT, IconSize.s, c.text3, IconWeight.bold)
                }
                Spacer(Modifier.height(Space.s))
                Row(horizontalArrangement = Arrangement.spacedBy(Space.s)) {
                    val delay = node?.delayMs
                    Tag(Fmt.delay(delay), tint = c.delayColor(delay))
                    // 只有一个线路分组时，它的名字（多为「手动选择」）没有信息量
                    if (m.selectableGroups.size > 1) m.mainGroup?.let { Tag(it.name) }
                    SmartTag(m.smartGroup(m.mainGroup))
                }
            }
        }
        Spacer(Modifier.height(Space.l))
        Text(L("home.mode"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(bottom = Space.s))
        Segmented(
            options = listOf(ProxyMode.RULE, ProxyMode.GLOBAL, ProxyMode.DIRECT),
            selected = m.mode,
            onSelect = { m.setMode(it) },
            label = { when (it) { ProxyMode.RULE -> L("mode.rule"); ProxyMode.GLOBAL -> L("mode.global"); ProxyMode.DIRECT -> L("mode.direct") } },
            icon = { when (it) { ProxyMode.RULE -> IconName.SPLIT; ProxyMode.GLOBAL -> IconName.GLOBE; ProxyMode.DIRECT -> IconName.ARROW_RIGHT } },
            modifier = Modifier.fillMaxWidth(),
        )
        Text(
            when (m.mode) { ProxyMode.RULE -> L("mode.rule_hint"); ProxyMode.GLOBAL -> L("mode.global_hint"); ProxyMode.DIRECT -> L("mode.direct_hint") },
            fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(top = Space.s),
        )
        // FakeIP 开关；排除域名在设置页
        m.fakeIp?.let { f ->
            Spacer(Modifier.height(Space.l))
            RowDivider()
            Row(Modifier.padding(top = Space.m), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(L("fakeip.title"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                    Text(L(if (f.enabled) "fakeip.home_on" else "fakeip.home_off"), fontSize = FontSize.caption, color = c.text3)
                }
                Switch(
                    checked = f.enabled, onCheckedChange = { m.saveFakeIp(it, f.exclude) }, enabled = !m.savingFakeIp,
                    colors = SwitchDefaults.colors(checkedTrackColor = c.primary, checkedThumbColor = c.onPrimary, uncheckedTrackColor = c.inset, uncheckedThumbColor = c.text3, uncheckedBorderColor = c.strokeStrong),
                )
            }
        }
        // 拦截广告：点文字进详情页
        m.ads?.let { a ->
            Spacer(Modifier.height(Space.m))
            RowDivider()
            Row(Modifier.padding(top = Space.m), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).clip(RoundedCornerShape(Radius.control)).clickable(onClick = openAds)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(L("ads.title"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                        Spacer(Modifier.width(Space.xs))
                        Icon(IconName.CHEVRON_RIGHT, IconSize.s, c.text3, IconWeight.bold)
                    }
                    AdsStatus(a)
                }
                Spacer(Modifier.width(Space.m))
                AdsSwitch(a)
            }
        }
    }
}

@Composable
private fun PowerButton(on: Boolean, busy: Boolean, onClick: () -> Unit) {
    val c = Theme.colors
    val fill by animateColorAsState(if (on) c.accent else c.insetStrong, label = "power")
    Box(
        Modifier.size(104.dp).clip(CircleShape).border(1.dp, if (on) c.accentLine else c.strokeStrong, CircleShape).padding(8.dp)
            .clip(CircleShape).background(fill).clickable(enabled = !busy, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (busy) CircularProgressIndicator(Modifier.size(36.dp), color = if (on) c.onAccent else c.accent, strokeWidth = 3.dp)
        else Icon(IconName.POWER, IconSize.hero * 0.8f, if (on) c.onAccent else c.text2, IconWeight.bold)
    }
}

@Composable
private fun TrafficCard() {
    val c = Theme.colors
    val m = AppModel
    val on = m.connected
    val t = m.traffic
    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(IconName.ACTIVITY, IconSize.m, c.text2, IconWeight.bold)
            Spacer(Modifier.width(Space.m))
            Text(L("home.traffic"), style = Type.label, color = c.text, modifier = Modifier.weight(1f))
            Legend(c.accent, L("home.download"))
            Spacer(Modifier.width(Space.m))
            Legend(c.amberFill, L("home.upload"))
        }
        Spacer(Modifier.height(Space.l))
        val recent = m.history.takeLast(120)
        TrafficChart(recent.map { it.down }, recent.map { it.up }, Modifier.fillMaxWidth().height(120.dp))
        Text(L("home.traffic_range", 2), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(top = Space.xs))
        Spacer(Modifier.height(Space.l))
        val dash = "—"
        Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            val (dv, du) = Fmt.speedParts(t.down)
            StatTile(IconName.ARROW_DOWN, c.accentText, c.accentSoft, L("home.down_speed"), if (on) dv else dash, du, Modifier.weight(1f))
            val (uv, uu) = Fmt.speedParts(t.up)
            StatTile(IconName.ARROW_UP, c.amber, c.amberSoft, L("home.up_speed"), if (on) uv else dash, uu, Modifier.weight(1f))
        }
        Spacer(Modifier.height(Space.m))
        Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            val (tv, tu) = Fmt.bytesParts(t.totalDown)
            StatTile(IconName.DOWNLOAD, c.accentText, c.accentSoft, L("home.down_total"), tv, tu, Modifier.weight(1f))
            val (uv, uu) = Fmt.bytesParts(t.totalUp)
            StatTile(IconName.ARROW_UP, c.amber, c.amberSoft, L("home.up_total"), uv, uu, Modifier.weight(1f))
        }
        Spacer(Modifier.height(Space.m))
        Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            StatTile(
                IconName.LINK, c.mint, c.mintSoft, L("home.active_conns"), if (on) "${t.activeConnections}" else dash, null, Modifier.weight(1f),
                onClick = { m.tab = Tab.CONNECTIONS },
            )
            val (mv, mu) = Fmt.bytesParts(t.memory)
            StatTile(IconName.CHIP, c.blue, c.blue.copy(alpha = 0.13f), L("home.core_memory"), if (on && t.memory > 0u) mv else dash, mu, Modifier.weight(1f))
        }
    }
}

@Composable
private fun Legend(color: androidx.compose.ui.graphics.Color, text: String) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.width(12.dp).height(3.dp).clip(RoundedCornerShape(2.dp)).background(color))
        Spacer(Modifier.width(Space.xs))
        Text(text, fontSize = FontSize.caption, color = Theme.colors.text2)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SiteTestCard() {
    val c = Theme.colors
    val m = AppModel
    var adding by remember { mutableStateOf(false) }
    var removing by remember { mutableStateOf<TestSite?>(null) }
    LaunchedEffect(m.testSites) { m.testSites.forEach { m.loadSiteIcon(it) } }
    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(IconName.BOLT, IconSize.m, c.text2, IconWeight.bold)
            Spacer(Modifier.width(Space.m))
            Text(L("home.site_test"), style = Type.label, color = c.text, modifier = Modifier.weight(1f))
            IconAction(IconName.REFRESH) { m.testAllSites() }
            IconAction(IconName.PLUS) { adding = true }
        }
        Spacer(Modifier.height(Space.m))
        if (m.testSites.isEmpty()) {
            Text(L("home.site_empty"), fontSize = FontSize.footnote, color = c.text3)
        }
        m.testSites.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(Space.m), modifier = Modifier.padding(bottom = Space.m)) {
                row.forEach { site ->
                    Column(
                        Modifier.weight(1f).clip(RoundedCornerShape(Radius.control + 2.dp)).background(c.inset.copy(alpha = 0.6f))
                            .combinedClickable(onClick = { m.testSite(site) }, onLongClick = { removing = site })
                            .padding(vertical = Space.l),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        SiteIcon(site)
                        Spacer(Modifier.height(Space.s))
                        Text(site.name, fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1)
                        Spacer(Modifier.height(Space.xs))
                        when (val r = m.siteResults[site.url]) {
                            null -> Text(L("home.site_test_one"), fontSize = FontSize.caption, color = c.accentText)
                            SiteResult.Testing -> CircularProgressIndicator(Modifier.size(IconSize.s), color = c.accent, strokeWidth = 2.dp)
                            is SiteResult.Ok -> Text("${r.ms} ms", fontSize = FontSize.caption, fontWeight = FontWeight.SemiBold, color = c.delayColor(r.ms))
                            is SiteResult.Failed -> Text(L("home.site_failed"), fontSize = FontSize.caption, color = c.red)
                        }
                    }
                }
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        Text(if (m.connected) L("home.site_hint_proxy") else L("home.site_hint_direct"), fontSize = FontSize.caption, color = c.text3)
    }
    if (adding) {
        var name by remember { mutableStateOf("") }
        var url by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { adding = false },
            title = { Text(L("home.site_add")) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
                    InputField(url, { url = it }, "https://…", icon = IconName.LINK)
                    InputField(name, { name = it }, L("home.site_name"))
                }
            },
            confirmButton = { TextButton(enabled = url.isNotBlank(), onClick = { m.addSite(name, url); adding = false }) { Text(L("common.add")) } },
            dismissButton = { TextButton(onClick = { adding = false }) { Text(L("common.cancel")) } },
        )
    }
    removing?.let { site ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text(site.name) },
            text = { Text(site.url) },
            confirmButton = { TextButton(onClick = { m.removeSite(site); removing = null }) { Text(L("common.delete"), color = c.red) } },
            dismissButton = { TextButton(onClick = { removing = null }) { Text(L("common.cancel")) } },
        )
    }
}

@Composable
private fun SiteIcon(site: TestSite) {
    val c = Theme.colors
    val bmp = AppModel.siteIcons[site.url]
    Box(
        Modifier.size(40.dp).clip(RoundedCornerShape(Radius.control)).background(if (bmp != null) androidx.compose.ui.graphics.Color.White else c.accentSoft),
        contentAlignment = Alignment.Center,
    ) {
        if (bmp != null) Image(bmp.asImageBitmap(), site.name, Modifier.size(26.dp))
        else Text(site.name.take(1).uppercase(), fontSize = FontSize.callout, fontWeight = FontWeight.Bold, color = c.accentText)
    }
}

@Composable
private fun IpCard() {
    val c = Theme.colors
    val m = AppModel
    var reveal by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { if (m.ipInfo == null) m.refreshIp() }
    // 连接状态变化后出口会变，重新查询
    LaunchedEffect(m.connected) { m.refreshIp() }
    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(IconName.GLOBE, IconSize.m, c.text2, IconWeight.bold)
            Spacer(Modifier.width(Space.m))
            Text(L("home.ip_title"), style = Type.label, color = c.text, modifier = Modifier.weight(1f))
            IconAction(IconName.REFRESH, loading = m.ipLoading) { m.refreshIp() }
        }
        Spacer(Modifier.height(Space.m))
        val ip = m.ipInfo
        when {
            ip == null && m.ipLoading -> Text(L("home.ip_loading"), fontSize = FontSize.footnote, color = c.text3)
            ip == null -> Text(m.ipError ?: "—", fontSize = FontSize.footnote, color = c.red)
            else -> {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    NodeFlag.flagForCountry(ip.countryCode)?.let { Text(it, fontSize = FontSize.title3); Spacer(Modifier.width(Space.m)) }
                    Text(ip.country.ifEmpty { "—" }, fontSize = FontSize.title3, fontWeight = FontWeight.SemiBold, color = c.text, modifier = Modifier.weight(1f))
                    Text(if (reveal) ip.ip else "••••••••••", style = Type.mono, color = c.text2)
                    IconAction(if (reveal) IconName.EYE_OFF else IconName.EYE) { reveal = !reveal }
                }
                Spacer(Modifier.height(Space.s))
                IpRow(L("home.ip_asn"), ip.asn)
                IpRow(L("home.ip_isp"), ip.isp)
                IpRow(L("home.ip_org"), ip.org)
                IpRow(L("home.ip_location"), listOf(ip.city, ip.region).filter { it.isNotEmpty() }.distinct().joinToString(", "))
                IpRow(L("home.ip_timezone"), ip.timezone)
                m.ipUpdatedAt?.let {
                    Text(L("home.ip_updated", Fmt.relative(it / 1000)) + " · " + L("home.ip_source", ip.source), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(top = Space.s))
                }
            }
        }
    }
}

@Composable
private fun IpRow(label: String, value: String) {
    if (value.isEmpty()) return
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().padding(vertical = Space.xs)) {
        Text(label, fontSize = FontSize.footnote, color = c.text3, maxLines = 1, modifier = Modifier.width(104.dp))
        Text(value, fontSize = FontSize.footnote, color = c.text)
    }
}
