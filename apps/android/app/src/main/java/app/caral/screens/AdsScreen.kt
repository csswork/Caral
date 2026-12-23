package app.caral.screens

import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import app.caral.AppModel
import app.caral.AppNames
import app.caral.OwnerServer
import app.caral.ui.Card
import app.caral.ui.FontSize
import app.caral.ui.Fmt
import app.caral.ui.Icon
import app.caral.ui.IconAction
import app.caral.ui.IconBadge
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.IconWeight
import app.caral.ui.L
import app.caral.ui.LetterAvatar
import app.caral.ui.LinkButton
import app.caral.ui.PrimaryButton
import app.caral.ui.Radius
import app.caral.ui.RowDivider
import app.caral.ui.ScreenPadding
import app.caral.ui.SecondaryButton
import app.caral.ui.SectionLabel
import app.caral.ui.Space
import app.caral.ui.Tag
import app.caral.ui.Theme
import app.caral.ui.Type
import kotlinx.coroutines.delay
import uniffi.caral_ffi.AdAppInfo
import uniffi.caral_ffi.AdSourceInfo
import uniffi.caral_ffi.AdsInfo
import uniffi.caral_ffi.ProxyMode

/** 应用打不开时全部暂停多久 */
private const val PAUSE_SECS = 300u

/** 页面显示期间定期刷新；暂停倒计时要每秒更新。 */
@Composable
fun AdsRefresher(seconds: Int) {
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(Unit) {
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) { // 切到后台时停下
            while (true) {
                AppModel.refreshAds()
                delay(if ((AppModel.ads?.pausedSecs ?: 0u) > 0u) 1000L else seconds * 1000L)
            }
        }
    }
}

@Composable
fun AdsSwitch(a: AdsInfo) {
    val c = Theme.colors
    Switch(
        checked = a.enabled, onCheckedChange = { AppModel.setAds(it, a.strong) }, enabled = !AppModel.savingAds,
        colors = SwitchDefaults.colors(checkedTrackColor = c.primary, checkedThumbColor = c.onPrimary, uncheckedTrackColor = c.inset, uncheckedThumbColor = c.text3, uncheckedBorderColor = c.strokeStrong),
    )
}

/** 当前状态的一句话：为什么没在拦，或者今天拦了多少。 */
@Composable
fun AdsStatus(a: AdsInfo) {
    val c = Theme.colors
    val m = AppModel
    val (text, color) = when {
        m.savingAds -> L("ads.applying") to c.text3
        !a.enabled -> L("ads.off_hint") to c.text3
        !m.connected -> L("ads.not_connected") to c.amber
        m.mode != ProxyMode.RULE -> L("ads.wrong_mode") to c.amber
        a.pausedSecs > 0u -> L("ads.paused", countdown(a.pausedSecs)) to c.amber
        else -> L("ads.today", a.today) to c.text3
    }
    Text(text, fontSize = FontSize.caption, color = color)
}

private fun countdown(secs: UInt) = "${secs / 60u}:${(secs % 60u).toString().padStart(2, '0')}"

private fun blocking(a: AdsInfo) = a.enabled && a.pausedSecs == 0u && AppModel.connected && AppModel.mode == ProxyMode.RULE

private sealed interface AdSheet {
    data object Strong : AdSheet
    data object Sources : AdSheet
    data object Fix : AdSheet
    data class App(val app: String, val fix: Boolean = false) : AdSheet
    data class Allow(val domain: String, val app: String) : AdSheet
}

