import AppKit
import CaralCore
import SwiftUI

/// 开发用：设置环境变量 CARAL_SNAPSHOT_DIR 后，启动时按「外观 × 语言 × 页面」依次渲染主窗口和菜单栏面板为 PNG。
/// 只截取本 App 自己的窗口，不需要屏幕录制权限。正常使用不会触发。
@MainActor
enum Snapshot {
    static func run(into dir: String) async {
        let model = AppModel.shared
        let i18n = Localizer.shared
        let savedAppearance = model.appearance
        let savedLanguage = i18n.preference
        try? await Task.sleep(for: .seconds(3))
        if ProcessInfo.processInfo.environment["CARAL_SNAPSHOT_ONLY"] == "scale" {
            await scales(into: dir)
            model.appearance = savedAppearance
            i18n.preference = savedLanguage
            NSApp.terminate(nil)
            return
        }
        if ProcessInfo.processInfo.environment["CARAL_SNAPSHOT_ONLY"] == "menubar" {
            await menuOnly(into: dir)
            model.appearance = savedAppearance
            i18n.preference = savedLanguage
            NSApp.terminate(nil)
            return
        }
        model.tab = .nodes
        model.testCurrentGroup()
        try? await Task.sleep(for: .seconds(7))
        await probeAll(into: dir)

        let combos: [(AppearancePref, String)] = [(.dark, "zh-Hans"), (.light, "zh-Hans"), (.light, "en"), (.dark, "en")]
        let pages: [(AppModel.Tab, String)] = [(.home, "home"), (.nodes, "nodes"), (.rules, "rules"), (.connections, "connections"), (.subscriptions, "subscriptions"), (.settings, "settings")]
        for (appearance, lang) in combos {
            model.appearance = appearance
            i18n.preference = lang
            for (tab, name) in pages {
                model.tab = tab
                try? await Task.sleep(for: .seconds(1.2))
                captureMain(to: url(dir, "\(appearance.rawValue)-\(lang)-\(name)"))
                if tab == .nodes { captureNodesGrid(to: url(dir, "\(appearance.rawValue)-\(lang)-nodes-grid")) }
            }
            captureMenu(to: url(dir, "\(appearance.rawValue)-\(lang)-menubar"), appearance: appearance)
            captureRuleEditor(to: url(dir, "\(appearance.rawValue)-\(lang)-rule-editor"), appearance: appearance, target: .proxy)
            if let g = AppModel.shared.groups.first?.name {
                captureRuleEditor(to: url(dir, "\(appearance.rawValue)-\(lang)-rule-editor-group"), appearance: appearance, target: .group(name: g))
            }
        }
        await captureAi(into: dir)
        await captureLan(into: dir)
        await captureHome(into: dir)
        await captureHosts(into: dir)
        model.appearance = savedAppearance
        i18n.preference = savedLanguage
        model.tab = .home
    }

    /// 节点页的网格布局：临时切换布局偏好，截完恢复原值。
    private static func captureNodesGrid(to url: URL) {
        let key = "nodes.layout"
        let saved = UserDefaults.standard.string(forKey: key)
        UserDefaults.standard.set("grid", forKey: key)
        RunLoop.main.run(until: Date().addingTimeInterval(1.2))
        captureMain(to: url)
        if let saved { UserDefaults.standard.set(saved, forKey: key) } else { UserDefaults.standard.removeObject(forKey: key) }
        RunLoop.main.run(until: Date().addingTimeInterval(0.5))
    }

    /// 规则测试：对几类目标各试连一次，结果写入 probe.txt；最后留下 github.com 的结果供规则页截图。
    private static func probeAll(into dir: String) async {
        guard let engine = AppModel.shared.engine, AppModel.shared.connected else { return }
        let targets = ["https://www.baidu.com", "127.0.0.1:1", "caral-test-nonexistent.invalid", "https://github.com/anthropics"]
        var lines: [String] = []
        for t in targets {
            let r = await Task.detached { try? engine.probe(target: t) }.value
            if let r {
                lines.append("\(t) → ok=\(r.ok) latency=\(r.latencyMs.map(String.init) ?? "-")ms rule=\(r.rule) \(r.rulePayload) custom=\(r.custom) chain=\(r.chain.joined(separator: " > ")) error=\(r.error ?? "-") matched=\(r.matched)")
                AppModel.shared.probeResult = r
            } else {
                lines.append("\(t) → 调用失败")
            }
        }
        try? lines.joined(separator: "\n").write(to: URL(fileURLWithPath: dir).appendingPathComponent("probe.txt"), atomically: true, encoding: .utf8)
    }

