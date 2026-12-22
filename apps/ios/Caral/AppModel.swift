import SwiftUI

struct TestSite: Codable, Hashable {
    var name: String
    var url: String

    static let defaults = [
        TestSite(name: "Apple", url: "https://www.apple.com"),
        TestSite(name: "GitHub", url: "https://github.com"),
        TestSite(name: "Google", url: "https://www.google.com"),
        TestSite(name: "YouTube", url: "https://www.youtube.com"),
        TestSite(name: "Bilibili", url: "https://www.bilibili.com"),
        TestSite(name: "百度", url: "https://www.baidu.com"),
    ]
}

enum SiteResult: Equatable {
    case testing, ok(UInt32), failed
}

struct TrafficSample: Identifiable {
    let id: Int
    let up: Double
    let down: Double
}

enum AppTab: Hashable { case home, nodes, routing, subscriptions, settings }

/// 界面状态。Rust 调用都在后台线程执行，结果回到主线程。
/// 连接、流量与延迟来自 `DemoTunnel`（模拟），其余都是核心的真实数据。
@MainActor @Observable
final class AppModel {
    static let historySeconds = 120

    @ObservationIgnored private let engine: CaralEngine
    @ObservationIgnored private let tunnel = DemoTunnel()

    var tab = AppTab.home
    var message: String?
    private(set) var loaded = false

    private(set) var connected = false
    private(set) var connecting = false
    private(set) var uptime: UInt64 = 0
    private(set) var traffic = DemoTunnel.idle
    private(set) var history: [TrafficSample] = (0 ..< AppModel.historySeconds).map { TrafficSample(id: $0, up: 0, down: 0) }

    private(set) var mode = ProxyMode.rule
    private(set) var activeIds: [String] = []
    private(set) var profiles: [ProfileInfo] = []
    private(set) var addingSubscription = false
    private(set) var updatingId: String?

    private(set) var groups: [ProxyGroup] = []
    var selectedGroup: String?
    private(set) var delays: [String: UInt32] = [:]
    private(set) var testingNodes: Set<String> = []

    private(set) var routing: RoutingInfo?
    private(set) var rules: [RuleItem] = []
    private(set) var customRules = CustomRulesInfo(rules: [], mainGroup: nil, fallback: [])

    private(set) var fakeIp = FakeIpInfo(enabled: false, exclude: [])
    private(set) var autoConnect = false
    private(set) var lan: LanSyncInfo?
    private(set) var lanBusy = false
    @ObservationIgnored private var lanGeneration: UInt64?

    private(set) var sites: [TestSite]
    private(set) var siteResults: [String: SiteResult] = [:]
    private(set) var siteIcons: [String: UIImage] = [:]
    @ObservationIgnored private var iconsRequested: Set<String> = []
    private(set) var ip: IpInfoRecord?
    private(set) var ipLoading = false
    private(set) var ipError: String?

    var appearance: AppearancePref {
        didSet { UserDefaults.standard.set(appearance.rawValue, forKey: "appearance") }
    }

    init() throws {
        let root = URL.applicationSupportDirectory.appending(path: "Caral")
        try Self.installGeo(into: root.appending(path: "run"))
        engine = try CaralEngine.withSecretBackend(dataDir: root.path(percentEncoded: false), resourcesDir: nil, secrets: KeychainSecrets())
        appearance = UserDefaults.standard.string(forKey: "appearance").flatMap(AppearancePref.init) ?? .system
        sites = UserDefaults.standard.data(forKey: "sites").flatMap { try? JSONDecoder().decode([TestSite].self, from: $0) } ?? TestSite.defaults
    }

    /// 核心在 run/ 里找域名分类库（分流页认应用用）；App 更新后大小不同就重新复制。
    private static func installGeo(into dir: URL) throws {
        guard let src = Bundle.main.url(forResource: "geosite", withExtension: "dat") else { return }
        let fm = FileManager.default
        let dst = dir.appending(path: "geosite.dat")
        func size(_ u: URL) -> Int? { (try? fm.attributesOfItem(atPath: u.path(percentEncoded: false)))?[.size] as? Int }
        if size(dst) == size(src) { return }
        try fm.createDirectory(at: dir, withIntermediateDirectories: true)
        try? fm.removeItem(at: dst)
        try fm.copyItem(at: src, to: dst)
    }

    // MARK: 派生状态

    var mainProfile: ProfileInfo? { profiles.first { $0.id == activeIds.first } }
    /// 「线路」页能选节点的分组；按用途分的组在「分流」页设置
    var selectableGroups: [ProxyGroup] { groups.filter { $0.selectable && !$0.purpose } }
    var mainGroup: ProxyGroup? { selectableGroups.first }
    var currentGroup: ProxyGroup? { selectableGroups.first { $0.name == selectedGroup } ?? mainGroup }
    var currentNode: ProxyNode? { mainGroup.flatMap { g in g.nodes.first { $0.name == g.now } } }

