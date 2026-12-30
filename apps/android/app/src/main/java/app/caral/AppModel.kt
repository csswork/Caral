package app.caral

import app.caral.screens.routeLabel
import android.content.Context
import android.os.Build
import android.net.Uri
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.caral.ui.AppearancePref
import app.caral.ui.L
import app.caral.ui.Localizer
import app.caral.ui.NodeFlag
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import uniffi.caral_ffi.AdsInfo
import uniffi.caral_ffi.AiConfigInfo
import uniffi.caral_ffi.CaralEngine
import uniffi.caral_ffi.CaralException
import uniffi.caral_ffi.ConnectionInfo
import uniffi.caral_ffi.CoreStatus
import uniffi.caral_ffi.CustomRuleItem
import uniffi.caral_ffi.CustomRuleKind
import uniffi.caral_ffi.CustomRulesInfo
import uniffi.caral_ffi.FallbackDomainInfo
import uniffi.caral_ffi.IpInfoRecord
import uniffi.caral_ffi.LanSyncInfo
import uniffi.caral_ffi.ShareInfo
import uniffi.caral_ffi.ShareItemInfo
import uniffi.caral_ffi.ShareKind
import uniffi.caral_ffi.ProbeInfo
import uniffi.caral_ffi.ProfileInfo
import uniffi.caral_ffi.ProxyGroup
import uniffi.caral_ffi.ProxyMode
import uniffi.caral_ffi.ProxyNode
import uniffi.caral_ffi.RuleItem
import uniffi.caral_ffi.RuleTarget
import uniffi.caral_ffi.AppRoute
import uniffi.caral_ffi.CatalogAppInfo
import uniffi.caral_ffi.FakeIpInfo
import uniffi.caral_ffi.RoutingInfo
import uniffi.caral_ffi.SeenDomainInfo
import uniffi.caral_ffi.SmartGroupInfo
import uniffi.caral_ffi.SmartSettingsInfo
import uniffi.caral_ffi.SmartStatusInfo
import uniffi.caral_ffi.SpeedProgressInfo
import uniffi.caral_ffi.SpeedReportInfo
import uniffi.caral_ffi.TrafficInfo
import uniffi.caral_ffi.TrafficPointInfo

/** 首页「网站测试」里的一个网站（默认列表与 macOS 版相同）。 */
data class TestSite(val name: String, val url: String) {
    companion object {
        val defaults = listOf(
            TestSite("Apple", "https://www.apple.com"),
            TestSite("GitHub", "https://github.com"),
            TestSite("Google", "https://www.google.com"),
            TestSite("YouTube", "https://www.youtube.com"),
            TestSite("Bilibili", "https://www.bilibili.com"),
            TestSite("百度", "https://www.baidu.com"),
        )
    }
}

sealed interface SiteResult {
    data object Testing : SiteResult
    data class Ok(val ms: UInt) : SiteResult
    data class Failed(val reason: String) : SiteResult
}

data class TrafficSample(val up: Double, val down: Double, val timeMs: Long)

/** 流量曲线保留的秒数（与 macOS 版相同） */
const val TRAFFIC_HISTORY_SECONDS = 300

/** 互传页的两个标签 */
enum class SharePane { SEND, HISTORY }

/** 节点页的两个标签 */
enum class NodesPane { LIST, SMART }

enum class Tab { HOME, NODES, SUBSCRIPTIONS, RULES, CONNECTIONS, SHARE, SETTINGS }

/**
 * 界面状态，对应 macOS 版 AppModel.swift。所有 Rust 调用都在后台线程执行，结果回到主线程更新界面。
 * 连接 / 断开要经过 VpnService，由界面层（MainActivity）处理系统授权后调用 [CaralVpnService]。
 */
object AppModel {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private lateinit var app: CaralApp
    private val engine: CaralEngine get() = app.engine
    private val prefs get() = app.getSharedPreferences("ui", Context.MODE_PRIVATE)

    /** 截图时为 true：界面只显示示例数据，不再调用核心（见 debug 源码里的 Demo） */
    var frozen = false

    var tab by mutableStateOf(Tab.HOME)
    var status by mutableStateOf<CoreStatus?>(null)
    var traffic by mutableStateOf(TrafficInfo(0u, 0u, 0u, 0u, 0u, 0u))
    val history = mutableStateListOf<TrafficSample>()

    var testSites by mutableStateOf(TestSite.defaults)
    val siteResults = mutableStateMapOf<String, SiteResult>()
    val siteIcons = mutableStateMapOf<String, Bitmap>()
    private val siteIconRequested = HashSet<String>()
    var ipInfo by mutableStateOf<IpInfoRecord?>(null)
    var ipLoading by mutableStateOf(false)
    var ipError by mutableStateOf<String?>(null)
    var ipUpdatedAt by mutableStateOf<Long?>(null)

    var groups by mutableStateOf<List<ProxyGroup>>(emptyList())
    /** 节点名 → 所属地区（出口 IP 实测优先），用于显示国旗 */
    var nodeRegions by mutableStateOf<Map<String, String>>(emptyMap())
        private set
    var selectedGroup by mutableStateOf<String?>(null)
    var profiles by mutableStateOf<List<ProfileInfo>>(emptyList())
    var settingsLoaded by mutableStateOf(false)

