import CaralCore
import SwiftUI

struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @Environment(Localizer.self) private var i18n
    @State private var portText = ""

    var body: some View {
        @Bindable var model = model
        @Bindable var i18n = i18n
        VStack(alignment: .leading, spacing: Space.xxl) {
            PageHeader(title: L("settings.title"), subtitle: L("settings.subtitle"))

            // 外观
            section(L("settings.appearance")) {
                HStack(spacing: Space.l) {
                    ForEach(AppearancePref.allCases) { a in
                        AppearanceTile(pref: a, selected: model.appearance == a) {
                            withAnimation(.easeOut(duration: 0.2)) { model.appearance = a }
                        }
                    }
                }
            }

            // 语言
            section(L("settings.language")) {
                Segmented(
                    items: [.init(value: Localizer.system, title: L("settings.follow_system"))]
                        + i18n.languages.map { .init(value: $0.code, title: $0.name) },
                    selection: i18n.preference
                ) { i18n.preference = $0 }
                Text(L("settings.language_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }

            // 界面大小
            section(L("settings.ui_scale")) {
                UIScaleSlider()
                Text(L("settings.ui_scale_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }

            if let s = model.settings {
                // 接管方式
                section(L("settings.takeover")) {
                    HStack(alignment: .top, spacing: Space.l) {
                        TakeCard(take: .systemProxy, icon: .monitor, title: L("take.system"), detail: L("take.system_detail"), badge: L("settings.recommended"))
                        TakeCard(take: .tun, icon: .route, title: L("take.tun"), detail: L("take.tun_detail"), badge: nil)
                        TakeCard(take: .portOnly, icon: .hash, title: L("take.port"), detail: L("take.port_detail", s.mixedPort), badge: nil)
                    }
                    .fixedSize(horizontal: false, vertical: true) // 三张卡片等高
                    HelperStatusRow()
                    if s.takeOver == .tun { FakeIpCard() }
                }

                ProxyBypassSection()

                // 常规
                section(L("settings.general")) {
                    VStack(spacing: 0) {
                        ToggleRow(icon: .power, title: L("settings.launch_at_login"), hint: L("settings.launch_at_login_hint"), isOn: Binding(
                            get: { model.launchAtLogin }, set: { model.launchAtLogin = $0 }
                        ))
                        RowDivider()
                        ToggleRow(icon: .bolt, title: L("settings.auto_connect"), hint: L("settings.auto_connect_hint"), isOn: Binding(
                            get: { s.autoConnect }, set: { save(s, autoConnect: $0) }
                        ))
                        RowDivider()
                        ToggleRow(icon: .wifi, title: L("settings.allow_lan"), hint: L("settings.allow_lan_hint"), isOn: Binding(
                            get: { s.allowLan }, set: { save(s, allowLan: $0) }
                        ))
                    }
                    .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
                }

                AiSettingsSection()

                LanSyncSection()

                // 高级
                section(L("settings.advanced")) {
                    VStack(spacing: 0) {
                        row(icon: .hash, title: L("settings.port"), hint: L("settings.port_hint")) {
                            FieldBox(height: ControlHeight.regular) {
                                TextField("7890", text: $portText)
                                    .font(.system(size: FontSize.body, design: .monospaced))
                                    .onSubmit { if let p = UInt16(portText), p > 1024 { save(s, port: p) } }
                            }
                            .frame(width: ui(110))
                        }
                        RowDivider()
                        row(icon: .chip, title: L("settings.core"), hint: L("settings.core_hint")) {
                            Text(model.status?.coreVersion.isEmpty == false ? "mihomo \(model.status!.coreVersion)" : L("settings.core_idle"))
                                .font(Theme.mono)
                                .foregroundStyle(Theme.text2)
                        }
                        RowDivider()
                        row(icon: .terminal, title: L("menu.copy_terminal"), hint: L("settings.terminal_hint")) {
                            Button(L("common.copy")) { model.copyTerminalCommand() }.buttonStyle(SecondaryButtonStyle())
                        }
                        RowDivider()
                        row(icon: .folder, title: L("settings.data_dir"), hint: "~/Library/Application Support/Caral") {
                            Button(L("settings.reveal")) {
                                let dir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/Caral")
                                NSWorkspace.shared.activateFileViewerSelecting([dir])
                            }
                            .buttonStyle(SecondaryButtonStyle())
                        }
                    }
                    .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
                    .onAppear {
                        portText = String(s.mixedPort)
                        model.refreshLaunchAtLogin() // 可能在系统设置里改过
                    }
                }
            }
        }
    }

    private func save(_ s: AppSettings, port: UInt16? = nil, allowLan: Bool? = nil, autoConnect: Bool? = nil) {
        model.saveSettings(port: port ?? s.mixedPort, allowLan: allowLan ?? s.allowLan, takeOver: s.takeOver, autoConnect: autoConnect ?? s.autoConnect)
    }

    private func section(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: Space.l) {
            SectionLabel(text: title)
            content()
        }
    }

    private func row(icon: IconName, title: String, hint: String, @ViewBuilder trailing: () -> some View) -> some View {
        HStack(spacing: Space.l) {
            IconTile(icon: icon)
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(title).font(.system(size: FontSize.body, weight: .medium))
                Text(hint).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
            }
            Spacer()
            trailing()
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
    }
}

/// 外观选择卡片：带迷你窗口预览。
private struct AppearanceTile: View {
    let pref: AppearancePref
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: Space.l) {
                preview
                    .frame(height: ui(64))
                    .clipShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(Theme.stroke))
                HStack {
                    Text(title).font(.system(size: FontSize.body, weight: .medium))
                    Spacer()
                    SelectionMark(selected: selected)
                }
            }
        }
        .buttonStyle(CardButtonStyle(selected: selected, radius: ui(16), padding: ui(12)))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var title: String {
        switch pref {
        case .system: L("settings.follow_system")
        case .light: L("settings.light")
        case .dark: L("settings.dark")
        }
    }

    @ViewBuilder private var preview: some View {
        switch pref {
        case .light: mini(bg: 0xF6F5FA, card: 0xFFFFFF, line: 0xDEDBE8)
        case .dark: mini(bg: 0x121118, card: 0x201F29, line: 0x34323F)
        case .system:
            HStack(spacing: 0) {
                mini(bg: 0xF6F5FA, card: 0xFFFFFF, line: 0xDEDBE8)
                mini(bg: 0x121118, card: 0x201F29, line: 0x34323F)
            }
        }
    }

    private func mini(bg: UInt32, card: UInt32, line: UInt32) -> some View {
        ZStack(alignment: .topLeading) {
            Color(nsColor: NSColor(hex: bg))
            VStack(alignment: .leading, spacing: Space.xs) {
                RoundedRectangle(cornerRadius: ui(3)).fill(Theme.brand).frame(width: ui(18), height: ui(6))
                RoundedRectangle(cornerRadius: ui(4)).fill(Color(nsColor: NSColor(hex: card))).frame(height: ui(18))
                RoundedRectangle(cornerRadius: ui(2)).fill(Color(nsColor: NSColor(hex: line))).frame(width: ui(40), height: ui(4))
            }
            .padding(Space.l)
        }
    }
}

private struct TakeCard: View {
    @Environment(AppModel.self) private var model
    let take: TakeOver
    let icon: IconName
    let title: String
    let detail: String
    let badge: String?

    var body: some View {
        let selected = model.settings?.takeOver == take
        Button { model.setTakeOver(take) } label: {
            VStack(alignment: .leading, spacing: Space.l) {
                HStack {
                    IconTile(icon: icon, tint: selected ? Theme.accentText : Theme.text2, background: selected ? Theme.accentSoft : Theme.inset)
                    Spacer()
                    if let badge { Tag(text: badge, tint: Theme.accentText, background: Theme.accentSoft) }
                }
                Text(title).font(.system(size: FontSize.body, weight: .semibold))
                Text(detail).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        .buttonStyle(CardButtonStyle(selected: selected, radius: ui(16), padding: ui(16)))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// 虚拟网卡助手状态与操作。
private struct HelperStatusRow: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: Space.l) {
            Icon(model.helperState == .ready ? .shieldCheck : .shield, size: IconSize.l)
                .foregroundStyle(model.helperState == .ready ? Theme.accentText : Theme.text3)
            Text(stateText).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
            Spacer()
            switch model.helperState {
            case .ready:
                Button(L("helper.uninstall")) { model.uninstallHelper() }.buttonStyle(SecondaryButtonStyle())
            case .needsUpdate:
                Button(L("helper.update")) { model.installHelper() }.buttonStyle(SecondaryButtonStyle()).disabled(model.installingHelper)
            case .notInstalled:
                Button(L("helper.install")) { model.showHelperSheet = true }.buttonStyle(SecondaryButtonStyle())
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(Theme.stroke))
    }

    private var stateText: String {
        switch model.helperState {
        case .ready: L("helper.state_ready")
        case .needsUpdate: L("helper.state_update")
        case .notInstalled: L("helper.state_missing")
        }
    }
}

/// 界面大小滑块：拖动时只更新百分比，松手才应用（应用时整个界面会重建、窗口跟着缩放，拖动中途应用会让滑块跑出鼠标下方）。
private struct UIScaleSlider: View {
    @State private var draft = UIScale.shared.factor

    var body: some View {
        HStack(spacing: Space.l) {
            Text("A").font(.system(size: FontSize.footnote, weight: .semibold)).foregroundStyle(Theme.text3)
            Slider(value: $draft, in: UIScale.range) { editing in
                if !editing { apply(draft) }
            }
            .tint(Theme.accent)
            .frame(maxWidth: ui(360))
            Text("A").font(.system(size: FontSize.title3, weight: .semibold)).foregroundStyle(Theme.text3)
            Text("\(Int((draft * 100).rounded()))%")
                .font(.system(size: FontSize.body, weight: .semibold).monospacedDigit())
                .frame(width: ui(48), alignment: .trailing)
            if UIScale.shared.factor != 1 {
                Button(L("settings.ui_scale_reset")) { apply(1) }
                    .buttonStyle(LinkButtonStyle())
            }
        }
    }

    private func apply(_ v: CGFloat) {
        let f = UIScale.clamp(v)
        draft = f
        if f != UIScale.shared.factor { UIScale.shared.factor = f }
    }
}
