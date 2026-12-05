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

    private static func url(_ dir: String, _ name: String) -> URL {
        URL(fileURLWithPath: dir).appendingPathComponent("\(name).png")
    }

    private static func captureMain(to url: URL) {
        guard let window = NSApp.windows.first(where: { $0.isVisible && $0.frame.width > 600 }),
              let view = window.contentView
        else { return }
        write(view, to: url)
    }

    /// 菜单栏面板在点开前不存在，这里放进一个离屏窗口渲染。
    private static func captureMenu(to url: URL, appearance: AppearancePref) {
        let host = NSHostingView(rootView: MenuBarView()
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
