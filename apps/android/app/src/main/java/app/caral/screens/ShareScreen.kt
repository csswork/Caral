package app.caral.screens

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import app.caral.AppModel
import app.caral.ShareBridge
import app.caral.ShareContent
import app.caral.SharePane
import app.caral.Tab
import app.caral.ui.Card
import app.caral.ui.ControlHeight
import app.caral.ui.EmptyState
import app.caral.ui.Fmt
import app.caral.ui.FontSize
import app.caral.ui.IconAction
import app.caral.ui.IconBadge
import app.caral.ui.Icon
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.InputField
import app.caral.ui.L
import app.caral.ui.LinkButton
import app.caral.ui.Localizer
import app.caral.ui.PageHeader
import app.caral.ui.PrimaryButton
import app.caral.ui.Radius
import app.caral.ui.RowDivider
import app.caral.ui.ScreenPadding
import app.caral.ui.SecondaryButton
import app.caral.ui.SectionLabel
import app.caral.ui.Segmented
import app.caral.ui.Space
import app.caral.ui.Tag
import app.caral.ui.Theme
import app.caral.ui.ToggleRow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import uniffi.caral_ffi.LanDeviceInfo
import uniffi.caral_ffi.LanSyncInfo
import uniffi.caral_ffi.ShareInfo
import uniffi.caral_ffi.ShareItemInfo
import uniffi.caral_ffi.ShareKind
import uniffi.caral_ffi.ShareState

/**
 * 互传：与 macOS 版相同。自己的设备在同一网络里直接连起来（自动配对，不用验证码），
 * 下面有三个各自独立的子功能：收发文字和文件、同步剪贴板、同步配置。
 */
@Composable
fun ShareScreen() {
    val m = AppModel
    val lan = m.lanInfo
    val share = m.share
    val on = lan?.enabled == true
    val paired = on && lan.devices.any { it.paired }
    var clearing by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { m.refreshLan(); m.refreshShare() }
    LazyColumn(Modifier.fillMaxSize().imePadding(), contentPadding = ScreenPadding) {
        item {
            PageHeader(L("share.title"), L("share.subtitle"))
            Segmented(
                listOf(SharePane.SEND, SharePane.HISTORY), m.sharePane, { m.sharePane = it }, Modifier.fillMaxWidth(),
                label = { L(if (it == SharePane.SEND) "share.tab_send" else "share.history") },
                icon = { if (it == SharePane.SEND) IconName.SEND else IconName.CLOCK },
            )
            Spacer(Modifier.height(Space.xl))
        }
        if (m.sharePane == SharePane.HISTORY) {
            val items = share?.items.orEmpty()
            if (items.isEmpty()) item { EmptyState(IconName.SEND, L("share.empty")) }
            else item { Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) { LinkButton(L("share.clear")) { clearing = true } } }
            itemsIndexed(items, key = { _, i -> i.id }) { i, item ->
                // 整段列表画成一张卡片：首尾圆角，中间用分隔线
                val top = if (i == 0) Radius.card else 0.dp
                val bottom = if (i == items.lastIndex) Radius.card else 0.dp
                Column(Modifier.clip(RoundedCornerShape(top, top, bottom, bottom)).background(Theme.colors.surface)) {
                    ShareRow(item)
                    if (i != items.lastIndex) RowDivider(Space.xl)
                }
            }
            return@LazyColumn
        }
        if (paired && share?.enabled == true) item { Composer(); Spacer(Modifier.height(Space.xl)) }
        item { Devices(lan) }
        if (on && share != null) item { Features(lan, share) }
        item {
            Row(Modifier.padding(top = Space.xl), verticalAlignment = Alignment.Top) {
                Icon(IconName.LOCK, IconSize.s, Theme.colors.text3)
                Spacer(Modifier.width(Space.m))
                Text(L("lan.privacy"), fontSize = FontSize.caption, color = Theme.colors.text3)
            }
        }
    }
    if (clearing) {
        AlertDialog(
            onDismissRequest = { clearing = false },
            title = { Text(L("share.clear")) },
            text = { Text(L("share.clear_hint")) },
            confirmButton = { TextButton(onClick = { m.clearShare(); clearing = false }) { Text(L("share.clear"), color = Theme.colors.red) } },
            dismissButton = { TextButton(onClick = { clearing = false }) { Text(L("common.cancel")) } },
        )
    }
}

