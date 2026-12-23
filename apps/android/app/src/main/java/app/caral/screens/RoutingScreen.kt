package app.caral.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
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
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import app.caral.AppModel
import app.caral.Tab
import app.caral.ui.Card
import app.caral.ui.EmptyState
import app.caral.ui.FontSize
import app.caral.ui.Fmt
import app.caral.ui.Icon
import app.caral.ui.IconAction
import app.caral.ui.IconBadge
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.IconWeight
import app.caral.ui.InputField
import app.caral.ui.L
import app.caral.ui.LetterAvatar
import app.caral.ui.LinkButton
import app.caral.ui.NodeFlag
import app.caral.ui.PageHeader
import app.caral.ui.PrimaryButton
import app.caral.ui.Radius
import app.caral.ui.RowDivider
import app.caral.ui.SecondaryButton
import app.caral.ui.SectionLabel
import app.caral.ui.Segmented
import app.caral.ui.Space
import app.caral.ui.Theme
import app.caral.ui.Type
import kotlinx.coroutines.delay
import uniffi.caral_ffi.AppRoute
import uniffi.caral_ffi.CatalogAppInfo
import uniffi.caral_ffi.ProxyMode
import uniffi.caral_ffi.RoutingAppInfo
import uniffi.caral_ffi.RoutingInfo
import uniffi.caral_ffi.SeenDomainInfo

/** 要为什么选择去向：弹出底部面板时使用。`follow` 是「恢复 / 跟随」一项的文字与操作。 */
private class RoutePick(
    val title: String,
    val current: AppRoute?,
    val allowReject: Boolean = true,
    val follow: Pair<String, () -> Unit>? = null,
    val onPick: (AppRoute) -> Unit,
)

private enum class Filter { ALL, CONFIGURED, DISCOVERED }

/** 分流页：每个应用走哪条线路（对应 macOS 版 RoutingView.swift）。详情、添加和高级是它的子页面。 */
@Composable
fun RoutingScreen() {
    val m = AppModel
    // "" = 列表，"add" = 添加，"custom" = 自己建，"advanced" = 高级，其余为应用 ID
    var page by rememberSaveable { mutableStateOf("") }
    var pick by remember { mutableStateOf<RoutePick?>(null) }
    val selection = remember { mutableStateOf<Set<String>?>(null) } // null = 不在多选
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(m.status?.profileId, m.connected) {
        m.refreshRules()
        // 页面显示期间定期刷新次数与新发现的应用，切到后台时停下
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                m.refreshRouting()
                delay(5000)
            }
        }
    }
    BackHandler(enabled = page.isNotEmpty() || selection.value != null) {
        if (page.isEmpty()) selection.value = null else page = if (page == "custom") "add" else ""
    }
    when (page) {
        "" -> AppList(selection, open = { page = it }, pick = { pick = it })
        "add" -> AddPage(back = { page = "" }, custom = { page = "custom" }) { page = it }
        "custom" -> CustomPage(back = { page = "add" }) { page = it }
        "advanced" -> RulesScreen(back = { page = "" })
        else -> DetailPage(page, back = { page = "" }) { pick = it }
    }
    pick?.let { p -> RouteSheet(p) { pick = null } }
}

// MARK: 列表

