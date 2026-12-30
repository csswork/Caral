package app.caral

import app.caral.ui.AppearancePref
import app.caral.ui.Localizer
import uniffi.caral_ffi.AppRoute
import uniffi.caral_ffi.ConnectionInfo
import uniffi.caral_ffi.ConnectionState
import uniffi.caral_ffi.CoreStatus
import uniffi.caral_ffi.CustomRulesInfo
import uniffi.caral_ffi.FakeIpInfo
import uniffi.caral_ffi.IpInfoRecord
import uniffi.caral_ffi.LanDeviceInfo
import uniffi.caral_ffi.LanSyncInfo
import uniffi.caral_ffi.ProfileInfo
import uniffi.caral_ffi.ProxyGroup
import uniffi.caral_ffi.ProxyMode
import uniffi.caral_ffi.ProxyNode
import uniffi.caral_ffi.RouteNode
import uniffi.caral_ffi.RouteRegion
import uniffi.caral_ffi.RoutingAppInfo
import uniffi.caral_ffi.RoutingInfo
import uniffi.caral_ffi.RuleItem
import uniffi.caral_ffi.SmartGroupInfo
import uniffi.caral_ffi.SmartSettingsInfo
import uniffi.caral_ffi.SmartStatusInfo
import uniffi.caral_ffi.SwitchEventInfo
import uniffi.caral_ffi.SwitchReason
import uniffi.caral_ffi.TakeOver
import uniffi.caral_ffi.TimelineSegmentInfo
import uniffi.caral_ffi.TrafficInfo
import kotlin.math.PI
import kotlin.math.max
import kotlin.math.sin

/**
 * README 截图用的示例状态（与 macOS 版 Demo.swift 相同）：全部是编造的数据，只写进内存，不连接、不读写用户的内容。
 * 只在调试版里，启动时带上 `--es demo <页面>` 才使用，见 scripts/screenshots-android.sh。
 */
object Demo {
    private val now = System.currentTimeMillis() / 1000
    private val zh get() = Localizer.code.startsWith("zh")
    private fun t(z: String, e: String) = if (zh) z else e

    private fun nodes(): List<ProxyNode> = listOf(
        Triple("HK", "香港" to "Hong Kong", listOf(42 to "Hysteria2", 38 to "Vless", 55 to "Vless", 61 to "Trojan")),
        Triple("SG", "新加坡" to "Singapore", listOf(68 to "Vless", 74 to "Hysteria2", 81 to "Vless")),
        Triple("JP", "日本" to "Japan", listOf(79 to "Vless", 58 to "Hysteria2", 92 to "Trojan")),
        Triple("US", "美国" to "United States", listOf(168 to "Vless", 152 to "Hysteria2")),
        Triple("GB", "英国" to "United Kingdom", listOf(214 to "Vless")),
    ).flatMap { (code, name, list) -> list.mapIndexed { i, (ms, kind) -> ProxyNode("%s %02d".format(t(name.first, name.second), i + 1), kind, ms.toUInt(), code) } }

    private fun node(region: String, i: Int) = nodes().filter { it.region == region }[i - 1].name

    @JvmStatic
    fun show(page: String, lang: String) {
        val m = AppModel
        m.frozen = true
        Localizer.preference = lang
        m.changeAppearance(AppearancePref.DARK)
        val main = t("节点选择", "Proxy")
        val current = node("HK", 2)
        m.message = null
        m.settingsLoaded = true
        m.status = CoreStatus(true, ProxyMode.RULE, TakeOver.TUN, 9_260u, 7890u, "a", listOf("a", "b"), "v1.19.34")
        m.traffic = TrafficInfo(486_000u, 8_640_000u, 214_000_000u, 3_860_000_000u, 71_000_000u, 46u)
        val at = System.currentTimeMillis()
        m.history.clear()
        m.history.addAll((0 until TRAFFIC_HISTORY_SECONDS).map { i ->
            val x = (i - TRAFFIC_HISTORY_SECONDS + 120).toDouble()
            val down = max(0.15, 2.6 + 1.7 * sin(x / 13) + 1.1 * sin(x / 5) + if (x in 40.0..95.0) 5.0 * sin((x - 40) / 55 * PI) else 0.0) * 1_000_000
            TrafficSample(down * 0.09 + 60_000, down, at - (TRAFFIC_HISTORY_SECONDS - i) * 1000L)
        })
        m.fakeIp = FakeIpInfo(true, listOf("game.example.com"))
        m.profiles = listOf(
            ProfileInfo("a", t("主力订阅", "Main subscription"), 96u, now - 1_500, 86_000_000_000u, 300_000_000_000u, now + 96 * 86_400, 12u, true),
            ProfileInfo("b", t("备用订阅", "Backup"), 24u, now - 7_300, 9_000_000_000u, 100_000_000_000u, null, 24u, true),
        )
        m.applyGroups(listOf(ProxyGroup(main, "Selector", true, current, nodes(), false)))
        m.testSites = listOf(TestSite("GitHub", "https://github.com"), TestSite("Google", "https://www.google.com"), TestSite("YouTube", "https://www.youtube.com"), TestSite("ChatGPT", "https://chatgpt.com"), TestSite("Netflix", "https://www.netflix.com"), TestSite("Wikipedia", "https://www.wikipedia.org"))
        m.siteIcons.clear()
        m.testSites.zip(listOf(86u, 64u, 58u, 71u, 93u, 88u)).forEach { (s, ms) -> m.siteResults[s.url] = SiteResult.Ok(ms) }
        m.ipInfo = IpInfoRecord("203.0.113.24", t("香港", "Hong Kong"), "HK", "", t("香港", "Hong Kong"), "AS64500", "Example Network", "Example Network", "Asia/Hong_Kong", 0.0, 0.0, "ipinfo.io")
        m.ipUpdatedAt = at
        m.rules = List(1_284) { RuleItem("DOMAIN-SUFFIX", "example.com", main, false) }
        m.customRules = CustomRulesInfo(emptyList(), main, emptyList())
        routing(m, main)
        smart(m, main, current)
        m.connections = listOf(
            conn(0, "api.anthropic.com", "GEOSITE", "category-ai-!cn", listOf(node("JP", 2)), 1_840_000u, 96_000u), conn(1, "github.com", "MATCH", "", listOf(main, current), 38_400_000u, 1_200_000u),
            conn(2, "www.apple.com", "DOMAIN-SUFFIX", "apple.com", listOf("DIRECT"), 920_000u, 0u), conn(3, "www.netflix.com", "GEOSITE", "netflix", listOf("Netflix", node("SG", 1)), 12_700_000u, 640_000u),
        )
        m.lanInfo = LanSyncInfo(true, "c4a4210f90739167", t("我的安卓手机", "My Android phone"), false, true, false, 0u, null, 0u, listOf(LanDeviceInfo("1f2e3d4c5b6a7980", "MacBook Pro", true, true, false, now - 180, false, null, "")))
        m.nodesPane = if (page == "smart") NodesPane.SMART else NodesPane.LIST
        m.tab = when (page) {
            "nodes", "smart" -> Tab.NODES
            "routing" -> Tab.RULES
            "subscriptions" -> Tab.SUBSCRIPTIONS
            "connections" -> Tab.CONNECTIONS
            "settings" -> Tab.SETTINGS
            else -> Tab.HOME
        }
    }

