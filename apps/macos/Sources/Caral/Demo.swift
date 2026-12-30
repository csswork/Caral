import CaralCore
import SwiftUI

/// README 截图用的示例状态：全部是编造的数据，只写进内存，不连接、不读写用户的任何内容。
/// 只在 `CARAL_SNAPSHOT_ONLY=readme` 时使用，见 `Snapshot.readme`。
@MainActor
enum Demo {
    private static let now = Int64(Date().timeIntervalSince1970)
    private static var zh: Bool { Localizer.shared.code.hasPrefix("zh") }
    private static func t(_ z: String, _ e: String) -> String { zh ? z : e }

    private static var nodes: [ProxyNode] {
        let list: [(String, String, String, [(UInt32, String)])] = [
            ("HK", "香港", "Hong Kong", [(42, "Hysteria2"), (38, "Vless"), (55, "Vless"), (61, "Trojan")]),
            ("SG", "新加坡", "Singapore", [(68, "Vless"), (74, "Hysteria2"), (81, "Vless")]),
            ("JP", "日本", "Japan", [(79, "Vless"), (58, "Hysteria2"), (92, "Trojan")]),
            ("TW", "台湾", "Taiwan", [(52, "Vless"), (66, "Vless")]),
            ("US", "美国", "United States", [(168, "Vless"), (152, "Hysteria2"), (189, "Trojan")]),
            ("GB", "英国", "United Kingdom", [(214, "Vless")]),
            ("DE", "德国", "Germany", [(226, "Vless")]),
        ]
        return list.flatMap { code, z, e, n in
            n.enumerated().map { i, x in ProxyNode(name: String(format: "%@ %02d", t(z, e), i + 1), kind: x.1, delayMs: x.0, region: code) }
        }
    }

    private static func node(_ region: String, _ i: Int) -> String { nodes.filter { $0.region == region }[i - 1].name }

    static func fill(_ m: AppModel) {
        let main = t("节点选择", "Proxy")
        let current = node("HK", 2)
        m.frozen = true
        m.lanFrozen = true
        m.message = nil
        m.status = CoreStatus(connected: true, mode: .rule, takeOver: .tun, uptimeSecs: 9_260, mixedPort: 7890, profileId: "a", activeProfiles: ["a", "b"], coreVersion: "v1.19.34")
        m.settings = AppSettings(mixedPort: 7890, allowLan: false, mode: .rule, takeOver: .tun, autoConnect: true)
        m.traffic = TrafficInfo(up: 486_000, down: 8_640_000, totalUp: 214_000_000, totalDown: 3_860_000_000, memory: 71_000_000, activeConnections: 46)
        let start = Date()
        m.history = (0 ..< trafficHistorySeconds).map { i in
            let x = Double(i)
            let wave = 2.6 + 1.7 * sin(x / 19) + 1.1 * sin(x / 6.3) + (i > 120 && i < 190 ? 5.4 * sin((x - 120) / 70 * .pi) : 0) + (i > 255 ? 4.2 * sin((x - 255) / 45 * .pi) : 0)
            let down = max(0.15, wave) * 1_000_000
            return TrafficSample(up: down * 0.09 + 60_000 * (1 + sin(x / 11)), down: down, time: start.addingTimeInterval(x - Double(trafficHistorySeconds)))
        }
        m.helperState = .ready
        m.vergeCount = 0
        m.siteIcons = [:]
        m.testSites = [
            TestSite(name: "GitHub", url: "https://github.com"), TestSite(name: "Google", url: "https://www.google.com"), TestSite(name: "YouTube", url: "https://www.youtube.com"),
            TestSite(name: "ChatGPT", url: "https://chatgpt.com"), TestSite(name: "Netflix", url: "https://www.netflix.com"), TestSite(name: "Wikipedia", url: "https://www.wikipedia.org"),
        ]
        m.fakeIp = FakeIpInfo(enabled: true, exclude: ["game.example.com", "nas.example.net"])
        m.profiles = [
            ProfileInfo(id: "a", name: t("主力订阅", "Main subscription"), nodes: 96, updatedAt: now - 1_500, usedBytes: 86_000_000_000, totalBytes: 300_000_000_000, expireAt: now + 96 * 86_400, updateIntervalHours: 12, remote: true),
            ProfileInfo(id: "b", name: t("备用订阅", "Backup"), nodes: 24, updatedAt: now - 7_300, usedBytes: 9_000_000_000, totalBytes: 100_000_000_000, expireAt: nil, updateIntervalHours: 24, remote: true),
            ProfileInfo(id: "c", name: t("自建节点", "Self-hosted"), nodes: 3, updatedAt: now - 5 * 86_400, usedBytes: 0, totalBytes: 0, expireAt: nil, updateIntervalHours: 0, remote: false),
        ]
        m.showDemoGroups([ProxyGroup(name: main, kind: "Selector", selectable: true, now: current, nodes: nodes, purpose: false)])
        m.ipInfo = IpInfoRecord(ip: "203.0.113.24", country: t("香港", "Hong Kong"), countryCode: "HK", region: "", city: t("香港", "Hong Kong"), asn: "AS64500", org: "Example Network", isp: "Example Network", timezone: "Asia/Hong_Kong", latitude: 0, longitude: 0, source: "ipinfo.io")
        m.ipUpdatedAt = Date()
        for (s, ms) in zip(m.testSites, [86, 64, 58, 71, 32, 24, 93, 66, 78, 102, 49, 88] as [UInt32]) { m.siteResults[s.url] = .ok(ms) }
        rules(m, main)
        routing(m, main)
        smart(m, main, current)
        connections(m, main, current)
        misc(m)
    }

