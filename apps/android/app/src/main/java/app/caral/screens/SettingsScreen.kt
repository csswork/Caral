package app.caral.screens

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.PowerManager
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import app.caral.AppModel
import app.caral.BuildConfig
import app.caral.Tab
import app.caral.ui.AppearancePref
import app.caral.ui.Card
import app.caral.ui.DarkColors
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
import app.caral.ui.LightColors
import app.caral.ui.LinkButton
import app.caral.ui.Localizer
import app.caral.ui.LogoMark
import app.caral.ui.PageHeader
import app.caral.ui.PrimaryButton
import app.caral.ui.Radius
import app.caral.ui.RowDivider
import app.caral.ui.ScreenPadding
import app.caral.ui.SecondaryButton
import app.caral.ui.SectionLabel
import app.caral.ui.Segmented
import app.caral.ui.Space
import app.caral.ui.Theme
import app.caral.ui.ToggleRow
import app.caral.ui.Type
import uniffi.caral_ffi.LanDeviceInfo
import uniffi.caral_ffi.checkFakeIpDomain

@Composable
fun SettingsScreen() {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(ScreenPadding)) {
        PageHeader(L("settings.title"), L("settings.subtitle"))
        AppearanceSection()
        LanguageSection()
        FakeIpSection()
        LanSyncSection()
        AiSection()
        BatterySection()
        AboutSection()
    }
}

/** 外观：三张带预览的卡片（与 macOS 版相同）。 */
@Composable
private fun AppearanceSection() {
    val c = Theme.colors
    SectionLabel(L("settings.appearance"))
    Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
        listOf(AppearancePref.SYSTEM to L("settings.follow_system"), AppearancePref.LIGHT to L("settings.light"), AppearancePref.DARK to L("settings.dark")).forEach { (p, label) ->
            val sel = AppModel.appearance == p
            Column(
                Modifier.weight(1f).clip(RoundedCornerShape(Radius.card)).background(if (sel) c.accentSoft else c.surface)
                    .border(if (sel) 1.5.dp else 1.dp, if (sel) c.accentLine else c.stroke, RoundedCornerShape(Radius.card))
                    .clickable { AppModel.changeAppearance(p) }.padding(Space.m),
            ) {
                Row(Modifier.fillMaxWidth().height(56.dp).clip(RoundedCornerShape(Radius.control))) {
                    when (p) {
                        AppearancePref.SYSTEM -> { Preview(false, Modifier.weight(1f)); Preview(true, Modifier.weight(1f)) }
                        AppearancePref.LIGHT -> Preview(false, Modifier.weight(1f))
                        AppearancePref.DARK -> Preview(true, Modifier.weight(1f))
                    }
                }
                Spacer(Modifier.height(Space.m))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(label, fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = c.text, modifier = Modifier.weight(1f), maxLines = 1)
                    Box(Modifier.size(18.dp).clip(CircleShape).background(if (sel) c.accent else Color.Transparent).border(1.dp, if (sel) c.accent else c.strokeStrong, CircleShape), contentAlignment = Alignment.Center) {
                        if (sel) Icon(IconName.CHECK, 9.dp, c.onAccent, IconWeight.heavy)
                    }
                }
            }
        }
    }
}

@Composable
private fun Preview(dark: Boolean, modifier: Modifier) {
    val p = if (dark) DarkColors else LightColors
    Column(modifier.fillMaxSize().background(p.bg).padding(Space.s), verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Box(Modifier.width(16.dp).height(5.dp).clip(RoundedCornerShape(3.dp)).background(p.accent))
        Box(Modifier.fillMaxWidth().height(14.dp).clip(RoundedCornerShape(4.dp)).background(p.surface))
        Box(Modifier.width(24.dp).height(3.dp).clip(RoundedCornerShape(2.dp)).background(p.strokeStrong))
    }
}

@Composable
private fun LanguageSection() {
    SectionLabel(L("settings.language"))
    val options = listOf(Localizer.SYSTEM) + Localizer.languages.map { it.code }
    Segmented(
        options, Localizer.preference.takeIf { it in options } ?: Localizer.SYSTEM,
        { Localizer.preference = it },
        label = { code -> if (code == Localizer.SYSTEM) L("settings.follow_system") else Localizer.languages.first { it.code == code }.name },
        modifier = Modifier.fillMaxWidth(),
    )
    // 读一下当前语言，切换后本区块也刷新
    @Suppress("UNUSED_VARIABLE") val code = Localizer.code
}

