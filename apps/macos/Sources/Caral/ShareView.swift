import AppKit
import CaralCore
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

/// 互传：自己的设备在同一网络里直接连起来（自动配对，不用验证码），下面有三个各自独立的子功能：
/// 收发文字和文件、同步剪贴板、同步配置（订阅、规则等）。记录在单独的子标签里。
struct ShareView: View {
    @Environment(AppModel.self) private var model
    @State private var confirmClear = false

    var body: some View {
        let lan = model.lanInfo
        let on = lan?.enabled == true
        let paired = on && lan?.devices.contains(where: \.paired) == true
        VStack(alignment: .leading, spacing: Space.xxl) {
            PageHeader(title: L("share.title"), subtitle: L("share.subtitle")) {
                Segmented(
                    items: [
                        .init(value: AppModel.SharePane.send, title: L("share.tab_send"), icon: .send),
                        .init(value: .history, title: L("share.history"), icon: .clock),
                    ],
                    selection: model.sharePane
                ) { model.sharePane = $0 }
            }
            if model.sharePane == .history {
                history(model.share?.items ?? [])
            } else {
                if paired, model.share?.enabled == true { Composer() }
                ShareDevices()
                if on, let lan, let share = model.share { features(lan, share) }
                HStack(alignment: .top, spacing: Space.m) {
                    Icon(.lock, size: IconSize.s)
                    Text(L("lan.privacy")).font(.system(size: FontSize.footnote)).fixedSize(horizontal: false, vertical: true)
                }
                .foregroundStyle(Theme.text3)
            }
        }
        .onAppear {
            model.refreshLan()
            model.refreshShare()
            model.clipboardBlocked = Clipboard.blocked
        }
    }

