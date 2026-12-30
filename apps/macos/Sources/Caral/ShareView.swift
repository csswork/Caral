import AppKit
import CaralCore
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

/// 互传：在已配对的设备之间直接传文字、图片和文件，以及同步剪贴板。
struct ShareView: View {
    @Environment(AppModel.self) private var model
    @State private var confirmClear = false

    var body: some View {
        let lan = model.lanInfo
        let paired = lan?.enabled == true && lan?.devices.contains(where: \.paired) == true
        VStack(alignment: .leading, spacing: Space.xxl) {
            PageHeader(title: L("share.title"), subtitle: L("share.subtitle"))
            if lan != nil, !paired {
                HStack(alignment: .top, spacing: Space.l) {
                    Icon(.info, size: IconSize.l).foregroundStyle(Theme.accentText)
                    Text(L("share.need_pair")).font(.system(size: FontSize.body)).fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                }
                .padding(Space.l)
                .background(Theme.accentSoft, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                LanSyncSection()
            } else if let share = model.share {
                if share.enabled { Composer() }
                switches(share)
                history(share)
            }
        }
        .onAppear {
            model.refreshLan()
            model.refreshShare()
            model.clipboardBlocked = Clipboard.blocked
        }
    }

    private func switches(_ s: ShareInfo) -> some View {
        VStack(spacing: 0) {
            ToggleRow(icon: .send, title: L("share.enable"), hint: L("share.enable_hint"), isOn: Binding(
                get: { s.enabled }, set: { model.setShareEnabled($0) }
            ))
            if s.enabled {
                RowDivider()
                ToggleRow(icon: .clipboard, title: L("share.clipboard"), hint: L("share.clipboard_hint"), isOn: Binding(
                    get: { s.clipboard }, set: { model.setShareClipboard($0) }
                ))
                if s.clipboard, model.clipboardBlocked {
                    HStack(spacing: Space.l) {
                        note(L("share.mac_paste_blocked"))
                        Button(L("share.open_settings")) { Clipboard.openPrivacySettings() }.buttonStyle(SecondaryButtonStyle())
                    }
                    .padding(.trailing, Space.xl)
                    .padding(.bottom, Space.l)
                }
                if s.clipboard, !s.clipOff.isEmpty {
                    note(L("share.clip_off", s.clipOff.joined(separator: "、"))).padding(.bottom, Space.l)
                }
            }
        }
        .cardFrame()
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .font(.system(size: FontSize.footnote))
            .foregroundStyle(Theme.amber)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, Space.xl + ControlHeight.regular + Space.l)
    }

    private func history(_ s: ShareInfo) -> some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack {
                SectionLabel(text: L("share.history"))
                Spacer()
                if !s.items.isEmpty {
                    Button(L("share.clear")) { confirmClear = true }.buttonStyle(LinkButtonStyle())
                }
            }
            Group {
                if s.items.isEmpty {
                    EmptyState(icon: .send, text: L("share.empty"))
                } else {
                    LazyVStack(spacing: 0) {
                        ForEach(s.items, id: \.id) { item in
                            ShareRow(item: item)
                            if item.id != s.items.last?.id { RowDivider() }
                        }
                    }
                }
            }
            .cardFrame()
        }
        .alert(L("share.clear"), isPresented: $confirmClear) {
            Button(L("share.clear"), role: .destructive) { model.clearShare() }
            Button(L("common.cancel"), role: .cancel) {}
        } message: {
            Text(L("share.clear_hint"))
        }
    }
}

private extension View {
    func cardFrame() -> some View {
        frame(maxWidth: .infinity)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }
}

// MARK: - 发送

/// 输入文字、选择或拖入文件，选好设备后发送。
private struct Composer: View {
    @Environment(AppModel.self) private var model
    @State private var text = ""
    @State private var dropping = false
    @FocusState private var focused: Bool