/** 选好设备后发送：输入的文字、选择的图片和文件，或从其他应用分享来的内容。 */
@Composable
private fun Composer() {
    val c = Theme.colors
    val m = AppModel
    val devices = m.shareDevices
    var text by rememberSaveable { mutableStateOf("") }
    val pickFiles = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { m.shareUris(it) }
    val pickImages = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { m.shareUris(it) }
    // 选中的设备离线了：回到「所有在线设备」
    LaunchedEffect(devices.map { it.id }) { if (m.shareTarget != null && devices.none { it.id == m.shareTarget }) m.shareTarget = null }
    Card(padding = Space.l) {
        val pending = m.sharePending
        if (pending != null) {
            val (icon, title) = when (pending) {
                is ShareContent.Text -> IconName.LIST_ROWS to pending.text.trim()
                is ShareContent.Files -> IconName.FILE to pending.names.let { if (it.size > 1) L("share.files_more", it[0], it.size) else it[0] }
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                IconBadge(icon, c.accentText, c.accentSoft)
                Text(title, fontSize = FontSize.body, color = c.text, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(horizontal = Space.l))
                IconAction(IconName.CLOSE) { m.sharePending = null }
            }
        } else {
            InputField(text, { text = it }, L("share.placeholder_mobile"), Modifier.fillMaxWidth().heightIn(max = 160.dp), singleLine = false)
        }
        Spacer(Modifier.height(Space.l))
        // 发给谁：在线的已配对设备
        if (devices.isEmpty()) {
            Text(L("share.no_online"), fontSize = FontSize.footnote, color = c.text3)
        } else {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Space.m), verticalAlignment = Alignment.CenterVertically) {
                Text(L("share.to"), fontSize = FontSize.footnote, color = c.text3)
                if (devices.size > 1) Chip(L("share.all_devices"), m.shareTarget == null) { m.shareTarget = null }
                devices.forEach { d -> Chip(d.name, m.shareTarget == d.id || devices.size == 1) { m.shareTarget = d.id } }
            }
        }
        Spacer(Modifier.height(Space.l))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            val ready = devices.isNotEmpty()
            if (pending == null) {
                IconAction(IconName.IMAGE, enabled = ready) { pickImages.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) }
                IconAction(IconName.FILE, enabled = ready) { pickFiles.launch(arrayOf("*/*")) }
                SecondaryButton(L("share.send_clipboard"), icon = IconName.CLIPBOARD, enabled = ready) { m.shareClipboardNow() }
            }
            Spacer(Modifier.weight(1f))
            PrimaryButton(L("share.send"), icon = IconName.SEND, enabled = ready && (pending != null || text.isNotBlank())) {
                if (pending != null) m.sendPending() else m.shareText(text) { text = "" }
            }
        }
    }
}

@Composable
private fun Chip(text: String, selected: Boolean, onClick: () -> Unit) {
    val c = Theme.colors
    Box(
        Modifier.height(ControlHeight.regular).clip(RoundedCornerShape(Radius.control)).background(if (selected) c.inverse else c.inset).clickable(onClick = onClick).padding(horizontal = Space.l),
        contentAlignment = Alignment.Center,
    ) { Text(text, fontSize = FontSize.footnote, fontWeight = FontWeight.Medium, color = if (selected) c.onInverse else c.text2, maxLines = 1) }
}