/** 「拦截广告」页，从首页连接卡进入。 */
@Composable
fun AdsScreen(back: () -> Unit) {
    val c = Theme.colors
    val m = AppModel
    var sheet by remember { mutableStateOf<AdSheet?>(null) }
    BackHandler(onBack = back)
    AdsRefresher(3)
    val a = m.ads
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(ScreenPadding)) {
        SubPageHeader(L("ads.title"), back)
        if (a == null) return@Column
        if (a.enabled && m.connected && m.mode != ProxyMode.RULE) {
            Note(L("ads.mode_note"), L("ads.mode_switch")) { m.setMode(ProxyMode.RULE) }
            Spacer(Modifier.height(Space.l))
        }
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val on = blocking(a)
                IconBadge(if (a.enabled) IconName.SHIELD_CHECK else IconName.SHIELD, if (on) c.mint else c.text2, if (on) c.mintSoft else c.inset)
                Spacer(Modifier.width(Space.l))
                Column(Modifier.weight(1f)) {
                    Text(L("ads.title"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                    AdsStatus(a)
                }
                Spacer(Modifier.width(Space.m))
                AdsSwitch(a)
            }
        }
        if (!a.enabled) {
            Text(L("ads.intro") + L("ads.limit"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(Space.xs).padding(top = Space.m))
        } else {
            Enabled(a) { sheet = it }
        }
    }
    sheet?.let { s -> Sheet(s, open = { sheet = it }) { sheet = null } }
}

@Composable
private fun ColumnScope.Enabled(a: AdsInfo, open: (AdSheet) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    SectionLabel(L("ads.strength"))
    Card(padding = 0.dp) {
        Strength(L("ads.standard"), L("ads.standard_hint"), !a.strong) { m.setAds(true, false) }
        RowDivider(Space.xl)
        Strength(L("ads.strong"), L("ads.strong_hint"), a.strong) { open(AdSheet.Strong) }
    }
    Text(L("ads.limit"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(horizontal = Space.xs, vertical = Space.m))
    Card(padding = 0.dp) {
        val used = a.sources.filter { it.inUse }
        val missing = used.any { it.count == 0u }
        LinkRow(L("ads.sources"), if (missing) L("ads.sources_missing") else used.joinToString(L("ads.sep")) { sourceName(it.id) }, if (missing) c.amber else c.text3) { open(AdSheet.Sources) }
    }
    Spacer(Modifier.height(Space.l))
    if (a.pausedSecs > 0u) {
        Note(L("ads.paused", countdown(a.pausedSecs)), L("ads.resume")) { m.pauseAds(0u) }
    } else {
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(L("ads.fix_title"), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                    Text(L("ads.fix_hint"), fontSize = FontSize.caption, color = c.text3)
                }
                Spacer(Modifier.width(Space.m))
                SecondaryButton(L("ads.fix_pick")) { open(AdSheet.Fix) }
            }
        }
    }
    SectionLabel(L("ads.apps_today"))
    Card(Modifier.fillMaxWidth(), padding = 0.dp) {
        if (a.apps.isEmpty()) Text(L("ads.apps_empty"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(Space.xl))
        a.apps.forEachIndexed { i, x ->
            if (i > 0) RowDivider(Space.xl)
            AppRow(x, Fmt.relative(x.last)) { open(AdSheet.App(x.app)) }
        }
    }
    if (Build.VERSION.SDK_INT < 29) {
        Text(L("ads.old_android"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(horizontal = Space.xs, vertical = Space.m))
    }
    val count = a.appsOff.size + a.allow.size
    if (count > 0) {
        SectionLabel(L("ads.exceptions", count))
        Card(padding = 0.dp) {
            a.appsOff.forEachIndexed { i, app ->
                if (i > 0) RowDivider(Space.xl)
                ExceptionRow(AppNames.label(app), L("ads.exc_app"), avatar = app) { m.setAdsApp(app, true) }
            }
            a.allow.forEachIndexed { i, x ->
                if (i > 0 || a.appsOff.isNotEmpty()) RowDivider(Space.xl)
                ExceptionRow(x.domain, if (x.app.isEmpty()) L("ads.exc_all") else L("ads.exc_in", AppNames.label(x.app)), mono = true) { m.setAdsAllow(x.domain, x.app, false) }
            }
        }
    }
}

// MARK: 行

@Composable
private fun Note(text: String, action: String, onClick: () -> Unit) {
    val c = Theme.colors
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(Radius.control)).background(c.amberSoft).padding(horizontal = Space.l, vertical = Space.m),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, fontSize = FontSize.footnote, color = c.amber, modifier = Modifier.weight(1f))
        LinkButton(action, c.amber, onClick)
    }
}

