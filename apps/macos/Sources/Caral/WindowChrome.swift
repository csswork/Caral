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
            guard let window, !AppModel.shared.frozen else { return }
            TitlebarStrip.install(in: window)
            WindowPlacement.attach(to: window)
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

/// 记住主窗口的位置和大小，下次打开时放回原处。
/// 系统也会存，但 SwiftUI 打开窗口时会再按默认位置摆一次，多个显示器时回不到原来的屏幕，所以自己保存和恢复。
@MainActor
private final class WindowPlacement {
    private static let key = "main.frame"
    /// SwiftUI 存的位置，第一次运行带有本功能的版本时用它
    private static let legacyKey = "NSWindow Frame main"
    private static var current: WindowPlacement?

    private weak var window: NSWindow?
    private let target: NSRect?
    /// 窗口刚打开的这段时间里，不是用户拖动造成的移动都是 SwiftUI 在摆放，要放回去
    private let settled = Date().addingTimeInterval(1)
    private var restoring = false
    private var observers: [NSObjectProtocol] = []

    static func attach(to window: NSWindow) {
        guard current?.window !== window else { return }
        current = WindowPlacement(window)
    }

    private init(_ window: NSWindow) {
        self.window = window
        target = Self.saved().flatMap(Self.fit)
        restore()
        DispatchQueue.main.async { [weak self] in self?.restore() }
        observers = [NSWindow.didMoveNotification, NSWindow.didResizeNotification].map { name in
            NotificationCenter.default.addObserver(forName: name, object: window, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.changed() }
            }
        }
    }

    deinit { observers.forEach(NotificationCenter.default.removeObserver) }

    private func restore() {
        guard let window, let target, window.frame != target, !window.styleMask.contains(.fullScreen) else { return }
        restoring = true
        window.setFrame(target, display: true)
        restoring = false
    }

    private func changed() {
        guard !restoring, let window, !window.styleMask.contains(.fullScreen), !window.isMiniaturized else { return }
        if Date() < settled, NSEvent.pressedMouseButtons == 0 {
            restore()
            return
        }
        UserDefaults.standard.set(NSStringFromRect(window.frame), forKey: Self.key)
    }

    private static func saved() -> NSRect? {
        let d = UserDefaults.standard
        if let s = d.string(forKey: key) {
            let r = NSRectFromString(s)
            return r.width > 0 && r.height > 0 ? r : nil
        }
        // 格式：窗口 x y 宽 高，后面是所在屏幕
        let n = (d.string(forKey: legacyKey) ?? "").split(separator: " ").compactMap { Double($0) }
        return n.count >= 4 && n[2] > 0 && n[3] > 0 ? NSRect(x: n[0], y: n[1], width: n[2], height: n[3]) : nil
    }

    /// 原来的屏幕还在就原样放回；屏幕已断开、标题栏露不出来时，保留大小并放到主屏幕中间。
    private static func fit(_ f: NSRect) -> NSRect? {
        let titlebar = NSRect(x: f.minX, y: f.maxY - 28, width: f.width, height: 28)
        let reachable = NSScreen.screens.contains { s in
            let r = s.visibleFrame.intersection(titlebar)
            return r.width >= 120 && r.height >= 14
        }
        if reachable { return f }
        guard let v = NSScreen.main?.visibleFrame else { return nil }
        let size = NSSize(width: min(f.width, v.width), height: min(f.height, v.height))
        return NSRect(x: v.midX - size.width / 2, y: v.midY - size.height / 2, width: size.width, height: size.height)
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