/** 总开关、配对和设备列表。 */
@Composable
private fun Devices(info: LanSyncInfo?) {
    val c = Theme.colors
    val m = AppModel
    var unpairing by remember { mutableStateOf<LanDeviceInfo?>(null) }
    Card(padding = 0.dp) {
        ToggleRow(IconName.MONITOR, L("lan.enable"), L("lan.enable_hint"), info?.enabled == true) { m.setLanEnabled(it) }
        if (info == null || !info.enabled) return@Card
        RowDivider()
        // 本机名称与「配对设备」；配对期间换成倒计时和说明
        Column(Modifier.fillMaxWidth().background(if (info.pairing) c.accentSoft else Color.Transparent).padding(horizontal = Space.xl, vertical = Space.l)) {
            val left = info.pairingSecsLeft.toInt()
            Text(
                if (info.pairing) L("lan.pair_wait", "%d:%02d".format(left / 60, left % 60)) else L("lan.this_device", info.deviceName),
                fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = if (info.pairing) c.accentText else c.text,
            )
            Text(L(if (info.pairing) "lan.pair_wait_hint" else "lan.pair_new_help"), fontSize = FontSize.footnote, color = if (info.pairing) c.text2 else c.text3, modifier = Modifier.padding(top = 2.dp, bottom = Space.l))
            when {
                info.pairing -> SecondaryButton(L("lan.pair_stop")) { m.cancelLanPairing() }
                info.devices.any { it.paired } -> SecondaryButton(L("lan.pair_new"), icon = IconName.PLUS) { m.beginLanPairing() }
                else -> PrimaryButton(L("lan.pair_new"), icon = IconName.PLUS) { m.beginLanPairing() }
            }
        }
        RowDivider()
        if (info.devices.isEmpty()) Text(L("lan.searching"), fontSize = FontSize.footnote, color = c.text3, modifier = Modifier.padding(Space.xl))
        info.devices.forEachIndexed { i, d ->
            DeviceRow(d, info) { unpairing = d }
            if (i != info.devices.lastIndex) RowDivider(Space.xl)
        }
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
private fun DeviceRow(d: LanDeviceInfo, info: LanSyncInfo, onUnpair: () -> Unit) {
    val c = Theme.colors
    val busy = d.syncing || (AppModel.lanSyncing && d.paired && d.online)
    // 只有同步配置会留下错误；关掉它之后不再显示
    val failed = d.errorCode != null && info.syncConfig && d.paired && !busy
    val state = L(if (d.online) "lan.online" else "lan.offline")
    val text = when {
        busy -> L("lan.syncing")
        !d.paired -> L(if (info.pairing) "lan.nearby_waiting" else "lan.nearby_hint")
        failed -> "error.${d.errorCode}".let { if (Localizer.has(it)) L(it, d.errorDetail) else d.errorDetail }
        !info.syncConfig -> state
        d.configOff -> "$state · ${L("lan.config_off")}"
        else -> "$state · ${d.lastSync?.let { L("lan.last_sync", Fmt.relative(it)) } ?: L("lan.never_synced")}"
    }
    Row(Modifier.fillMaxWidth().padding(start = Space.xl, end = Space.m, top = Space.l, bottom = Space.l), verticalAlignment = Alignment.CenterVertically) {
        IconBadge(IconName.MONITOR, if (d.online) c.accentText else c.text3, if (d.online) c.accentSoft else c.inset)
        Column(Modifier.weight(1f).padding(horizontal = Space.l)) {
            Text(d.name, fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text)
            Text(text, fontSize = FontSize.caption, color = if (failed) c.red else c.text3)
        }
        if (d.paired) {
            if (info.syncConfig) IconAction(IconName.SYNC, enabled = d.online, loading = busy) { AppModel.syncLan() }
            IconAction(IconName.TRASH, onClick = onUnpair)
        }
    }
}

/** 三个子功能的开关。 */
@Composable
private fun Features(lan: LanSyncInfo, s: ShareInfo) {
    val m = AppModel
    SectionLabel(L("share.features"))
    Card(padding = 0.dp) {
        ToggleRow(IconName.SEND, L("share.enable"), L("share.enable_hint"), s.enabled) { m.setShareEnabled(it) }
        // 从系统设置回来时重新检查
        val context = LocalContext.current
        var canNotify by remember { mutableStateOf(true) }
        LifecycleResumeEffect(Unit) {
            canNotify = ShareBridge.canNotify(context)
            onPauseOrDispose {}
        }
        if (s.enabled && !canNotify) {
            Row(Modifier.fillMaxWidth().padding(start = Space.xl, end = Space.m, bottom = Space.l), verticalAlignment = Alignment.CenterVertically) {
                Text(L("android.share_notify_off"), fontSize = FontSize.footnote, color = Theme.colors.amber, modifier = Modifier.weight(1f))
                LinkButton(L("android.battery_open")) { ShareBridge.openNotificationSettings(context) }
            }
        }
        RowDivider()
        ToggleRow(IconName.CLIPBOARD, L("share.clipboard"), L("share.clipboard_hint"), s.clipboard) { m.setShareClipboard(it) }
        if (s.clipboard && s.clipOff.isNotEmpty()) {
            Text(L("share.clip_off", s.clipOff.joinToString("、")), fontSize = FontSize.footnote, color = Theme.colors.amber, modifier = Modifier.padding(start = Space.xl, end = Space.xl, bottom = Space.l))
        }
        RowDivider()
        ToggleRow(IconName.SYNC, L("share.config"), L("share.config_hint"), lan.syncConfig) { m.setSyncConfig(it) }
        if (lan.syncConfig) {
            RowDivider()
            ToggleRow(IconName.KEY, L("lan.share_ai_key"), L("lan.share_ai_key_hint"), lan.shareAiKey) { m.setLanShareAiKey(it) }
        }
    }
}

@Composable
private fun ShareRow(item: ShareItemInfo) {
    val c = Theme.colors
    val m = AppModel
    val active = item.transfers.any { it.state == ShareState.ACTIVE }
    var menu by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(start = Space.xl, end = Space.m, top = Space.l, bottom = Space.l), verticalAlignment = Alignment.CenterVertically) {
        val thumb by thumbnail(item, active)
        thumb?.let { Image(it.asImageBitmap(), null, Modifier.size(36.dp).clip(RoundedCornerShape(Radius.tag)), contentScale = ContentScale.Crop) }
            ?: IconBadge(
                when (item.kind) {
                    ShareKind.TEXT -> if (item.clipboard) IconName.CLIPBOARD else IconName.LIST_ROWS
                    ShareKind.IMAGE -> IconName.IMAGE
                    ShareKind.FILES -> IconName.FILE
                },
                c.text2, c.inset,
            )
        Spacer(Modifier.width(Space.l))
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.m)) {
                Text(m.shareTitle(item), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text, maxLines = if (item.kind == ShareKind.TEXT) 3 else 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                if (item.clipboard) Tag(L("share.clip_tag"))
            }
            val who = L(if (item.incoming) "share.from" else "share.sent_to", item.transfers.joinToString("、") { it.deviceName })
            Text(
                listOfNotNull(who, if (item.kind == ShareKind.TEXT) null else Fmt.bytes(item.size), Fmt.relative(item.createdAt)).joinToString(" · "),
                fontSize = FontSize.caption, color = c.text3, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            item.transfers.forEach { t ->
                when (t.state) {
                    ShareState.DONE -> {}
                    ShareState.ACTIVE -> {
                        val f = if (item.size == 0uL) 0f else (t.bytes.toFloat() / item.size.toFloat()).coerceIn(0f, 1f)
                        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = Space.xs)) {
                            LinearProgressIndicator({ f }, Modifier.weight(1f), color = c.accent, trackColor = c.inset)
                            Spacer(Modifier.width(Space.m))
                            Text(L(if (item.incoming) "share.receiving" else "share.sending", (f * 100).toInt()), fontSize = FontSize.caption, color = c.text3)
                        }
                    }
                    ShareState.FAILED -> {
                        val key = "error.${t.errorCode}"
                        Text(L("share.failed", t.deviceName, if (Localizer.has(key)) L(key, t.errorDetail) else t.errorDetail), fontSize = FontSize.caption, color = c.red)
                    }
                }
            }
        }
        if (active) {
            IconAction(IconName.CLOSE) { m.removeShare(item.id) }
        } else {
            IconAction(IconName.CLIPBOARD) { m.copyShare(item) }
            Box {
                IconAction(IconName.MORE) { menu = true }
                DropdownMenu(menu, { menu = false }) {
                    if (item.kind != ShareKind.TEXT) DropdownMenuItem({ Text(L("share.open")) }, { menu = false; m.openShare(item) })
                    DropdownMenuItem({ Text(L("share.save_as")) }, { menu = false; m.saveShare(item) })
                    m.shareDevices.forEach { d -> DropdownMenuItem({ Text(L("share.resend") + " · " + d.name) }, { menu = false; m.resendShare(item.id, d.id) }) }
                    DropdownMenuItem({ Text(L("share.remove"), color = c.red) }, { menu = false; m.removeShare(item.id) })
                }
            }
        }
    }
}