    /// 三个子功能的开关
    private func features(_ lan: LanSyncInfo, _ s: ShareInfo) -> some View {
        VStack(alignment: .leading, spacing: Space.l) {
            SectionLabel(text: L("share.features"))
            VStack(spacing: 0) {
                ToggleRow(icon: .send, title: L("share.enable"), hint: L("share.enable_hint"), isOn: Binding(
                    get: { s.enabled }, set: { model.setShareEnabled($0) }
                ))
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
                RowDivider()
                ToggleRow(icon: .sync, title: L("share.config"), hint: L("share.config_hint"), isOn: Binding(
                    get: { lan.syncConfig }, set: { model.setSyncConfig($0) }
                ))
                if lan.syncConfig {
                    RowDivider()
                    ToggleRow(icon: .key, title: L("lan.share_ai_key"), hint: L("lan.share_ai_key_hint"), isOn: Binding(
                        get: { lan.shareAiKey }, set: { model.setLanShareAiKey($0) }
                    ))
                }
            }
            .cardFrame()
        }
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .font(.system(size: FontSize.footnote))
            .foregroundStyle(Theme.amber)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.leading, Space.xl + ControlHeight.regular + Space.l)
    }

    private func history(_ items: [ShareItemInfo]) -> some View {
        VStack(alignment: .trailing, spacing: Space.l) {
            if !items.isEmpty {
                Button(L("share.clear")) { confirmClear = true }.buttonStyle(LinkButtonStyle())
            }
            Group {
                if items.isEmpty {
                    EmptyState(icon: .send, text: L("share.empty"))
                } else {
                    LazyVStack(spacing: 0) {
                        ForEach(items, id: \.id) { item in
                            ShareRow(item: item)
                            if item.id != items.last?.id { RowDivider() }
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

// MARK: - 设备

/// 互传总开关、配对和设备列表。
struct ShareDevices: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let info = model.lanInfo
        VStack(spacing: 0) {
            ToggleRow(icon: .monitor, title: L("lan.enable"), hint: L("lan.enable_hint"), isOn: Binding(
                get: { info?.enabled ?? false }, set: { model.setLanEnabled($0) }
            ))
            if let info, info.enabled {
                RowDivider(inset: 0)
                pairing(info)
                ForEach(info.devices, id: \.id) { d in
                    RowDivider(inset: Space.xl)
                    DeviceRow(device: d, info: info)
                }
                if info.devices.isEmpty {
                    RowDivider(inset: Space.xl)
                    HStack(spacing: Space.m) {
                        ProgressView().controlSize(.small)
                        Text(L("lan.searching")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Space.xl)
                    .padding(.vertical, Space.l)
                }
            }
        }
        .cardFrame()
    }

    /// 本机名称与「配对设备」；配对期间换成倒计时和说明。
    private func pairing(_ info: LanSyncInfo) -> some View {
        HStack(spacing: Space.l) {
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(info.pairing ? L("lan.pair_wait", Fmt.clock(UInt64(info.pairingSecsLeft))) : L("lan.this_device", info.deviceName))
                    .font(.system(size: FontSize.body, weight: .medium).monospacedDigit())
                    .foregroundStyle(info.pairing ? Theme.accentText : Theme.text)
                Text(info.pairing ? L("lan.pair_wait_hint") : L("lan.pair_new_help"))
                    .font(.system(size: FontSize.footnote))
                    .foregroundStyle(info.pairing ? Theme.text2 : Theme.text3)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: Space.m)
            if info.pairing {
                ProgressView().controlSize(.small)
                Button(L("lan.pair_stop")) { model.cancelLanPairing() }.buttonStyle(SecondaryButtonStyle())
            } else if info.devices.contains(where: \.paired) {
                Button { model.beginLanPairing() } label: { IconLabel(icon: .plus, text: L("lan.pair_new")) }.buttonStyle(SecondaryButtonStyle())
            } else {
                Button { model.beginLanPairing() } label: { IconLabel(icon: .plus, text: L("lan.pair_new")) }.buttonStyle(PrimaryButtonStyle())
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
        .background(info.pairing ? Theme.accentSoft.opacity(0.5) : .clear)
    }
}

private struct DeviceRow: View {
    @Environment(AppModel.self) private var model
    let device: LanDeviceInfo
    let info: LanSyncInfo
    @State private var confirmUnpair = false

    var body: some View {
        let d = device
        let busy = d.syncing || (model.lanSyncing && d.paired && d.online)
        HStack(spacing: Space.l) {
            Circle()
                .fill(d.online ? Theme.mint : Theme.text3.opacity(0.5))
                .frame(width: ui(8), height: ui(8))
                .frame(width: ControlHeight.regular)
            VStack(alignment: .leading, spacing: Space.xxs) {
                HStack(spacing: Space.m) {
                    Text(d.name).font(.system(size: FontSize.body, weight: .medium)).lineLimit(1)
                    if d.paired { Tag(text: L("lan.paired"), tint: Theme.accentText, background: Theme.accentSoft) }
                }
                Text(status(busy))
                    .font(.system(size: FontSize.footnote))
                    .foregroundStyle(failed && !busy ? Theme.red : Theme.text3)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: Space.m)
            if busy {
                ProgressView().controlSize(.small)
            } else if d.paired {
                if info.syncConfig {
                    Button { model.syncLan() } label: { Icon(.sync, size: IconSize.m) }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                        .disabled(!d.online)
                        .opacity(d.online ? 1 : 0.4)
                        .help(L("lan.sync_now"))
                        .accessibilityLabel(L("lan.sync_now"))
                }
                Button { confirmUnpair = true } label: { Icon(.trash, size: IconSize.m) }
                    .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                    .help(L("lan.unpair"))
                    .accessibilityLabel(L("lan.unpair"))
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
        .alert(L("lan.unpair_confirm", d.name), isPresented: $confirmUnpair) {
            Button(L("lan.unpair"), role: .destructive) { model.unpairLan(d.id) }
            Button(L("common.cancel"), role: .cancel) {}
        } message: {
            Text(L("lan.unpair_hint"))
        }
    }

    /// 只有同步配置会留下错误；关掉它之后不再显示
    private var failed: Bool { device.errorCode != nil && info.syncConfig }

    private func status(_ busy: Bool) -> String {
        let d = device
        if busy { return L("lan.syncing") }
        if !d.paired { return L(info.pairing ? "lan.nearby_waiting" : "lan.nearby_hint") }
        if failed, let code = d.errorCode {
            let key = "error.\(code)"
            return Localizer.shared.has(key) ? L(key, d.errorDetail) : d.errorDetail
        }
        let state = L(d.online ? "lan.online" : "lan.offline")
        guard info.syncConfig else { return state }
        if d.configOff { return "\(state) · \(L("lan.config_off"))" }
        return "\(state) · \(d.lastSync.map { L("lan.last_sync", Fmt.relative($0)) } ?? L("lan.never_synced"))"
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
                action(.download, L("share.save_as")) { model.saveShare(item) }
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
            thumb = await Task.detached { ShareThumbnail.load(path) }.value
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
}

/// 只解码到缩略图大小，大照片也不占内存。
enum ShareThumbnail {
    static func load(_ path: String) -> NSImage? {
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
        case .text: String(text.prefix(600)).trimmingCharacters(in: .whitespacesAndNewlines) // 全文可能有几 MB，这里只用来预览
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

    var icon: IconName {
        switch kind {
        case .text: clipboard ? .clipboard : .listRows
        case .image: .image
        case .files: .file
        }
    }

    /// 单张图片时用来显示缩略图；还在接收时文件不完整，不读
    func imagePath(ready: Bool) -> String? {
        guard ready, paths.count == 1, let p = paths.first, let t = UTType(filenameExtension: (p as NSString).pathExtension), t.conforms(to: .image) else { return nil }
        return p
    }
}
