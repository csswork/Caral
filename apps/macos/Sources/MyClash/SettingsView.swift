import MyClashCore
import SwiftUI

struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @Environment(Localizer.self) private var i18n
    @State private var portText = ""

    var body: some View {
        @Bindable var model = model
        @Bindable var i18n = i18n
        VStack(alignment: .leading, spacing: 28) {
            PageHeader(title: L("settings.title"), subtitle: L("settings.subtitle"))

            // 外观
            section(L("settings.appearance")) {
                HStack(spacing: 12) {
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
                Text(L("settings.language_hint")).font(.system(size: 12)).foregroundStyle(Theme.text3)
            }

            if let s = model.settings {
                // 接管方式
                section(L("settings.takeover")) {
                    HStack(alignment: .top, spacing: 12) {
                        TakeCard(take: .systemProxy, icon: "network", title: L("take.system"), detail: L("take.system_detail"), badge: L("settings.recommended"))
                        TakeCard(take: .tun, icon: "point.3.connected.trianglepath.dotted", title: L("take.tun"), detail: L("take.tun_detail"), badge: nil)
                        TakeCard(take: .portOnly, icon: "number", title: L("take.port"), detail: L("take.port_detail", s.mixedPort), badge: nil)
                    }
                    .fixedSize(horizontal: false, vertical: true) // 三张卡片等高
                    HelperStatusRow()
                }

                // 常规
                section(L("settings.general")) {
                    VStack(spacing: 0) {
                        ToggleRow(icon: "power.circle", title: L("settings.launch_at_login"), hint: L("settings.launch_at_login_hint"), isOn: Binding(
                            get: { model.launchAtLogin }, set: { model.launchAtLogin = $0 }
                        ))
                        Divider().overlay(Theme.stroke).padding(.leading, 64)
                        ToggleRow(icon: "bolt.badge.automatic", title: L("settings.auto_connect"), hint: L("settings.auto_connect_hint"), isOn: Binding(
                            get: { s.autoConnect }, set: { save(s, autoConnect: $0) }
                        ))
                        Divider().overlay(Theme.stroke).padding(.leading, 64)
                        ToggleRow(icon: "wifi", title: L("settings.allow_lan"), hint: L("settings.allow_lan_hint"), isOn: Binding(
                            get: { s.allowLan }, set: { save(s, allowLan: $0) }
                        ))
                    }
                    .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous).strokeBorder(Theme.stroke))
                }

                // 高级
                section(L("settings.advanced")) {
                    VStack(spacing: 0) {
                        row(icon: "number", title: L("settings.port"), hint: L("settings.port_hint")) {
                            FieldBox(height: 32) {
                                TextField("7890", text: $portText)
                                    .font(.system(size: 13, design: .monospaced))
                                    .onSubmit { if let p = UInt16(portText), p > 1024 { save(s, port: p) } }
                            }
                            .frame(width: 110)
                        }
                        Divider().overlay(Theme.stroke).padding(.leading, 64)
                        row(icon: "cpu", title: L("settings.core"), hint: L("settings.core_hint")) {
                            Text(model.status?.coreVersion.isEmpty == false ? "mihomo \(model.status!.coreVersion)" : L("settings.core_idle"))
                                .font(Theme.mono)
                                .foregroundStyle(Theme.text2)
                        }
                        Divider().overlay(Theme.stroke).padding(.leading, 64)
                        row(icon: "terminal", title: L("menu.copy_terminal"), hint: L("settings.terminal_hint")) {
                            Button(L("common.copy")) { model.copyTerminalCommand() }.buttonStyle(SecondaryButtonStyle())
                        }
                        Divider().overlay(Theme.stroke).padding(.leading, 64)
                        row(icon: "folder", title: L("settings.data_dir"), hint: "~/Library/Application Support/MyClash") {
                            Button(L("settings.reveal")) {
                                let dir = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/MyClash")
                                NSWorkspace.shared.activateFileViewerSelecting([dir])
                            }
                            .buttonStyle(SecondaryButtonStyle())
                        }
                    }
                    .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous).strokeBorder(Theme.stroke))
                    .onAppear { portText = String(s.mixedPort) }
                }
            }
        }
    }

    private func save(_ s: AppSettings, port: UInt16? = nil, allowLan: Bool? = nil, autoConnect: Bool? = nil) {
        model.saveSettings(port: port ?? s.mixedPort, allowLan: allowLan ?? s.allowLan, takeOver: s.takeOver, autoConnect: autoConnect ?? s.autoConnect)
    }

    private func section(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            SectionLabel(text: title)
            content()
        }
    }

    private func row(icon: String, title: String, hint: String, @ViewBuilder trailing: () -> some View) -> some View {
        HStack(spacing: 14) {
            IconTile(icon: icon)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.system(size: 14, weight: .medium))
                Text(hint).font(.system(size: 12)).foregroundStyle(Theme.text3).lineLimit(1)
            }
            Spacer()
            trailing()
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 12)
    }
}

