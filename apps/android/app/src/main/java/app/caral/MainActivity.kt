package app.caral

import android.Manifest
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.caral_ffi.CaralException
import uniffi.caral_ffi.CoreStatus
import uniffi.caral_ffi.LanDeviceInfo
import uniffi.caral_ffi.LanSyncInfo
import uniffi.caral_ffi.ProfileInfo
import uniffi.caral_ffi.ProxyGroup
import uniffi.caral_ffi.ProxyMode

/** M0 原型界面：添加订阅 → 选节点 → 连接 VPN → 查出口 IP。正式界面见 docs/android-port.md §5。 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()) {
                Surface(Modifier.fillMaxSize()) { PrototypeScreen() }
            }
        }
    }
}

fun Throwable.userMessage(): String = when (this) {
    is CaralException.Failed -> fallback
    else -> message ?: toString()
}

@Composable
private fun PrototypeScreen() {
    val ctx = LocalContext.current
    val engine = remember { CaralApp.instance.engine }
    val scope = rememberCoroutineScope()

    var status by remember { mutableStateOf<CoreStatus?>(null) }
    var profiles by remember { mutableStateOf<List<ProfileInfo>>(emptyList()) }
    var groups by remember { mutableStateOf<List<ProxyGroup>>(emptyList()) }
    var lan by remember { mutableStateOf<LanSyncInfo?>(null) }
    var url by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var info by remember { mutableStateOf<String?>(null) }
    val vpnError by CaralVpnService.error.collectAsStateWithLifecycle()

    suspend fun refresh() = withContext(Dispatchers.IO) {
        status = engine.status()
        profiles = engine.profiles()
        groups = runCatching { engine.groups() }.getOrDefault(emptyList())
        lan = engine.lanInfo()
    }

    fun run(block: suspend () -> Unit) = scope.launch {
        busy = true
        try { block() } catch (e: Exception) { info = e.userMessage() } finally { busy = false; refresh() }
    }

    val notifyPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    val vpnConsent = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        if (r.resultCode == android.app.Activity.RESULT_OK) CaralVpnService.start(ctx) else info = "未授予 VPN 权限"
    }

    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= 33) notifyPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
        while (true) { refresh(); delay(1000) }
    }

    val connected = status?.connected == true
    LazyColumn(
        Modifier.fillMaxSize().systemBarsPadding().padding(horizontal = 16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        contentPadding = PaddingValues(vertical = 16.dp),
    ) {
        item {
            Text("Caral · M0 原型", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold)
            Text(
                if (connected) "已连接 · 内核 ${status?.coreVersion} · ${status?.uptimeSecs}s" else "未连接",
                color = if (connected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline,
            )
            (vpnError ?: info)?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(enabled = !busy && profiles.isNotEmpty(), onClick = {
                    info = null
                    if (connected) {
                        CaralVpnService.stop(ctx)
                    } else {
                        val consent = VpnService.prepare(ctx)
                        if (consent != null) vpnConsent.launch(consent) else CaralVpnService.start(ctx)
                    }
                }) { Text(if (connected) "断开" else "连接") }
                OutlinedButton(enabled = !busy, onClick = {
                    run {
                        val ip = withContext(Dispatchers.IO) { engine.ipInfo() }
                        info = "出口 IP：${ip.ip} · ${ip.country} ${ip.city} · ${ip.org}"
                    }
                }) { Text("出口 IP") }
            }
        }
        item {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(ProxyMode.RULE to "规则", ProxyMode.GLOBAL to "全局", ProxyMode.DIRECT to "直连").forEach { (m, label) ->
                    FilterChip(
                        selected = status?.mode == m,
                        enabled = !busy,
                        onClick = { run { withContext(Dispatchers.IO) { engine.setMode(m) } } },
                        label = { Text(label) },
                    )
                }
            }
        }
        item { LanSyncSection(lan, busy) { block -> run(block) } }
        item {
            Text("订阅", style = MaterialTheme.typography.titleMedium)
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(url, { url = it }, Modifier.weight(1f), singleLine = true, label = { Text("订阅链接") })
                Button(enabled = !busy && url.isNotBlank(), onClick = {
                    run {
                        val p = withContext(Dispatchers.IO) { engine.addSubscription(url.trim(), null) }
                        withContext(Dispatchers.IO) { engine.useProfile(p.id) }
                        info = "已添加「${p.name}」，${p.nodes} 个节点"
                        url = ""
                    }
                }) { Text("添加") }
            }
        }
        items(profiles, key = { it.id }) { p ->
            val current = p.id == status?.profileId
            Text(
                "${if (current) "● " else "○ "}${p.name}（${p.nodes} 个节点）",
                Modifier.fillMaxWidth().clickable(enabled = !busy && !current) {
                    run { withContext(Dispatchers.IO) { engine.useProfile(p.id) } }
                }.padding(vertical = 6.dp),
                fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal,
            )
        }
        groups.filter { it.selectable }.take(3).forEach { g ->
            item(key = "g-${g.name}") {
                Text("${g.name} → ${g.now}", style = MaterialTheme.typography.titleMedium)
            }
            items(g.nodes.take(30), key = { "n-${g.name}-${it.name}" }) { n ->
                Text(
                    "${if (n.name == g.now) "● " else "○ "}${n.name}${n.delayMs?.let { "  ${it}ms" } ?: ""}",
                    Modifier.fillMaxWidth().clickable(enabled = !busy) {
                        run { withContext(Dispatchers.IO) { engine.select(g.name, n.name) } }
                    }.padding(vertical = 4.dp, horizontal = 8.dp),
                )
            }
        }
    }
}

/** 局域网同步：与同一网络里的 Caral（macOS / 安卓）配对后，自动同步订阅、自定义规则、节点选择等。 */
@Composable
private fun LanSyncSection(info: LanSyncInfo?, busy: Boolean, run: (suspend () -> Unit) -> Unit) {
    val app = CaralApp.instance
    var pairing by remember { mutableStateOf<LanDeviceInfo?>(null) }
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("局域网同步", style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f))
            Switch(checked = info?.enabled == true, enabled = !busy, onCheckedChange = { on ->
                run { withContext(Dispatchers.IO) { app.setLanEnabled(on) } }
            })
        }
        if (info == null || !info.enabled) {
            Text("开启后可与同一网络里的 Caral 配对，同步订阅与规则。设备之间端到端加密直连。", style = MaterialTheme.typography.bodySmall)
            return@Column
        }
        Text("本机：${info.deviceName} · ${info.deviceId.take(8)}", style = MaterialTheme.typography.bodySmall)
        val code = info.pairingCode
        when {
            code != null -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(code, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold)
                Text("${info.pairingSecsLeft} 秒内在另一台设备上输入", style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                TextButton(onClick = { run { withContext(Dispatchers.IO) { app.engine.lanCancelPairing() } } }) { Text("取消") }
            }
            info.pairingFailed -> Text("配对码输入错误，已作废，请重新生成", color = MaterialTheme.colorScheme.error)
            info.justPaired != null -> Text("已与「${info.justPaired}」配对", color = MaterialTheme.colorScheme.primary)
        }
        if (code == null) {
            OutlinedButton(enabled = !busy, onClick = { run { withContext(Dispatchers.IO) { app.engine.lanBeginPairing() } } }) {
                Text("配对新设备")
            }
        }
        if (info.devices.isEmpty()) {
            Text("正在查找同一网络里的设备…", style = MaterialTheme.typography.bodySmall)
        }
        info.devices.forEach { d ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(d.name, fontWeight = FontWeight.Medium)
                    val state = when {
                        d.syncing -> "同步中…"
                        d.errorCode != null -> "失败：${d.errorDetail.ifEmpty { d.errorCode!! }}"
                        d.paired && d.lastSync != null -> "已配对 · ${if (d.online) "在线" else "离线"} · 上次同步 ${ago(d.lastSync!!)}"
                        d.paired -> "已配对 · ${if (d.online) "在线" else "离线"}"
                        else -> "附近的设备，未配对"
                    }
                    Text(state, style = MaterialTheme.typography.bodySmall,
                        color = if (d.errorCode != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.outline)
                }
                if (d.paired) {
                    TextButton(enabled = !busy && d.online && !d.syncing, onClick = {
                        run { withContext(Dispatchers.IO) { app.engine.lanSync(d.id) } }
                    }) { Text("同步") }
                } else if (d.online) {
                    TextButton(enabled = !busy, onClick = { pairing = d }) { Text("配对") }
                }
            }
        }
    }
    pairing?.let { d ->
        var input by remember(d.id) { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { pairing = null },
            title = { Text("与「${d.name}」配对") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("在「${d.name}」的局域网同步设置里点「配对新设备」，把显示的配对码输入到这里。")
                    OutlinedTextField(input, { input = it.filter(Char::isLetterOrDigit).take(12) }, singleLine = true, label = { Text("配对码") })
                }
            },
            confirmButton = {
                TextButton(enabled = input.isNotBlank(), onClick = {
                    val code = input.trim()
                    pairing = null
                    run { withContext(Dispatchers.IO) { app.engine.lanPair(d.id, code) } }
                }) { Text("配对") }
            },
            dismissButton = { TextButton(onClick = { pairing = null }) { Text("取消") } },
        )
    }
}

private fun ago(unixSecs: Long): String {
    val s = System.currentTimeMillis() / 1000 - unixSecs
    return when {
        s < 60 -> "刚刚"
        s < 3600 -> "${s / 60} 分钟前"
        s < 86400 -> "${s / 3600} 小时前"
        else -> "${s / 86400} 天前"
    }
}