    private static func rules(_ m: AppModel, _ main: String) {
        let base: [(String, String, String)] = [("DOMAIN-SUFFIX", "example.com", main), ("GEOSITE", "cn", "DIRECT"), ("GEOIP", "CN", "DIRECT"), ("MATCH", "", main)]
        m.rules = (0 ..< 1_284).map { i in RuleItem(kind: base[i % 4].0, payload: base[i % 4].1, proxy: base[i % 4].2, custom: false) }
        m.customRules = CustomRulesInfo(
            rules: [
                CustomRuleItem(kind: .domainSuffix, value: "corp.example.com", target: .direct, enabled: true),
                CustomRuleItem(kind: .ipCidr, value: "10.8.0.0/16", target: .direct, enabled: true),
                CustomRuleItem(kind: .domainKeyword, value: "telemetry", target: .reject, enabled: true),
            ], mainGroup: main, fallback: []
        )
    }

    private static func routing(_ m: AppModel, _ main: String) {
        func app(_ id: String, _ name: String, _ route: AppRoute, _ today: UInt32, sub: Bool = false, set: Bool = true, category: Bool = false, size: UInt32 = 40, def: AppRoute? = nil, exceptions: UInt32 = 0, whole: Bool = false, program: String? = nil) -> RoutingAppInfo {
            RoutingAppInfo(id: id, name: name, category: category, size: size, fromSubscription: sub, configured: set, route: route, defaultRoute: def, today: today, lastSeen: now - 120, exceptions: exceptions, whole: whole, program: program)
        }
        m.routing = RoutingInfo(
            apps: [
                app("geo:CATEGORY-AI-!CN", t("AI 服务", "AI services"), .region(code: "JP"), 548, category: true, size: 312),
                app("sub:Netflix", "Netflix", .region(code: "SG"), 36, sub: true, def: .main),
                app("sub:Telegram", "Telegram", .region(code: "SG"), 326, sub: true, def: .main, whole: true, program: "Telegram"),
                app("sub:Apple", "Apple", .direct, 214, sub: true, set: false, exceptions: 1),
                app("sub:Microsoft", "Microsoft", .main, 73, sub: true, set: false),
                app("sub:Bilibili", t("哔哩哔哩", "Bilibili"), .direct, 96, sub: true, set: false),
                app("geo:CATEGORY-ADS-ALL", t("广告与跟踪", "Ads and trackers"), .reject, 402, category: true, size: 4_820),
            ],
            discovered: [
                app("geo:GITHUB", "GitHub", .main, 91, set: false), app("geo:YOUTUBE", "YouTube", .main, 64, set: false),
                app("geo:DISCORD", "Discord", .main, 37, set: false, program: "Discord"), app("geo:STEAM", "Steam", .main, 12, set: false, program: "Steam"),
            ],
            unknown: [
                UnknownSourceInfo(program: "Google Chrome", domains: [SeenDomainInfo(domain: "cdn.example.net", count: 12, route: nil), SeenDomainInfo(domain: "img.example.org", count: 7, route: nil)]),
                UnknownSourceInfo(program: "curl", domains: [SeenDomainInfo(domain: "pkg.example.dev", count: 9, route: nil)]),
            ],
            unknownToday: 28, domains: [], other: .main, otherChanged: false, mainGroup: main,
            regions: Dictionary(grouping: nodes, by: \.region).map { RouteRegion(code: $0, nodes: UInt32($1.count), current: ["JP": node("JP", 2), "SG": node("SG", 1)][$0], down: false) }.sorted { $0.code < $1.code },
            nodes: nodes.map { RouteNode(name: $0.name, region: $0.region) }
        )
        m.routingDomains = [
            SeenDomainInfo(domain: "cdn-telegram.org", count: 42, route: .direct), SeenDomainInfo(domain: "api.telegram.org", count: 188, route: nil),
            SeenDomainInfo(domain: "web.telegram.org", count: 96, route: nil), SeenDomainInfo(domain: "t.me", count: 21, route: nil),
        ]
    }