@Composable
private fun Strength(title: String, hint: String, selected: Boolean, onClick: () -> Unit) {
    val c = Theme.colors
    Row(
        Modifier.fillMaxWidth().clickable(enabled = !selected && !AppModel.savingAds, onClick = onClick).padding(horizontal = Space.xl, vertical = Space.l),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(if (selected) IconName.CHECK_CIRCLE else IconName.CIRCLE, IconSize.l, if (selected) c.accentText else c.text3)
        Spacer(Modifier.width(Space.l))
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
            Text(hint, fontSize = FontSize.footnote, color = c.text3)
        }
    }
}

@Composable
private fun LinkRow(title: String, hint: String, hintColor: Color, onClick: () -> Unit) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
            Text(hint, fontSize = FontSize.caption, color = hintColor)
        }
        Icon(IconName.CHEVRON_RIGHT, IconSize.s, c.text3, IconWeight.bold)
    }
}

/** 应用图标；拿不到图标的用字母，不清楚来源的用问号。 */
@Composable
private fun AppAvatar(app: String, size: Dp = 34.dp) {
    val c = Theme.colors
    val icon = AppNames.icon(app)
    when {
        icon != null -> Image(icon, null, Modifier.size(size).clip(RoundedCornerShape(Radius.control)))
        app.isEmpty() || app == OwnerServer.SYSTEM -> Box(Modifier.size(size).clip(RoundedCornerShape(Radius.control)).background(c.inset), contentAlignment = Alignment.Center) {
            if (app.isEmpty()) Text("?", fontSize = FontSize.callout, fontWeight = FontWeight.Bold, color = c.text2) else Icon(IconName.CHIP, IconSize.m, c.text2, IconWeight.bold)
        }
        else -> LetterAvatar(AppNames.label(app), size)
    }
}

@Composable
private fun AppRow(x: AdAppInfo, hint: String, onClick: () -> Unit) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = Space.xl, vertical = Space.m), verticalAlignment = Alignment.CenterVertically) {
        AppAvatar(x.app)
        Spacer(Modifier.width(Space.l))
        Column(Modifier.weight(1f)) {
            Text(AppNames.label(x.app), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(hint, fontSize = FontSize.caption, color = c.text3, maxLines = 1)
        }
        Spacer(Modifier.width(Space.m))
        if (x.off) Tag(L("ads.app_off"), c.mint, c.mintSoft) else Text(L("ads.times", x.count), fontSize = FontSize.footnote, color = c.text3)
        Spacer(Modifier.width(Space.s))
        Icon(IconName.CHEVRON_RIGHT, IconSize.s, c.text3, IconWeight.bold)
    }
}