    var busy by mutableStateOf(false)
    var testing by mutableStateOf(false)
    val testingNodes = mutableStateListOf<String>()

    /** 智能选路 */
    var nodesPane by mutableStateOf(NodesPane.LIST)
    var smart by mutableStateOf(SmartSettingsInfo(false, true, true, true, true, true, false, emptyList(), ""))
    var smartStatus by mutableStateOf(SmartStatusInfo(emptyList(), emptyList(), emptyList(), 0u, emptyList(), 0u, emptyList()))
    private var smartGeneration: ULong? = null
    var savingSmart by mutableStateOf(false)
    var fakeIp by mutableStateOf<FakeIpInfo?>(null)
    var savingFakeIp by mutableStateOf(false)
    /** 拦截广告：设置、今天的统计与名单 */
    var ads by mutableStateOf<AdsInfo?>(null)
    var savingAds by mutableStateOf(false)
    var updatingAds by mutableStateOf(false)
    /** 最近一次拦截设置的修改：提示文字与怎样改回去 */
    var adsUndo by mutableStateOf<Pair<String, (CaralEngine) -> Unit>?>(null)
    var routing by mutableStateOf<RoutingInfo?>(null)
    var routingDomains by mutableStateOf<List<SeenDomainInfo>>(emptyList())
    var savingRouting by mutableStateOf(false)
    /** 最近一次分流修改：提示文字与修改前的快照，供撤销 */
    var routingUndo by mutableStateOf<Pair<String, String>?>(null)
    /** 节点列表只显示这个地区（* = 全部） */
    var listRegion by mutableStateOf("*")
    var findingFastest by mutableStateOf(false)
    var speedProgress by mutableStateOf<SpeedProgressInfo?>(null)
    /** 当前订阅的测速历史，最新的在前 */
    var speedReports by mutableStateOf<List<SpeedReportInfo>>(emptyList())

    var rules by mutableStateOf<List<RuleItem>>(emptyList())
    var loadingRules by mutableStateOf(false)
    var customRules by mutableStateOf(CustomRulesInfo(emptyList(), null, emptyList()))
    var connections by mutableStateOf<List<ConnectionInfo>>(emptyList())
    var probing by mutableStateOf(false)
    var probeResult by mutableStateOf<ProbeInfo?>(null)
    var fallbackDomains by mutableStateOf<List<FallbackDomainInfo>>(emptyList())
    var aiConfig by mutableStateOf(AiConfigInfo(false, "deepseek", "https://api.deepseek.com", "deepseek-chat", false))
    var updatingId by mutableStateOf<String?>(null)

    var lanInfo by mutableStateOf<LanSyncInfo?>(null)
    var lanSyncing by mutableStateOf(false)
    private var lanGeneration: ULong? = null

    /** 互传的设置与记录 */
    var share by mutableStateOf<ShareInfo?>(null)
    private var shareGeneration: ULong? = null
    var sharePane by mutableStateOf(SharePane.SEND)
    /** 发给哪台设备；null 表示所有在线的已配对设备 */
    var shareTarget by mutableStateOf<String?>(null)
    /** 从其他应用分享来、还没发送的内容 */
    var sharePending by mutableStateOf<ShareContent?>(null)
    /** Caral 是否获得焦点（系统只允许这时读取剪贴板） */
    var focused = false

    /** 底部提示条 */
    var message by mutableStateOf<String?>(null)

    var appearance by mutableStateOf(AppearancePref.SYSTEM)
        private set

    fun changeAppearance(p: AppearancePref) {
        appearance = p
        prefs.edit().putString("appearance", p.name).apply()
    }

    // MARK: 派生状态

    val connected get() = status?.connected == true
    val mode get() = status?.mode ?: ProxyMode.RULE
    val currentProfile get() = profiles.firstOrNull { it.id == status?.profileId }
    /** 「线路」页能选节点的分组；按用途分的组（Netflix 等）在「分流」页设置 */
    val selectableGroups get() = groups.filter { it.selectable && !it.purpose }
    val mainGroup get() = selectableGroups.firstOrNull()
    val currentGroup get() = selectableGroups.firstOrNull { it.name == selectedGroup } ?: mainGroup
    val currentNode: ProxyNode? get() = mainGroup?.let { g -> g.nodes.firstOrNull { it.name == g.now } }

    fun init(application: CaralApp) {
        app = application
        appearance = runCatching { AppearancePref.valueOf(prefs.getString("appearance", "SYSTEM")!!) }.getOrDefault(AppearancePref.SYSTEM)
        testSites = loadSites()
        fillHistory(emptyList())
        reloadAll()
        startShareReceiver()
        // 停留在 Caral 里复制的内容
        app.getSystemService(android.content.ClipboardManager::class.java).addPrimaryClipChangedListener { if (focused) syncClipboard() }
        scope.launch {
            visible.collectLatest { shown ->
                if (shown) {
                    if (!frozen) runCatching { withContext(Dispatchers.IO) { engine.trafficHistory() } }.onSuccess { if (!frozen) fillHistory(it) }
                    while (true) {
                        tick()
                        delay(1000)
                    }
                }
                // 不在前台时不刷新界面：系统会结束后台长期占用 CPU 超过 2% 的应用。
                // 只偶尔查一下状态，内核意外退出时引擎据此释放虚拟网卡，免得手机断网
                while (true) {
                    delay(BACKGROUND_CHECK_MS)
                    if (!frozen) withContext(Dispatchers.IO) { runCatching { engine.status() } }
                }
            }
        }
    }

