import AppKit
import CaralCore
import Observation
import ServiceManagement
import SwiftUI
import SystemConfiguration

struct TrafficSample {
    let up: Double
    let down: Double
    let time: Date

    /// `end` 之前 `seconds` 秒，没有流量
    static func idle(_ seconds: Int, before end: Date) -> [TrafficSample] {
        (0 ..< seconds).map { TrafficSample(up: 0, down: 0, time: end.addingTimeInterval(Double($0 - seconds))) }
    }
}

/// 首页「网站测试」里的一个网站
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

    /// 后来加入默认列表的网站：已保存过自定义列表的用户也补上一次
    static let addedLater = [
        (version: 2, sites: [TestSite(name: "Bilibili", url: "https://www.bilibili.com"), TestSite(name: "百度", url: "https://www.baidu.com")]),
    ]
}

enum SiteResult: Equatable {
    case testing
    case ok(UInt32)
    case failed(String)
}

/// 流量曲线保留的秒数
let trafficHistorySeconds = 300

/// 界面状态。所有 Rust 调用都放到后台线程，结果回到主线程更新界面。
@MainActor @Observable
final class AppModel {
    static let shared = AppModel()

    enum Tab: Hashable { case home, nodes, rules, connections, subscriptions, share, hosts, settings }

    var tab: Tab = .home
    /// 核心状态，每秒读一次。运行时长每秒都变，单独放在 `uptime`（这里的 `uptimeSecs` 恒为 0）：
    /// 混在一起的话，凡是用到「是否已连接」的界面，连同菜单栏图标，每秒都要重画一遍。
    var status: CoreStatus? {
        get { core }
        set {
            var s = newValue
            uptime = s?.uptimeSecs ?? 0
            s?.uptimeSecs = 0
            if core != s { core = s }
        }
    }
    private var core: CoreStatus?
    private(set) var uptime: UInt64 = 0
    var traffic = TrafficInfo(up: 0, down: 0, totalUp: 0, totalDown: 0, memory: 0, activeConnections: 0)
    var history = TrafficSample.idle(trafficHistorySeconds, before: Date())

    /// 首页：网站测试、出口 IP、局域网地址
    var testSites: [TestSite] = {
        let ud = UserDefaults.standard
        guard let d = ud.data(forKey: "home.sites"),
              var list = try? JSONDecoder().decode([TestSite].self, from: d) else { return TestSite.defaults }
        let seen = ud.integer(forKey: "home.sites.version")
        for added in TestSite.addedLater where added.version > seen {
            list += added.sites.filter { s in !list.contains { $0.url == s.url } }
        }
        ud.set(TestSite.addedLater.map(\.version).max() ?? 1, forKey: "home.sites.version")
        ud.set(try? JSONEncoder().encode(list), forKey: "home.sites")
        return list
    }() {
        didSet { UserDefaults.standard.set(try? JSONEncoder().encode(testSites), forKey: "home.sites") }
    }
    var siteResults: [String: SiteResult] = [:]
    /// 网站 → 图标（取不到的不会重复请求）
    var siteIcons: [String: NSImage] = [:]
    private var siteIconRequested: Set<String> = []
    var ipInfo: IpInfoRecord?
    var ipLoading = false
    var ipError: String?
    var ipUpdatedAt: Date?
    var lanAddresses: [String] = []

    /// hosts 方案与系统代理排除
    var hostsState: HostsStateInfo?
    var hostsSaving = false
    var proxyBypass: ProxyBypassInfo?
    /// 虚拟网卡模式下的 FakeIP 设置
    var fakeIp: FakeIpInfo?
    var savingFakeIp = false
    /// 分流页的数据
    var routing: RoutingInfo?
    var routingDomains: [SeenDomainInfo] = []
    var routingSelection: Set<String> = []
    var routingAdvanced: Set<AdvancedSection> = []
    var savingRouting = false
    /// 最近一次分流修改：提示文字与修改前的快照，供撤销
    var routingUndo: (message: String, snapshot: String)?

    enum AdvancedSection: Hashable { case tester, manual, full }
    var groups: [ProxyGroup] = []
    var selectedGroup: String?
    var profiles: [ProfileInfo] = []
    var settings: AppSettings?
    var vergeCount: UInt32 = 0
    var helperState: HelperState = .notInstalled

    var busy = false
    var testing = false
    /// 正在单独测速的节点名
    var testingNodes: Set<String> = []

    /// 智能选路
    var smart = SmartSettingsInfo(enabled: false, autoBest: true, failover: true, remember: true, keepIdle: true, slowDirect: true, parallel: false, parallelSites: [], speedUrl: "")
    var smartStatus = SmartStatusInfo(groups: [], events: [], timeline: [], rescued: 0, parallel: [], networks: 0, slowSites: [])
    private var smartGeneration: UInt64?
    var savingSmart = false
    /// 节点页当前显示的标签
    var nodesPane = NodesPane.list
    var findingFastest = false
    /// 节点列表只显示这个地区（* = 全部）
    var listRegion = "*"
    /// 节点名 → 所属地区（出口 IP 实测优先），用于显示国旗
    private(set) var nodeRegions: [String: String] = [:]
    var speedProgress: SpeedProgressInfo?
    /// 当前订阅的测速历史，最新的在前
    var speedReports: [SpeedReportInfo] = []

    enum NodesPane: Hashable { case list, smart }

    var rules: [RuleItem] = []
    var ruleProviders: [RuleProviderInfo] = []
    var loadingRules = false
    /// 正在更新的规则集名
    var updatingProviders: Set<String> = []
    var customRules = CustomRulesInfo(rules: [], mainGroup: nil, fallback: [])
    var savingCustomRules = false
    /// 连接记录（活动、已结束、失败），停留在连接记录页时每秒刷新
    var connections: [ConnectionInfo] = []
    /// 从连接记录发起的「添加规则」：规则页打开后据此预填编辑表单
    var pendingRuleDraft: CustomRuleItem?
    /// 规则测试
    var probing = false
    var probeResult: ProbeInfo?
    /// 从连接记录发起的测试：规则页打开后据此自动测试
    var pendingProbeTarget: String?

    /// AI 判断
    var aiConfig = AiConfigInfo(enabled: false, provider: "deepseek", baseUrl: "https://api.deepseek.com", model: "deepseek-chat", hasKey: false)
    /// 等待用户确认发送的内容（确认前不会发出任何请求）
    var aiPending: AiQueryInfo?
    var aiJudging = false
    var aiVerdict: AiVerdictInfo?
    /// 判断结果对应的域名，与当前测试结果不一致时不显示
    var aiVerdictHost: String?
    var aiFromCache = false

    /// AI 批量判断：落到兜底规则的域名
    var fallbackDomains: [FallbackDomainInfo] = []
    /// 域名 → 判断结果（含缓存）
    var batchResults: [String: AiVerdictInfo] = [:]
    /// 等待用户确认发送的域名（确认前不会发出任何请求）
    var batchPending: [AiQueryInfo]?
    var batchJudging = false
    var batchSelected: Set<String> = []
    var installingHelper = false
    var updatingId: String?

