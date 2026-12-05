import AppKit

/// 开发用：设置环境变量 MYCLASH_SNAPSHOT_DIR 后，启动时依次切换各页面并把主窗口渲染成 PNG。
/// 只截取本 App 自己的窗口，不需要屏幕录制权限。正常使用不会触发。
@MainActor
enum Snapshot {
    static func run(into dir: String) async {
        let model = AppModel.shared
        try? await Task.sleep(for: .seconds(3))
        let pages: [(AppModel.Tab, String)] = [(.home, "home"), (.nodes, "nodes"), (.subscriptions, "subscriptions"), (.settings, "settings")]
        for (tab, name) in pages {
            model.tab = tab
            if tab == .nodes {
                model.testCurrentGroup()
                try? await Task.sleep(for: .seconds(7))
            }
            try? await Task.sleep(for: .seconds(1.2))
            capture(to: URL(fileURLWithPath: dir).appendingPathComponent("\(name).png"))
        }
        model.tab = .home
    }

    private static func capture(to url: URL) {
        guard let window = NSApp.windows.first(where: { $0.isVisible && $0.frame.width > 600 }),
              let view = window.contentView,
              let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds)
        else { return }
        view.cacheDisplay(in: view.bounds, to: rep)
        try? rep.representation(using: .png, properties: [:])?.write(to: url)
    }
}