    private static func smart(_ m: AppModel, _ main: String, _ current: String) {
        m.smart = SmartSettingsInfo(enabled: true, autoBest: true, failover: true, remember: true, keepIdle: true, slowDirect: true, parallel: true, parallelSites: ["huggingface.co", "github.com"], speedUrl: "https://speed.cloudflare.com/__down?bytes=25000000")
        let h: Int64 = 3_600
        m.smartStatus = SmartStatusInfo(
            groups: [SmartGroupInfo(name: main, pinned: false, region: "HK", temporary: false)],
            events: [
                SwitchEventInfo(at: now - 2 * h, group: main, fromNode: node("HK", 1), toNode: current, reason: .faster),
                SwitchEventInfo(at: now - 7 * h, group: main, fromNode: node("HK", 3), toNode: node("HK", 1), reason: .failed),
                SwitchEventInfo(at: now - 13 * h, group: main, fromNode: current, toNode: node("HK", 3), reason: .slow),
            ],
            timeline: [
                TimelineSegmentInfo(node: current, start: now - 24 * h, end: now - 13 * h, rescued: false), TimelineSegmentInfo(node: node("HK", 3), start: now - 13 * h, end: now - 7 * h, rescued: true),
                TimelineSegmentInfo(node: node("HK", 1), start: now - 7 * h, end: now - 2 * h, rescued: true), TimelineSegmentInfo(node: current, start: now - 2 * h, end: now, rescued: false),
            ],
            rescued: 2, parallel: [current, node("HK", 1), node("HK", 3)], networks: 3,
            slowSites: [SlowSiteInfo(domain: "downloads.example.com", direct: 52_000, proxied: nil, switched: false, at: now - 3 * h)]
        )
        m.speedReports = [SpeedReportInfo(group: main, region: "HK", testedAt: now - 2 * h, screened: 4, nodes: [
            SpeedNodeInfo(name: current, current: true, delayMs: 38, speed: 24_600_000, atLeast: false), SpeedNodeInfo(name: node("HK", 1), current: false, delayMs: 42, speed: 19_200_000, atLeast: false),
            SpeedNodeInfo(name: node("HK", 3), current: false, delayMs: 55, speed: 12_800_000, atLeast: false), SpeedNodeInfo(name: node("HK", 4), current: false, delayMs: 61, speed: 7_400_000, atLeast: false),
        ], bytes: 38_000_000, unstable: false)]
    }