    func flag(_ n: ProxyNode) -> String? {
        (n.region.isEmpty || n.region == "other" ? nil : NodeFlag.flag(countryCode: n.region)) ?? NodeFlag.flag(for: n.name)
    }

    // MARK: 后台执行

    private func call<T: Sendable>(_ work: @escaping @Sendable (CaralEngine) throws -> T) async throws -> T {
        let engine = engine
        return try await withCheckedThrowingContinuation { c in
            DispatchQueue.global(qos: .userInitiated).async { c.resume(with: Result { try work(engine) }) }
        }
    }

    /// Rust 错误码 → 当前语言文案；没有对应翻译时用核心给出的中文原文。
    func describe(_ e: Error) -> String {
        guard let c = e.coreError else { return e.localizedDescription }
        return Localizer.shared.has("error.\(c.code)") ? L("error.\(c.code)", c.detail) : c.message
    }

    /// 执行一次修改；失败时显示原因。
    private func perform(_ body: @escaping @MainActor () async throws -> Void) {
        Task {
            do { try await body() } catch { message = describe(error) }
        }
    }

    // MARK: 生命周期

    /// 由根视图的 `.task` 驱动，每秒一次。
    func run() async {
        do {
            let s = try await call { ($0.settings(), $0.fakeIp()) }
            autoConnect = s.0.autoConnect
            fakeIp = s.1
            try await reload()
        } catch { message = describe(error) }
        loaded = true
        if autoConnect, !profiles.isEmpty { toggleConnection() }
        while !Task.isCancelled {
            try? await Task.sleep(for: .seconds(1))
            tunnel.tick()
            traffic = tunnel.traffic
            uptime = tunnel.uptime
            history.removeFirst()
            history.append(TrafficSample(id: history.last!.id + 1, up: Double(traffic.up), down: Double(traffic.down)))
            if lan?.enabled == true || tab == .settings { await refreshLan() }
        }
    }

    private func reload() async throws {
        let (s, p) = try await call { ($0.status(), $0.profiles()) }
        mode = s.mode
        activeIds = s.activeProfiles
        profiles = p
        guard !p.isEmpty else {
            groups = []; rules = []; routing = nil
            return
        }
        let lang = Localizer.shared.code
        let (g, r, c, rt) = try await call { (try $0.groups(), try $0.rules(), $0.customRules(), try $0.routing(lang: lang)) }
        groups = g
        rules = r
        customRules = c
        routing = rt
    }

    // MARK: 连接

    func toggleConnection() {
        guard !connecting else { return }
        connecting = true
        Task {
            defer { connecting = false }
            do {
                if connected { try await tunnel.disconnect() } else { try await tunnel.connect() }
                connected = tunnel.connectedAt != nil
                uptime = tunnel.uptime
                traffic = tunnel.traffic
            } catch { message = describe(error) }
        }
    }

    func setMode(_ m: ProxyMode) {
        mode = m
        perform { [self] in
            try await call { try $0.setMode(mode: m) }
            try await reload()
        }
    }

    // MARK: 线路

    func select(_ node: String, in group: String) {
        perform { [self] in
            groups = try await call { try $0.select(group: group, node: node); return try $0.groups() }
        }
    }

    func test(_ names: [String]) {
        let names = names.filter { !testingNodes.contains($0) }
        testingNodes.formUnion(names)
        for n in names {
            Task {
                delays[n] = try? await tunnel.delay(of: n)
                testingNodes.remove(n)
            }
        }
    }

    // MARK: 订阅

    func addSubscription(_ url: String, then done: @escaping () -> Void) {
        guard !addingSubscription else { return }
        addingSubscription = true
        perform { [self] in
            defer { addingSubscription = false }
            _ = try await call { try $0.addSubscription(url: url, name: nil) }
            try await reload()
            done()
        }
    }

    func updateSubscription(_ id: String) {
        guard updatingId == nil else { return }
        updatingId = id
        perform { [self] in
            defer { updatingId = nil }
            _ = try await call { try $0.updateSubscription(id: id) }
            try await reload()
        }
    }

    func useProfile(_ id: String) { setActive([id]) }
    func addActive(_ id: String) { setActive(activeIds + [id]) }
    func removeActive(_ id: String) { setActive(activeIds.filter { $0 != id }) }
    func makeMain(_ id: String) { setActive([id] + activeIds.filter { $0 != id }) }

    private func setActive(_ ids: [String]) {
        perform { [self] in
            try await call { try $0.setActiveProfiles(ids: ids) }
            try await reload()
        }
    }