    var body: some View {
        let devices = model.shareDevices
        VStack(spacing: 0) {
            TextEditor(text: $text)
                .font(.system(size: FontSize.body))
                .scrollContentBackground(.hidden)
                .focused($focused)
                .frame(height: ui(96))
                .overlay(alignment: .topLeading) {
                    if text.isEmpty {
                        Text(L("share.placeholder"))
                            .font(.system(size: FontSize.body))
                            .foregroundStyle(Theme.text3)
                            .padding(.leading, 5) // TextEditor 自带的文字内边距
                            .allowsHitTesting(false)
                    }
                }
                .padding(Space.l)
            Rectangle().fill(Theme.stroke).frame(height: 1)
            HStack(spacing: Space.m) {
                Button(action: pick) { IconLabel(icon: .file, text: L("share.pick_files")) }.buttonStyle(SecondaryButtonStyle())
                Button { model.shareClipboardNow() } label: { IconLabel(icon: .clipboard, text: L("share.send_clipboard")) }.buttonStyle(SecondaryButtonStyle())
                Spacer(minLength: Space.m)
                TargetMenu(devices: devices)
                Button { model.shareText(text) { text = "" } } label: { IconLabel(icon: .send, text: L("share.send")) }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.return, modifiers: .command)
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || devices.isEmpty)
            }
            .disabled(devices.isEmpty)
            .padding(Space.l)
        }
        .cardFrame()
        .overlay {
            if dropping {
                let shape = RoundedRectangle(cornerRadius: Radius.card, style: .continuous)
                shape.fill(Theme.surface.opacity(0.92))
                    .overlay(shape.strokeBorder(Theme.accent, style: StrokeStyle(lineWidth: 1.5, dash: [6, 4])))
                    .overlay(IconLabel(icon: .download, text: L("share.drop"), size: IconSize.l).foregroundStyle(Theme.accentText))
                    .allowsHitTesting(false)
            }
        }
        .onDrop(of: [.fileURL], isTargeted: $dropping, perform: drop)
    }

    private func pick() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true
        p.canChooseDirectories = true
        p.prompt = L("share.send")
        if p.runModal() == .OK { model.shareFiles(p.urls.map(\.path)) }
    }

    private func drop(_ providers: [NSItemProvider]) -> Bool {
        Task { @MainActor in
            var paths: [String] = []
            for p in providers {
                let url: URL? = await withCheckedContinuation { c in
                    _ = p.loadObject(ofClass: URL.self) { url, _ in c.resume(returning: url) }
                }
                if let url, url.isFileURL { paths.append(url.path) }
            }
            model.shareFiles(paths)
        }
        return true
    }
}

/// 发给哪台设备。
private struct TargetMenu: View {
    @Environment(AppModel.self) private var model
    let devices: [LanDeviceInfo]

    var body: some View {
        let current = devices.first { $0.id == model.shareTarget }
        Menu {
            Button(L("share.all_devices")) { model.shareTarget = nil }
            Divider()
            ForEach(devices, id: \.id) { d in
                Button(d.name) { model.shareTarget = d.id }
            }
        } label: {
            Text(devices.isEmpty ? L("share.no_online") : "\(L("share.to")) \(current?.name ?? L("share.all_devices"))")
        }
        .menuStyle(.button)
        .buttonStyle(SecondaryButtonStyle())
        .fixedSize()
        .onChange(of: devices.map(\.id)) { _, ids in
            // 选中的设备离线了：回到「所有在线设备」，菜单上看得到
            if let t = model.shareTarget, !ids.contains(t) { model.shareTarget = nil }
        }
    }
}

// MARK: - 记录

private struct ShareRow: View {
    @Environment(AppModel.self) private var model
    let item: ShareItemInfo
    @State private var copied = false
    @State private var thumb: NSImage?

