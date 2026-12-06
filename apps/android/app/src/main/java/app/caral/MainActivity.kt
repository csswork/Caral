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
    var url by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var info by remember { mutableStateOf<String?>(null) }
    val vpnError by CaralVpnService.error.collectAsStateWithLifecycle()

    suspend fun refresh() = withContext(Dispatchers.IO) {
        status = engine.status()
        profiles = engine.profiles()
        groups = runCatching { engine.groups() }.getOrDefault(emptyList())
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
        item {
            // M1 自检：凭据是否经 Keystore 持久化（重启 App 后设备 ID 不变、AI Key 仍在）
            var secrets by remember { mutableStateOf("") }
            fun readSecrets() {
                val lan = engine.lanInfo()
                secrets = "设备 ID：${lan.deviceId.ifEmpty { "（未生成）" }} · AI Key：${if (engine.aiConfig().hasKey) "已保存" else "无"}"
            }
            LaunchedEffect(Unit) { withContext(Dispatchers.IO) { readSecrets() } }
            Text("凭据自检", style = MaterialTheme.typography.titleMedium)
            Text(secrets, style = MaterialTheme.typography.bodySmall)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(enabled = !busy, onClick = {
                    run {
                        withContext(Dispatchers.IO) {
                            engine.lanSetEnabled(true, "Caral 模拟器")
                            val c = engine.aiConfig()
                            engine.setAiConfig(c.enabled, c.provider, c.baseUrl, c.model, "m1-placeholder-key")
                            readSecrets()
                        }
                    }
                }) { Text("写入测试凭据") }
            }
        }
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
