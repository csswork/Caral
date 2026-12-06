import AppKit
import SwiftUI

/// 主窗口用 hiddenTitleBar，SwiftUI 内容铺满了标题栏区域，双击缩放、拖动窗口等标题栏行为会被内容吃掉。
/// 这里在窗口层（红绿灯之下、内容之上）补一条透明标题栏：拖动移动窗口，双击按系统设置缩放 / 最小化。
struct TitlebarBehavior: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { Installer() }
    func updateNSView(_ nsView: NSView, context: Context) {}

    private final class Installer: NSView {
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard let window else { return }
            TitlebarStrip.install(in: window)
        }
    }
}

/// 主窗口：界面大小变化时跟着等比缩放，保持布局比例不变（否则放大后窗口不变，内容会被挤压）。
@MainActor
enum MainWindow {
    fileprivate static weak var window: NSWindow?

    static func rescale(from old: CGFloat, to new: CGFloat) {
        guard let w = window, old > 0, !w.styleMask.contains(.fullScreen) else { return }
        let ratio = new / old
        var f = w.frame
        let top = f.maxY
        f.size = NSSize(width: (f.width * ratio).rounded(), height: (f.height * ratio).rounded())
        if let screen = (w.screen ?? NSScreen.main)?.visibleFrame {
            f.size.width = min(f.width, screen.width)
            f.size.height = min(f.height, screen.height)
            f.origin.y = top - f.height // 保持左上角不动
            f.origin.x = min(max(f.minX, screen.minX), screen.maxX - f.width)
            f.origin.y = min(max(f.minY, screen.minY), screen.maxY - f.height)
        }
        w.setFrame(f, display: true, animate: true)
    }
}

private final class TitlebarStrip: NSView {
    private var observers: [NSObjectProtocol] = []

    static func install(in window: NSWindow) {
        MainWindow.window = window
        guard let content = window.contentView, let frame = content.superview,
              !frame.subviews.contains(where: { $0 is TitlebarStrip })
        else { return }
        let strip = TitlebarStrip()
        strip.autoresizingMask = [.width, .minYMargin]
        frame.addSubview(strip, positioned: .above, relativeTo: content)
        strip.track(window)
    }

    private func track(_ window: NSWindow) {
        relayout()
        let names: [Notification.Name] = [
            NSWindow.didResizeNotification, NSWindow.didEnterFullScreenNotification, NSWindow.didExitFullScreenNotification,
        ]
        observers = names.map { name in
            NotificationCenter.default.addObserver(forName: name, object: window, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.relayout() }
            }
        }
    }

    deinit { observers.forEach(NotificationCenter.default.removeObserver) }

    /// 标题栏高度 = 窗口高度 − 内容布局区域高度；全屏时为 0（系统自己处理顶部）。
    private func relayout() {
        guard let window, let parent = superview else { return }
        let height = window.styleMask.contains(.fullScreen) ? 0 : max(0, window.frame.height - window.contentLayoutRect.height)
        frame = NSRect(x: 0, y: parent.bounds.height - height, width: parent.bounds.width, height: height)
    }

    override var mouseDownCanMoveWindow: Bool { true }

    override func mouseDown(with event: NSEvent) {
        guard let window else { return }
        if event.clickCount == 2 {
            Self.doubleClick(window)
        } else {
            window.performDrag(with: event)
        }
    }

    /// 遵循「系统设置 › 桌面与程序坞 › 连按窗口标题栏以…」
    private static func doubleClick(_ window: NSWindow) {
        let defaults = UserDefaults.standard
        let action = defaults.string(forKey: "AppleActionOnDoubleClick")
            ?? (defaults.bool(forKey: "AppleMiniaturizeOnDoubleClick") ? "Minimize" : "Maximize")
        switch action {
        case "Minimize": window.miniaturize(nil)
        case "None": break
        default: window.zoom(nil)
        }
    }
}