    /// 互传：总开关、设备与配对状态
    var lanInfo: LanSyncInfo?
    /// 正在由本机发起配置同步
    var lanSyncing = false
    private var lanGeneration: UInt64?
    /// 互传的设置与记录
    var share: ShareInfo?
    private var shareGeneration: UInt64?
    /// 发给哪台设备；nil 表示所有在线的已配对设备
    var shareTarget: String?
    /// 互传页的子标签
    enum SharePane: Hashable { case send, history }
    var sharePane = SharePane.send
    /// 打开主窗口（窗口关着时只有 SwiftUI 的 openWindow 能打开，由界面设置）
    @ObservationIgnored var openMain: (() -> Void)?
    /// macOS 不允许自动读取剪贴板（见 `Clipboard.blocked`）
    var clipboardBlocked = false
    /// 开发截图时固定示例状态，不被后台刷新覆盖
    var lanFrozen = false
    /// README 截图时为 true：界面只显示 `Demo` 里的示例数据，不再调用核心
    var frozen = false
    var message: String?
    var showHelperSheet = false

    var appearance: AppearancePref {
        didSet {
            UserDefaults.standard.set(appearance.rawValue, forKey: "appearance")
            NSApp.appearance = appearance.nsAppearance
        }
    }

    let engine: CaralEngine?
    private var timer: Timer?
    private var ticking = false

