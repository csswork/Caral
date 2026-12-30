package app.caral

import android.Manifest
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.caral.screens.ConnectionsScreen
import app.caral.screens.HomeScreen
import app.caral.screens.NodesScreen
import app.caral.screens.RoutingScreen
import app.caral.screens.SettingsScreen
import app.caral.screens.ShareAlertCard
import app.caral.screens.ShareScreen
import app.caral.screens.SubscriptionsScreen
import app.caral.screens.WelcomeScreen
import app.caral.ui.AppearancePref
import app.caral.ui.CaralTheme
import app.caral.ui.FontSize
import app.caral.ui.Icon
import app.caral.ui.IconName
import app.caral.ui.IconSize
import app.caral.ui.IconWeight
import app.caral.ui.L
import app.caral.ui.Localizer
import app.caral.ui.MessageBanner
import app.caral.ui.Radius
import app.caral.ui.RowDivider
import app.caral.ui.Space
import app.caral.ui.Theme
import kotlinx.coroutines.delay
import uniffi.caral_ffi.ShareKind

class MainActivity : ComponentActivity() {
    override fun onStart() {
        super.onStart()
        AppModel.setVisible(true)
    }

    /** 只有获得焦点时系统才允许读取剪贴板：回到 Caral 时把刚复制的内容发出去。 */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        AppModel.focused = hasFocus
        if (hasFocus) AppModel.syncClipboard()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    /** 从其他应用分享来的内容，或点了「收到文件」的通知。 */
    private fun handle(intent: Intent) {
        when (intent.action) {
            ShareBridge.ACTION_OPEN -> {
                AppModel.tab = Tab.SHARE
                AppModel.sharePane = SharePane.HISTORY
            }
            ShareBridge.ACTION_FOLDER -> {
                intent.getStringExtra(ShareBridge.EXTRA_ID)?.let { ShareBridge.cancelNotification(this, it) }
                AppModel.openShareFolder()
            }
            ShareBridge.ACTION_SAVE -> intent.getStringExtra(ShareBridge.EXTRA_ID)?.let {
                ShareBridge.cancelNotification(this, it)
                AppModel.saveShare(it)
            }
            Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE -> AppModel.receiveIntent(intent)
        }
    }

    override fun onStop() {
        AppModel.setVisible(false)
        super.onStop()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (savedInstanceState == null) handle(intent) // 旋转屏幕等重建时不重复处理
        // 调试版截图：am start … --es demo home --es lang en --es look LIGHT
        val demo = if (BuildConfig.DEBUG) intent.getStringExtra("demo") else null
        setContent {
            LaunchedEffect(demo) {
                if (demo == null) return@LaunchedEffect
                AppModel.frozen = true
                delay(1500) // 等启动时的读取结束，免得盖掉示例数据
                Class.forName("app.caral.Demo").getMethod("show", String::class.java, String::class.java).invoke(null, demo, intent.getStringExtra("lang") ?: "en")
                intent.getStringExtra("look")?.let { AppModel.changeAppearance(AppearancePref.valueOf(it)) }
            }
            val dark = when (AppModel.appearance) {
                AppearancePref.SYSTEM -> androidx.compose.foundation.isSystemInDarkTheme()
                AppearancePref.LIGHT -> false
                AppearancePref.DARK -> true
            }
            // 状态栏 / 导航栏图标颜色跟随界面外观
            LaunchedEffect(dark) {
                val style = if (dark) SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
                else SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT)
                enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
            }
            CaralTheme(AppModel.appearance) { Root() }
        }
    }
}

/** 底部导航的入口（连接记录从首页、规则页进入，其余与 macOS 侧栏对应）。 */
private val bottomTabs = listOf(
    Tab.HOME to (IconName.POWER to "nav.home"),
    Tab.NODES to (IconName.GLOBE to "nav.nodes"),
    Tab.RULES to (IconName.SPLIT to "nav.rules"),
    Tab.SUBSCRIPTIONS to (IconName.LAYERS to "nav.subscriptions"),
    Tab.SHARE to (IconName.SEND to "nav.share"),
    Tab.SETTINGS to (IconName.SLIDERS to "nav.settings"),
)