@Composable
private fun AppList(selection: androidx.compose.runtime.MutableState<Set<String>?>, open: (String) -> Unit, pick: (RoutePick) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    val r = m.routing
    var query by rememberSaveable { mutableStateOf("") }
    var filter by rememberSaveable { mutableStateOf(Filter.ALL) }
    var showUnknown by rememberSaveable { mutableStateOf(false) }
    val selected = selection.value
    val q = query.trim()
    val hit = { a: RoutingAppInfo -> q.isEmpty() || a.name.contains(q, true) || a.id.contains(q, true) }

    Box(Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxWidth().padding(horizontal = Space.xl), contentPadding = PaddingValues(top = Space.xl, bottom = 96.dp)) {
            item {
                PageHeader(L("routing.title"), L("routing.subtitle")) {
                    IconAction(IconName.ACTIVITY) { m.tab = Tab.CONNECTIONS }
                    IconAction(IconName.CHECK_CIRCLE, tint = if (selected != null) c.accentText else c.text2) { selection.value = if (selected == null) emptySet() else null }
                    IconAction(IconName.PLUS, enabled = r != null) { open("add") }
                }
                if (m.mode != ProxyMode.RULE) {
                    Text(L("routing.mode_note"), fontSize = FontSize.footnote, color = c.amber, modifier = Modifier.padding(bottom = Space.m))
                }
                Card {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        IconBadge(IconName.ROUTE, c.accentText, c.accentSoft)
                        Spacer(Modifier.width(Space.l))
                        Column(Modifier.weight(1f)) {
                            Text(L("routing.main"), fontSize = FontSize.caption, color = c.text3)
                            Text(m.mainGroup?.now?.let { NodeFlag.displayName(it) } ?: "—", fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        LinkButton(L("routing.change")) { m.tab = Tab.NODES }
                    }
                }
                Spacer(Modifier.height(Space.l))
                InputField(query, { query = it }, L("routing.search"), Modifier.fillMaxWidth(), icon = IconName.SEARCH)
                Spacer(Modifier.height(Space.m))
                Segmented(
                    Filter.entries, filter, { filter = it },
                    label = { when (it) { Filter.ALL -> L("routing.filter_all"); Filter.CONFIGURED -> L("routing.filter_set"); Filter.DISCOVERED -> L("routing.filter_new") } },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            if (r != null) {
                if (filter != Filter.DISCOVERED) {
                    val list = r.apps.filter(hit)
                    item { SectionLabel(L("routing.configured", r.apps.size)) }
                    apps(list, L("routing.no_match"), selection, open, pick)
                }
                if (filter != Filter.CONFIGURED) {
                    val list = r.discovered.filter(hit)
                    item {
                        SectionLabel(L("routing.discovered", r.discovered.size)) {
                            if (list.isNotEmpty()) LinkButton(L("routing.keep_all")) { m.dismissApps(list.map { it.id }) }
                        }
                        Text(L("routing.discovered_hint"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(bottom = Space.m))
                    }
                    apps(list, if (q.isEmpty()) L("routing.discovered_empty") else L("routing.no_match"), selection, open, pick)
                }
                item {
                    SectionLabel(L("routing.rest"))
                    Rest(r, showUnknown, { showUnknown = !showUnknown }, pick)
                }
            }
            item {
                SectionLabel(L("routing.advanced"))
                Card(padding = 0.dp) { NavRow(IconName.TERMINAL, L("routing.manual"), L("routing.tester") + " · " + L("routing.full")) { open("advanced") } }
            }
        }
        if (!selected.isNullOrEmpty()) {
            Row(
                Modifier.align(Alignment.BottomCenter).padding(Space.l).fillMaxWidth().clip(RoundedCornerShape(Radius.card)).background(c.surface)
                    .border(1.dp, c.strokeStrong, RoundedCornerShape(Radius.card)).padding(start = Space.xl, end = Space.m, top = Space.m, bottom = Space.m),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val title = L("routing.selected", selected.size)
                Text(title, fontSize = FontSize.body, fontWeight = FontWeight.SemiBold, color = c.text, modifier = Modifier.weight(1f))
                PrimaryButton(L("routing.set_route"), enabled = !m.savingRouting) {
                    pick(RoutePick(title, null) { route -> m.setAppRoute(selected.toList(), title, route); selection.value = null })
                }
            }
        }
    }
}

private fun LazyListScope.apps(list: List<RoutingAppInfo>, empty: String, selection: androidx.compose.runtime.MutableState<Set<String>?>, open: (String) -> Unit, pick: (RoutePick) -> Unit) {
    if (list.isEmpty()) {
        item { Card { Text(empty, fontSize = FontSize.footnote, color = Theme.colors.text2) } }
        return
    }
    items(list, key = { it.id }) { a ->
        // 每行单独成项，首尾行带圆角，看起来是一张卡片
        val shape = RoundedCornerShape(
            topStart = if (a === list.first()) Radius.card else 0.dp, topEnd = if (a === list.first()) Radius.card else 0.dp,
            bottomStart = if (a === list.last()) Radius.card else 0.dp, bottomEnd = if (a === list.last()) Radius.card else 0.dp,
        )
        Column(Modifier.clip(shape).background(Theme.colors.surface)) {
            AppRow(a, selection, open, pick)
            if (a !== list.last()) RowDivider(Space.xl)
        }
    }
}

@Composable
private fun AppRow(a: RoutingAppInfo, selection: androidx.compose.runtime.MutableState<Set<String>?>, open: (String) -> Unit, pick: (RoutePick) -> Unit) {
    val c = Theme.colors
    val selected = selection.value
    val on = selected != null && a.id in selected
    Row(
        Modifier.fillMaxWidth().background(if (on) c.accentSoft else Color.Transparent)
            .clickable { if (selected == null) open(a.id) else selection.value = if (on) selected - a.id else selected + a.id }
            .padding(horizontal = Space.l, vertical = Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (selected != null) {
            Icon(if (on) IconName.CHECK_CIRCLE else IconName.CIRCLE, IconSize.l, if (on) c.accentText else c.text3)
            Spacer(Modifier.width(Space.m))
        }
        LetterAvatar(a.name, 34.dp)
        Spacer(Modifier.width(Space.m))
        Column(Modifier.weight(1f)) {
            Text(a.name, fontSize = FontSize.body, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            StatusText(a.route, if (a.today > 0u) L("routing.today", a.today) + " · " + summary(a) else summary(a))
        }
        Spacer(Modifier.width(Space.m))
        if (selected == null) RouteButton(a.route, "") { pick(pickFor(a)) }
    }
}

private fun pickFor(a: RoutingAppInfo): RoutePick {
    val m = AppModel
    val reset = if (!a.configured) null else {
        val title = if (a.fromSubscription) L("route.restore_sub") else L("route.remove")
        title to { m.setAppRoute(listOf(a.id), a.name, null, L("routing.changed", a.name, title)) }
    }
    return RoutePick(a.name, a.route, follow = reset) { m.setAppRoute(listOf(a.id), a.name, it) }
}

/** 选了国家时：现在自动用的是哪个节点，或这个国家的节点都连不上（第二项为 true）。 */
private fun regionStatus(route: AppRoute): Pair<String, Boolean>? {
    val x = (route as? AppRoute.Region)?.let { r -> AppModel.routing?.regions?.firstOrNull { it.code == r.code } } ?: return null
    if (x.down) return L("route.region_down") to true
    return x.current?.let { L("route.region_now", NodeFlag.displayName(it)) to false }
}

@Composable
private fun StatusText(route: AppRoute, fallback: String) {
    val c = Theme.colors
    val s = regionStatus(route)
    Text(s?.first ?: fallback, fontSize = FontSize.caption, color = if (s == null) c.text3 else if (s.second) c.red else c.accentText, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

private fun summary(a: RoutingAppInfo): String {
    val parts = mutableListOf<String>()
    if (a.category) parts += L("routing.category")
    val d = a.defaultRoute
    parts += when {
        d != null -> L("routing.modified", routeLabel(d))
        a.fromSubscription -> L("routing.from_sub")
        a.configured -> L("routing.mine")
        else -> L("routing.not_set")
    }
    if (a.exceptions > 0u) parts += L("routing.exceptions", a.exceptions)
    return parts.joinToString(" · ")
}

// MARK: 其余流量

@Composable
private fun Rest(r: RoutingInfo, open: Boolean, toggle: () -> Unit, pick: (RoutePick) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    val follow = L("route.follow_other")
    Card(padding = 0.dp) {
        NavRow(IconName.SEARCH, L("routing.unknown"), if (r.unknownToday > 0u) L("routing.today", r.unknownToday) else null, open, toggle)
        if (open) {
            val domains = r.unknown.flatMap { it.domains }.sortedByDescending { it.count }
            Column(Modifier.padding(horizontal = Space.xl)) {
                if (domains.isEmpty()) Text(L("routing.unknown_empty"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(vertical = Space.m))
                domains.take(50).forEach { DomainRow(it, "", follow, pick) }
                if (domains.size > 50) Text(L("conns.more", domains.size - 50), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(vertical = Space.m))
            }
        }
        if (r.domains.isNotEmpty()) {
            RowDivider()
            Column(Modifier.padding(horizontal = Space.xl)) {
                Text(L("routing.own_domains"), fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = c.text2, modifier = Modifier.padding(top = Space.l))
                r.domains.forEach { DomainRow(it, "", follow, pick) }
            }
        }
        RowDivider()
        Row(Modifier.padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(L("routing.other"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                StatusText(r.other, L("routing.other_hint"))
            }
            Spacer(Modifier.width(Space.m))
            RouteButton(r.other, "") {
                val reset = if (r.otherChanged) L("route.restore_sub") to { m.setOtherRoute(null) } else null
                pick(RoutePick(L("routing.other"), r.other, allowReject = false, follow = reset) { m.setOtherRoute(it) })
            }
        }
    }
}

@Composable
private fun DomainRow(d: SeenDomainInfo, app: String, follow: String, pick: (RoutePick) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    Row(Modifier.fillMaxWidth().heightIn(min = 46.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(d.domain, style = Type.mono, fontSize = FontSize.footnote, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (d.count > 0u) Text("×${d.count}", fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(horizontal = Space.m))
        RouteButton(d.route, follow) {
            val reset = if (d.route != null) follow to { m.setDomainRoute(d.domain, app, null) } else null
            pick(RoutePick(d.domain, d.route, follow = reset) { m.setDomainRoute(d.domain, app, it) })
        }
    }
}

@Composable
private fun NavRow(icon: IconName, title: String, hint: String?, open: Boolean? = null, onClick: () -> Unit) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
        IconBadge(icon, c.text2, c.inset)
        Spacer(Modifier.width(Space.l))
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
            if (!hint.isNullOrEmpty()) Text(hint, fontSize = FontSize.caption, color = c.text3, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Box(Modifier.rotate(if (open == true) 90f else 0f)) { Icon(IconName.CHEVRON_RIGHT, IconSize.s, c.text3, IconWeight.bold) }
    }
}

// MARK: 去向

fun routeLabel(r: AppRoute): String = when (r) {
    AppRoute.Main -> L("route.main")
    is AppRoute.Region -> L("route.region", regionName(r.code))
    is AppRoute.Node -> NodeFlag.displayName(r.name)
    AppRoute.Direct -> L("custom.target_direct")
    AppRoute.Reject -> L("custom.target_reject")
    is AppRoute.Group -> r.name.ifEmpty { "—" }
}

@Composable
private fun RouteButton(route: AppRoute?, placeholder: String, onClick: () -> Unit) {
    val c = Theme.colors
    val (fg, bg) = when (route) {
        null, AppRoute.Main -> c.text2 to c.inset
        AppRoute.Direct -> c.mint to c.mintSoft
        AppRoute.Reject -> c.red to c.redSoft
        else -> c.accentText to c.accentSoft
    }
    Row(
        Modifier.width(118.dp).height(34.dp).clip(RoundedCornerShape(Radius.control)).background(bg).clickable(enabled = !AppModel.savingRouting, onClick = onClick).padding(horizontal = Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(route?.let(::routeLabel) ?: placeholder, fontSize = FontSize.caption, fontWeight = FontWeight.SemiBold, color = fg, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Box(Modifier.rotate(90f)) { Icon(IconName.CHEVRON_RIGHT, IconSize.xs, fg, IconWeight.heavy) }
    }
}

/** 选择去向的底部面板：先选种类，地区和节点再进一层。 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun RouteSheet(p: RoutePick, close: () -> Unit) {
    val c = Theme.colors
    val r = AppModel.routing
    var step by remember { mutableStateOf("") }
    val choose = { route: AppRoute -> close(); p.onPick(route) }
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.surface) {
        Column(Modifier.fillMaxWidth().heightIn(max = 520.dp).verticalScroll(rememberScrollState()).padding(start = Space.m, end = Space.m, bottom = Space.xxl)) {
            val title = when (step) { "region" -> L("route.pick_region"); "node" -> L("route.pick_node"); else -> p.title }
            Row(Modifier.padding(horizontal = Space.l, vertical = Space.m), verticalAlignment = Alignment.CenterVertically) {
                if (step.isNotEmpty()) LinkButton(L("routing.back")) { step = "" }
                Text(title, fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            when (step) {
                "region" -> r?.regions?.forEach { x ->
                    val route = AppRoute.Region(x.code)
                    SheetItem(IconName.GLOBE, regionName(x.code), "${x.nodes}", p.current == route) { choose(route) }
                }
                "node" -> r?.nodes?.forEach { n ->
                    val route = AppRoute.Node(n.name)
                    SheetItem(null, NodeFlag.displayName(n.name), if (n.region == "other") null else regionName(n.region), p.current == route) { choose(route) }
                }
                else -> {
                    p.follow?.let { (text, action) ->
                        SheetItem(IconName.REFRESH, text, null, false) { close(); action() }
                        RowDivider()
                    }
                    SheetItem(IconName.ROUTE, L("route.main"), AppModel.mainGroup?.now?.let { NodeFlag.displayName(it) }, p.current == AppRoute.Main) { choose(AppRoute.Main) }
                    if (!r?.regions.isNullOrEmpty()) SheetItem(IconName.BOLT, L("route.pick_region"), null, p.current is AppRoute.Region, more = true) { step = "region" }
                    if (!r?.nodes.isNullOrEmpty()) SheetItem(IconName.LOCK, L("route.pick_node"), null, p.current is AppRoute.Node, more = true) { step = "node" }
                    RowDivider()
                    SheetItem(IconName.ARROW_RIGHT, L("custom.target_direct"), null, p.current == AppRoute.Direct) { choose(AppRoute.Direct) }
                    if (p.allowReject) SheetItem(IconName.CLOSE, L("custom.target_reject"), null, p.current == AppRoute.Reject) { choose(AppRoute.Reject) }
                }
            }
        }
    }
}

@Composable
private fun SheetItem(icon: IconName?, text: String, detail: String?, selected: Boolean, more: Boolean = false, onClick: () -> Unit) {
    val c = Theme.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.control)).clickable(onClick = onClick).padding(horizontal = Space.l).heightIn(min = 48.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, IconSize.m, c.text2)
            Spacer(Modifier.width(Space.l))
        }
        Text(text, fontSize = FontSize.body, color = if (selected) c.accentText else c.text, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        if (!detail.isNullOrEmpty()) Text(detail, fontSize = FontSize.caption, color = c.text3, maxLines = 1, modifier = Modifier.padding(start = Space.m))
        if (selected || more) {
            Spacer(Modifier.width(Space.m))
            Icon(if (more) IconName.CHEVRON_RIGHT else IconName.CHECK, IconSize.s, if (selected) c.accentText else c.text3, IconWeight.bold)
        }
    }
}

// MARK: 子页面

@Composable
fun SubPageHeader(title: String, back: () -> Unit, trailing: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(bottom = Space.l), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.rotate(180f)) { IconAction(IconName.CHEVRON_RIGHT, onClick = back) }
        Spacer(Modifier.width(Space.s))
        Text(title, fontSize = FontSize.title3, fontWeight = FontWeight.SemiBold, color = Theme.colors.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        trailing()
    }
}

@Composable
private fun DetailPage(id: String, back: () -> Unit, pick: (RoutePick) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    LaunchedEffect(id) { m.refreshRoutingDomains(id) }
    val r = m.routing ?: return
    val a = (r.apps + r.discovered).firstOrNull { it.id == id }
    if (a == null) {
        LaunchedEffect(Unit) { back() } // 已移除
        return
    }
    LazyColumn(Modifier.fillMaxWidth().padding(horizontal = Space.xl), contentPadding = PaddingValues(top = Space.xl, bottom = 96.dp)) {
        item {
            SubPageHeader(a.name, back)
            Card {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    LetterAvatar(a.name)
                    Spacer(Modifier.width(Space.l))
                    Column(Modifier.weight(1f)) {
                        Text(L("routing.route_title"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                        StatusText(a.route, summary(a))
                    }
                    Spacer(Modifier.width(Space.m))
                    RouteButton(a.route, "") { pick(pickFor(a)) }
                }
            }
            SectionLabel(L("routing.recent_domains"))
            Text(L("routing.recent_hint"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(bottom = Space.m))
            Card(padding = 0.dp) {
                Column(Modifier.padding(horizontal = Space.xl)) {
                    if (m.routingDomains.isEmpty()) Text(L("routing.no_domains"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(vertical = Space.xl))
                    m.routingDomains.forEach { DomainRow(it, a.id, L("route.follow_app"), pick) }
                }
            }
            Column(Modifier.padding(top = Space.l), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                if (a.category) Text(L("routing.category_note"), fontSize = FontSize.caption, color = c.text3)
                if (a.size > 0u) Text(L("routing.basis", a.size), fontSize = FontSize.caption, color = c.text3)
            }
        }
    }
}

@Composable
private fun AddPage(back: () -> Unit, custom: () -> Unit, added: (String) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    var query by rememberSaveable { mutableStateOf("") }
    var list by remember { mutableStateOf<List<CatalogAppInfo>>(emptyList()) }
    LaunchedEffect(query) { list = m.searchCatalog(query) }
    LazyColumn(Modifier.fillMaxWidth().padding(horizontal = Space.xl), contentPadding = PaddingValues(top = Space.xl, bottom = 96.dp)) {
        item {
            SubPageHeader(L("routing.add_title"), back)
            InputField(query, { query = it }, L("routing.add_search"), Modifier.fillMaxWidth(), icon = IconName.SEARCH)
            Spacer(Modifier.height(Space.m))
            SecondaryButton(L("routing.custom_new"), Modifier.fillMaxWidth(), icon = IconName.PLUS, onClick = custom)
        }
        if (list.isEmpty()) item { EmptyState(IconName.SEARCH, L("routing.not_found", query)) }
        list.groupBy { it.category }.toSortedMap(compareByDescending { it }).forEach { (category, group) ->
            item { SectionLabel(L(if (category) "routing.categories" else "routing.apps")) }
            items(group, key = { it.id }) { x ->
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.control))
                        .clickable(enabled = !x.configured && !m.savingRouting) { m.setAppRoute(listOf(x.id), x.name, AppRoute.Main, L("routing.added", x.name)) { added(x.id) } }
                        .padding(vertical = Space.m),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    LetterAvatar(x.name, 34.dp)
                    Spacer(Modifier.width(Space.l))
                    Column(Modifier.weight(1f)) {
                        Text(x.name, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                        Text(L("routing.domain_rules", x.size), fontSize = FontSize.caption, color = c.text3)
                    }
                    if (x.configured) Text(L("routing.already"), fontSize = FontSize.caption, color = c.text3) else Icon(IconName.PLUS, IconSize.m, c.text2)
                }
            }
        }
    }
}

@Composable
private fun CustomPage(back: () -> Unit, added: (String) -> Unit) {
    val m = AppModel
    var name by rememberSaveable { mutableStateOf("") }
    var entries by rememberSaveable { mutableStateOf("") }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.l)) {
        SubPageHeader(L("routing.custom_new"), back)
        InputField(name, { name = it }, L("routing.custom_name"), Modifier.fillMaxWidth())
        InputField(entries, { entries = it }, L("routing.custom_entries"), Modifier.fillMaxWidth().heightIn(min = 140.dp), singleLine = false, textStyle = Type.mono)
        PrimaryButton(L("routing.create"), Modifier.fillMaxWidth(), enabled = name.isNotBlank() && entries.isNotBlank(), loading = m.savingRouting) {
            m.addCustomApp(name, entries.lines(), added)
        }
    }
}
