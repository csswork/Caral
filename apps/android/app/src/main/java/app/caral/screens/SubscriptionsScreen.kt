package app.caral.screens

import androidx.compose.foundation.background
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
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.caral.AppModel
import app.caral.ui.Card
import app.caral.ui.FontSize
import app.caral.ui.Fmt
import app.caral.ui.Icon
import app.caral.ui.IconAction
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.InputField
import app.caral.ui.L
import app.caral.ui.LetterAvatar
import app.caral.ui.PageHeader
import app.caral.ui.PrimaryButton
import app.caral.ui.ScreenPadding
import app.caral.ui.SecondaryButton
import app.caral.ui.Space
import app.caral.ui.Tag
import app.caral.ui.Theme
import uniffi.caral_ffi.ProfileInfo

@Composable
fun SubscriptionsScreen() {
    val m = AppModel
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(ScreenPadding)) {
        PageHeader(L("subs.title"), L("subs.subtitle"))
        AddSubscriptionRow()
        Spacer(Modifier.height(Space.l))
        val active = m.activeProfiles
        if (active.size > 1) {
            Text(L("subs.merged_hint", m.currentProfile?.name.orEmpty()), fontSize = FontSize.footnote, color = Theme.colors.text2)
            Spacer(Modifier.height(Space.m))
        }
        // 正在使用的排在最前，主订阅第一
        val list = m.profiles.sortedBy { p -> active.indexOf(p.id).let { if (it < 0) active.size else it } }
        list.forEach { p ->
            ProfileCard(p)
            Spacer(Modifier.height(Space.m))
        }
    }
}

@Composable
fun AddSubscriptionRow(onAdded: () -> Unit = {}) {
    val m = AppModel
    val clipboard = LocalClipboardManager.current
    var url by rememberSaveable { mutableStateOf("") }
    Column(verticalArrangement = Arrangement.spacedBy(Space.m)) {
        InputField(url, { url = it }, L("subs.placeholder"), Modifier.fillMaxWidth(), icon = IconName.LINK)
        Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            SecondaryButton(L("subs.paste"), Modifier.weight(1f), icon = IconName.CLIPBOARD) {
                clipboard.getText()?.text?.trim()?.let { url = it }
            }
            PrimaryButton(if (m.busy) L("subs.adding") else L("subs.add"), Modifier.weight(1f), enabled = url.isNotBlank(), loading = m.busy) {
                m.addSubscription(url) { url = ""; onAdded() }
            }
        }
    }
}