@Composable
private fun ExceptionRow(title: String, hint: String, avatar: String? = null, mono: Boolean = false, restore: () -> Unit) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().padding(start = Space.xl, end = Space.m, top = Space.m, bottom = Space.m), verticalAlignment = Alignment.CenterVertically) {
        if (avatar != null) {
            AppAvatar(avatar)
            Spacer(Modifier.width(Space.l))
        }
        Column(Modifier.weight(1f)) {
            if (mono) Text(title, style = Type.mono, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            else Text(title, fontSize = FontSize.body, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(hint, fontSize = FontSize.caption, color = c.text3)
        }
        LinkButton(L("ads.restore"), onClick = restore)
    }
}

// MARK: 底部面板

private fun sourceName(id: String) = L("ads.src_$id")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Sheet(s: AdSheet, open: (AdSheet) -> Unit, close: () -> Unit) {
    val c = Theme.colors
    val a = AppModel.ads ?: return
    ModalBottomSheet(onDismissRequest = close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = c.surface) {
        Column(Modifier.fillMaxWidth().heightIn(max = 560.dp).verticalScroll(rememberScrollState()).padding(bottom = Space.xxl)) {
            when (s) {
                AdSheet.Strong -> StrongSheet(close)
                AdSheet.Sources -> SourcesSheet(a)
                AdSheet.Fix -> FixSheet(a, open, close)
                is AdSheet.App -> AppSheet(a, s, open)
                is AdSheet.Allow -> AllowSheet(s, close)
            }
        }
    }
}

@Composable
private fun SheetTitle(title: String, hint: String? = null) {
    val c = Theme.colors
    Column(Modifier.padding(horizontal = Space.xl).padding(bottom = Space.l)) {
        Text(title, fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold, color = c.text)
        if (hint != null) Text(hint, fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(top = Space.xs))
    }
}

@Composable
private fun StrongSheet(close: () -> Unit) {
    SheetTitle(L("ads.strong_title"), L("ads.strong_detail"))
    Row(Modifier.padding(horizontal = Space.xl), horizontalArrangement = Arrangement.spacedBy(Space.m)) {
        SecondaryButton(L("ads.strong_no"), Modifier.weight(1f), onClick = close)
        PrimaryButton(L("ads.strong_yes"), Modifier.weight(1f)) { close(); AppModel.setAds(true, true) }
    }
}

@Composable
private fun SourcesSheet(a: AdsInfo) {
    val c = Theme.colors
    val m = AppModel
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) { SheetTitle(L("ads.sources")) }
        IconAction(IconName.REFRESH, Modifier.padding(end = Space.m, bottom = Space.l), loading = m.updatingAds) { m.updateAdLists() }
    }
    a.sources.forEachIndexed { i, s ->
        if (i > 0) RowDivider(Space.xl)
        Row(Modifier.padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(sourceName(s.id), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
                Text(L("ads.src_${s.id}_hint"), fontSize = FontSize.caption, color = c.text3)
                Text(sourceStatus(s), fontSize = FontSize.caption, color = if (s.inUse && s.count == 0u) c.amber else c.text3)
            }
            Spacer(Modifier.width(Space.m))
            if (s.inUse) Tag(L("ads.src_used"), c.accentText, c.accentSoft) else Tag(L("ads.src_strong_only"))
        }
    }
    RowDivider(Space.xl)
    Text(L("ads.sources_note"), fontSize = FontSize.caption, color = c.text3, modifier = Modifier.padding(horizontal = Space.xl, vertical = Space.l))
}

private fun sourceStatus(s: AdSourceInfo): String {
    if (s.count == 0u) return L("ads.src_missing")
    val n = L("ads.src_count", s.count)
    return s.checkedAt?.let { n + " · " + L("ads.src_checked", Fmt.relative(it)) } ?: n
}

/** 「哪个应用打不开？」：刚拦过的排在最前。 */
@Composable
private fun FixSheet(a: AdsInfo, open: (AdSheet) -> Unit, close: () -> Unit) {
    val c = Theme.colors
    if (!blocking(a)) {
        SheetTitle(L("ads.which"), L("ads.which_idle"))
        return
    }
    val apps = a.apps.filter { it.app.isNotEmpty() }.sortedByDescending { it.last }
    SheetTitle(L("ads.which"), L(if (apps.isEmpty()) "ads.which_none" else "ads.which_hint"))
    apps.forEach { x -> AppRow(x, L("ads.blocked_ago", Fmt.relative(x.last))) { open(AdSheet.App(x.app, fix = true)) } }
    RowDivider(Space.xl)
    Option(IconName.CLOCK, L("ads.pause_all"), L("ads.pause_hint")) { close(); AppModel.pauseAds(PAUSE_SECS) }
}