    private init() {
        appearance = AppearancePref(rawValue: UserDefaults.standard.string(forKey: "appearance") ?? "") ?? .system
        var startupError: Error?
        do {
            // CARAL_DATA_DIR：开发调试时使用独立的数据目录
            let dataDir = ProcessInfo.processInfo.environment["CARAL_DATA_DIR"]
            engine = try CaralEngine(dataDir: dataDir, resourcesDir: Bundle.main.resourceURL?.path)
        } catch {
            engine = nil
            startupError = error
        }
        if let startupError { message = describe(startupError) }
        reloadAll {
            if self.settings?.autoConnect == true, !self.profiles.isEmpty { self.toggleConnect() }
        }
        timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
            Task { @MainActor in AppModel.shared.tick() }
        }
        startShareReceiver()
    }

    func applyAppearance() {
        NSApp.appearance = appearance.nsAppearance
    }

    // MARK: - 派生状态

    var connected: Bool { status?.connected ?? false }
    var mode: ProxyMode { status?.mode ?? settings?.mode ?? .rule }
    var takeOver: TakeOver { status?.takeOver ?? settings?.takeOver ?? .systemProxy }
    var currentProfile: ProfileInfo? { profiles.first { $0.id == status?.profileId } }
    /// 「线路」页能选节点的分组；按用途分的组（Netflix 等）在「分流」页设置
    var selectableGroups: [ProxyGroup] { groups.filter { $0.selectable && !$0.purpose } }
    var mainGroup: ProxyGroup? { selectableGroups.first }
    var currentGroup: ProxyGroup? { selectableGroups.first { $0.name == selectedGroup } ?? mainGroup }

    var currentNode: ProxyNode? {
        guard let g = mainGroup else { return nil }
        return g.nodes.first { $0.name == g.now }
    }

    // MARK: - 错误文案

    /// Rust 错误码 → 当前语言文案；没有对应翻译时用核心给出的中文原文。
    func describe(_ error: Error) -> String {
        guard let e = error.coreError else { return error.localizedDescription }
        let key = "error.\(e.code)"
        return Localizer.shared.has(key) ? L(key, e.detail) : e.message
    }

    // MARK: - 后台执行

    private func perform<T>(
        _ work: @escaping (CaralEngine) throws -> T,
        done: @escaping @MainActor (T) -> Void = { _ in }
    ) {
        guard !frozen, let engine else { return }
        Task.detached {
            do {
                let r = try work(engine)
                await MainActor.run { done(r) }
            } catch {
                await MainActor.run {
                    let model = AppModel.shared
                    model.busy = false
                    model.testing = false
                    model.testingNodes = []
                    model.savingSmart = false
                    model.savingFakeIp = false
                    model.savingRouting = false
                    model.loadingRules = false
                    model.savingCustomRules = false
                    model.probing = false
                    model.aiJudging = false
                    model.batchJudging = false
                    model.updatingProviders = []
                    model.installingHelper = false
                    model.updatingId = nil
                    model.lanSyncing = false
                    model.hostsSaving = false
                    // hosts 已保存但写入失败：刷新状态以显示「未写入」
                    if model.tab == .hosts { model.refreshHosts() }
                    if error.coreError?.code == "cancelled" { return }
                    if error.coreError?.code == "helper_required" {
                        model.showHelperSheet = true
                        return
                    }
                    model.message = model.describe(error)
                }
            }
        }
    }

    /// 每秒一次：告知当前网络（没变时核心不做任何事），返回自动选路的状态计数。
    private nonisolated static func smartTick(_ e: CaralEngine) -> UInt64 {
        e.setNetwork(id: NetworkIdentity.current())
        return e.smartGeneration()
    }

    private func tick() {
        pollClipboard()
        guard !ticking else { return }
        ticking = true
        let wantConnections = tab == .connections
        // 互传开着，或在互传页时，跟进设备和同步状态（其他设备的改动会在这里被发现）
        let wantLan = lanInfo?.enabled == true || tab == .share
        if wantLan { refreshShare() }
        perform({ ($0.status(), $0.traffic(), wantConnections ? $0.connections() : nil, wantLan ? $0.lanInfo() : nil, AppModel.smartTick($0)) }) { s, t, c, lan, generation in
            let wasConnected = self.connected
            self.status = s
            self.traffic = t
            self.ticking = false
            self.record(t)
            if wasConnected != s.connected { self.refreshGroups() }
            // 后台自动切换了节点：更新分组与切换记录
            if self.smartGeneration != generation {
                self.smartGeneration = generation
                self.refreshGroups()
                self.refreshSmartStatus()
            }
            if let c { self.connections = c }
            if let lan { self.applyLan(lan) }
        }
    }

    /// 记下这一秒的流量。睡眠期间没有记录，醒来后补成 0，让曲线始终是最近 5 分钟：
    /// 横轴要是跨了几小时，曲线会挤成一团，每秒还得排几百个时间刻度。
    private func record(_ t: TrafficInfo) {
        let now = Date()
        let missed = Int(now.timeIntervalSince(history.last?.time ?? now))
        let gap = missed > 10 ? TrafficSample.idle(min(missed, trafficHistorySeconds), before: now) : []
        history = Array((history + gap + [TrafficSample(up: Double(t.up), down: Double(t.down), time: now)]).suffix(trafficHistorySeconds))
    }

    func reloadAll(then: @escaping @MainActor () -> Void = {}) {
        perform({ e in (e.status(), e.profiles(), e.settings(), e.vergeImportable(), e.helperState()) }) { s, p, st, v, h in
            self.status = s
            self.profiles = p
            self.settings = st
            self.vergeCount = v
            self.helperState = h
            self.refreshLaunchAtLogin()
            self.refreshGroups()
            self.loadAiConfig()
            self.loadSmart()
            then()
        }
    }

    /// 节点的国旗：查过出口 IP 的按实际所在地区，其余按名称推断。
    func nodeFlag(_ name: String) -> String? {
        if let r = nodeRegions[name], r != "other" { return NodeFlag.flag(countryCode: r) }
        return NodeFlag.flag(for: name)
    }

    func refreshGroups() {
        guard !profiles.isEmpty else { groups = []; return }
        perform({ try $0.groups() }) { g in self.applyGroups(g) }
    }

    func showDemoGroups(_ g: [ProxyGroup]) { applyGroups(g) }

    private func applyGroups(_ g: [ProxyGroup]) {
        groups = g
        var regions: [String: String] = [:]
        for n in g.flatMap(\.nodes) where !n.region.isEmpty { regions[n.name] = n.region }
        nodeRegions = regions
        if selectedGroup == nil || !g.contains(where: { $0.name == selectedGroup && $0.selectable && !$0.purpose }) {
            selectedGroup = g.first { $0.selectable && !$0.purpose }?.name
        }
    }

    // MARK: - 连接

    func toggleConnect() {
        guard !busy else { return }
        busy = true
        let wasConnected = connected
        perform({ e in
            if wasConnected { try e.disconnect() } else { try e.connect() }
            return e.status()
        }) { s in
            self.status = s
            self.busy = false
            self.refreshGroups()
        }
    }

    func setMode(_ m: ProxyMode) {
        perform({ e in try e.setMode(mode: m); return e.status() }) { s in
            self.status = s
            self.refreshGroups()
        }
    }

    /// 切换接管方式。虚拟网卡需要特权助手，未安装时先弹出安装说明。
    func setTakeOver(_ t: TakeOver) {
        guard let s = settings, s.takeOver != t else { return }
        if t == .tun, helperState != .ready {
            showHelperSheet = true
            return
        }
        saveSettings(port: s.mixedPort, allowLan: s.allowLan, takeOver: t, autoConnect: s.autoConnect)
    }

    // MARK: - 虚拟网卡助手

    func installHelper() {
        installingHelper = true
        let prompt = L("helper.auth_prompt")
        perform({ e in
            try e.installHelper(prompt: prompt)
            return e.helperState()
        }) { h in
            self.helperState = h
            self.installingHelper = false
            self.showHelperSheet = false
            self.message = L("helper.installed")
            if h == .ready { self.setTakeOver(.tun) }
        }
    }

    func uninstallHelper() {
        let prompt = L("helper.auth_prompt_uninstall")
        perform({ e in
            try e.uninstallHelper(prompt: prompt)
            return (e.helperState(), e.settings(), e.status())
        }) { h, st, s in
            self.helperState = h
            self.settings = st
            self.status = s
            if st.takeOver == .tun {
                self.saveSettings(port: st.mixedPort, allowLan: st.allowLan, takeOver: .systemProxy, autoConnect: st.autoConnect)
            }
        }
    }

    // MARK: - 节点

    func select(group: String, node: String) {
        if let i = groups.firstIndex(where: { $0.name == group }) {
            groups[i].now = node // 先更新界面，避免点击后迟滞
        }
        perform({ try $0.select(group: group, node: node) }) { _ in self.refreshGroups() }
    }

    func testCurrentGroup() { testGroup(currentGroup) }

    /// 测试某个策略组内所有节点的延迟（菜单栏面板测的是主策略组）。
    func testGroup(_ group: ProxyGroup?) {
        guard let g = group, !testing else { return }
        guard connected else {
            message = L("nodes.connect_first")
            return
        }
        testing = true
        perform({ try $0.testGroup(group: g.name) }) { groups in
            self.applyGroups(groups)
            self.testing = false
        }
    }

    /// 单独测试一个节点的延迟。
    func testNode(_ name: String) {
        guard !testingNodes.contains(name) else { return }
        guard connected else {
            message = L("nodes.connect_first")
            return
        }
        testingNodes.insert(name)
        perform({ try $0.testNode(node: name) }) { groups in
            self.applyGroups(groups)
            self.testingNodes.remove(name)
        }
    }

    // MARK: - 智能选路

    func loadSmart() {
        perform({ ($0.smartSettings(), $0.speedReports()) }) { s, r in
            self.smart = s
            self.speedReports = r
        }
    }

    func refreshSmartStatus() {
        perform({ $0.smartStatus() }) { self.smartStatus = $0 }
    }

    /// 不再提示这个直连很慢的网站。已经改走代理的，线路不变。
    func ignoreSlowSite(_ domain: String) {
        perform({ e in e.ignoreSlowSite(domain: domain); return e.smartStatus() }) { self.smartStatus = $0 }
    }

    /// 自动优选是否生效（总开关与功能开关都开着）
    var autoBest: Bool { smart.enabled && smart.autoBest }

    /// 分组的自动选路状态；分组引用了别的分组时看真正选节点的那个。
    func smartGroup(_ g: ProxyGroup?) -> SmartGroupInfo? {
        guard let leaf = leafGroup(g) else { return nil }
        return smartStatus.groups.first { $0.name == leaf.name }
    }

    func setGroupPolicy(_ group: String, pinned: Bool, region: String) {
        perform({ e in
            try e.setGroupPolicy(group: group, pinned: pinned, region: region)
            return (e.smartStatus(), try e.groups())
        }) { s, g in
            self.smartStatus = s
            self.applyGroups(g)
        }
    }

    /// 采用测速结果：不算固定节点，之后仍可自动切换。
    func useFastest(group: String, node: String) {
        perform({ e in try e.selectKeepAuto(group: group, node: node) }) { _ in self.refreshGroups() }
    }

    func clearNetworkMemory() {
        perform({ e in e.clearNetworkMemory(); return e.smartStatus() }) { self.smartStatus = $0 }
    }

    func clearSmartLog() {
        perform({ e in e.clearSmartLog(); return e.smartStatus() }) { self.smartStatus = $0 }
    }

    /// 修改智能选路设置。开关会让内核热重载配置，不主动断开连接；失败时核心会恢复原设置。
    func saveSmart(_ change: (inout SmartSettingsInfo) -> Void) {
        guard !savingSmart else { return }
        var new = smart
        change(&new)
        guard new != smart else { return }
        savingSmart = true
        perform({ try $0.setSmartSettings(settings: new) }) { s in
            self.smart = s
            self.savingSmart = false
            self.refreshGroups()
        }
    }

    /// 分组选中的可能是另一个分组：沿引用找到真正放节点的分组。
    func leafGroup(_ g: ProxyGroup?) -> ProxyGroup? {
        guard var at = g else { return nil }
        var seen: Set<String> = []
        while seen.insert(at.name).inserted, let next = groups.first(where: { $0.name == at.now }) { at = next }
        return at
    }

    /// 找最快节点：先测延迟再实测下载，期间每 0.3 秒刷新一次进度。
    func findFastest(group: String, region: String) {
        guard let engine, !findingFastest else { return }
        findingFastest = true
        speedProgress = nil
        Task {
            let work = Task.detached { try engine.findFastest(group: group, region: region) }
            let poll = Task {
                while !Task.isCancelled {
                    self.speedProgress = await Task.detached { engine.speedProgress() }.value
                    try? await Task.sleep(for: .milliseconds(300))
                }
            }
            do {
                _ = try await work.value
                self.speedReports = await Task.detached { engine.speedReports() }.value
                self.refreshGroups()
            } catch {
                if error.coreError?.code != "cancelled" { self.message = self.describe(error) }
            }
            poll.cancel()
            self.findingFastest = false
            self.speedProgress = nil
        }
    }

    func cancelFindFastest() {
        perform({ $0.cancelSpeedTest() })
    }

    // MARK: - 规则

    /// 读取规则与规则集：连接时来自内核，未连接时来自当前订阅。
    func refreshRules() {
        guard !profiles.isEmpty else { rules = []; ruleProviders = []; return }
        loadingRules = true
        perform({ e in (try e.rules(), try e.ruleProviders(), e.customRules()) }) { r in
            self.rules = r.0
            self.ruleProviders = r.1
            self.customRules = r.2
            self.loadingRules = false
        }
    }

    /// 校验一条自定义规则：成功返回规范化后的规则（如从网址中提取出域名），失败返回提示文案。纯计算，可在主线程调用。
    func checkCustomRule(_ rule: CustomRuleItem) -> RuleCheck {
        guard let engine else { return .invalid(L("error.no_core")) }
        do { return .ok(try engine.checkCustomRule(rule: rule)) } catch { return .invalid(describe(error)) }
    }

    enum RuleCheck {
        case ok(CustomRuleItem)
        case invalid(String)
    }

    /// 整体保存自定义规则；连接中会热重载，保存后刷新规则列表。
    func saveCustomRules(_ list: [CustomRuleItem]) {
        savingCustomRules = true
        perform({ try $0.setCustomRules(rules: list) }) { info in
            self.customRules = info
            self.savingCustomRules = false
            self.refreshRules()
        }
    }

    /// 依次更新规则集（需要已连接）；names 为空表示全部。
    func updateRuleProviders(_ names: [String]) {
        let todo = names.filter { !updatingProviders.contains($0) }
        guard !todo.isEmpty else { return }
        guard connected else {
            message = L("rules.connect_to_update")
            return
        }
        updatingProviders.formUnion(todo)
        perform({ e in
            var latest: [RuleProviderInfo] = []
            for n in todo { latest = try e.updateRuleProvider(name: n) }
            return latest
        }) { p in
            self.ruleProviders = p
            self.updatingProviders.subtract(todo)
        }
    }

    // MARK: - 连接记录

    func refreshConnections() {
        perform({ $0.connections() }) { self.connections = $0 }
    }

    func closeConnection(_ id: String) {
        perform({ try $0.closeConnection(id: id) }) { _ in self.refreshConnections() }
    }

    func closeAllConnections() {
        perform({ try $0.closeAllConnections() }) { _ in self.refreshConnections() }
    }

    func clearConnectionHistory() {
        perform({ $0.clearConnectionHistory() }) { _ in self.refreshConnections() }
    }

    /// 为某条连接的目标添加自定义规则。
    func addRule(for c: ConnectionInfo, target: RuleTarget) {
        addRule(host: c.host, target: target)
    }

    /// 为某个主机添加自定义规则：跳到规则页，打开预填好的编辑表单。
    /// 域名用「域名后缀」（去掉 www.），IP 用「IP / 网段」。
    func addRule(host: String, target: RuleTarget) {
        let isIP = host.allSatisfy { $0.isNumber || $0 == "." } || host.contains(":")
        let value = isIP ? host : (host.hasPrefix("www.") ? String(host.dropFirst(4)) : host)
        pendingRuleDraft = CustomRuleItem(kind: isIP ? .ipCidr : .domainSuffix, value: value, target: target, enabled: true)
        tab = .rules
    }

    /// 规则测试：经代理试连目标，看内核命中哪条规则、走哪条线路、能否连通。
    func probe(_ target: String) {
        let t = target.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty, !probing else { return }
        guard connected else {
            message = L("probe.connect_first")
            return
        }
        probing = true
        aiPending = nil
        perform({ try $0.probe(target: t) }) { r in
            self.probeResult = r
            self.probing = false
        }
    }

    // MARK: - AI 判断

    func loadAiConfig() {
        perform({ $0.aiConfig() }) { self.aiConfig = $0 }
    }

    /// 保存 AI 配置。apiKey 为 nil 表示不改，空字符串表示删除。
    func saveAiConfig(enabled: Bool, provider: String, baseUrl: String, model aiModel: String, apiKey: String?) {
        perform({ try $0.setAiConfig(enabled: enabled, provider: provider, baseUrl: baseUrl, model: aiModel, apiKey: apiKey) }) {
            self.aiConfig = $0
        }
    }

    func clearAiCache() {
        perform({ try $0.clearAiCache() }) { _ in
            self.aiVerdict = nil
            self.message = L("ai.cache_cleared")
        }
    }

    /// 由测试结果得出要发送的内容：只有域名、端口、大致走向和命中的规则类型，不含分组名、节点名。
    func aiQuery(for r: ProbeInfo) -> AiQueryInfo {
        let last = r.chain.last?.uppercased() ?? ""
        let route: AiRoute = r.chain.isEmpty ? .unknown
            : last == "DIRECT" ? .direct
            : last.hasPrefix("REJECT") ? .reject
            : .proxy
        return AiQueryInfo(domain: r.host, port: r.port, route: route, matchedRuleType: r.rule)
    }

    /// 发送前展示给用户的内容。
    func aiPreview(_ q: AiQueryInfo) -> String {
        engine?.aiPreview(query: q) ?? ""
    }

    /// 请求 AI 判断：有本地缓存直接显示；否则先展示要发送的内容，等用户确认。
    func requestAi(for r: ProbeInfo, refresh: Bool = false) {
        let q = aiQuery(for: r)
        if !refresh, let cached = engine?.aiCached(query: q, lang: Localizer.shared.code) {
            aiVerdict = cached
            aiVerdictHost = r.host
            aiFromCache = true
            return
        }
        aiPending = q
    }

    /// 用户确认后才真正发送。
    func confirmAi() {
        guard let q = aiPending, !aiJudging else { return }
        aiJudging = true
        let lang = Localizer.shared.code
        perform({ try $0.aiJudge(query: q, lang: lang) }) { v in
            self.aiVerdict = v
            self.aiVerdictHost = q.domain
            self.aiFromCache = false
            self.aiPending = nil
            self.aiJudging = false
        }
    }

    // MARK: - AI 批量判断

    /// 读取落到兜底规则的域名，并带出已有缓存的判断结果。
    // MARK: - 互传：设备、配对与同步配置

    func refreshLan() {
        perform({ $0.lanInfo() }) { self.applyLan($0) }
    }

    /// 其他设备的改动已应用到本机时，重新读取各页数据。
    private func applyLan(_ info: LanSyncInfo) {
        if lanFrozen { return }
        if let g = lanGeneration, g != info.generation {
            reloadAll()
            refreshRules()
            message = L("lan.applied")
        }
        lanGeneration = info.generation
        if let name = info.justPaired, let old = lanInfo, old.justPaired != name { message = L("lan.paired_with", name) }
        lanInfo = info
    }

    func setLanEnabled(_ on: Bool) {
        let name = SCDynamicStoreCopyComputerName(nil, nil) as String? ?? "Mac"
        perform({ try $0.lanSetEnabled(enabled: on, deviceName: name) }) { self.applyLan($0) }
    }

    func setLanShareAiKey(_ on: Bool) {
        perform({ try $0.lanSetShareAiKey(on: on) }) { self.refreshLan() }
    }

    func setSyncConfig(_ on: Bool) {
        perform({ try $0.lanSetSyncConfig(on: on) }) { self.refreshLan() }
    }

    func beginLanPairing() {
        perform({ try $0.lanBeginPairing() }) { _ in self.refreshLan() }
    }

    func cancelLanPairing() {
        perform({ $0.lanCancelPairing() }) { self.refreshLan() }
    }

    /// 立即与所有在线设备同步一次配置
    func syncLan() {
        lanSyncing = true
        perform({ try $0.lanSync(deviceId: nil) }) {
            self.lanSyncing = false
            self.message = L("lan.synced")
            self.refreshLan()
        }
    }

    func unpairLan(_ id: String) {
        perform({ try $0.lanUnpair(deviceId: id) }) { self.refreshLan() }
    }

    // MARK: - 互传

    /// 在线的已配对设备（可以发送的目标）
    var shareDevices: [LanDeviceInfo] { lanInfo?.devices.filter { $0.paired && $0.online } ?? [] }

    /// 记录、设置或进度有变化时才重新读取。
    func refreshShare() {
        let known = shareGeneration
        perform({ e -> (UInt64, ShareInfo)? in
            let g = e.shareGeneration()
            return g == known ? nil : (g, e.shareInfo())
        }) { r in
            guard let (g, info) = r else { return }
            self.shareGeneration = g
            self.share = info
        }
    }

    /// 后台线程一直等着收新内容，收到立即处理。
    private func startShareReceiver() {
        guard let engine else { return }
        engine.shareSetDownloadDir(dir: FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first?.path)
        let t = Thread {
            while let items = engine.shareWait(timeoutMs: 60_000) {
                if items.isEmpty { continue }
                Task { @MainActor in items.forEach(AppModel.shared.received) }
            }
        }
        t.name = "caral-share"
        t.start()
    }

    private func received(_ item: ShareItemInfo) {
        refreshShare()
        if item.clipboard {
            Clipboard.write(kind: item.kind, text: item.text, paths: item.paths)
            return
        }
        ShareAlerts.shared.show(item)
        if item.kind != .text {
            // 让程序坞里的「下载」弹跳一下，与浏览器下载完成时相同
            for p in item.paths {
                DistributedNotificationCenter.default().post(name: .init("com.apple.DownloadFileFinished"), object: p)
            }
        }
    }

    /// 每秒检查一次本机剪贴板（没变化时只比较一个计数）。
    private func pollClipboard() {
        guard !frozen, lanInfo?.enabled == true, let s = share, s.clipboard else { return }
        let blocked = Clipboard.blocked
        if clipboardBlocked != blocked { clipboardBlocked = blocked }
        guard let content = Clipboard.poll() else { return }
        let name = imageName()
        // 自动同步失败不打扰用户，核心会记进日志
        performQuietly { e in
            switch content {
            case .text(let s): _ = try e.shareClipText(text: s)
            case .files(let paths): _ = try e.shareClipFiles(paths: paths, image: false)
            case .image(let data):
                if let p = try e.stageImage(data, name: name) { _ = try e.shareClipFiles(paths: [p], image: true) }
            }
        }
    }

    private func performQuietly(_ work: @escaping (CaralEngine) throws -> Void) {
        guard let engine else { return }
        Task.detached { try? work(engine) }
    }

    private func imageName() -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd HH.mm.ss"
        return L("share.image_name", f.string(from: Date()))
    }

    func setShareEnabled(_ on: Bool) {
        perform({ try $0.shareSetEnabled(on: on) }) { self.refreshShare() }
    }

    func setShareClipboard(_ on: Bool) {
        Clipboard.markSeen()
        if on {
            // 主动读一次：macOS 只有在 App 读过剪贴板之后，才会把它列进「从其他 App 粘贴」的设置里
            if !Clipboard.blocked { _ = Clipboard.read() }
            clipboardBlocked = Clipboard.blocked
        }
        perform({ try $0.shareSetClipboard(on: on) }) { self.refreshShare() }
    }

    /// 实际发送的目标：选中的设备已不在线时发给所有在线设备会出人意料，所以照样发给它，由核心报错。
    func shareText(_ text: String, then: @escaping @MainActor () -> Void) {
        let to = shareTarget
        perform({ try $0.shareSendText(text: text, target: to) }) { self.refreshShare(); then() }
    }

    func shareFiles(_ paths: [String]) {
        guard !paths.isEmpty else { return }
        let to = shareTarget
        perform({ try $0.shareSendFiles(paths: paths, image: false, target: to) }) { self.refreshShare() }
    }

    func shareClipboardNow() {
        guard let content = Clipboard.read() else {
            message = L("share.clipboard_empty")
            return
        }
        switch content {
        case .text(let s): shareText(s) {}
        case .files(let paths): shareFiles(paths)
        case .image(let data):
            let (to, name) = (shareTarget, imageName())
            perform({ e in
                if let p = try e.stageImage(data, name: name) { try e.shareSendFiles(paths: [p], image: true, target: to) }
            }) { self.refreshShare() }
        }
    }

    func resendShare(_ id: String, to device: String?) {
        perform({ try $0.shareResend(id: id, target: device) }) { self.refreshShare() }
    }

    func removeShare(_ id: String) {
        perform({ $0.shareRemove(id: id) }) { self.refreshShare() }
    }

    func clearShare() {
        perform({ $0.shareClear() }) { self.refreshShare() }
    }

    /// 把一条记录的内容放到剪贴板。
    func copyShare(_ item: ShareItemInfo, then: @escaping @MainActor () -> Void) {
        perform({ $0.shareText(id: item.id) }) { text in
            if Clipboard.write(kind: item.kind, text: text, paths: item.paths) { then() } else { self.message = L("share.file_missing") }
        }
    }

    /// 另存为：文字和单个文件选保存位置，多个文件或文件夹选目标目录。
    func saveShare(_ item: ShareItemInfo, then: @escaping @MainActor () -> Void = {}) {
        var isDir: ObjCBool = false
        let single = item.kind == .text || (item.paths.count == 1 && FileManager.default.fileExists(atPath: item.paths[0], isDirectory: &isDir) && !isDir.boolValue)
        NSApp.activate(ignoringOtherApps: true)
        let url: URL?
        if single {
            let p = NSSavePanel()
            p.nameFieldStringValue = item.kind == .text ? L("share.text_name", item.transfers.first?.deviceName ?? "") : item.names[0]
            url = p.runModal() == .OK ? p.url : nil
        } else {
            let p = NSOpenPanel()
            p.canChooseFiles = false
            p.canChooseDirectories = true
            p.canCreateDirectories = true
            p.prompt = L("share.save_as")
            url = p.runModal() == .OK ? p.url : nil
        }
        guard let url else { return }
        perform({ try $0.shareSave(id: item.id, dest: url.path, intoDir: !single) }) {
            self.message = L("share.saved")
            then()
        }
    }

    func revealShare(_ item: ShareItemInfo) {
        let urls = item.paths.filter { FileManager.default.fileExists(atPath: $0) }.map { URL(fileURLWithPath: $0) }
        if urls.isEmpty { message = L("share.file_missing") } else { NSWorkspace.shared.activateFileViewerSelecting(urls) }
    }

    // MARK: - hosts

    func refreshHosts() {
        perform({ $0.hostsState() }) { self.hostsState = $0 }
    }

    /// 保存方案（新建时 id 为 nil），写入系统后回调新的方案 ID。
    func saveHosts(id: String?, name: String, content: String, then: @escaping @MainActor (String) -> Void = { _ in }) {
        hostsSaving = true
        perform({ try $0.hostsSave(id: id, name: name, content: content) }) { newId in
            self.hostsSaving = false
            self.refreshHosts()
            self.refreshProxyBypass()
            then(newId)
        }
    }

    func setHostsEnabled(_ id: String, _ on: Bool) {
        perform({ try $0.hostsSetEnabled(id: id, enabled: on) }) {
            self.refreshHosts()
            self.refreshProxyBypass()
        }
    }

    func removeHosts(_ id: String) {
        perform({ try $0.hostsRemove(id: id) }) { self.refreshHosts() }
    }

    func moveHosts(_ id: String, to: Int) {
        perform({ try $0.hostsMove(id: id, to: UInt32(max(0, to))) }) { self.refreshHosts() }
    }

    func importSwitchHosts() {
        perform({ try $0.hostsImportSwitchhosts() }) { n in
            self.message = L("hosts.imported", Int(n))
            self.refreshHosts()
        }
    }

    func applyHosts() {
        hostsSaving = true
        perform({ try $0.hostsApply() }) {
            self.hostsSaving = false
            self.message = L("hosts.applied")
            self.refreshHosts()
        }
    }

    // MARK: - 系统代理排除

    func refreshProxyBypass() {
        perform({ $0.proxyBypass() }) { self.proxyBypass = $0 }
    }

    func saveProxyBypass(custom: [String], includeDefaults: Bool, hostsDirect: Bool) {
        perform({ try $0.setProxyBypass(custom: custom, includeDefaults: includeDefaults, hostsDirect: hostsDirect) }) {
            self.proxyBypass = $0
            self.refreshHosts()
        }
    }

    func setProxyGuard(_ on: Bool, secs: UInt32) {
        perform({ try $0.setProxyGuard(on: on, secs: secs) }) { self.proxyBypass = $0 }
    }

    // MARK: - 分流

    func refreshRouting() {
        guard !frozen, !profiles.isEmpty, !savingRouting, let engine else { return }
        let lang = Localizer.shared.code
        Task.detached {
            // 定期刷新，失败时保留原来的内容，不打扰用户
            guard let r = try? engine.routing(lang: lang) else { return }
            await MainActor.run { if AppModel.shared.routing != r { AppModel.shared.routing = r } }
        }
    }

    func refreshRoutingDomains(_ id: String) {
        guard !frozen else { return }
        routingDomains = []
        perform({ try $0.routingDomains(id: id) }) { self.routingDomains = $0 }
    }

    func searchCatalog(_ query: String) async -> [CatalogAppInfo] {
        guard let engine else { return [] }
        let lang = Localizer.shared.code
        return await Task.detached { engine.routingCatalog(query: query, lang: lang) }.value
    }

    /// 修改分流设置：立即生效，提示里可以撤销。
    private func changeRouting<T>(_ message: String, _ work: @escaping (CaralEngine) throws -> T, done: @escaping @MainActor (T) -> Void = { _ in }) {
        guard !savingRouting else { return }
        savingRouting = true
        let lang = Localizer.shared.code
        perform({ e in
            let snapshot = e.routingSnapshot()
            let r = try work(e)
            return (r, snapshot, try e.routing(lang: lang))
        }) { r, snapshot, routing in
            self.savingRouting = false
            self.routing = routing
            self.routingUndo = (message, snapshot)
            self.message = message
            self.refreshRules()
            done(r)
        }
    }

    func setAppRoute(_ ids: [String], name: String, route: AppRoute?, message: String? = nil, done: @escaping @MainActor () -> Void = {}) {
        let text = message ?? L("routing.changed", name, route.map(RouteText.label) ?? L("routing.not_set"))
        changeRouting(text, { try $0.setAppRoute(ids: ids, route: route) }) { _ in done() }
    }

    /// 恢复订阅的设置，或移除用户添加的；没有可恢复的为 nil。
    func resetAction(_ a: RoutingAppInfo) -> (String, () -> Void)? {
        guard a.configured else { return nil }
        let title = a.fromSubscription ? L("route.restore_sub") : L("route.remove")
        return (title, { self.setAppRoute([a.id], name: a.name, route: nil, message: L("routing.changed", a.name, title)) })
    }

    func setAppWhole(_ a: RoutingAppInfo, on: Bool) {
        changeRouting(L("routing.changed", a.name, on ? L("routing.whole") : L("routing.not_set")), { try $0.setAppWhole(id: a.id, on: on, route: a.route) })
    }

    func setDomainRoute(_ domain: String, app: String, route: AppRoute?) {
        let d = domain.hasPrefix("www.") ? String(domain.dropFirst(4)) : domain
        changeRouting(L("routing.changed", d, route.map(RouteText.label) ?? L(app.isEmpty ? "route.follow_other" : "route.follow_app")), {
            try $0.setDomainRoute(domain: d, app: app, route: route)
        }) { _ in if !app.isEmpty { self.refreshRoutingDomains(app) } }
    }

    func setOtherRoute(_ route: AppRoute?) {
        changeRouting(L("routing.changed", L("routing.other"), route.map(RouteText.label) ?? L("route.restore_sub")), { try $0.setOtherRoute(route: route) })
    }

    func addCustomApp(_ name: String, entries: [String], done: @escaping @MainActor (String) -> Void) {
        changeRouting(L("routing.added", name), { try $0.addCustomApp(name: name, entries: entries) }, done: done)
    }

    func dismissApps(_ ids: [String]) {
        changeRouting(L("routing.kept", ids.count), { try $0.dismissApps(ids: ids) })
    }

    func undoRouting() {
        guard let u = routingUndo, !savingRouting else { return }
        routingUndo = nil
        savingRouting = true
        let lang = Localizer.shared.code
        perform({ e in
            try e.restoreRouting(snapshot: u.snapshot)
            return try e.routing(lang: lang)
        }) {
            self.savingRouting = false
            self.routing = $0
            self.message = L("routing.undone")
            self.refreshRules()
        }
    }

    func isDomain(_ host: String) -> Bool { host.contains(where: \.isLetter) && !host.contains(":") && host.contains(".") }

    /// 把粘贴的规则接在现有手写规则后面，已有的跳过。
    func appendCustomRules(_ rules: [CustomRuleItem]) {
        let new = rules.filter { r in !customRules.rules.contains { $0.kind == r.kind && $0.value == r.value } }
        guard !new.isEmpty else { message = L("batch.exists"); return }
        saveCustomRules(customRules.rules + new)
    }

    // MARK: - FakeIP

    func refreshFakeIp() {
        perform({ $0.fakeIp() }) { self.fakeIp = $0 }
    }

    /// 保存并立即生效（虚拟网卡运行中会热重载内核配置）。
    func saveFakeIp(enabled: Bool, exclude: [String]) {
        guard !savingFakeIp else { return }
        savingFakeIp = true
        perform({ try $0.setFakeIp(enabled: enabled, exclude: exclude) }) {
            self.fakeIp = $0
            self.savingFakeIp = false
        }
    }

    // MARK: - 首页

    /// 测试一个网站（已连接时经代理）。
    func testSite(_ site: TestSite) {
        guard !frozen, siteResults[site.url] != .testing, let engine else { return }
        siteResults[site.url] = .testing
        let url = site.url
        Task.detached {
            let r: SiteResult
            do { r = .ok(try engine.testSite(url: url)) } catch { r = .failed(await AppModel.shared.describe(error)) }
            await MainActor.run { AppModel.shared.siteResults[url] = r }
        }
    }

    /// 读取网站图标（本地缓存 7 天，每次启动只请求一次）。
    func loadSiteIcon(_ site: TestSite) {
        guard !frozen, !siteIconRequested.contains(site.url), let engine else { return }
        siteIconRequested.insert(site.url)
        let url = site.url
        Task.detached {
            guard let data = try? engine.siteIcon(url: url) else { return }
            await MainActor.run {
                guard let img = NSImage(data: data), img.isValid else { return }
                AppModel.shared.siteIcons[url] = img
            }
        }
    }

    func testAllSites() {
        testSites.forEach(testSite)
    }

    func addTestSite(name: String, url: String) {
        var u = url.trimmingCharacters(in: .whitespaces)
        if !u.contains("://") { u = "https://" + u }
        guard let host = URL(string: u)?.host(), !testSites.contains(where: { $0.url == u }) else { return }
        let n = name.trimmingCharacters(in: .whitespaces)
        testSites.append(TestSite(name: n.isEmpty ? host : n, url: u))
    }

    func removeTestSite(_ site: TestSite) {
        testSites.removeAll { $0 == site }
        siteResults[site.url] = nil
    }

    /// 查询出口 IP（已连接时经代理，反映的是实际出口）。
    func refreshIpInfo() {
        guard !frozen, !ipLoading, let engine else { return }
        ipLoading = true
        Task.detached {
            do {
                let info = try engine.ipInfo()
                await MainActor.run {
                    let m = AppModel.shared
                    m.ipInfo = info
                    m.ipError = nil
                    m.ipUpdatedAt = Date()
                    m.ipLoading = false
                }
            } catch {
                let text = await AppModel.shared.describe(error)
                await MainActor.run {
                    let m = AppModel.shared
                    m.ipError = text
                    m.ipLoading = false
                }
            }
        }
    }

    func refreshLanAddresses() {
        perform({ $0.lanAddresses() }) { self.lanAddresses = $0 }
    }

    func refreshFallbackDomains() {
        perform({ $0.fallbackDomains(limit: 100) }) { list in
            self.fallbackDomains = list
            self.loadBatchCache()
        }
    }

    /// 清空兜底域名记录（本地文件一并删除），同时丢弃这批的判断结果与勾选。
    func clearFallbackDomains() {
        perform({ try $0.clearFallbackDomains() }) { _ in
            self.fallbackDomains = []
            self.batchResults = [:]
            self.batchSelected.removeAll()
            self.batchPending = nil
            self.message = L("batch.cleared")
        }
    }

    /// 还需要处理的域名：已被启用的自定义规则覆盖的不再列出。
    var pendingFallbackDomains: [FallbackDomainInfo] {
        // 能认出属于哪个应用的在分流页按应用设置，这里只剩未识别的
        let unknown = routing.map { Set($0.unknown.flatMap { $0.domains.map(\.domain) }) }
        return fallbackDomains.filter { !coveredByCustomRule($0.domain) && unknown?.contains($0.domain) != false }
    }

    private func coveredByCustomRule(_ domain: String) -> Bool {
        customRules.rules.contains { r in
            guard r.enabled else { return false }
            switch r.kind {
            case .domainSuffix: return domain == r.value || domain.hasSuffix("." + r.value)
            case .domain: return domain == r.value
            case .domainKeyword: return domain.contains(r.value)
            default: return false
            }
        }
    }

    /// 要判断的内容：域名、端口、大致走向、规则类型（MATCH），不含节点名。
    private var batchQueries: [AiQueryInfo] {
        pendingFallbackDomains.map { d in
            let exit = d.exit.uppercased()
            let route: AiRoute = exit.isEmpty ? .unknown : exit == "DIRECT" ? .direct : exit.hasPrefix("REJECT") ? .reject : .proxy
            return AiQueryInfo(domain: d.domain, port: UInt16(d.port) ?? 443, route: route, matchedRuleType: "MATCH")
        }
    }

    private func loadBatchCache() {
        guard let engine else { return }
        for r in engine.aiCachedMany(queries: batchQueries, lang: Localizer.shared.code) where batchResults[r.domain] == nil {
            batchResults[r.domain] = r.verdict
            preselect(r.domain, r.verdict)
        }
    }

    /// 有把握（≥70%）且建议与当前走向不同的，默认勾选。
    private func preselect(_ domain: String, _ v: AiVerdictInfo) {
        guard v.suggestion != .keep, v.confidence >= 0.7, v.ruleKind != nil else { return }
        if !aiMatchesCurrent(domain, v) { batchSelected.insert(domain) }
    }

    /// AI 的建议与这个兜底域名当前的走向一致（无需改动）
    func aiMatchesCurrent(_ domain: String, _ v: AiVerdictInfo) -> Bool {
        let current = batchQueries.first { $0.domain == domain }?.route
        return (v.suggestion == .proxy && current == .proxy) || (v.suggestion == .direct && current == .direct) || (v.suggestion == .reject && current == .reject)
    }

    /// AI 建议对应的自定义规则；建议保持不变或没有给出规则时为 nil。
    private func suggestedRule(_ v: AiVerdictInfo) -> CustomRuleItem? {
        guard v.suggestion != .keep, let kind = v.ruleKind, !v.ruleValue.isEmpty else { return nil }
        let target: RuleTarget = switch v.suggestion {
        case .direct: .direct
        case .reject: .reject
        default: .proxy
        }
        return CustomRuleItem(kind: kind, value: v.ruleValue, target: target, enabled: true)
    }

    /// 按某个域名的 AI 建议直接加入一条自定义规则（已有相同规则则跳过）。
    func applyAiSuggestion(_ domain: String) {
        guard let v = batchResults[domain], let item = suggestedRule(v) else { return }
        batchSelected.remove(domain)
        var list = customRules.rules
        if list.contains(where: { $0.kind == item.kind && $0.value == item.value }) {
            message = L("batch.exists")
            return
        }
        list.append(item)
        saveCustomRules(list)
        message = L("batch.added", 1)
    }

    /// 发起批量判断：先算出实际要发送的（没有缓存的，最多 30 个），交给用户确认。
    func requestBatch() {
        guard let engine else { return }
        loadBatchCache()
        let todo = engine.aiUncached(queries: batchQueries, lang: Localizer.shared.code)
        if todo.isEmpty {
            message = L("batch.all_cached")
            return
        }
        batchPending = todo
    }

    func batchPreview(_ qs: [AiQueryInfo]) -> String {
        engine?.aiBatchPreview(queries: qs) ?? ""
    }

    /// 用户确认后才真正发送。
    func confirmBatch() {
        guard let qs = batchPending, !batchJudging else { return }
        batchJudging = true
        let lang = Localizer.shared.code
        perform({ try $0.aiJudgeBatch(queries: qs, lang: lang) }) { results in
            for r in results {
                self.batchResults[r.domain] = r.verdict
                self.preselect(r.domain, r.verdict)
            }
            self.batchPending = nil
            self.batchJudging = false
        }
    }

    /// 把勾选的建议一次性加入自定义规则（已存在的相同规则跳过）。
    func applyBatch() {
        var list = customRules.rules
        var added = 0
        for d in pendingFallbackDomains where batchSelected.contains(d.domain) {
            guard let v = batchResults[d.domain], let item = suggestedRule(v) else { continue }
            if list.contains(where: { $0.kind == item.kind && $0.value == item.value }) { continue }
            list.append(item)
            added += 1
        }
        batchSelected.removeAll()
        guard added > 0 else { return }
        saveCustomRules(list)
        message = L("batch.added", added)
    }

    /// 按 AI 的建议添加自定义规则（打开预填好的表单，保存前仍可修改）。
    func addRule(from v: AiVerdictInfo, host: String) {
        let target: RuleTarget = switch v.suggestion {
        case .direct: .direct
        case .reject: .reject
        default: .proxy
        }
        pendingRuleDraft = CustomRuleItem(kind: v.ruleKind ?? .domainSuffix, value: v.ruleValue.isEmpty ? host : v.ruleValue, target: target, enabled: true)
        tab = .rules
    }

    // MARK: - 订阅

    func addSubscription(_ url: String) {
        let url = url.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !url.isEmpty, !busy else { return }
        busy = true
        perform({ e in
            _ = try e.addSubscription(url: url, name: nil)
            return (e.profiles(), e.status())
        }) { p, s in
            self.profiles = p
            self.status = s
            self.busy = false
            self.refreshGroups()
        }
    }

    func importFromVerge() {
        busy = true
        perform({ e in (try e.importFromVerge(), e.profiles(), e.status()) }) { n, p, s in
            self.profiles = p
            self.status = s
            self.busy = false
            self.vergeCount = 0
            self.message = n > 0 ? L("subs.imported", n) : L("subs.nothing_to_import")
            self.refreshGroups()
        }
    }

    func updateSubscription(_ id: String) {
        updatingId = id
        perform({ e in _ = try e.updateSubscription(id: id); return e.profiles() }) { p in
            self.profiles = p
            self.updatingId = nil
            self.refreshGroups()
        }
    }

    /// 正在使用的订阅，主订阅在最前。
    var activeProfiles: [String] { status?.activeProfiles ?? [] }

    /// 切换为只使用这一个订阅。
    func useProfile(_ id: String) { setActiveProfiles([id]) }

    /// 与正在使用的订阅一起使用：它的节点并入主订阅的分组。
    func addActiveProfile(_ id: String) { setActiveProfiles(activeProfiles + [id]) }

    func removeActiveProfile(_ id: String) { setActiveProfiles(activeProfiles.filter { $0 != id }) }

    /// 改由这个订阅提供规则和分组，其余的继续一起使用。
    func makeMainProfile(_ id: String) { setActiveProfiles([id] + activeProfiles.filter { $0 != id }) }

    private func setActiveProfiles(_ ids: [String]) {
        let mainChanged = ids.first != status?.profileId
        perform({ e in try e.setActiveProfiles(ids: ids); return e.status() }) { s in
            self.status = s
            if mainChanged { self.selectedGroup = nil }
            self.refreshGroups()
            self.loadSmart()
        }
    }

    func removeProfile(_ id: String) {
        perform({ e in try e.removeSubscription(id: id); return (e.profiles(), e.status()) }) { p, s in
            self.profiles = p
            self.status = s
            self.refreshGroups()
        }
    }

    func renameProfile(_ id: String, to name: String) {
        perform({ e in try e.renameSubscription(id: id, name: name); return e.profiles() }) { p in self.profiles = p }
    }

    // MARK: - 设置

    func saveSettings(port: UInt16, allowLan: Bool, takeOver: TakeOver, autoConnect: Bool) {
        busy = true
        perform({ e in
            let restart = try e.updateSettings(mixedPort: port, allowLan: allowLan, takeOver: takeOver, autoConnect: autoConnect)
            if restart {
                try e.disconnect()
                try e.connect()
            }
            return (e.settings(), e.status())
        }) { st, s in
            self.settings = st
            self.status = s
            self.busy = false
        }
    }

    /// 开机启动状态的缓存。界面每秒都会重绘，直接读 SMAppService 会让系统服务被频繁查询，
    /// 所以只在启动、刷新全部数据和用户切换时读取。
    private var launchAtLoginState = SMAppService.mainApp.status == .enabled

    var launchAtLogin: Bool {
        get { launchAtLoginState }
        set {
            do {
                if newValue { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            } catch {
                message = L("settings.launch_failed", error.localizedDescription)
            }
            refreshLaunchAtLogin()
        }
    }

    /// 重新读取开机启动状态（用户可能在系统设置里改过）。
    func refreshLaunchAtLogin() {
        launchAtLoginState = SMAppService.mainApp.status == .enabled
    }

    func copyTerminalCommand() {
        let p = status?.mixedPort ?? settings?.mixedPort ?? 7890
        let cmd = "export https_proxy=http://127.0.0.1:\(p) http_proxy=http://127.0.0.1:\(p) all_proxy=socks5://127.0.0.1:\(p)"
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(cmd, forType: .string)
        message = L("menu.copied")
    }

    func shutdown() {
        engine?.shutdown()
    }
}