    /// AI 判断的三种界面状态（确认发送、判断结果、设置）。只改内存里的状态：不写钥匙串、不发请求。
    private static func captureAi(into dir: String) async {
        let model = AppModel.shared
        guard let probe = model.probeResult else { return }
        let saved = model.aiConfig
        model.aiConfig = AiConfigInfo(enabled: true, provider: "deepseek", baseUrl: "https://api.deepseek.com", model: "deepseek-chat", hasKey: true)
        for appearance in [AppearancePref.light, .dark] {
            model.appearance = appearance
            Localizer.shared.preference = "zh-Hans"
            model.tab = .rules
            model.aiVerdict = nil
            model.aiPending = model.aiQuery(for: probe)
            try? await Task.sleep(for: .seconds(1.2))
            captureMain(to: url(dir, "\(appearance.rawValue)-ai-confirm"))
            model.aiPending = nil
            model.aiVerdict = AiVerdictInfo(service: "GitHub", category: "开发工具", region: "global", suggestion: .proxy, confidence: 0.92,
                                            reason: "GitHub 是境外代码托管平台，在中国大陆直连通常较慢或不稳定，建议走代理。",
                                            ruleKind: .domainSuffix, ruleValue: "github.com")
            model.aiVerdictHost = probe.host
            model.aiFromCache = false
            try? await Task.sleep(for: .seconds(1.2))
            captureMain(to: url(dir, "\(appearance.rawValue)-ai-verdict"))
            // 设置页的 AI 区块在首屏以下，单独渲染
            let host = NSHostingView(rootView: AiSettingsSection()
                .frame(width: 860)
                .padding(Space.xxl)
                .background(Theme.bg)
                .environment(AppModel.shared)
                .environment(Localizer.shared))
            host.frame = NSRect(origin: .zero, size: host.fittingSize)
            let w = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
            w.appearance = appearance.nsAppearance
            w.contentView = host
            host.layoutSubtreeIfNeeded()
            try? await Task.sleep(for: .seconds(0.5))
            write(host, to: url(dir, "\(appearance.rawValue)-ai-settings"))
        }
        await captureBatch(into: dir)
        model.aiVerdict = nil
        model.aiConfig = saved
    }

    /// hosts 页与系统代理排除区块（离屏渲染）。
    private static func captureHosts(into dir: String) async {
        let model = AppModel.shared
        model.tab = .hosts
        model.refreshHosts()
        model.refreshProxyBypass()
        try? await Task.sleep(for: .seconds(1.5))
        for (appearance, lang) in [(AppearancePref.light, "zh-Hans"), (.dark, "zh-Hans"), (.light, "en")] {
            model.appearance = appearance
            Localizer.shared.preference = lang
            for (name, view) in [("hosts", AnyView(HostsView())), ("bypass", AnyView(ProxyBypassSection()))] {
                let host = NSHostingView(rootView: view
                    .frame(width: 1040)
                    .padding(Space.xxl)
                    .background(Theme.bg)
                    .environment(AppModel.shared)
                    .environment(Localizer.shared))
                host.frame = NSRect(origin: .zero, size: host.fittingSize)
                let w = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
                w.appearance = appearance.nsAppearance
                w.contentView = host
                host.layoutSubtreeIfNeeded()
                try? await Task.sleep(for: .seconds(1))
                write(host, to: url(dir, "\(appearance.rawValue)-\(lang)-\(name)"))
            }
        }
    }

    /// 完整首页（窗口装不下，离屏渲染整页）。
    private static func captureHome(into dir: String) async {
        let model = AppModel.shared
        model.tab = .home
        try? await Task.sleep(for: .seconds(1))
        model.testAllSites()
        try? await Task.sleep(for: .seconds(6))
        for (appearance, lang) in [(AppearancePref.light, "zh-Hans"), (.dark, "zh-Hans"), (.light, "en")] {
            model.appearance = appearance
            Localizer.shared.preference = lang
            let host = NSHostingView(rootView: HomeView()
                .frame(width: 1040)
                .padding(Space.xxl)
                .background(Theme.bg)
                .environment(AppModel.shared)
                .environment(Localizer.shared))
            host.frame = NSRect(origin: .zero, size: host.fittingSize)
            let w = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
            w.appearance = appearance.nsAppearance
            w.contentView = host
            host.layoutSubtreeIfNeeded()
            try? await Task.sleep(for: .seconds(1))
            write(host, to: url(dir, "\(appearance.rawValue)-\(lang)-home-full"))
        }
    }