@Composable
private fun Option(icon: IconName, title: String, hint: String, onClick: () -> Unit) {
    val c = Theme.colors
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = Space.xl, vertical = Space.l), verticalAlignment = Alignment.CenterVertically) {
        IconBadge(icon, c.text2, c.inset)
        Spacer(Modifier.width(Space.l))
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
            Text(hint, fontSize = FontSize.footnote, color = c.text3)
        }
    }
}

/** 一个应用：单独关掉拦截，或只放行某个域名。 */
@Composable
private fun AppSheet(a: AdsInfo, s: AdSheet.App, open: (AdSheet) -> Unit) {
    val c = Theme.colors
    val m = AppModel
    val x = a.apps.firstOrNull { it.app == s.app }
    val off = s.app in a.appsOff
    Row(Modifier.padding(horizontal = Space.xl).padding(bottom = Space.l), verticalAlignment = Alignment.CenterVertically) {
        AppAvatar(s.app, 44.dp)
        Spacer(Modifier.width(Space.l))
        Column(Modifier.weight(1f)) {
            Text(AppNames.label(s.app), fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(L("ads.today", x?.count ?: 0u), fontSize = FontSize.caption, color = c.text3)
        }
    }
    if (s.app.isEmpty()) {
        Text(L("ads.unknown_hint"), fontSize = FontSize.footnote, color = c.text2, modifier = Modifier.padding(horizontal = Space.xl).padding(bottom = Space.m))
    } else {
        if (s.fix) {
            Text(
                L(if (off) "ads.fix_after" else "ads.fix_before"), fontSize = FontSize.footnote, color = c.accentText,
                modifier = Modifier.padding(horizontal = Space.xl).fillMaxWidth().clip(RoundedCornerShape(Radius.control)).background(c.accentSoft).padding(Space.l),
            )
        }
        app.caral.ui.ToggleRow(null, L("ads.app_toggle"), L(if (off) "ads.app_toggle_off" else "ads.app_toggle_on"), !off, enabled = !m.savingAds) { m.setAdsApp(s.app, it) }
    }
    Column(Modifier.alpha(if (off) 0.5f else 1f)) {
        x?.domains?.take(50)?.forEach { d ->
            Row(Modifier.padding(start = Space.xl, end = Space.m, top = Space.s, bottom = Space.s), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(listOf(d.platform, L("ads.times", d.count)).filter { it.isNotEmpty() }.joinToString(" · "), fontSize = FontSize.footnote, color = c.text2)
                    Text(d.domain, style = Type.mono, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Spacer(Modifier.width(Space.m))
                if (d.allowed) Tag(L("ads.allowed"), c.mint, c.mintSoft)
                else if (!off && !m.savingAds) LinkButton(L("ads.allow")) { open(AdSheet.Allow(d.domain, s.app)) }
            }
        }
    }
}

@Composable
private fun AllowSheet(s: AdSheet.Allow, close: () -> Unit) {
    val m = AppModel
    val name = AppNames.label(s.app)
    val root = rootDomain(s.domain)
    val known = s.app.isNotEmpty()
    val allow = { domain: String, app: String -> close(); m.setAdsAllow(domain, app, true) }
    SheetTitle(L("ads.allow_title"), s.domain)
    if (known) Option(IconName.CHECK, L("ads.allow_in", name), L("ads.allow_in_hint")) { allow(s.domain, s.app) }
    Option(IconName.GLOBE, L("ads.allow_all"), L("ads.allow_all_hint")) { allow(s.domain, "") }
    if (root != s.domain) {
        Option(IconName.LAYERS, L("ads.allow_root", root), if (known) L("ads.allow_root_in", name) else L("ads.allow_root_all")) { allow(root, s.app) }
    }
}

/** 注册域名：example.com、example.com.cn。 */
private fun rootDomain(d: String): String {
    val p = d.split('.')
    val double = p.size > 2 && p.last().length == 2 && p[p.size - 2] in setOf("com", "net", "org", "gov", "edu", "co", "ac")
    return p.takeLast(if (double) 3 else 2).joinToString(".")
}