    private fun conn(i: Int, host: String, rule: String, payload: String, chain: List<String>, down: ULong, speed: ULong) =
        ConnectionInfo("$i", ConnectionState.ACTIVE, host, "443", "tcp", "", rule, payload, chain, down / 24u, down, speed / 20u, speed, now - 8 - i * 17, null, null)

    private fun routing(m: AppModel, main: String) {
        fun app(id: String, name: String, route: AppRoute, today: UInt, sub: Boolean = false, set: Boolean = true, category: Boolean = false, def: AppRoute? = null) =
            RoutingAppInfo(id, name, category, 40u, sub, set, route, def, today, now - 120, 0u, false, null)
        m.routing = RoutingInfo(
            apps = listOf(
                app("geo:CATEGORY-AI-!CN", t("AI 服务", "AI services"), AppRoute.Region("JP"), 548u, category = true),
                app("sub:Netflix", "Netflix", AppRoute.Region("SG"), 36u, sub = true, def = AppRoute.Main),
                app("sub:Telegram", "Telegram", AppRoute.Region("SG"), 326u, sub = true, def = AppRoute.Main),
                app("sub:Microsoft", "Microsoft", AppRoute.Main, 73u, sub = true, set = false),
                app("sub:Bilibili", t("哔哩哔哩", "Bilibili"), AppRoute.Direct, 96u, sub = true, set = false),
                app("geo:CATEGORY-ADS-ALL", t("广告与跟踪", "Ads and trackers"), AppRoute.Reject, 402u, category = true),
            ),
            discovered = listOf(app("geo:GITHUB", "GitHub", AppRoute.Main, 91u, set = false), app("geo:YOUTUBE", "YouTube", AppRoute.Main, 64u, set = false), app("geo:DISCORD", "Discord", AppRoute.Main, 37u, set = false)),
            unknown = emptyList(), unknownToday = 28u, domains = emptyList(), other = AppRoute.Main, otherChanged = false, mainGroup = main,
            regions = nodes().groupBy { it.region }.map { (c, n) -> RouteRegion(c, n.size.toUInt(), mapOf("JP" to node("JP", 2), "SG" to node("SG", 1))[c], false) },
            nodes = nodes().map { RouteNode(it.name, it.region) },
        )
    }

    private fun smart(m: AppModel, main: String, current: String) {
        val h = 3_600L
        m.smart = SmartSettingsInfo(true, true, true, true, true, true, false, emptyList(), "https://speed.cloudflare.com/__down?bytes=25000000")
        m.smartStatus = SmartStatusInfo(
            listOf(SmartGroupInfo(main, false, "HK", false)),
            listOf(SwitchEventInfo(now - 2 * h, main, node("HK", 1), current, SwitchReason.FASTER), SwitchEventInfo(now - 7 * h, main, node("HK", 3), node("HK", 1), SwitchReason.FAILED)),
            listOf(TimelineSegmentInfo(current, now - 24 * h, now - 13 * h, false), TimelineSegmentInfo(node("HK", 3), now - 13 * h, now - 7 * h, true), TimelineSegmentInfo(node("HK", 1), now - 7 * h, now - 2 * h, true), TimelineSegmentInfo(current, now - 2 * h, now, false)),
            2u, emptyList(), 3u, emptyList(),
        )
    }
}