    private const val BACKGROUND_CHECK_MS = 5000L

    /** 界面是否在前台，由 MainActivity 更新 */
    private val visible = MutableStateFlow(false)

    fun setVisible(on: Boolean) {
        visible.value = on
    }

    /** 用核心记下的每秒速度重建曲线；没有连接的时段为 0。 */
    private fun fillHistory(points: List<TrafficPointInfo>) {
        val now = System.currentTimeMillis() / 1000
        val at = points.associateBy { it.at }
        history.clear()
        history.addAll((now - TRAFFIC_HISTORY_SECONDS until now).map { s ->
            // 采样间隔不是正好 1 秒，偶尔会跳过一秒，用前一秒的补上
            val p = at[s] ?: at[s - 1]
            TrafficSample(p?.up?.toDouble() ?: 0.0, p?.down?.toDouble() ?: 0.0, s * 1000)
        })
    }

    /** Rust 错误码 → 当前语言文案；没有对应翻译时用核心给出的中文原文。 */
    fun describe(e: Throwable): String {
        if (e is CaralException.Failed) {
            val key = "error.${e.code}"
            return if (Localizer.has(key)) L(key, e.detail) else e.fallback
        }
        return e.message ?: e.toString()
    }

    /** 后台执行；出错时复位所有进行中的标记并显示错误。 */
    private fun <T> perform(work: (CaralEngine) -> T, done: (T) -> Unit = {}) {
        if (frozen) return
        scope.launch {
            try {
                val r = withContext(Dispatchers.IO) { work(engine) }
                if (!frozen) done(r)
            } catch (e: Exception) {
                busy = false; testing = false; testingNodes.clear(); loadingRules = false; probing = false
                updatingId = null; lanSyncing = false; savingSmart = false; savingFakeIp = false; savingRouting = false; savingAds = false; updatingAds = false
                if ((e as? CaralException.Failed)?.code == "cancelled") return@launch
                message = describe(e)
            }
        }
    }

    private var ticking = false

    private fun tick() {
        if (ticking) return
        ticking = true
        val wantConnections = tab == Tab.CONNECTIONS
        val wantLan = lanInfo?.enabled == true || tab == Tab.SHARE
        if (wantLan) refreshShare()
        perform({ e ->
            Quad(e.status() to e.smartGeneration(), e.traffic(), if (wantConnections) e.connections() else null, if (wantLan) e.lanInfo() else null)
        }) { (st, t, c, lan) ->
            val (s, generation) = st
            val was = connected
            status = s
            traffic = t
            ticking = false
            if (history.size >= TRAFFIC_HISTORY_SECONDS) history.removeAt(0)
            history.add(TrafficSample(t.up.toDouble(), t.down.toDouble(), System.currentTimeMillis()))
            if (was != s.connected) {
                refreshGroups()
                busy = false
            }
            // 后台自动切换了节点：更新分组与切换记录
            if (smartGeneration != generation) {
                smartGeneration = generation
                refreshGroups()
                refreshSmartStatus()
            }
            if (c != null) connections = c
            if (lan != null) applyLan(lan)
        }
        // perform 出错时也要能继续下一轮
        scope.launch { delay(3000); ticking = false }
    }

    private data class Quad<A, B, C, D>(val a: A, val b: B, val c: C, val d: D)

    fun reloadAll(then: () -> Unit = {}) {
        perform({ e -> Triple(e.status(), e.profiles(), e.aiConfig()) }) { (s, p, ai) ->
            status = s
            profiles = p
            aiConfig = ai
            settingsLoaded = true
            refreshGroups()
            loadSmart()
            then()
        }
    }

    fun refreshGroups() {
        if (profiles.isEmpty()) {
            groups = emptyList(); return
        }
        perform({ it.groups() }) { applyGroups(it) }
    }

    internal fun applyGroups(g: List<ProxyGroup>) {
        groups = g
        nodeRegions = g.flatMap { it.nodes }.filter { it.region.isNotEmpty() }.associate { it.name to it.region }
        if (selectedGroup == null || g.none { it.name == selectedGroup && it.selectable && !it.purpose }) {
            selectedGroup = g.firstOrNull { it.selectable && !it.purpose }?.name
        }
    }

    /** 节点的国旗：查过出口 IP 的按实际所在地区，其余按名称推断。 */
    fun nodeFlag(name: String): String? =
        nodeRegions[name]?.takeIf { it != "other" }?.let(NodeFlag::flagForCountry) ?: NodeFlag.flag(name)

    // MARK: 连接（VPN 授权由 MainActivity 处理）

    /** 界面点了连接 / 断开：返回 true 表示需要界面去申请 VPN 授权并启动服务。 */
    fun toggleConnect(): Boolean {
        if (busy) return false
        message = null
        busy = true
        if (connected) {
            CaralVpnService.stop(app)
            return false
        }
        return true
    }

    /** VPN 服务结束了这次连接尝试（成功由 tick 发现，失败在这里显示原因）。 */
    fun onVpnResult(error: String?) {
        if (error != null) {
            busy = false
            message = error
        }
    }