/** FakeIP：安卓始终通过 VPN（虚拟网卡）接管流量，所以一直显示；打开后才显示排除域名。 */
@Composable
private fun FakeIpSection() {
    val c = Theme.colors
    val m = AppModel
    LaunchedEffect(Unit) { m.refreshFakeIp() }
    val f = m.fakeIp ?: return
    var text by remember { mutableStateOf("") }
    var invalid by remember { mutableStateOf<List<String>>(emptyList()) }
    // 一次可以粘贴多个；合法的加入，不合法的留在输入框里并列出来
    val add = {
        if (!m.savingFakeIp) {
            val (ok, bad) = text.split(Regex("[,;，；\\s]+")).filter { it.isNotEmpty() }
                .map { it to runCatching { checkFakeIpDomain(it) }.getOrNull() }.partition { it.second != null }
            invalid = bad.map { it.first }
            text = invalid.joinToString(" ")
            val new = ok.mapNotNull { it.second }.distinct() - f.exclude.toSet()
            if (new.isNotEmpty()) m.saveFakeIp(f.enabled, f.exclude + new)
        }
    }
    SectionLabel(L("take.tun"))
    Card(padding = 0.dp) {
        ToggleRow(IconName.BOLT, L("fakeip.title"), L("fakeip.hint"), f.enabled, enabled = !m.savingFakeIp) { m.saveFakeIp(it, f.exclude) }
        if (f.enabled) {
            RowDivider()
            Column(Modifier.padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.m)) {
                Column {
                    Text(L("fakeip.exclude"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                    Text(L("fakeip.exclude_hint"), fontSize = FontSize.footnote, color = c.text3)
                }
                f.exclude.forEach { d ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.control)).background(c.inset).padding(start = Space.l),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(d, fontSize = FontSize.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        IconAction(IconName.CLOSE, enabled = !m.savingFakeIp) { m.saveFakeIp(f.enabled, f.exclude - d) }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                    InputField(text, { text = it }, L("fakeip.add_placeholder"), Modifier.weight(1f), onDone = add)
                    SecondaryButton(L("common.add"), enabled = text.isNotBlank() && !m.savingFakeIp, onClick = add)
                }
                if (invalid.isNotEmpty()) Text(L("bypass.invalid", invalid.joinToString("、")), fontSize = FontSize.footnote, color = c.red)
            }
        }
    }
}