    /// 局域网同步区块：内存里的示例状态（配对码、已配对 / 不在线 / 出错 / 附近的设备），不启动服务、不写钥匙串。
    private static func captureLan(into dir: String) async {
        let model = AppModel.shared
        let saved = model.lanInfo
        model.lanFrozen = true
        let now = Int64(Date().timeIntervalSince1970)
        model.lanInfo = LanSyncInfo(
            enabled: true, deviceId: "c4a4210f90739167", deviceName: "Haibo 的 MacBook Pro", shareAiKey: false,
            pairingCode: "482913", pairingSecsLeft: 96, pairingFailed: false, justPaired: nil, generation: 0,
            devices: [
                LanDeviceInfo(id: "1f2e3d4c5b6a7980", name: "Studio iMac", paired: true, online: true, syncing: false, lastSync: now - 180, errorCode: nil, errorDetail: ""),
                LanDeviceInfo(id: "aa11bb22cc33dd44", name: "Mac mini", paired: true, online: false, syncing: false, lastSync: now - 3 * 86400, errorCode: nil, errorDetail: ""),
                LanDeviceInfo(id: "0badc0de0badc0de", name: "办公室 MacBook Air", paired: false, online: true, syncing: false, lastSync: nil, errorCode: "lan_bad_code", errorDetail: ""),
                LanDeviceInfo(id: "9988776655443322", name: "家里的 MacBook Air", paired: false, online: true, syncing: false, lastSync: nil, errorCode: nil, errorDetail: ""),
            ]
        )
        for (appearance, lang) in [(AppearancePref.light, "zh-Hans"), (.dark, "zh-Hans"), (.light, "en")] {
            model.appearance = appearance
            Localizer.shared.preference = lang
            let host = NSHostingView(rootView: LanSyncSection()
                .frame(width: 860)
                .padding(Space.xxl)
                .background(Theme.bg)
                .environment(AppModel.shared)
                .environment(Localizer.shared))
            host.frame = NSRect(origin: .zero, size: host.fittingSize)
            let w = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
            w.appearance = appearance.nsAppearance
            w.contentView = host
            host.layoutSubtreeIfNeeded()
            try? await Task.sleep(for: .seconds(0.5))
            write(host, to: url(dir, "\(appearance.rawValue)-\(lang)-lan"))
        }
        model.lanFrozen = false
        model.lanInfo = saved
    }

    /// 兜底域名区块（在规则页首屏以下，单独渲染）：发送前确认、判断结果与勾选两种状态。结果为内存里的示例数据，不发请求。
    private static func captureBatch(into dir: String) async {
        let model = AppModel.shared
        model.refreshFallbackDomains()
        try? await Task.sleep(for: .seconds(1))
        let domains = model.pendingFallbackDomains.prefix(6).map(\.domain)
        guard !domains.isEmpty else { return }
        let render = { (name: String, appearance: AppearancePref) in
            let host = NSHostingView(rootView: FallbackSection()
                .frame(width: 860)
                .padding(Space.xxl)
                .background(Theme.bg)
                .environment(AppModel.shared)
                .environment(Localizer.shared))
            host.frame = NSRect(origin: .zero, size: host.fittingSize)
            let w = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
            w.appearance = appearance.nsAppearance
            w.contentView = host
            host.layoutSubtreeIfNeeded()
            write(host, to: url(dir, "\(appearance.rawValue)-\(name)"))
        }
        for appearance in [AppearancePref.light, .dark] {
            model.appearance = appearance
            model.batchResults = [:]
            model.batchSelected = []
            model.batchPending = domains.map { AiQueryInfo(domain: $0, port: 443, route: .proxy, matchedRuleType: "MATCH") }
            try? await Task.sleep(for: .seconds(0.5))
            render("batch-confirm", appearance)
            model.batchPending = nil
            let samples: [(AiSuggestion, Float, String)] = [(.direct, 0.86, "中国大陆服务，直连更快。"), (.proxy, 0.93, "境外服务，直连较慢。"),
                                                           (.keep, 0.6, "无法确定，建议维持现状。"), (.reject, 0.9, "广告追踪域名。")]
            for (i, d) in domains.enumerated() {
                let (s, c, reason) = samples[i % samples.count]
                let root = d.split(separator: ".").suffix(2).joined(separator: ".")
                model.batchResults[d] = AiVerdictInfo(service: "示例服务 \(i + 1)", category: "", region: "unknown", suggestion: s, confidence: c,
                                                      reason: reason, ruleKind: .domainSuffix, ruleValue: root)
                if s != .keep && c >= 0.7 { model.batchSelected.insert(d) }
            }
            try? await Task.sleep(for: .seconds(0.5))
            render("batch-results", appearance)
        }
        model.batchResults = [:]
        model.batchSelected = []
    }

