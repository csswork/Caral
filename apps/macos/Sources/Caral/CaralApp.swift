import AppKit
import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate {
    /// 终止信号的监听（需要持有，否则会被释放）
    private var signalSources: [DispatchSourceSignal] = []

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.regular)
        handleTerminationSignals()
        MainActor.assumeIsolated { AppModel.shared.applyAppearance() }
        if let dir = ProcessInfo.processInfo.environment["CARAL_SNAPSHOT_DIR"] {
            Task { @MainActor in await Snapshot.run(into: dir) }
        }
    }

    /// 被 kill / 终端 Ctrl-C / 关机脚本等结束时，走正常退出流程：断开、恢复系统代理、结束内核。
    /// 强制结束（SIGKILL）无法拦截，由下次启动时清理残留内核兜底。
    private func handleTerminationSignals() {
        for sig in [SIGTERM, SIGINT, SIGHUP] {
            signal(sig, SIG_IGN)
            let source = DispatchSource.makeSignalSource(signal: sig, queue: .main)
            source.setEventHandler { NSApp.terminate(nil) }
            source.resume()
            signalSources.append(source)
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
struct CaralApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var model = AppModel.shared
    @State private var i18n = Localizer.shared

    var body: some Scene {
        Window("Caral", id: "main") {
            MainView()
                .environment(model)
                .environment(i18n)
        }
        .windowStyle(.hiddenTitleBar)
        .windowToolbarStyle(.unifiedCompact)
        .defaultSize(width: ui(1080), height: ui(740))
        .commands {
            // 显示菜单：全局界面大小
            CommandGroup(before: .toolbar) {
                Button(L("view.zoom_in")) { UIScale.shared.step(1) }
                    .keyboardShortcut("=", modifiers: .command)
                    .disabled(!UIScale.shared.canGrow)
                Button(L("view.zoom_out")) { UIScale.shared.step(-1) }
                    .keyboardShortcut("-", modifiers: .command)
                    .disabled(!UIScale.shared.canShrink)
                Button(L("view.zoom_reset")) { UIScale.shared.reset() }
                    .keyboardShortcut("0", modifiers: .command)
                    .disabled(UIScale.shared.factor == 1)
                Divider()
            }
        }

        MenuBarExtra {
            MenuBarView()
                .environment(model)
                .environment(i18n)
        } label: {
            Image(nsImage: MenuBarIcon.image(connected: model.connected))
                .accessibilityLabel("Caral")
        }
        .menuBarExtraStyle(.window)
    }
}
