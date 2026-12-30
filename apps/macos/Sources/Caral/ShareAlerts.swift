import AppKit
import CaralCore
import SwiftUI

/// 收到其他设备主动发来的内容时，在屏幕右上角弹出的提醒：文字可以直接复制，文件和图片可以另存为或打开所在目录。
/// 用自己的浮动面板而不是系统通知：不需要通知权限，主窗口关着、在别的应用里或全屏时都看得到，也不会抢走焦点。
@MainActor @Observable
final class ShareAlerts {
    static let shared = ShareAlerts()
    /// 同时显示的上限，更早的可以在「记录」里找到
    private static let limit = 3

    private(set) var items: [ShareItemInfo] = []
    @ObservationIgnored private var panel: NSPanel?

    func show(_ item: ShareItemInfo) {
        items.insert(item, at: 0)
        if items.count > Self.limit { items.removeLast(items.count - Self.limit) }
        NSSound(named: "Glass")?.play()
        layout()
    }

    func dismiss(_ id: String) {
        items.removeAll { $0.id == id }
        layout()
    }

    /// 按内容调整大小并贴到鼠标所在屏幕的右上角；没有提醒时收起面板。
    private func layout() {
        guard !items.isEmpty else {
            panel?.orderOut(nil)
            panel = nil // 不留着隐藏的视图，免得继续刷新
            return
        }
        let first = panel == nil
        let p = panel ?? makePanel()
        panel = p
        // 等 SwiftUI 按新的列表排好再量大小
        DispatchQueue.main.async {
            guard self.panel === p, let view = p.contentView else { return }
            view.layoutSubtreeIfNeeded()
            let size = view.fittingSize
            let mouse = NSEvent.mouseLocation
            let screen = first ? NSScreen.screens.first { $0.frame.contains(mouse) } : p.screen
            guard let area = (screen ?? NSScreen.main)?.visibleFrame else { return }
            p.setFrame(NSRect(x: area.maxX - size.width, y: area.maxY - size.height, width: size.width, height: size.height), display: true)
            p.orderFrontRegardless()
        }
    }

    private func makePanel() -> NSPanel {
        let p = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.level = .statusBar
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary]
        p.hidesOnDeactivate = false // NSPanel 默认在切到别的应用时隐藏
        p.isReleasedWhenClosed = false
        p.backgroundColor = .clear
        p.isOpaque = false
        p.hasShadow = false // 卡片自己画阴影
        p.contentView = ClickThroughHost(rootView: AnyView(ShareAlertList().environment(AppModel.shared).environment(Localizer.shared)))
        return p
    }
}

/// 面板不会成为当前窗口，要让第一次点击就触发按钮，而不是只用来激活窗口。
private final class ClickThroughHost: NSHostingView<AnyView> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}

private struct ShareAlertList: View {
    var body: some View {
        VStack(spacing: Space.m) {
            ForEach(ShareAlerts.shared.items, id: \.id) { ShareAlertCard(item: $0) }
        }
        .padding(Space.l) // 给阴影留的边
        .fixedSize()
    }
}

private struct ShareAlertCard: View {
    @Environment(AppModel.self) private var model
    let item: ShareItemInfo
    @State private var hovering = false
    @State private var copied = false
    @State private var thumb: NSImage?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(alignment: .top, spacing: Space.l) {
                if let thumb {
                    Image(nsImage: thumb).resizable().scaledToFill()
                        .frame(width: ui(44), height: ui(44))
                        .clipShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                } else {
                    IconTile(icon: item.icon, tint: Theme.accentText, background: Theme.accentSoft)
                }
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(L(item.kind == .text ? "share.got_text" : "share.got_file", item.transfers.first?.deviceName ?? ""))
                        .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).lineLimit(1)
                    Text(item.title)
                        .font(.system(size: FontSize.body, weight: .medium))
                        .lineLimit(item.kind == .text ? 4 : 2)
                        .fixedSize(horizontal: false, vertical: true)
                    if item.kind != .text {
                        Text("\(Fmt.bytes(item.size)) · \(L("share.in_downloads"))").font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
                .onTapGesture { open() }
                Button { ShareAlerts.shared.dismiss(item.id) } label: { Icon(.close, size: IconSize.s, weight: IconWeight.bold) }
                    .buttonStyle(IconButtonStyle(size: ControlHeight.tag + Space.xs))
                    .accessibilityLabel(L("common.close"))
            }
            HStack(spacing: Space.m) {
                if item.kind == .text {
                    Button(action: copy) { IconLabel(icon: copied ? .check : .clipboard, text: L(copied ? "share.copied" : "common.copy")).frame(maxWidth: .infinity) }
                        .buttonStyle(PrimaryButtonStyle())
                } else {
                    Button { model.saveShare(item) { ShareAlerts.shared.dismiss(item.id) } } label: { IconLabel(icon: .download, text: L("share.save_as")).frame(maxWidth: .infinity) }
                        .buttonStyle(PrimaryButtonStyle())
                    Button {
                        model.revealShare(item)
                        ShareAlerts.shared.dismiss(item.id)
                    } label: { IconLabel(icon: .folder, text: L("share.open_folder")).frame(maxWidth: .infinity) }
                        .buttonStyle(SecondaryButtonStyle())
                }
            }
        }
        .padding(Space.l)
        .frame(width: ui(340))
        .foregroundStyle(Theme.text)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.strokeStrong))
        .shadow(color: .black.opacity(0.18), radius: ui(10), y: ui(4))
        .onHover { hovering = $0 }
        // 十几秒后自动收起；鼠标停在上面时不收
        .task(id: hovering) {
            guard !hovering else { return }
            try? await Task.sleep(for: .seconds(15))
            if !Task.isCancelled { ShareAlerts.shared.dismiss(item.id) }
        }
        .task {
            if let p = item.imagePath(ready: true) { thumb = await Task.detached { ShareThumbnail.load(p) }.value }
        }
    }

    private func copy() {
        model.copyShare(item) {
            copied = true
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(0.9))
                ShareAlerts.shared.dismiss(item.id)
            }
        }
    }

    private func open() {
        model.tab = .share
        model.sharePane = .history
        model.openMain?()
        ShareAlerts.shared.dismiss(item.id)
    }
}