    private static func url(_ dir: String, _ name: String) -> URL {
        URL(fileURLWithPath: dir).appendingPathComponent("\(name).png")
    }

    private static func captureMain(to url: URL) {
        guard let window = NSApp.windows.first(where: { $0.isVisible && $0.frame.width > 600 }),
              let view = window.contentView
        else { return }
        write(view, to: url)
    }

    /// 界面大小（CARAL_SNAPSHOT_ONLY=scale）：浅色中文下，各档位的首页、设置页与菜单栏面板；截完恢复原比例。
    private static func scales(into dir: String) async {
        let saved = UIScale.shared.factor
        UIScale.shared.factor = 1
        try? await Task.sleep(for: .seconds(1))
        // 先放成常用宽度，后续各档位按比例缩放
        if let w = NSApp.windows.first(where: { $0.isVisible && $0.frame.width > 600 }) {
            w.setFrame(NSRect(x: w.frame.minX, y: w.frame.maxY - 800, width: 1200, height: 800), display: true)
        }
        AppModel.shared.appearance = .light
        Localizer.shared.preference = "zh-Hans"
        for f in [CGFloat(0.85), 1.0, 1.3] {
            UIScale.shared.factor = f
            let tag = "scale-\(Int(f * 100))"
            for (tab, name) in [(AppModel.Tab.home, "home"), (.settings, "settings")] {
                AppModel.shared.tab = tab
                try? await Task.sleep(for: .seconds(1.2))
                captureMain(to: url(dir, "\(tag)-\(name)"))
            }
            captureMenu(to: url(dir, "\(tag)-menubar"), appearance: .light)
        }
        UIScale.shared.factor = saved
        AppModel.shared.tab = .home
    }

    /// 只截菜单栏面板（CARAL_SNAPSHOT_ONLY=menubar）：四种外观 × 语言，外加底部图标的悬停提示。
    private static func menuOnly(into dir: String) async {
        let combos: [(AppearancePref, String)] = [(.dark, "zh-Hans"), (.light, "zh-Hans"), (.light, "en"), (.dark, "en")]
        for (appearance, lang) in combos {
            AppModel.shared.appearance = appearance
            Localizer.shared.preference = lang
            try? await Task.sleep(for: .seconds(0.8))
            captureMenu(to: url(dir, "\(appearance.rawValue)-\(lang)-menubar"), appearance: appearance)
            for (key, name) in [("menu.open_main", "tip-open"), ("menu.copy_terminal", "tip-copy"), ("menu.quit", "tip-quit")] {
                captureMenu(to: url(dir, "\(appearance.rawValue)-\(lang)-menubar-\(name)"), appearance: appearance, tip: L(key))
            }
        }
    }

    /// 菜单栏面板在点开前不存在，这里放进一个离屏窗口渲染。
    private static func captureMenu(to url: URL, appearance: AppearancePref, tip: String? = nil) {
        let host = NSHostingView(rootView: MenuBarView()
            .environment(\.menuTipPreview, tip)
            .environment(AppModel.shared)
            .environment(Localizer.shared))
        host.frame = NSRect(origin: .zero, size: host.fittingSize)
        let w = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        w.appearance = appearance.nsAppearance
        w.contentView = host
        host.layoutSubtreeIfNeeded()
        write(host, to: url)
    }

    /// 自定义规则的编辑表单要点击才出现，这里单独放进离屏窗口渲染。
    private static func captureRuleEditor(to url: URL, appearance: AppearancePref, target: RuleTarget) {
        let draft = CustomRulesSection.Draft(
            index: nil,
            rule: CustomRuleItem(kind: .domainSuffix, value: "https://www.github.com/anthropics", target: target, enabled: true)
        )
        let host = NSHostingView(rootView: CustomRuleEditor(draft: draft, onCancel: {}, onSave: { _ in })
            .frame(width: 860)
            .background(Theme.surface)
            .environment(AppModel.shared)
            .environment(Localizer.shared))
        host.frame = NSRect(origin: .zero, size: host.fittingSize)
        let w = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        w.appearance = appearance.nsAppearance
        w.contentView = host
        host.layoutSubtreeIfNeeded()
        write(host, to: url)
    }

    private static func write(_ view: NSView, to url: URL) {
        guard let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { return }
        view.cacheDisplay(in: view.bounds, to: rep)
        try? rep.representation(using: .png, properties: [:])?.write(to: url)
    }
}
