package app.caral.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.caral.AppModel
import app.caral.Tab
import app.caral.ui.Card
import app.caral.ui.EmptyState
import app.caral.ui.FontSize
import app.caral.ui.Icon
import app.caral.ui.IconAction
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.IconWeight
import app.caral.ui.InputField
import app.caral.ui.L
import app.caral.ui.LinkButton
import app.caral.ui.PageHeader
import app.caral.ui.PrimaryButton
import app.caral.ui.Radius
import app.caral.ui.RowDivider
import app.caral.ui.SectionLabel
import app.caral.ui.Segmented
import app.caral.ui.Space
import app.caral.ui.Tag
import app.caral.ui.Theme
import app.caral.ui.Type
import uniffi.caral_ffi.CustomRuleItem
import uniffi.caral_ffi.CustomRuleKind
import uniffi.caral_ffi.ProxyMode
import uniffi.caral_ffi.RuleTarget

@Composable
fun RulesScreen() {
    val m = AppModel
    LaunchedEffect(m.status?.profileId, m.connected) { m.refreshRules() }
    var query by rememberSaveable { mutableStateOf("") }
    var editing by remember { mutableStateOf<Int?>(null) } // -1 = 新建
    var ruleFor by remember { mutableStateOf<String?>(null) }

    val q = query.trim().lowercase()
    val shown = m.rules.filter { q.isEmpty() || it.payload.lowercase().contains(q) || it.kind.lowercase().contains(q) || it.proxy.lowercase().contains(q) }

    LazyColumn(Modifier.fillMaxWidth().padding(horizontal = Space.xl), contentPadding = androidx.compose.foundation.layout.PaddingValues(top = Space.xl, bottom = Space.huge)) {
        item {
            PageHeader(
                L("rules.title"),
                L("rules.subtitle", m.rules.size) + if (!m.connected) " · " + L("rules.from_profile") else "",
            ) {
                IconAction(IconName.ACTIVITY) { m.tab = Tab.CONNECTIONS }
                IconAction(IconName.REFRESH, loading = m.loadingRules) { m.refreshRules() }
            }
        }
        item { ProbeCard { ruleFor = it } }
        item {
            SectionLabel(L("custom.title", m.customRules.rules.size)) {
                LinkButton(L("custom.add")) { editing = -1 }
            }
            CustomRulesCard(onEdit = { editing = it })
        }
        item {
            SectionLabel(L("batch.title", m.fallbackDomains.size)) {
                if (m.fallbackDomains.isNotEmpty()) IconAction(IconName.TRASH) { m.clearFallbackDomains() }
            }
            FallbackCard { ruleFor = it }
        }
        item {
            SectionLabel(L("rules.col_payload", m.rules.size))
            InputField(query, { query = it }, L("rules.search"), Modifier.fillMaxWidth(), icon = IconName.SEARCH)
            Spacer(Modifier.height(Space.m))
        }
        if (m.rules.isEmpty()) {
            item { EmptyState(IconName.FILTER, if (m.loadingRules) L("rules.loading") else L("rules.empty")) }
        }
        items(shown.take(500)) { r ->
            val c = Theme.colors
            Row(Modifier.fillMaxWidth().padding(vertical = Space.s), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(r.payload.ifEmpty { "—" }, fontSize = FontSize.footnote, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(r.kind, fontSize = FontSize.caption, color = c.text3)
                }
                Spacer(Modifier.width(Space.m))
                if (r.custom) {
                    Tag(L("custom.badge"), tint = c.accentText, background = c.accentSoft)
                    Spacer(Modifier.width(Space.s))
                }
                Text(r.proxy, fontSize = FontSize.caption, fontWeight = FontWeight.Medium, color = routeColor(r.proxy), maxLines = 1)
            }
            RowDivider()
        }
    }

    editing?.let { idx ->
        RuleEditor(
            initial = m.customRules.rules.getOrNull(idx),
            onDismiss = { editing = null },
            onSave = { rule ->
                val list = m.customRules.rules.toMutableList()
                if (idx in list.indices) list[idx] = rule else list.add(0, rule)
                m.saveCustomRules(list)
                editing = null
            },
        )
    }
    ruleFor?.let { host ->
        AddRuleDialog(host, onDismiss = { ruleFor = null }) { target ->
            m.addRule(host, target)
            ruleFor = null
        }
    }
}