    fun connectCancelled() {
        busy = false
        message = L("android.vpn_denied")
    }

    fun setMode(m: ProxyMode) {
        perform({ it.setMode(m); it.status() }) { status = it }
    }

    fun select(group: String, node: String) {
        perform({ it.select(group, node); it.groups() }) { applyGroups(it) }
    }

    fun testCurrentGroup() = currentGroup?.let { testGroup(it) }

    fun testGroup(g: ProxyGroup) {
        if (!connected) {
            message = L("nodes.connect_first"); return
        }
        testing = true
        perform({ it.testGroup(g.name) }) {
            testing = false
            applyGroups(it)
        }
    }

    fun testNode(name: String) {
        if (!connected) {
            message = L("nodes.connect_first"); return
        }
        testingNodes.add(name)
        perform({ it.testNode(name) }) {
            testingNodes.remove(name)
            applyGroups(it)
        }
    }

    // MARK: 智能选路

    fun loadSmart() = perform({ it.smartSettings() to it.speedReports() }) { (s, r) -> smart = s; speedReports = r }

    fun refreshSmartStatus() = perform({ it.smartStatus() }) { smartStatus = it }

    /** 自动优选是否生效（总开关与功能开关都开着） */
    val autoBest get() = smart.enabled && smart.autoBest

    /** 分组的自动选路状态；分组引用了别的分组时看真正选节点的那个。 */
    fun smartGroup(g: ProxyGroup?): SmartGroupInfo? = leafGroup(g)?.let { leaf -> smartStatus.groups.firstOrNull { it.name == leaf.name } }

    fun setGroupPolicy(group: String, pinned: Boolean, region: String) {
        perform({ it.setGroupPolicy(group, pinned, region); it.smartStatus() to it.groups() }) { (s, g) -> smartStatus = s; applyGroups(g) }
    }

    /** 采用测速结果：不算固定节点，之后仍可自动切换。 */
    fun useFastest(group: String, node: String) = perform({ it.selectKeepAuto(group, node); it.groups() }) { applyGroups(it) }

    /** 不再提示这个直连很慢的网站。已经改走代理的，线路不变。 */
    fun ignoreSlowSite(domain: String) = perform({ it.ignoreSlowSite(domain); it.smartStatus() }) { smartStatus = it }

    fun clearNetworkMemory() = perform({ it.clearNetworkMemory(); it.smartStatus() }) { smartStatus = it }

    fun clearSmartLog() = perform({ it.clearSmartLog(); it.smartStatus() }) { smartStatus = it }

    /** 保存并立即生效。安卓内核不支持热重载，已连接时会重启内核，连接短暂中断。 */
    fun saveSmart(new: SmartSettingsInfo) {
        if (savingSmart || new == smart) return
        savingSmart = true
        perform({ it.setSmartSettings(new) }) {
            smart = it
            savingSmart = false
            refreshGroups()
        }
    }

    // MARK: 分流

    /** 定期刷新，失败时保留原来的内容，不打扰用户。 */
    fun refreshRouting() {
        if (frozen || profiles.isEmpty() || savingRouting) return
        scope.launch {
            val r = withContext(Dispatchers.IO) { runCatching { engine.routing(Localizer.code) }.getOrNull() } ?: return@launch
            if (!frozen && !savingRouting) routing = r
        }
    }

    fun refreshRoutingDomains(id: String) {
        routingDomains = emptyList()
        perform({ it.routingDomains(id) }) { routingDomains = it }
    }

    suspend fun searchCatalog(query: String): List<CatalogAppInfo> = withContext(Dispatchers.IO) { engine.routingCatalog(query, Localizer.code) }

    /** 修改分流设置：立即生效，提示里可以撤销。规则有变化时会重启内核，连接短暂中断；只换去向时不会。 */
    private fun <T> changeRouting(text: String, work: (CaralEngine) -> T, done: (T) -> Unit = {}) {
        if (savingRouting) return
        savingRouting = true
        val lang = Localizer.code
        perform({ e ->
            val snapshot = e.routingSnapshot()
            val r = work(e)
            Triple(r, snapshot, e.routing(lang))
        }) { (r, snapshot, info) ->
            savingRouting = false
            routing = info
            routingUndo = text to snapshot
            message = text
            refreshRules()
            done(r)
        }
    }

    fun setAppRoute(ids: List<String>, name: String, route: AppRoute?, text: String? = null, done: () -> Unit = {}) =
        changeRouting(text ?: L("routing.changed", name, route?.let(::routeLabel) ?: L("routing.not_set")), { it.setAppRoute(ids, route) }) { done() }

    fun setDomainRoute(domain: String, app: String, route: AppRoute?) {
        val d = domain.removePrefix("www.")
        val target = route?.let(::routeLabel) ?: L(if (app.isEmpty()) "route.follow_other" else "route.follow_app")
        changeRouting(L("routing.changed", d, target), { it.setDomainRoute(d, app, route) }) { if (app.isNotEmpty()) refreshRoutingDomains(app) }
    }

    fun setOtherRoute(route: AppRoute?) =
        changeRouting(L("routing.changed", L("routing.other"), route?.let(::routeLabel) ?: L("route.restore_sub")), { it.setOtherRoute(route) })

    fun addCustomApp(name: String, entries: List<String>, done: (String) -> Unit) =
        changeRouting(L("routing.added", name), { it.addCustomApp(name, entries) }, done)