/// 外观选择卡片：带迷你窗口预览。
private struct AppearanceTile: View {
    let pref: AppearancePref
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 10) {
                preview
                    .frame(height: 64)
                    .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Theme.stroke))
                HStack {
                    Text(title).font(.system(size: 13, weight: .medium))
                    Spacer()
                    Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                        .foregroundStyle(selected ? Theme.accent : Theme.strokeStrong)
                }
            }
        }
        .buttonStyle(CardButtonStyle(selected: selected, radius: 16, padding: 12))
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
        case .light: mini(bg: 0xF4F5F7, card: 0xFFFFFF, line: 0xD9DCE1)
        case .dark: mini(bg: 0x0E1116, card: 0x1B2029, line: 0x2F3541)
        case .system:
            HStack(spacing: 0) {
                mini(bg: 0xF4F5F7, card: 0xFFFFFF, line: 0xD9DCE1)
                mini(bg: 0x0E1116, card: 0x1B2029, line: 0x2F3541)
            }
        }
    }

    private func mini(bg: UInt32, card: UInt32, line: UInt32) -> some View {
        ZStack(alignment: .topLeading) {
            Color(nsColor: NSColor(hex: bg))
            VStack(alignment: .leading, spacing: 5) {
                RoundedRectangle(cornerRadius: 3).fill(Color(nsColor: NSColor(hex: 0x12B886))).frame(width: 18, height: 6)
                RoundedRectangle(cornerRadius: 4).fill(Color(nsColor: NSColor(hex: card))).frame(height: 18)
                RoundedRectangle(cornerRadius: 2).fill(Color(nsColor: NSColor(hex: line))).frame(width: 40, height: 4)
            }
            .padding(10)
        }
    }
}

private struct TakeCard: View {
    @Environment(AppModel.self) private var model
    let take: TakeOver
    let icon: String
    let title: String
    let detail: String
    let badge: String?

    var body: some View {
        let selected = model.settings?.takeOver == take
        Button { model.setTakeOver(take) } label: {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    IconTile(icon: icon, tint: selected ? Theme.accentText : Theme.text2, background: selected ? Theme.accentSoft : Theme.inset)
                    Spacer()
                    if let badge { Text(badge).font(.system(size: 11, weight: .semibold)).foregroundStyle(Theme.accentText) }
                }
                Text(title).font(.system(size: 14, weight: .semibold))
                Text(detail).font(.system(size: 12)).foregroundStyle(Theme.text2).fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
        .buttonStyle(CardButtonStyle(selected: selected, radius: 16, padding: 16))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// 虚拟网卡助手状态与操作。
private struct HelperStatusRow: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: model.helperState == .ready ? "checkmark.shield.fill" : "shield")
                .foregroundStyle(model.helperState == .ready ? Theme.accentText : Theme.text3)
            Text(stateText).font(.system(size: 12)).foregroundStyle(Theme.text2)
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
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(Theme.inset.opacity(0.6), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }

    private var stateText: String {
        switch model.helperState {
        case .ready: L("helper.state_ready")
        case .needsUpdate: L("helper.state_update")
        case .notInstalled: L("helper.state_missing")
        }
    }
}
