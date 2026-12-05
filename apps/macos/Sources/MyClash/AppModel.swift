import AppKit
import MyClashCore
import Observation
import ServiceManagement
import SwiftUI

/// 界面状态。所有 Rust 调用都放到后台线程，结果回到主线程更新界面。
@MainActor @Observable
final class AppModel {
    static let shared = AppModel()

    enum Tab: Hashable { case home, nodes, subscriptions, settings }

    var tab: Tab = .home
    var status: CoreStatus?
    var traffic = TrafficInfo(up: 0, down: 0, totalUp: 0, totalDown: 0)
    var groups: [ProxyGroup] = []
    var selectedGroup: String?
    var profiles: [ProfileInfo] = []
    var settings: AppSettings?
    var vergeCount: UInt32 = 0

    var busy = false
    var testing = false
    var updatingId: String?
    var message: String?

    let engine: MyClash?
    private var timer: Timer?
    private var ticking = false

    private init() {
        var startupError: String?
        do {
            // MYCLASH_DATA_DIR：开发调试时使用独立的数据目录
            let dataDir = ProcessInfo.processInfo.environment["MYCLASH_DATA_DIR"]
            engine = try MyClash(dataDir: dataDir, resourcesDir: Bundle.main.resourceURL?.path)
        } catch {
            engine = nil
            startupError = error.readable
        }
        message = startupError
        reloadAll {
            if self.settings?.autoConnect == true, !self.profiles.isEmpty { self.toggleConnect() }
        }
        timer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
            Task { @MainActor in AppModel.shared.tick() }
        }
    }

    // MARK: - 派生状态

    var connected: Bool { status?.connected ?? false }
    var mode: ProxyMode { status?.mode ?? settings?.mode ?? .rule }
    var currentProfile: ProfileInfo? { profiles.first { $0.id == status?.profileId } }
    var selectableGroups: [ProxyGroup] { groups.filter(\.selectable) }
    var mainGroup: ProxyGroup? { selectableGroups.first }

    var currentGroup: ProxyGroup? {
        selectableGroups.first { $0.name == selectedGroup } ?? mainGroup
    }

    /// 主分组当前选中的节点（及其延迟）。
    var currentNode: ProxyNode? {
        guard let g = mainGroup else { return nil }
        return g.nodes.first { $0.name == g.now }
    }

    // MARK: - 后台执行

    private func perform<T>(
        _ work: @escaping (MyClash) throws -> T,
        done: @escaping @MainActor (T) -> Void = { _ in }
    ) {
        guard let engine else { return }
        Task.detached {
            do {
                let r = try work(engine)
                await MainActor.run { done(r) }
            } catch {
                let m = error.readable
                await MainActor.run {
                    let model = AppModel.shared
                    model.message = m
                    model.busy = false
                    model.testing = false
                    model.updatingId = nil
                }
            }
        }
    }

    private func tick() {
        guard !ticking else { return }
        ticking = true
        perform({ ($0.status(), $0.traffic()) }) { s, t in
            let wasConnected = self.connected
            self.status = s
            self.traffic = t
            self.ticking = false
            if wasConnected != s.connected { self.refreshGroups() }
        }
    }

    func reloadAll(then: @escaping @MainActor () -> Void = {}) {
        perform({ e in (e.status(), e.profiles(), e.settings(), e.vergeImportable()) }) { s, p, st, v in
            self.status = s
            self.profiles = p
            self.settings = st
            self.vergeCount = v
            self.refreshGroups()
            then()
        }
    }

    func refreshGroups() {
        guard !profiles.isEmpty else { groups = []; return }
        perform({ try $0.groups() }) { g in self.applyGroups(g) }
    }

    private func applyGroups(_ g: [ProxyGroup]) {
        groups = g
        if selectedGroup == nil || !g.contains(where: { $0.name == selectedGroup && $0.selectable }) {
            selectedGroup = g.first(where: \.selectable)?.name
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

    // MARK: - 节点

    func select(group: String, node: String) {
        if let i = groups.firstIndex(where: { $0.name == group }) {
            groups[i].now = node // 先更新界面，避免点击后迟滞
        }
        perform({ try $0.select(group: group, node: node) }) { _ in self.refreshGroups() }
    }

    func testCurrentGroup() {
        guard let g = currentGroup, !testing else { return }
        guard connected else {
            message = "请先连接，再测试节点延迟"
            return
        }
        testing = true
        perform({ try $0.testGroup(group: g.name) }) { groups in
            self.applyGroups(groups)
            self.testing = false
        }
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
            self.message = n > 0 ? "已从 Clash Verge 导入 \(n) 个订阅" : "没有需要导入的新订阅"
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

    func useProfile(_ id: String) {
        perform({ e in try e.useProfile(id: id); return e.status() }) { s in
            self.status = s
            self.selectedGroup = nil
            self.refreshGroups()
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
        }
    }

    var launchAtLogin: Bool {
        get { SMAppService.mainApp.status == .enabled }
        set {
            do {
                if newValue { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            } catch {
                message = "设置开机启动失败：\(error.localizedDescription)"
            }
        }
    }

    func shutdown() {
        engine?.shutdown()
    }
}