    var body: some View {
        let active = item.transfers.contains { $0.state == .active }
        HStack(alignment: .center, spacing: Space.l) {
            leading
            VStack(alignment: .leading, spacing: Space.xs) {
                HStack(spacing: Space.m) {
                    Text(item.title)
                        .font(.system(size: FontSize.body, weight: .medium))
                        .lineLimit(item.kind == .text ? 3 : 1)
                        .truncationMode(item.kind == .text ? .tail : .middle)
                    if item.clipboard { Tag(text: L("share.clip_tag")) }
                }
                Text(item.summary).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
                ForEach(item.transfers, id: \.deviceId) { t in TransferLine(item: item, transfer: t) }
            }
            Spacer(minLength: Space.m)
            if active {
                action(.close, L("share.cancel")) { model.removeShare(item.id) }
            } else {
                action(copied ? .check : .clipboard, copied ? L("share.copied") : L("share.copy_hint"), tint: copied ? Theme.mint : nil) { copy() }
                if item.kind != .text { action(.folder, L("share.reveal_mac")) { model.revealShare(item) } }
                Menu {
                    Menu(L("share.resend")) {
                        ForEach(model.shareDevices, id: \.id) { d in Button(d.name) { model.resendShare(item.id, to: d.id) } }
                    }
                    .disabled(model.shareDevices.isEmpty)
                    Divider()
                    Button(L("share.remove"), role: .destructive) { model.removeShare(item.id) }
                } label: {
                    Icon(.more, size: IconSize.m)
                }
                .menuStyle(.button)
                .menuIndicator(.hidden)
                .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                .fixedSize()
                .accessibilityLabel(L("common.more"))
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
        .task(id: item.imagePath(ready: !active)) {
            guard let path = item.imagePath(ready: !active) else { return }
            thumb = await Task.detached { Self.thumbnail(path) }.value
        }
    }

    @ViewBuilder private var leading: some View {
        if let thumb {
            Image(nsImage: thumb)
                .resizable()
                .scaledToFill()
                .frame(width: ControlHeight.regular, height: ControlHeight.regular)
                .clipShape(RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
        } else {
            IconTile(icon: item.icon)
        }
    }

    private func action(_ icon: IconName, _ help: String, tint: Color? = nil, _ run: @escaping () -> Void) -> some View {
        Button(action: run) {
            if let tint { Icon(icon, size: IconSize.m).foregroundStyle(tint) } else { Icon(icon, size: IconSize.m) }
        }
        .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
        .help(help)
        .accessibilityLabel(help)
    }

    private func copy() {
        model.copyShare(item) {
            copied = true
            Task { @MainActor in
                try? await Task.sleep(for: .seconds(1.6))
                copied = false
            }
        }
    }

    /// 只解码到缩略图大小，大照片也不占内存。
    private nonisolated static func thumbnail(_ path: String) -> NSImage? {
        guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return nil }
        let opts: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: 128, kCGImageSourceCreateThumbnailWithTransform: true]
        return CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary).map { NSImage(cgImage: $0, size: .zero) }
    }
}

/// 一台设备的传输状态：传输中显示进度，失败显示原因，完成的不占地方。
private struct TransferLine: View {
    let item: ShareItemInfo
    let transfer: ShareTransferInfo

    var body: some View {
        switch transfer.state {
        case .done: EmptyView()
        case .active:
            let f = item.size == 0 ? 0 : min(1, Double(transfer.bytes) / Double(item.size))
            HStack(spacing: Space.m) {
                ProgressView(value: f).progressViewStyle(.linear).tint(Theme.accent).frame(width: ui(140))
                Text(L(item.incoming ? "share.receiving" : "share.sending", Int(f * 100)))
                    .font(.system(size: FontSize.footnote).monospacedDigit())
                    .foregroundStyle(Theme.text3)
            }
        case .failed:
            let key = "error.\(transfer.errorCode ?? "")"
            Text(L("share.failed", transfer.deviceName, Localizer.shared.has(key) ? L(key, transfer.errorDetail) : transfer.errorDetail))
                .font(.system(size: FontSize.footnote))
                .foregroundStyle(Theme.red)
                .lineLimit(2)
        }
    }
}

@MainActor
extension ShareItemInfo {
    /// 标题：文字内容，或文件名
    var title: String {
        switch kind {
        case .text: text.trimmingCharacters(in: .whitespacesAndNewlines)
        case .image: L("share.image")
        case .files: names.count > 1 ? L("share.files_more", names[0], names.count) : names.first ?? ""
        }
    }

    /// 来源或去向 · 大小 · 时间
    fileprivate var summary: String {
        let devices = transfers.map(\.deviceName).joined(separator: "、")
        var parts = [L(incoming ? "share.from" : "share.sent_to", devices)]
        if kind != .text { parts.append(Fmt.bytes(size)) }
        parts.append(Fmt.relative(createdAt))
        return parts.joined(separator: " · ")
    }

    fileprivate var icon: IconName {
        switch kind {
        case .text: clipboard ? .clipboard : .listRows
        case .image: .image
        case .files: .file
        }
    }

    /// 单张图片时用来显示缩略图；还在接收时文件不完整，不读
    fileprivate func imagePath(ready: Bool) -> String? {
        guard ready, paths.count == 1, let p = paths.first, let t = UTType(filenameExtension: (p as NSString).pathExtension), t.conforms(to: .image) else { return nil }
        return p
    }
}