    func renameSubscription(_ id: String, to name: String) {
        perform { [self] in
            try await call { try $0.renameSubscription(id: id, name: name) }
            try await reload()
        }
    }

    func removeSubscription(_ id: String) {
        perform { [self] in
            try await call { try $0.removeSubscription(id: id) }
            try await reload()
            if profiles.isEmpty, connected { toggleConnection() }
        }
    }

    // MARK: 分流与规则

    func setRoute(_ id: String, _ route: AppRoute?) {
        perform { [self] in
            try await call { try $0.setAppRoute(ids: [id], route: route) }
            try await reload()
        }
    }

    func setOtherRoute(_ route: AppRoute?) {
        perform { [self] in
            try await call { try $0.setOtherRoute(route: route) }
            try await reload()
        }
    }

    func catalog(_ query: String) async -> [CatalogAppInfo] {
        let lang = Localizer.shared.code
        return (try? await call { $0.routingCatalog(query: query, lang: lang) }) ?? []
    }

    func saveCustomRules(_ list: [CustomRuleItem]) {
        perform { [self] in
            _ = try await call { try $0.setCustomRules(rules: list) }
            try await reload()
        }
    }

    /// 校验并规范化一条规则（如从网址中提取域名）。
    func checkRule(_ r: CustomRuleItem) async throws -> CustomRuleItem { try await call { try $0.checkCustomRule(rule: r) } }

    // MARK: 设置

    func setFakeIp(_ on: Bool) {
        let exclude = fakeIp.exclude
        perform { [self] in fakeIp = try await call { try $0.setFakeIp(enabled: on, exclude: exclude) } }
    }

    func setAutoConnect(_ on: Bool) {
        perform { [self] in
            _ = try await call {
                let s = $0.settings()
                return try $0.updateSettings(mixedPort: s.mixedPort, allowLan: s.allowLan, takeOver: s.takeOver, autoConnect: on)
            }
            autoConnect = on
        }
    }

    // MARK: 局域网同步

    private func refreshLan() async {
        guard let info = try? await call({ $0.lanInfo() }) else { return }
        if lan != info { lan = info }
        // 其他设备的改动已应用到本机：重新读取
        if let old = lanGeneration, old != info.generation { try? await reload() }
        lanGeneration = info.generation
    }

    private func lanAction(_ work: @escaping @Sendable (CaralEngine) throws -> Void) {
        guard !lanBusy else { return }
        lanBusy = true
        perform { [self] in
            defer { lanBusy = false }
            try await call(work)
            await refreshLan()
        }
    }

    func setLan(_ on: Bool) {
        let name = UIDevice.current.name
        lanAction { _ = try $0.lanSetEnabled(enabled: on, deviceName: name) }
    }

    func beginPairing() { lanAction { _ = try $0.lanBeginPairing() } }
    func cancelPairing() { lanAction { $0.lanCancelPairing() } }
    func pair(_ id: String, code: String) { lanAction { try $0.lanPair(deviceId: id, code: code) } }
    func unpair(_ id: String) { lanAction { try $0.lanUnpair(deviceId: id) } }
    func syncNow(_ id: String) { lanAction { try $0.lanSync(deviceId: id) } }

    // MARK: 网站测试与出口 IP（真实请求）

    func testSite(_ s: TestSite) {
        guard siteResults[s.url] != .testing else { return }
        siteResults[s.url] = .testing
        Task {
            let ms = try? await call { try $0.testSite(url: s.url) }
            siteResults[s.url] = ms.map(SiteResult.ok) ?? .failed
        }
    }

    func loadIcon(_ s: TestSite) {
        guard iconsRequested.insert(s.url).inserted else { return }
        Task {
            if let d = try? await call({ try $0.siteIcon(url: s.url) }) { siteIcons[s.url] = UIImage(data: d) }
        }
    }

    func addSite(name: String, url: String) {
        var u = url.trimmingCharacters(in: .whitespaces)
        if !u.contains("://") { u = "https://" + u }
        guard let host = URL(string: u)?.host(), !sites.contains(where: { $0.url == u }) else { return }
        let n = name.trimmingCharacters(in: .whitespaces)
        saveSites(sites + [TestSite(name: n.isEmpty ? host : n, url: u)])
    }

    func removeSite(_ s: TestSite) { saveSites(sites.filter { $0 != s }) }

    private func saveSites(_ list: [TestSite]) {
        sites = list
        UserDefaults.standard.set(try? JSONEncoder().encode(list), forKey: "sites")
    }

    func refreshIp() {
        guard !ipLoading else { return }
        ipLoading = true
        Task {
            defer { ipLoading = false }
            do {
                ip = try await call { try $0.ipInfo() }
                ipError = nil
            } catch { ipError = describe(error) }
        }
    }
}