    fun dismissApps(ids: List<String>) = changeRouting(L("routing.kept", ids.size), { it.dismissApps(ids) })

    fun undoRouting() {
        val (_, snapshot) = routingUndo ?: return
        if (savingRouting) return
        routingUndo = null
        savingRouting = true
        val lang = Localizer.code
        perform({ it.restoreRouting(snapshot); it.routing(lang) }) {
            savingRouting = false
            routing = it
            message = L("routing.undone")
            refreshRules()
        }
    }

    /** 把粘贴的规则接在现有手写规则后面，已有的跳过。 */
    fun appendCustomRules(new: List<CustomRuleItem>) {
        val add = new.filter { r -> customRules.rules.none { it.kind == r.kind && it.value == r.value } }
        if (add.isEmpty()) message = L("batch.exists") else saveCustomRules(customRules.rules + add)
    }

    // MARK: FakeIP

    fun refreshFakeIp() = perform({ it.fakeIp() }) { fakeIp = it }

    /** 保存并立即生效。与智能选路一样，已连接时会重启内核，连接短暂中断。 */
    fun saveFakeIp(enabled: Boolean, exclude: List<String>) {
        if (savingFakeIp) return
        savingFakeIp = true
        perform({ it.setFakeIp(enabled, exclude) }) {
            fakeIp = it
            savingFakeIp = false
        }
    }

    // MARK: 拦截广告

    private fun readAds(e: CaralEngine): AdsInfo {
        val a = e.ads(Localizer.code)
        AppNames.load(app, a.apps.map { it.app } + a.appsOff + a.allow.map { it.app })
        return a
    }

    /** 定期刷新；正在保存时跳过，免得旧结果盖掉新设置。 */
    fun refreshAds() {
        if (frozen || savingAds) return
        scope.launch {
            val a = withContext(Dispatchers.IO) { runCatching { readAds(engine) }.getOrNull() } ?: return@launch
            if (!frozen && !savingAds) ads = a
        }
    }

    /** 保存并立即生效。已连接时会重启内核，连接短暂中断。`undo` 为空表示不提供撤销。 */
    private fun changeAds(text: String, undo: ((CaralEngine) -> Unit)?, work: (CaralEngine) -> Unit) {
        if (savingAds) return
        savingAds = true
        perform({ work(it); readAds(it) }) {
            savingAds = false
            ads = it
            adsUndo = undo?.let { u -> text to u }
            message = text
        }
    }

    /** 开关与强度。第一次开启时要先下载名单，可能等几秒。 */
    fun setAds(enabled: Boolean, strong: Boolean) {
        val old = ads ?: return
        val text = if (!enabled) L("ads.turned_off") else L("ads.turned_on", L(if (strong) "ads.strong" else "ads.standard"))
        changeAds(text, { it.setAds(old.enabled, old.strong) }) { it.setAds(enabled, strong) }
    }

    fun setAdsApp(pkg: String, block: Boolean) =
        changeAds(L(if (block) "ads.app_restored" else "ads.app_stopped", AppNames.label(pkg)), { it.setAdsApp(pkg, !block) }) { it.setAdsApp(pkg, block) }

    fun setAdsAllow(domain: String, pkg: String, allow: Boolean) {
        val text = when {
            !allow -> L("ads.domain_restored", domain)
            pkg.isEmpty() -> L("ads.domain_allowed", domain)
            else -> L("ads.domain_allowed_in", AppNames.label(pkg), domain)
        }
        changeAds(text, { it.setAdsAllow(domain, pkg, !allow) }) { it.setAdsAllow(domain, pkg, allow) }
    }

    /** 暂停 / 恢复不重启内核，连接不中断。 */
    fun pauseAds(secs: UInt) = perform({ it.pauseAds(secs); readAds(it) }) {
        ads = it
        message = if (secs > 0u) L("ads.pause_done", secs / 60u) else L("ads.resumed")
    }

    fun undoAds() {
        val (_, undo) = adsUndo ?: return
        adsUndo = null
        changeAds(L("ads.undone"), null, undo)
    }

    fun updateAdLists() {
        if (updatingAds) return
        updatingAds = true
        perform({ it.updateAdsLists(); readAds(it) }) {
            updatingAds = false
            ads = it
            message = L("ads.lists_updated")
        }
    }

    /** 分组选中的可能是另一个分组：沿引用找到真正放节点的分组。 */
    fun leafGroup(g: ProxyGroup?): ProxyGroup? {
        var at = g ?: return null
        val seen = HashSet<String>()
        while (seen.add(at.name)) at = groups.firstOrNull { it.name == at.now } ?: return at
        return at
    }

    /** 找最快节点：先测延迟再实测下载，期间每 0.3 秒刷新一次进度。 */
    fun findFastest(group: String, region: String) {
        if (findingFastest) return
        findingFastest = true
        speedProgress = null
        scope.launch {
            val poll = launch {
                while (true) {
                    speedProgress = withContext(Dispatchers.IO) { engine.speedProgress() }
                    delay(300)
                }
            }
            try {
                speedReports = withContext(Dispatchers.IO) { engine.findFastest(group, region); engine.speedReports() }
                refreshGroups()
            } catch (e: Exception) {
                if ((e as? CaralException.Failed)?.code != "cancelled") message = describe(e)
            }
            poll.cancel()
            findingFastest = false
            speedProgress = null
        }
    }