@Composable
private fun routeColor(proxy: String): androidx.compose.ui.graphics.Color {
    val c = Theme.colors
    val p = proxy.uppercase()
    return when {
        p == "DIRECT" -> c.mint
        p.startsWith("REJECT") -> c.red
        else -> c.accentText
    }
}

/** 测试规则：输入域名，看看它会走哪条规则（内核真实连接一次）。 */
@Composable
private fun ProbeCard(onAddRule: (String) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    var target by rememberSaveable { mutableStateOf("") }
    SectionLabel(L("probe.title"))
    Card {
        InputField(target, { target = it }, L("probe.placeholder"), Modifier.fillMaxWidth(), icon = IconName.SEARCH, onDone = { m.probe(target) })
        Spacer(Modifier.height(Space.m))
        PrimaryButton(if (m.probing) L("probe.testing") else L("probe.test"), Modifier.fillMaxWidth(), enabled = m.connected && target.isNotBlank(), loading = m.probing) {
            m.probe(target)
        }
        if (!m.connected) {
            Text(L("probe.connect_first"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(top = Space.m))
        }
        m.probeResult?.let { r ->
            Spacer(Modifier.height(Space.l))
            RowDivider()
            Spacer(Modifier.height(Space.l))
            if (m.mode != ProxyMode.RULE) {
                Text(L("probe.no_rule", if (m.mode == ProxyMode.GLOBAL) L("mode.global") else L("mode.direct")), fontSize = FontSize.footnote, color = c.text2)
            } else {
                ProbeLine(L("probe.rule"), if (r.matched) "${r.rule}${if (r.rulePayload.isNotEmpty()) " · ${r.rulePayload}" else ""}" else L("probe.no_log"))
                if (r.custom) Tag(L("custom.badge"), tint = c.accentText, background = c.accentSoft)
            }
            ProbeLine(L("probe.route"), r.chain.reversed().joinToString(" → ").ifEmpty { "—" })
            val status = when {
                r.ok -> L("probe.ok", r.latencyMs ?: 0u)
                else -> L("probe.failed", r.error ?: "—")
            }
            Text(status, fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = if (r.ok) c.mint else c.red, modifier = Modifier.padding(top = Space.s))
            Spacer(Modifier.height(Space.m))
            Text(L("probe.change_to"), fontSize = FontSize.caption, color = c.text3)
            Spacer(Modifier.height(Space.xs))
            LinkButton(L("custom.add")) { onAddRule(r.host) }
        }
        Text(L("probe.hint"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(top = Space.m))
    }
}

@Composable
private fun ProbeLine(label: String, value: String) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().padding(vertical = Space.xs)) {
        Text(label, fontSize = FontSize.footnote, color = c.text3, modifier = Modifier.width(72.dp))
        Text(value, fontSize = FontSize.footnote, color = c.text)
    }
}

private fun kindLabel(k: CustomRuleKind) = when (k) {
    CustomRuleKind.DOMAIN_SUFFIX -> L("custom.kind_suffix")
    CustomRuleKind.DOMAIN -> L("custom.kind_domain")
    CustomRuleKind.DOMAIN_KEYWORD -> L("custom.kind_keyword")
    CustomRuleKind.IP_CIDR -> L("custom.kind_ip")
    CustomRuleKind.PROCESS_NAME -> L("custom.kind_process")
}