@Composable
private fun Root() {
    val c = Theme.colors
    val m = AppModel
    // 读一次语言状态，切换语言后整体重组
    @Suppress("UNUSED_VARIABLE") val lang = Localizer.code

    val notify = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    val consent = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
        if (r.resultCode == android.app.Activity.RESULT_OK) CaralVpnService.start(CaralApp.instance) else m.connectCancelled()
    }
    val connect: () -> Unit = {
        if (m.toggleConnect()) {
            val intent = VpnService.prepare(CaralApp.instance)
            if (intent != null) consent.launch(intent) else CaralVpnService.start(CaralApp.instance)
        }
    }
    LaunchedEffect(Unit) {
        if (Build.VERSION.SDK_INT >= 33) notify.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
    // 提示条几秒后自动消失
    LaunchedEffect(m.message) {
        if (m.message != null) {
            delay(5000)
            m.message = null
        }
    }
    // 互传的「另存为」：文字和单个文件选保存位置，多个文件或文件夹选目录
    val saveFile = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { m.finishSave(it) }
    val saveTree = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { m.finishSave(it) }
    LaunchedEffect(m.saving) {
        val item = m.saving
        if (item == null || m.savePicking) return@LaunchedEffect
        m.savePicking = true
        runCatching {
            if (!ShareBridge.isSingle(item)) saveTree.launch(null)
            else saveFile.launch(if (item.kind == ShareKind.TEXT) L("share.text_name", item.transfers.firstOrNull()?.deviceName.orEmpty()) else item.names[0])
        }.onFailure { m.finishSave(null) }
    }
    BackHandler(enabled = m.tab != Tab.HOME) { m.tab = if (m.tab == Tab.CONNECTIONS) Tab.HOME else Tab.HOME }

    Box(Modifier.fillMaxSize().background(c.bg)) {
        Column(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxWidth().statusBarsPadding()) {
                if (m.settingsLoaded && m.profiles.isEmpty() && m.tab != Tab.SETTINGS && m.tab != Tab.SHARE) {
                    WelcomeScreen()
                } else {
                    when (m.tab) {
                        Tab.HOME -> HomeScreen(connect)
                        Tab.NODES -> NodesScreen()
                        Tab.SUBSCRIPTIONS -> SubscriptionsScreen()
                        Tab.RULES -> RoutingScreen()
                        Tab.CONNECTIONS -> ConnectionsScreen()
                        Tab.SHARE -> ShareScreen()
                        Tab.SETTINGS -> SettingsScreen()
                    }
                }
            }
            BottomBar()
        }
        // 收到其他设备发来的内容：从顶部弹出，在哪个页面都看得到
        Column(Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(horizontal = Space.l, vertical = Space.m), verticalArrangement = Arrangement.spacedBy(Space.m)) {
            m.shareAlerts.forEach { item -> key(item.id) { ShareAlertCard(item) } }
        }
        AnimatedVisibility(
            visible = m.message != null,
            enter = fadeIn() + slideInVertically { it / 2 },
            exit = fadeOut() + slideOutVertically { it / 2 },
            modifier = Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 84.dp, start = Space.xl, end = Space.xl),
        ) {
            m.message?.let { text ->
                val undo: (() -> Unit)? = when (text) {
                    m.routingUndo?.first -> m::undoRouting
                    m.adsUndo?.first -> m::undoAds
                    else -> null
                }
                MessageBanner(text, onDismiss = { m.message = null }, action = undo?.let { L("routing.undo") to it })
            }
        }
    }
}

@Composable
private fun BottomBar() {
    val c = Theme.colors
    val current = if (AppModel.tab == Tab.CONNECTIONS) Tab.HOME else AppModel.tab
    Column(Modifier.fillMaxWidth().background(c.sidebar).navigationBarsPadding()) {
        RowDivider()
        Row(Modifier.fillMaxWidth().height(64.dp).padding(horizontal = Space.s), verticalAlignment = Alignment.CenterVertically) {
            bottomTabs.forEach { (tab, meta) ->
                val (icon, key) = meta
                val sel = tab == current
                Column(
                    Modifier.weight(1f).clip(RoundedCornerShape(Radius.control)).clickable { AppModel.tab = tab }.padding(vertical = Space.s),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    // 选中项与 macOS 侧栏一致：反色块
                    Box(
                        Modifier.clip(RoundedCornerShape(50)).background(if (sel) c.inverse else androidx.compose.ui.graphics.Color.Transparent)
                            .padding(horizontal = Space.l, vertical = Space.xs),
                    ) {
                        Icon(icon, IconSize.m, if (sel) c.onInverse else c.text2, if (sel) IconWeight.bold else IconWeight.regular)
                    }
                    Spacer(Modifier.height(Space.xs))
                    Text(
                        L(key), fontSize = FontSize.caption, maxLines = 1,
                        fontWeight = if (sel) FontWeight.SemiBold else FontWeight.Medium, color = if (sel) c.text else c.text2,
                    )
                }
            }
        }
    }
}