    fun cancelFindFastest() = perform({ it.cancelSpeedTest() })

    // MARK: 订阅

    fun addSubscription(url: String, then: () -> Unit) {
        busy = true
        perform({ e ->
            val p = e.addSubscription(url.trim(), null)
            if (e.status().profileId == null) e.useProfile(p.id)
            e.profiles()
        }) {
            busy = false
            profiles = it
            refreshGroups()
            then()
        }
    }

    fun updateSubscription(id: String) {
        updatingId = id
        perform({ it.updateSubscription(id); it.profiles() }) {
            updatingId = null
            profiles = it
            refreshGroups()
        }
    }

    /** 正在使用的订阅，主订阅在最前。 */
    val activeProfiles: List<String> get() = status?.activeProfiles.orEmpty()

    /** 切换为只使用这一个订阅。 */
    fun useProfile(id: String) = setActiveProfiles(listOf(id))

    /** 与正在使用的订阅一起使用：它的节点并入主订阅的分组。 */
    fun addActiveProfile(id: String) = setActiveProfiles(activeProfiles + id)

    fun removeActiveProfile(id: String) = setActiveProfiles(activeProfiles - id)

    /** 改由这个订阅提供规则和分组，其余的继续一起使用。 */
    fun makeMainProfile(id: String) = setActiveProfiles(listOf(id) + (activeProfiles - id))

    private fun setActiveProfiles(ids: List<String>) {
        perform({ it.setActiveProfiles(ids); it.status() to it.profiles() }) { (s, p) ->
            status = s; profiles = p; refreshGroups(); loadSmart()
        }
    }

    fun renameSubscription(id: String, name: String) {
        perform({ it.renameSubscription(id, name); it.profiles() }) { profiles = it }
    }

    fun removeSubscription(id: String) {
        perform({ it.removeSubscription(id); it.status() to it.profiles() }) { (s, p) ->
            status = s; profiles = p; refreshGroups()
        }
    }

    // MARK: 规则

    fun refreshRules() {
        loadingRules = true
        perform({ Triple(it.rules(), it.customRules(), it.fallbackDomains(2000u)) }) { (r, c, f) ->
            loadingRules = false
            rules = r; customRules = c; fallbackDomains = f
        }
    }

    fun probe(target: String) {
        val t = target.trim()
        if (t.isEmpty()) return
        if (!connected) {
            message = L("probe.connect_first"); return
        }
        probing = true
        probeResult = null
        perform({ it.probe(t) }) {
            probing = false
            probeResult = it
        }
    }

    fun saveCustomRules(list: List<CustomRuleItem>) {
        perform({ it.setCustomRules(list) }) { customRules = it; refreshRules() }
    }

    fun checkCustomRule(rule: CustomRuleItem, done: (CustomRuleItem?, String?) -> Unit) {
        scope.launch {
            try {
                done(withContext(Dispatchers.IO) { engine.checkCustomRule(rule) }, null)
            } catch (e: Exception) {
                done(null, describe(e))
            }
        }
    }

    /** 从连接记录「为此添加规则」：域名去掉 www.，IP 直接用。 */
    fun addRule(host: String, target: RuleTarget) {
        val isIp = host.all { it.isDigit() || it == '.' } || host.contains(':')
        val value = if (isIp) host else host.removePrefix("www.")
        val kind = if (isIp) CustomRuleKind.IP_CIDR else CustomRuleKind.DOMAIN_SUFFIX
        val rule = CustomRuleItem(kind, value, target, true)
        checkCustomRule(rule) { ok, err ->
            if (ok != null) saveCustomRules(customRules.rules + ok) else message = err
        }
    }

    fun clearFallbackDomains() {
        perform({ it.clearFallbackDomains() }) { fallbackDomains = emptyList() }
    }

    // MARK: 连接记录

    fun refreshConnections() = perform({ it.connections() }) { connections = it }
    fun closeConnection(id: String) = perform({ it.closeConnection(id); it.connections() }) { connections = it }
    fun closeAllConnections() = perform({ it.closeAllConnections(); it.connections() }) { connections = it }
    fun clearConnectionHistory() = perform({ it.clearConnectionHistory(); it.connections() }) { connections = it }

    // MARK: 首页：网站测试、出口 IP

    private fun loadSites(): List<TestSite> {
        val raw = prefs.getString("home.sites", null) ?: return TestSite.defaults
        return runCatching {
            val arr = JSONArray(raw)
            (0 until arr.length()).map { arr.getJSONObject(it).let { o -> TestSite(o.getString("name"), o.getString("url")) } }
        }.getOrDefault(TestSite.defaults)
    }

    private fun saveSites() {
        val arr = JSONArray()
        testSites.forEach { arr.put(JSONObject().put("name", it.name).put("url", it.url)) }
        prefs.edit().putString("home.sites", arr.toString()).apply()
    }

    fun addSite(name: String, url: String) {
        var u = url.trim()
        if (!u.startsWith("http://") && !u.startsWith("https://")) u = "https://$u"
        val n = name.trim().ifEmpty { u.removePrefix("https://").removePrefix("http://").removePrefix("www.").substringBefore('/') }
        if (testSites.any { it.url == u }) return
        testSites = testSites + TestSite(n, u)
        saveSites()
        testSite(testSites.last())
    }