private fun placeholder(k: CustomRuleKind) = when (k) {
    CustomRuleKind.DOMAIN_SUFFIX -> L("custom.ph_suffix")
    CustomRuleKind.DOMAIN -> L("custom.ph_domain")
    CustomRuleKind.DOMAIN_KEYWORD -> L("custom.ph_keyword")
    CustomRuleKind.IP_CIDR -> L("custom.ph_ip")
    CustomRuleKind.PROCESS_NAME -> L("custom.ph_process")
}

private fun targetLabel(t: RuleTarget, main: String?) = when (t) {
    RuleTarget.Proxy -> if (main != null) L("custom.target_proxy_to", main) else L("custom.target_proxy")
    RuleTarget.Direct -> L("custom.target_direct")
    RuleTarget.Reject -> L("custom.target_reject")
    is RuleTarget.Group -> t.name
}

@Composable
private fun CustomRulesCard(onEdit: (Int) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    val info = m.customRules
    Card(padding = 0.dp) {
        if (info.rules.isEmpty()) {
            Text(L("custom.empty"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(Space.xl))
        }
        info.rules.forEachIndexed { i, r ->
            Row(
                Modifier.fillMaxWidth().clickable { onEdit(i) }.padding(horizontal = Space.xl, vertical = Space.m),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(r.value, fontSize = FontSize.body, color = if (r.enabled) c.text else c.text3, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(kindLabel(r.kind) + " · " + targetLabel(r.target, info.mainGroup), fontSize = FontSize.caption, color = c.text3, maxLines = 1)
                }
                Switch(
                    checked = r.enabled,
                    onCheckedChange = { on -> m.saveCustomRules(info.rules.mapIndexed { j, x -> if (j == i) x.copy(enabled = on) else x }) },
                    colors = SwitchDefaults.colors(checkedTrackColor = c.primary, checkedThumbColor = c.onPrimary, uncheckedTrackColor = c.inset, uncheckedThumbColor = c.text3, uncheckedBorderColor = c.strokeStrong),
                )
                IconAction(IconName.TRASH) { m.saveCustomRules(info.rules.filterIndexed { j, _ -> j != i }) }
            }
            if (i != info.rules.lastIndex) RowDivider(Space.xl)
        }
        Text(L("custom.hint", info.mainGroup ?: "—"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(Space.xl))
    }
}

/** 新建 / 编辑自定义规则。 */
@Composable
private fun RuleEditor(initial: CustomRuleItem?, onDismiss: () -> Unit, onSave: (CustomRuleItem) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    var kind by remember { mutableStateOf(initial?.kind ?: CustomRuleKind.DOMAIN_SUFFIX) }
    var value by remember { mutableStateOf(initial?.value ?: "") }
    var target by remember { mutableStateOf(initial?.target ?: RuleTarget.Proxy) }
    var error by remember { mutableStateOf<String?>(null) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(if (initial == null) L("custom.add") else L("custom.edit")) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
                val kinds = listOf(CustomRuleKind.DOMAIN_SUFFIX, CustomRuleKind.DOMAIN, CustomRuleKind.DOMAIN_KEYWORD, CustomRuleKind.IP_CIDR, CustomRuleKind.PROCESS_NAME)
                kinds.chunked(3).forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(Space.s)) {
                        row.forEach { k ->
                            val sel = k == kind
                            Text(
                                kindLabel(k), fontSize = FontSize.caption, fontWeight = FontWeight.Medium, maxLines = 1,
                                color = if (sel) c.onInverse else c.text2,
                                modifier = Modifier.clip(RoundedCornerShape(Radius.tag)).background(if (sel) c.inverse else c.inset)
                                    .clickable { kind = k }.padding(horizontal = Space.m, vertical = Space.s),
                            )
                        }
                    }
                }
                InputField(value, { value = it; error = null }, placeholder(kind))
                if (kind == CustomRuleKind.PROCESS_NAME) Text(L("custom.process_hint"), fontSize = FontSize.caption, color = c.text3)
                Segmented(
                    listOf<RuleTarget>(RuleTarget.Proxy, RuleTarget.Direct, RuleTarget.Reject), target.takeIf { it !is RuleTarget.Group } ?: RuleTarget.Proxy,
                    { target = it }, label = { when (it) { RuleTarget.Proxy -> L("custom.target_proxy"); RuleTarget.Direct -> L("custom.target_direct"); else -> L("custom.target_reject") } },
                    modifier = Modifier.fillMaxWidth(),
                )
                if (target == RuleTarget.Proxy && m.customRules.mainGroup != null) {
                    Text(L("custom.proxy_means", m.customRules.mainGroup!!), fontSize = FontSize.caption, color = c.text3)
                }
                error?.let { Text(it, fontSize = FontSize.caption, color = c.red) }
            }
        },
        confirmButton = {
            TextButton(enabled = value.isNotBlank(), onClick = {
                m.checkCustomRule(CustomRuleItem(kind, value.trim(), target, initial?.enabled ?: true)) { ok, err ->
                    if (ok != null) onSave(ok) else error = err
                }
            }) { Text(L("common.save")) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(L("common.cancel")) } },
    )
}