    private static func connections(_ m: AppModel, _ main: String, _ current: String) {
        let rows: [(String, String, String, String, [String], UInt64, UInt64, ConnectionState)] = [
            ("api.anthropic.com", "Claude", "GEOSITE", "category-ai-!cn", [node("JP", 2)], 1_840_000, 96_000, .active),
            ("api.telegram.org", "Telegram", "GEOSITE", "telegram", ["Telegram", node("SG", 1)], 640_000, 12_000, .active),
            ("rr4.googlevideo.com", "Google Chrome", "MATCH", "", [main, current], 286_000_000, 6_900_000, .active),
            ("github.com", "git", "MATCH", "", [main, current], 38_400_000, 1_200_000, .active),
            ("www.apple.com", "Safari", "DOMAIN-SUFFIX", "apple.com", ["DIRECT"], 920_000, 0, .active),
            ("api.bilibili.com", "Google Chrome", "GEOSITE", "cn", ["DIRECT"], 4_300_000, 48_000, .active),
            ("www.netflix.com", "Google Chrome", "GEOSITE", "netflix", ["Netflix", node("SG", 1)], 12_700_000, 0, .closed),
            ("doubleclick.net", "Google Chrome", "GEOSITE", "category-ads-all", ["REJECT"], 0, 0, .closed),
            ("registry.npmjs.org", "node", "MATCH", "", [main, current], 7_800_000, 0, .closed),
            ("cdn.example.net", "Google Chrome", "MATCH", "", [main, node("HK", 3)], 0, 0, .failed),
            ("time.apple.com", "timed", "DOMAIN-SUFFIX", "apple.com", ["DIRECT"], 1_200, 0, .closed),
            ("huggingface.co", "python3", "DOMAIN-SUFFIX", "huggingface.co", [node("HK", 1)], 96_500_000, 8_100_000, .active),
        ]
        m.connections = rows.enumerated().map { i, r in
            ConnectionInfo(id: "\(i)", state: r.7, host: r.0, port: "443", network: "tcp", process: r.1, rule: r.2, rulePayload: r.3, chain: r.4, upload: r.5 / 24, download: r.5, upSpeed: r.6 / 20, downSpeed: r.6,
                           start: now - Int64(8 + i * 17), end: r.7 == .active ? nil : now - Int64(i * 5), error: r.7 == .failed ? "i/o timeout" : nil)
        }
    }

    private static func misc(_ m: AppModel) {
        m.proxyBypass = ProxyBypassInfo(defaults: ["127.0.0.1", "192.168.0.0/16", "10.0.0.0/8", "*.local"], custom: ["*.corp.example.com"], includeDefaults: true, hostsDirect: true, hosts: ["dev.example.com", "api.example.com"],
                                        effective: ["127.0.0.1", "192.168.0.0/16", "10.0.0.0/8", "*.local", "*.corp.example.com", "dev.example.com", "api.example.com"], guard: true, guardSecs: 30)
        m.aiConfig = AiConfigInfo(enabled: true, provider: "deepseek", baseUrl: "https://api.deepseek.com", model: "deepseek-chat", hasKey: true)
        m.hostsState = HostsStateInfo(
            profiles: [
                HostsProfileInfo(id: "1", name: t("开发环境", "Development"), enabled: true, content: "# \(t("本地服务", "Local services"))\n127.0.0.1 dev.example.com api.example.com\n10.0.0.21 db.example.com # MySQL\n# 10.0.0.22 cache.example.com\n"),
                HostsProfileInfo(id: "2", name: t("测试环境", "Staging"), enabled: false, content: "10.0.1.10 dev.example.com\n"),
            ],
            system: "##\n# Host Database\n##\n127.0.0.1 localhost\n", appliedAt: now - 1_800, pending: false, conflicts: [], activeHosts: 3, switchhostsAvailable: false, tookOverSwitchhosts: false, hostsDirect: true
        )
        m.lanInfo = LanSyncInfo(
            enabled: true, deviceId: "c4a4210f90739167", deviceName: "MacBook Pro", shareAiKey: false, syncConfig: true, pairing: false, pairingSecsLeft: 0, justPaired: nil, generation: 0,
            devices: [
                LanDeviceInfo(id: "1f2e3d4c5b6a7980", name: t("我的安卓手机", "My Android phone"), paired: true, online: true, syncing: false, lastSync: now - 180, configOff: false, errorCode: nil, errorDetail: ""),
                LanDeviceInfo(id: "aa11bb22cc33dd44", name: "Windows PC", paired: true, online: true, syncing: false, lastSync: now - 640, configOff: false, errorCode: nil, errorDetail: ""),
            ]
        )
    }
}