    fun removeSite(site: TestSite) {
        testSites = testSites - site
        siteResults.remove(site.url)
        saveSites()
    }

    fun testSite(site: TestSite) {
        if (frozen) return
        siteResults[site.url] = SiteResult.Testing
        scope.launch {
            siteResults[site.url] = try {
                SiteResult.Ok(withContext(Dispatchers.IO) { engine.testSite(site.url) })
            } catch (e: Exception) {
                SiteResult.Failed(describe(e))
            }
        }
    }

    fun testAllSites() = testSites.forEach { testSite(it) }

    fun loadSiteIcon(site: TestSite) {
        if (frozen) return
        if (!siteIconRequested.add(site.url)) return
        scope.launch {
            val bytes = runCatching { withContext(Dispatchers.IO) { engine.siteIcon(site.url) } }.getOrNull() ?: return@launch
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.let { siteIcons[site.url] = it }
        }
    }

    fun refreshIp() {
        if (frozen) return
        if (ipLoading) return
        ipLoading = true
        ipError = null
        scope.launch {
            try {
                ipInfo = withContext(Dispatchers.IO) { engine.ipInfo() }
                ipUpdatedAt = System.currentTimeMillis()
            } catch (e: Exception) {
                ipError = describe(e)
            }
            ipLoading = false
        }
    }

    // MARK: AI

    fun saveAiConfig(enabled: Boolean, provider: String, baseUrl: String, model: String, apiKey: String?) {
        perform({ it.setAiConfig(enabled, provider, baseUrl, model, apiKey) }) { aiConfig = it }
    }

    // MARK: 互传：设备、配对与同步配置

    private fun applyLan(info: LanSyncInfo) {
        val gen = lanGeneration
        info.justPaired?.let { if (lanInfo != null && lanInfo?.justPaired != it) message = L("lan.paired_with", it) }
        lanInfo = info
        lanGeneration = info.generation
        // 其他设备的改动应用到了本机：重新读取订阅、规则等
        if (gen != null && gen != info.generation) {
            reloadAll()
            if (tab == Tab.RULES) refreshRules()
            message = L("lan.applied")
        }
    }

    fun refreshLan() = perform({ it.lanInfo() }) { applyLan(it) }

    fun setLanEnabled(on: Boolean) = perform({ app.setLanEnabled(on) }) { applyLan(it) }
    fun setLanShareAiKey(on: Boolean) = perform({ it.lanSetShareAiKey(on); it.lanInfo() }) { applyLan(it) }
    fun beginLanPairing() = perform({ it.lanBeginPairing(); it.lanInfo() }) { applyLan(it) }
    fun cancelLanPairing() = perform({ it.lanCancelPairing(); it.lanInfo() }) { applyLan(it) }

    /** 立即与所有在线设备同步一次配置 */
    fun syncLan() {
        lanSyncing = true
        perform({ it.lanSync(null); it.lanInfo() }) {
            lanSyncing = false
            applyLan(it)
            message = L("lan.synced")
        }
    }

    fun setSyncConfig(on: Boolean) = perform({ it.lanSetSyncConfig(on); it.lanInfo() }) { applyLan(it) }

    fun unpairLan(id: String) = perform({ it.lanUnpair(id); it.lanInfo() }) { applyLan(it) }

    // MARK: 互传

    /** 在线的已配对设备（可以发送的目标） */
    val shareDevices get() = lanInfo?.devices?.filter { it.paired && it.online }.orEmpty()

    /** 记录、设置或进度有变化时才重新读取。 */
    fun refreshShare() {
        val known = shareGeneration
        perform({ e -> e.shareGeneration().takeIf { it != known }?.let { it to e.shareInfo() } }) { r ->
            if (r != null) { shareGeneration = r.first; share = r.second }
        }
    }

    /** 后台线程一直等着收新内容，收到立即处理；界面不在前台时也有效。 */
    private fun startShareReceiver() {
        Thread({
            while (true) {
                val items = engine.shareWait(60_000u) ?: break
                items.forEach(::received)
            }
        }, "caral-share").apply { isDaemon = true }.start()
    }

    /** 在接收线程上调用。 */
    private fun received(item: ShareItemInfo) {
        if (item.clipboard) {
            scope.launch { ShareBridge.write(app, item, item.text); refreshShare() }
            return
        }
        val from = item.transfers.firstOrNull()?.deviceName.orEmpty()
        val file = item.kind != ShareKind.TEXT
        if (file) runCatching { ShareBridge.saveToDownloads(app, item) }
        scope.launch {
            refreshShare()
            if (visible.value) {
                shareAlerts.add(0, item)
                while (shareAlerts.size > 3) shareAlerts.removeAt(shareAlerts.lastIndex)
            } else {
                ShareBridge.notify(app, item, L(if (file) "share.got_file" else "share.got_text", from), shareTitle(item))
            }
        }
    }

    /** 收到的内容在界面上弹出的提醒，新的在前 */
    val shareAlerts = mutableStateListOf<ShareItemInfo>()

    fun dismissAlert(id: String) { shareAlerts.removeAll { it.id == id } }