/** 为某个域名添加规则：代理 / 直连 / 拒绝。 */
@Composable
fun AddRuleDialog(host: String, onDismiss: () -> Unit, onPick: (RuleTarget) -> Unit) {
    val c = Theme.colors
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(L("conns.add_rule")) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
                Text(host, style = Type.mono, color = c.text)
                Text(L("probe.note"), fontSize = FontSize.caption, color = c.text3)
                listOf(RuleTarget.Proxy to IconName.GLOBE, RuleTarget.Direct to IconName.ARROW_RIGHT, RuleTarget.Reject to IconName.CLOSE).forEach { (t, icon) ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.control)).background(c.inset).clickable { onPick(t) }
                            .padding(horizontal = Space.l, vertical = Space.m),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(icon, IconSize.s, c.text2, IconWeight.bold)
                        Spacer(Modifier.width(Space.m))
                        Text(targetLabel(t, AppModel.customRules.mainGroup), fontSize = FontSize.body, color = c.text)
                    }
                }
            }
        },
        confirmButton = {},
        dismissButton = { TextButton(onClick = onDismiss) { Text(L("common.cancel")) } },
    )
}

/** 兜底域名：没有命中具体规则、走了兜底策略的域名。 */
@Composable
private fun FallbackCard(onAddRule: (String) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    Card(padding = 0.dp) {
        Text(L("batch.hint_off"), fontSize = FontSize.caption, color = c.text2, modifier = Modifier.padding(start = Space.xl, end = Space.xl, top = Space.l))
        Row(Modifier.padding(start = Space.xl, end = Space.xl, top = Space.xs, bottom = Space.m), verticalAlignment = Alignment.Top) {
            Icon(IconName.LOCK, IconSize.xs, c.text3)
            Spacer(Modifier.width(Space.xs))
            Text(L("batch.storage"), fontSize = FontSize.caption, color = c.text3)
        }
        RowDivider()
        if (m.fallbackDomains.isEmpty()) {
            Text(if (m.connected) L("batch.empty") else L("batch.empty_idle"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(Space.xl))
        }
        m.fallbackDomains.take(50).forEach { d ->
            Row(
                Modifier.fillMaxWidth().clickable { onAddRule(d.domain) }.padding(horizontal = Space.xl, vertical = Space.m),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(d.domain, fontSize = FontSize.footnote, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                Text("×${d.count}", fontSize = FontSize.caption, color = c.text3, style = Type.mono)
                Spacer(Modifier.width(Space.m))
                val exit = d.exit.uppercase()
                Text(
                    when {
                        exit == "DIRECT" -> L("custom.target_direct")
                        exit.startsWith("REJECT") -> L("custom.target_reject")
                        exit.isEmpty() -> "—"
                        else -> L("custom.target_proxy")
                    },
                    fontSize = FontSize.caption, fontWeight = FontWeight.Medium, color = routeColor(exit),
                )
            }
        }
    }
}