/** 收到内容时从顶部弹出的提醒：文字可以直接复制，文件和图片可以另存为或打开所在目录，点内容进入记录，十几秒后自动收起。 */
@Composable
fun ShareAlertCard(item: ShareItemInfo) {
    val c = Theme.colors
    val m = AppModel
    LaunchedEffect(item.id) { delay(15_000); m.dismissAlert(item.id) }
    val shape = RoundedCornerShape(Radius.card)
    Column(Modifier.fillMaxWidth().shadow(12.dp, shape).clip(shape).background(c.surface).border(1.dp, c.strokeStrong, shape).padding(Space.l)) {
        Row(verticalAlignment = Alignment.Top) {
            val thumb by thumbnail(item, false)
            thumb?.let { Image(it.asImageBitmap(), null, Modifier.size(44.dp).clip(RoundedCornerShape(Radius.control)), contentScale = ContentScale.Crop) }
                ?: IconBadge(if (item.kind == ShareKind.TEXT) IconName.LIST_ROWS else if (item.kind == ShareKind.IMAGE) IconName.IMAGE else IconName.FILE, c.accentText, c.accentSoft)
            Column(
                Modifier.weight(1f).padding(horizontal = Space.l).clickable { m.tab = Tab.SHARE; m.sharePane = SharePane.HISTORY; m.dismissAlert(item.id) },
            ) {
                Text(L(if (item.kind == ShareKind.TEXT) "share.got_text" else "share.got_file", item.transfers.firstOrNull()?.deviceName.orEmpty()), fontSize = FontSize.caption, color = c.text2, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(m.shareTitle(item), fontSize = FontSize.body, fontWeight = FontWeight.Medium, color = c.text, maxLines = 4, overflow = TextOverflow.Ellipsis)
                if (item.kind != ShareKind.TEXT) Text("${Fmt.bytes(item.size)} · ${L("share.in_downloads")}", fontSize = FontSize.caption, color = c.text3)
            }
            IconAction(IconName.CLOSE) { m.dismissAlert(item.id) }
        }
        Row(Modifier.fillMaxWidth().padding(top = Space.l), horizontalArrangement = Arrangement.spacedBy(Space.m)) {
            if (item.kind == ShareKind.TEXT) {
                PrimaryButton(L("common.copy"), Modifier.weight(1f), icon = IconName.CLIPBOARD) { m.copyShare(item) }
            } else {
                PrimaryButton(L("share.save_as"), Modifier.weight(1f), icon = IconName.DOWNLOAD) { m.saveShare(item) }
                SecondaryButton(L("share.open_folder"), Modifier.weight(1f), icon = IconName.FOLDER) { m.openShareFolder(); m.dismissAlert(item.id) }
            }
        }
    }
}

private val imageTypes = setOf("png", "jpg", "jpeg", "webp", "gif", "heic", "heif", "bmp")

/** 单张图片的缩略图：按比例缩小解码，大照片也不占内存。还在接收时文件不完整，不读。 */
@Composable
private fun thumbnail(item: ShareItemInfo, active: Boolean) = produceState<Bitmap?>(null, item.id, active) {
    val path = item.paths.singleOrNull()
    if (active || path == null || path.substringAfterLast('.', "").lowercase() !in imageTypes) return@produceState
    value = withContext(Dispatchers.IO) {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(path, o)
        o.inSampleSize = (minOf(o.outWidth, o.outHeight) / 120).coerceAtLeast(1)
        o.inJustDecodeBounds = false
        BitmapFactory.decodeFile(path, o)
    }
}