@Composable
private fun ProfileCard(p: ProfileInfo) {
    val c = Theme.colors
    val m = AppModel
    val active = m.activeProfiles
    val inUse = p.id in active
    val together = inUse && active.size > 1
    val main = p.id == active.firstOrNull()
    // 已有几个订阅一起使用时，「使用」会替换掉它们，按钮上写明
    val useTitle = L(if (active.size > 1) "subs.use_only" else "subs.use")
    var menu by remember { mutableStateOf(false) }
    var renaming by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    Card(highlighted = inUse) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            LetterAvatar(p.name)
            Spacer(Modifier.width(Space.l))
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(p.name, fontSize = FontSize.callout, fontWeight = FontWeight.SemiBold, color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                    if (inUse) {
                        Spacer(Modifier.width(Space.s))
                        Tag(L(if (!together) "subs.in_use" else if (main) "subs.main" else "subs.merged"), tint = c.accentText, background = c.accentSoft, dot = true)
                    }
                }
                Spacer(Modifier.height(Space.xs))
                Row(horizontalArrangement = Arrangement.spacedBy(Space.m), verticalAlignment = Alignment.CenterVertically) {
                    Meta(IconName.SERVER, L("subs.nodes", p.nodes))
                    if (p.updatedAt > 0) Meta(IconName.CLOCK, L("subs.updated", Fmt.relative(p.updatedAt)))
                }
                Spacer(Modifier.height(2.dp))
                if (p.remote) Meta(IconName.SYNC, L("subs.every_hours", p.updateIntervalHours)) else Meta(IconName.DRIVE, L("subs.local"))
            }
            if (p.remote) IconAction(IconName.REFRESH, loading = m.updatingId == p.id) { m.updateSubscription(p.id) }
            Box {
                IconAction(IconName.MORE) { menu = true }
                DropdownMenu(menu, { menu = false }) {
                    if (!inUse) DropdownMenuItem({ Text(useTitle) }, onClick = { menu = false; m.useProfile(p.id) })
                    if (together && !main) DropdownMenuItem({ Text(L("subs.make_main")) }, onClick = { menu = false; m.makeMainProfile(p.id) })
                    if (together) {
                        DropdownMenuItem({ Text(L("subs.use_only")) }, onClick = { menu = false; m.useProfile(p.id) })
                        DropdownMenuItem({ Text(L("subs.stop")) }, onClick = { menu = false; m.removeActiveProfile(p.id) })
                    }
                    DropdownMenuItem({ Text(L("subs.rename")) }, onClick = { menu = false; renaming = true })
                    DropdownMenuItem({ Text(L("common.delete"), color = c.red) }, onClick = { menu = false; deleting = true })
                }
            }
        }
        if (!inUse) {
            Spacer(Modifier.height(Space.m))
            Row(horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                if (active.isNotEmpty()) SecondaryButton(L("subs.use_together"), Modifier.weight(1f)) { m.addActiveProfile(p.id) }
                PrimaryButton(useTitle, Modifier.weight(1f)) { m.useProfile(p.id) }
            }
        }
        if (p.totalBytes > 0u || p.expireAt != null) {
            Spacer(Modifier.height(Space.l))
            if (p.totalBytes > 0u) {
                val ratio = (p.usedBytes.toDouble() / p.totalBytes.toDouble()).coerceIn(0.0, 1.0)
                Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(c.inset)) {
                    Box(
                        Modifier.fillMaxWidth(ratio.toFloat()).height(6.dp).clip(RoundedCornerShape(3.dp))
                            .background(if (ratio > 0.9) c.red else c.accent),
                    )
                }
                Spacer(Modifier.height(Space.s))
                Text(
                    L("subs.used", Fmt.bytes(p.usedBytes), Fmt.bytes(p.totalBytes)) + " · ${(ratio * 100).toInt()}%",
                    fontSize = FontSize.caption, color = c.text2,
                )
            } else {
                Text(L("subs.unlimited"), fontSize = FontSize.caption, color = c.text2)
            }
            p.expireAt?.let {
                val days = Fmt.daysLeft(it)
                Text(
                    L("subs.expires_in", Fmt.date(it), days), fontSize = FontSize.caption,
                    color = if (days < 7) c.red else c.text2, modifier = Modifier.padding(top = 2.dp),
                )
            }
        }
    }
    if (renaming) {
        var name by remember { mutableStateOf(p.name) }
        AlertDialog(
            onDismissRequest = { renaming = false },
            title = { Text(L("subs.rename")) },
            text = { InputField(name, { name = it }, L("subs.name")) },
            confirmButton = { TextButton(enabled = name.isNotBlank(), onClick = { m.renameSubscription(p.id, name.trim()); renaming = false }) { Text(L("common.save")) } },
            dismissButton = { TextButton(onClick = { renaming = false }) { Text(L("common.cancel")) } },
        )
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text(L("subs.delete_confirm", p.name)) },
            text = { Text(L("subs.delete_hint")) },
            confirmButton = { TextButton(onClick = { m.removeSubscription(p.id); deleting = false }) { Text(L("common.delete"), color = c.red) } },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text(L("common.cancel")) } },
        )
    }
}

@Composable
private fun Meta(icon: IconName, text: String) {
    val c = Theme.colors
    Row(verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, IconSize.xs, c.text3)
        Spacer(Modifier.width(Space.xs))
        Text(text, fontSize = FontSize.caption, color = c.text2, maxLines = 1)
    }
}