/** 局域网同步：与 macOS 版同一套流程（配对码一次有效、端到端加密直连）。 */
@Composable
private fun LanSyncSection() {
    val c = Theme.colors
    val m = AppModel
    val info = m.lanInfo
    var pairing by remember { mutableStateOf<LanDeviceInfo?>(null) }
    var unpairing by remember { mutableStateOf<LanDeviceInfo?>(null) }
    // 点「输入配对码」后、还不能直接输入时的说明（没发现设备 / 发现了多台）
    var enterHint by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { m.refreshLan() }
    val candidates = info?.devices?.filter { !it.paired && it.online }.orEmpty()
    // 点过「输入配对码」后正好发现一台设备：直接弹出输入框
    LaunchedEffect(candidates.map { it.id }) {
        if (enterHint != null && candidates.size == 1) { enterHint = null; pairing = candidates[0] }
    }
    SectionLabel(L("lan.section"))
    Card(padding = 0.dp) {
        ToggleRow(IconName.SYNC, L("lan.enable"), L("lan.enable_hint"), info?.enabled == true) { m.setLanEnabled(it) }
        if (info != null && info.enabled) {
            RowDivider()
            Row(Modifier.fillMaxWidth().padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(L("lan.this_device", info.deviceName), fontSize = FontSize.body, color = c.text)
                    Text(L("lan.device_id", info.deviceId.take(8)), fontSize = FontSize.caption, color = c.text3, style = Type.mono)
                }
            }
            if (info.pairingCode == null) {
                // 手机屏幕窄：两个按钮单独一行
                Row(Modifier.fillMaxWidth().padding(start = Space.xl, end = Space.xl, bottom = Space.l), horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                    SecondaryButton(L("lan.enter_code_button"), icon = IconName.HASH) {
                        when (candidates.size) {
                            1 -> { enterHint = null; pairing = candidates[0] }
                            0 -> enterHint = L("lan.enter_code_none")
                            else -> enterHint = L("lan.enter_code_choose")
                        }
                    }
                    SecondaryButton(L("lan.pair_new"), icon = IconName.PLUS) { enterHint = null; m.beginLanPairing() }
                }
            }
            val code = info.pairingCode
            when {
                code != null -> Column(
                    Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.l).fillMaxWidth().clip(RoundedCornerShape(Radius.control))
                        .background(c.accentSoft).padding(Space.l),
                ) {
                    Text(L("lan.code_title"), fontSize = FontSize.footnote, color = c.text2)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(code.chunked(3).joinToString(" "), style = Type.number(FontSize.display), color = c.accentText, modifier = Modifier.weight(1f))
                        LinkButton(L("common.cancel")) { m.cancelLanPairing() }
                    }
                    Text(L("lan.code_hint", info.pairingSecsLeft), fontSize = FontSize.caption, color = c.text3)
                }
                info.pairingFailed -> Text(L("lan.pair_failed_here"), fontSize = FontSize.footnote, color = c.red, modifier = Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.l))
                info.justPaired != null -> Text(L("lan.paired_with", info.justPaired!!), fontSize = FontSize.footnote, color = c.mint, modifier = Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.l))
            }
            enterHint?.takeIf { code == null }?.let {
                Text(it, fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.l))
            }
            RowDivider()
            if (info.devices.isEmpty()) {
                Text(L("lan.searching"), fontSize = FontSize.footnote, color = c.text3, modifier = Modifier.padding(Space.xl))
            }
            info.devices.forEachIndexed { i, d ->
                DeviceRow(d, onPair = { enterHint = null; pairing = d }, onSync = { m.syncLan(d.id) }, onUnpair = { unpairing = d })
                if (i != info.devices.lastIndex) RowDivider(Space.xl)
            }
            RowDivider()
            Row(Modifier.fillMaxWidth().clickable { m.tab = Tab.SHARE }.padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
                IconBadge(IconName.SEND, c.text2, c.inset)
                Column(Modifier.weight(1f).padding(horizontal = Space.l)) {
                    Text(L("share.title"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                    Text(L("share.subtitle"), fontSize = FontSize.footnote, color = c.text3, modifier = Modifier.padding(top = 2.dp))
                }
                Icon(IconName.CHEVRON_RIGHT, IconSize.s, c.text3)
            }
            RowDivider()
            ToggleRow(IconName.KEY, L("lan.share_ai_key"), L("lan.share_ai_key_hint"), info.shareAiKey) { m.setLanShareAiKey(it) }
            RowDivider()
            Row(Modifier.padding(Space.xl), verticalAlignment = Alignment.Top) {
                Icon(IconName.LOCK, IconSize.s, c.text3)
                Spacer(Modifier.width(Space.m))
                Text(L("lan.privacy"), fontSize = FontSize.caption, color = c.text3)
            }
        }
    }
    pairing?.let { d ->
        var input by remember(d.id) { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { pairing = null },
            title = { Text(L("lan.pair") + " · " + d.name) },
            text = { InputField(input, { v -> input = v.filter(Char::isDigit).take(6) }, L("lan.enter_code"), keyboardType = KeyboardType.Number) },
            confirmButton = { TextButton(enabled = input.isNotBlank(), onClick = { m.pairLan(d.id, input.trim()); pairing = null }) { Text(L("lan.pair")) } },
            dismissButton = { TextButton(onClick = { pairing = null }) { Text(L("common.cancel")) } },
        )
    }
    unpairing?.let { d ->
        AlertDialog(
            onDismissRequest = { unpairing = null },
            title = { Text(L("lan.unpair_confirm", d.name)) },
            text = { Text(L("lan.unpair_hint")) },
            confirmButton = { TextButton(onClick = { m.unpairLan(d.id); unpairing = null }) { Text(L("lan.unpair"), color = c.red) } },
            dismissButton = { TextButton(onClick = { unpairing = null }) { Text(L("common.cancel")) } },
        )
    }
}

