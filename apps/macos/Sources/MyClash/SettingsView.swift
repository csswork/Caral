import MyClashCore
import SwiftUI

struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @State private var showAdvanced = false
    @State private var portText = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 28) {
            PageHeader(title: "设置", subtitle: "只留真正需要动的选项，其余都有合理默认值")

            if let s = model.settings {
                section("接管方式") {
                    HStack(spacing: 12) {
                        takeCard(s, .systemProxy, "系统代理 · 推荐", "浏览器和大多数应用自动生效，无需管理员权限")
                        takeCard(s, .tun, "增强模式（TUN）", "接管全部流量，含终端和游戏；下一个版本提供")
                        takeCard(s, .portOnly, "仅本地端口", "不改系统设置，手动给应用配置 127.0.0.1:\(s.mixedPort)")
                    }
                }

                VStack(spacing: 0) {
                    toggleRow("开机自动启动", "登录系统后在后台安静运行", Binding(
                        get: { model.launchAtLogin },
                        set: { model.launchAtLogin = $0 }
                    ))
                    Divider().overlay(Color.white.opacity(0.06))
                    toggleRow("启动后自动连接", "沿用上次的节点和模式", Binding(
                        get: { s.autoConnect },
                        set: { save(s, autoConnect: $0) }
                    ))
                    Divider().overlay(Color.white.opacity(0.06))
                    toggleRow("允许局域网设备连接", "让手机、电视通过这台电脑上网", Binding(
                        get: { s.allowLan },
                        set: { save(s, allowLan: $0) }
                    ))
                }
                .background(Theme.panel, in: RoundedRectangle(cornerRadius: 16))
                .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(Theme.stroke))

                Button(showAdvanced ? "收起高级选项 ↑" : "显示高级选项 ↓") { showAdvanced.toggle() }
                    .buttonStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundStyle(Theme.text2)

                if showAdvanced {
                    HStack(alignment: .top, spacing: 12) {
                        Card {
                            VStack(alignment: .leading, spacing: 8) {
                                Text("本地端口（HTTP + SOCKS）").font(.system(size: 12)).foregroundStyle(Theme.text3)
                                TextField("7890", text: $portText)
                                    .textFieldStyle(.plain)
                                    .font(.system(size: 13, design: .monospaced))
                                    .padding(.horizontal, 10)
                                    .frame(height: 32)
                                    .background(Color.black.opacity(0.25), in: RoundedRectangle(cornerRadius: 8))
                                    .onSubmit { if let p = UInt16(portText), p > 1024 { save(s, port: p) } }
                                Text("回车保存，已连接时会自动重连").font(.system(size: 11)).foregroundStyle(Theme.text3)
                            }
                        }
                        Card {
                            VStack(alignment: .leading, spacing: 8) {
                                Text("内核").font(.system(size: 12)).foregroundStyle(Theme.text3)
                                Text("mihomo " + (model.status?.coreVersion.isEmpty == false ? model.status!.coreVersion : "（未运行）"))
                                    .font(.system(size: 13, design: .monospaced))
                                Text("官方稳定版，随应用更新").font(.system(size: 12)).foregroundStyle(Theme.text2)
                            }
                        }
                        Card {
                            VStack(alignment: .leading, spacing: 8) {
                                Text("数据目录").font(.system(size: 12)).foregroundStyle(Theme.text3)
                                Button("在访达中显示") {
                                    let dir = FileManager.default.homeDirectoryForCurrentUser
                                        .appendingPathComponent("Library/Application Support/MyClash")
                                    NSWorkspace.shared.activateFileViewerSelecting([dir])
                                }
                                .buttonStyle(SecondaryButtonStyle())
                            }
                        }
                    }
                    .onAppear { portText = String(s.mixedPort) }
                }
            }
        }
    }

    private func save(_ s: AppSettings, port: UInt16? = nil, allowLan: Bool? = nil, take: TakeOver? = nil, autoConnect: Bool? = nil) {
        model.saveSettings(
            port: port ?? s.mixedPort,
            allowLan: allowLan ?? s.allowLan,
            takeOver: take ?? s.takeOver,
            autoConnect: autoConnect ?? s.autoConnect
        )
    }

    private func section(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title).font(.system(size: 13, weight: .medium)).foregroundStyle(Theme.text3)
            content()
        }
    }

    private func takeCard(_ s: AppSettings, _ t: TakeOver, _ title: String, _ detail: String) -> some View {
        let on = s.takeOver == t
        let disabled = t == .tun
        return Button { save(s, take: t) } label: {
            VStack(alignment: .leading, spacing: 6) {
                Text(title).font(.system(size: 14, weight: .semibold))
                Text(detail).font(.system(size: 12)).foregroundStyle(Theme.text2).fixedSize(horizontal: false, vertical: true)
            }
            .padding(18)
            .frame(maxWidth: .infinity, minHeight: 96, alignment: .topLeading)
            .background(Theme.panel, in: RoundedRectangle(cornerRadius: 16))
            .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(on ? Theme.accent.opacity(0.7) : Theme.stroke))
            .contentShape(RoundedRectangle(cornerRadius: 16))
            .opacity(disabled ? 0.5 : 1)
        }
        .buttonStyle(.plain)
        .disabled(disabled)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func toggleRow(_ title: String, _ hint: String, _ binding: Binding<Bool>) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                Text(hint).font(.system(size: 12)).foregroundStyle(Theme.text3)
            }
            Spacer()
            Toggle(title, isOn: binding).labelsHidden().toggleStyle(.switch).tint(Theme.accent)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 14)
    }
}
