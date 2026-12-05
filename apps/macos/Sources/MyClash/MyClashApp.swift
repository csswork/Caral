import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        MainActor.assumeIsolated { AppModel.shared.applyAppearance() }
        if let dir = ProcessInfo.processInfo.environment["MYCLASH_SNAPSHOT_DIR"] {
            Task { @MainActor in await Snapshot.run(into: dir) }
        }
    }

    /// 关掉主窗口后继续留在菜单栏运行。
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { false }

    /// 退出前断开并恢复系统代理。
    func applicationWillTerminate(_ notification: Notification) {
        MainActor.assumeIsolated { AppModel.shared.shutdown() }
    }
}

@main
struct MyClashApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var model = AppModel.shared
    @State private var i18n = Localizer.shared

    var body: some Scene {
        Window("MyClash", id: "main") {
            MainView()
                .environment(model)
                .environment(i18n)
        }
        .windowStyle(.hiddenTitleBar)
        .windowToolbarStyle(.unifiedCompact)
        .defaultSize(width: 1080, height: 740)

        MenuBarExtra {
            MenuBarView()
                .environment(model)
                .environment(i18n)
        } label: {
            Image(systemName: model.connected ? "bolt.fill" : "bolt")
                .accessibilityLabel("MyClash")
        }
        .menuBarExtraStyle(.window)
    }
}