@Composable
private fun DeviceRow(d: LanDeviceInfo, onPair: () -> Unit, onSync: () -> Unit, onUnpair: () -> Unit) {
    val c = Theme.colors
    val busy = d.id in AppModel.lanBusy || d.syncing
    Row(Modifier.fillMaxWidth().padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
        IconBadge(IconName.MONITOR, if (d.online) c.accentText else c.text3, if (d.online) c.accentSoft else c.inset)
        Spacer(Modifier.width(Space.l))
        Column(Modifier.weight(1f)) {
            Text(d.name, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
            val state = when {
                busy -> L("lan.syncing")
                d.errorCode != null -> L("error.${d.errorCode}", d.errorDetail).takeIf { Localizer.has("error.${d.errorCode}") } ?: d.errorDetail
                !d.paired -> L("lan.nearby_hint")
                !d.online -> L("lan.offline")
                d.lastSync != null -> L("lan.last_sync", Fmt.relative(d.lastSync!!))
                else -> L("lan.never_synced")
            }
            Text(state, fontSize = FontSize.caption, color = if (d.errorCode != null) c.red else c.text3)
        }
        when {
            !d.paired && d.online -> PrimaryButton(L("lan.pair"), loading = busy, onClick = onPair)
            d.paired -> Row {
                SecondaryButton(L("lan.sync_now"), enabled = d.online && !busy, onClick = onSync)
                Spacer(Modifier.width(Space.s))
                app.caral.ui.IconAction(IconName.CLOSE, onClick = onUnpair)
            }
        }
    }
}

/** AI 判断：OpenAI 兼容接口。API Key 加密保存在本机，只写不读。 */
@Composable
private fun AiSection() {
    val c = Theme.colors
    val m = AppModel
    val cfg = m.aiConfig
    var baseUrl by remember(cfg.baseUrl) { mutableStateOf(cfg.baseUrl) }
    var model by remember(cfg.model) { mutableStateOf(cfg.model) }
    var key by remember { mutableStateOf("") }
    SectionLabel(L("ai.section"))
    Card(padding = 0.dp) {
        ToggleRow(IconName.SPARKLES, L("ai.enable"), L("ai.enable_hint"), cfg.enabled) {
            m.saveAiConfig(it, cfg.provider, cfg.baseUrl, cfg.model, null)
        }
        if (cfg.enabled) {
            RowDivider()
            Column(Modifier.padding(Space.xl), verticalArrangement = Arrangement.spacedBy(Space.m)) {
                Text(L("ai.base_url"), fontSize = FontSize.footnote, color = c.text2)
                InputField(baseUrl, { baseUrl = it }, L("ai.base_url_hint"))
                Text(L("ai.model"), fontSize = FontSize.footnote, color = c.text2)
                InputField(model, { model = it }, "deepseek-chat")
                Text(L("ai.key"), fontSize = FontSize.footnote, color = c.text2)
                InputField(key, { key = it }, if (cfg.hasKey) L("ai.key_saved") else "sk-…")
                Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                    PrimaryButton(L("common.save"), Modifier.weight(1f), enabled = baseUrl.isNotBlank() && model.isNotBlank()) {
                        m.saveAiConfig(true, if (baseUrl.contains("deepseek.com")) "deepseek" else "custom", baseUrl.trim(), model.trim(), key.trim().ifEmpty { null })
                        key = ""
                    }
                    if (cfg.hasKey) SecondaryButton(L("ai.remove_key"), tint = c.red) {
                        m.saveAiConfig(cfg.enabled, cfg.provider, cfg.baseUrl, cfg.model, "")
                    }
                }
                Text(L("ai.privacy"), fontSize = FontSize.caption, color = c.text3)
            }
        }
    }
}

/** 后台保活：电池优化白名单（安卓专有）。 */
@Composable
private fun BatterySection() {
    val c = Theme.colors
    val ctx = LocalContext.current
    val pm = ctx.getSystemService(Context.POWER_SERVICE) as PowerManager
    var exempt by remember { mutableStateOf(pm.isIgnoringBatteryOptimizations(ctx.packageName)) }
    // 从系统设置返回后刷新
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) { exempt = pm.isIgnoringBatteryOptimizations(ctx.packageName) }
    }
    SectionLabel(L("android.battery"))
    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBadge(IconName.SHIELD_CHECK, if (exempt) c.mint else c.amber, if (exempt) c.mintSoft else c.amberSoft)
            Spacer(Modifier.width(Space.l))
            Text(L("android.battery_hint"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.weight(1f))
            Spacer(Modifier.width(Space.m))
            if (exempt) {
                Text(L("android.battery_ok"), fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = c.mint)
            } else {
                SecondaryButton(L("android.battery_open")) {
                    @Suppress("BatteryLife")
                    ctx.startActivity(Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:${ctx.packageName}")))
                }
            }
        }
    }
}

@Composable
private fun AboutSection() {
    val c = Theme.colors
    val m = AppModel
    SectionLabel(L("android.about"))
    Card {
        Row(verticalAlignment = Alignment.CenterVertically) {
            LogoMark(48.dp)
            Spacer(Modifier.width(Space.l))
            Column {
                Text("Caral", fontSize = FontSize.title3, fontWeight = FontWeight.Bold, color = c.text)
                Text(L("android.version", BuildConfig.VERSION_NAME), fontSize = FontSize.footnote, color = c.text2)
                val core = m.status?.coreVersion?.takeIf { it.isNotEmpty() }
                Text(if (core != null) L("android.core", core) else L("settings.core_hint"), fontSize = FontSize.caption, color = c.text3)
            }
        }
    }
}