    /** 等待用户选择保存位置的记录；界面据此打开系统的保存窗口 */
    var saving by mutableStateOf<ShareItemInfo?>(null)
    /** 保存窗口已经打开，界面重建时不再打开一次 */
    var savePicking = false

    fun saveShare(item: ShareItemInfo) { savePicking = false; saving = item }

    /** 从通知上点「另存为」 */
    fun saveShare(id: String) = perform({ e -> e.shareInfo().items.firstOrNull { it.id == id } }) { if (it != null) saveShare(it) else message = L("share.file_missing") }

    /** 用户选好了位置（取消时为 null） */
    fun finishSave(uri: Uri?) {
        val item = saving ?: return
        saving = null
        savePicking = false
        if (uri == null) return
        perform({ e -> if (ShareBridge.isSingle(item)) ShareBridge.saveTo(app, item, e.shareText(item.id), uri) else ShareBridge.saveInto(app, item, uri) }) {
            message = L("share.saved")
            dismissAlert(item.id)
        }
    }

    fun shareTitle(i: ShareItemInfo): String = when (i.kind) {
        ShareKind.TEXT -> i.text.take(600).trim() // 全文可能有几 MB，放进通知会超出系统限制
        ShareKind.IMAGE -> L("share.image")
        ShareKind.FILES -> if (i.names.size > 1) L("share.files_more", i.names[0], i.names.size) else i.names.firstOrNull().orEmpty()
    }

    /** Caral 获得焦点时，把本机刚复制的内容发给其他设备。 */
    fun syncClipboard() {
        if (frozen) return
        perform({ e -> e.lanInfo().enabled && e.shareInfo().clipboard }) { on ->
            if (!on || !focused) return@perform
            val clip = runCatching { ShareBridge.freshClip(app) }.getOrNull() ?: return@perform
            // 自动同步失败不打扰用户，核心会记进日志
            scope.launch(Dispatchers.IO) {
                runCatching {
                    when (val content = ShareBridge.read(app, engine, clip)) {
                        is ShareContent.Text -> engine.shareClipText(content.text)
                        is ShareContent.Files -> engine.shareClipFiles(content.paths, content.image)
                        null -> {}
                    }
                }
            }
        }
    }

    fun setShareEnabled(on: Boolean) = perform({ it.shareSetEnabled(on) }) { refreshShare() }

    fun setShareClipboard(on: Boolean) {
        runCatching { ShareBridge.markSeen(app) }
        perform({ it.shareSetClipboard(on) }) { refreshShare() }
    }

    private fun send(content: ShareContent, then: () -> Unit = {}) {
        val to = shareTarget
        perform({ e ->
            when (content) {
                is ShareContent.Text -> e.shareSendText(content.text, to)
                is ShareContent.Files -> e.shareSendFiles(content.paths, content.image, to)
            }
        }) { refreshShare(); then() }
    }

    fun shareText(text: String, then: () -> Unit) = send(ShareContent.Text(text), then)

    /** 发送选择的图片或文件 */
    fun shareUris(uris: List<Uri>) {
        if (uris.isEmpty()) return
        perform({ ShareBridge.stage(app, it, uris) }) { if (it == null) message = L("error.share_gone") else send(it) }
    }

    fun shareClipboardNow() {
        val clip = runCatching { ShareBridge.currentClip(app) }.getOrNull()
        perform({ e -> clip?.let { ShareBridge.read(app, e, it) } }) { if (it == null) message = L("share.clipboard_empty") else send(it) }
    }

    fun sendPending() {
        sharePending?.let { send(it) { sharePending = null } }
    }

    /** 其他应用分享来的内容：先存一份（临时读取权限随界面结束失效），选好设备再发送。 */
    fun receiveIntent(intent: Intent) {
        tab = Tab.SHARE
        sharePane = SharePane.SEND
        @Suppress("DEPRECATION")
        val uris = if (intent.action == Intent.ACTION_SEND_MULTIPLE) intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
        else listOfNotNull(intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
        // 只接受其他应用通过内容提供方分享的数据：file:// 可能指向 Caral 自己的私有文件
        val safe = uris.filter { it.scheme == "content" && it.authority != "${app.packageName}.files" }
        val text = intent.getStringExtra(Intent.EXTRA_TEXT)
        if (safe.isEmpty()) {
            sharePending = text?.takeIf { it.isNotEmpty() }?.let { ShareContent.Text(it) }
            return
        }
        perform({ ShareBridge.stage(app, it, safe) }) { if (it == null) message = L("error.share_gone") else sharePending = it }
    }

    fun resendShare(id: String, device: String) = perform({ it.shareResend(id, device) }) { refreshShare() }
    fun removeShare(id: String) = perform({ it.shareRemove(id) }) { refreshShare() }
    fun clearShare() = perform({ it.shareClear() }) { refreshShare() }

    fun copyShare(item: ShareItemInfo) = perform({ it.shareText(item.id) }) { text ->
        message = L(if (ShareBridge.write(app, item, text)) "share.copied" else "share.file_missing")
        dismissAlert(item.id)
    }

    /** 打开收到的文件所在的「下载/Caral」 */
    fun openShareFolder() {
        if (!ShareBridge.openFolder(app)) message = L("share.file_missing")
    }

    fun openShare(item: ShareItemInfo) {
        if (!ShareBridge.open(app, item)) message = L("share.file_missing")
    }
}
