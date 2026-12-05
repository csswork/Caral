import MyClashCore
import SwiftUI

/// 菜单栏面板：日常开关、切模式、换节点都在这里完成，不用打开主窗口。
struct MenuBarView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.connected ? "已连接 · \(model.mainGroup?.now ?? "")" : "未连接")
                        .font(.system(size: 15, weight: .semibold))
                        .lineLimit(1)
                    Text(model.connected ? "已运行 \(Fmt.uptime(model.status?.uptimeSecs ?? 0))" : "打开开关即恢复上次的设置")
                        .font(.system(size: 12))
                        .foregroundStyle(Theme.text3)
                }
                Spacer()
                Toggle("连接", isOn: Binding(get: { model.connected }, set: { _ in model.toggleConnect() }))
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .tint(Theme.accent)
                    .disabled(model.busy || model.profiles.isEmpty)
            }

            ModePicker(compact: true)

            HStack {
                Text("↓ " + (model.connected ? Fmt.speed(model.traffic.down) : "—"))
                Spacer()
                Text("↑ " + (model.connected ? Fmt.speed(model.traffic.up) : "—"))
            }
            .font(Theme.mono)
            .foregroundStyle(Theme.text2)
            .padding(.horizontal, 12)
            .frame(height: 34)
            .background(Color.white.opacity(0.04), in: RoundedRectangle(cornerRadius: 10))

            if let g = model.mainGroup {
                VStack(alignment: .leading, spacing: 4) {
                    Text("常用节点 · \(g.name)").font(.system(size: 12)).foregroundStyle(Theme.text3).padding(.horizontal, 4)
                    ForEach(topNodes(g), id: \.name) { n in
                        Button { model.select(group: g.name, node: n.name) } label: {
                            HStack(spacing: 10) {
                                Circle().fill(n.name == g.now ? Theme.accent : Color.white.opacity(0.2)).frame(width: 6, height: 6)
                                Text(n.name).lineLimit(1)
                                Spacer()
                                Text(Theme.delayText(n.delayMs)).font(Theme.mono).foregroundStyle(Theme.delayColor(n.delayMs))
                            }
                            .padding(.horizontal, 12)
                            .frame(height: 36)
                            .background(n.name == g.now ? Theme.accent.opacity(0.12) : .clear, in: RoundedRectangle(cornerRadius: 8))
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
            }

            Divider().overlay(Color.white.opacity(0.08))

            VStack(spacing: 2) {
                menuRow("打开主窗口") {
                    openWindow(id: "main")
                    NSApp.activate(ignoringOtherApps: true)
                }
                menuRow("复制终端代理命令") {
                    let p = model.status?.mixedPort ?? 7890
                    let cmd = "export https_proxy=http://127.0.0.1:\(p) http_proxy=http://127.0.0.1:\(p) all_proxy=socks5://127.0.0.1:\(p)"
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(cmd, forType: .string)
                }
                menuRow("退出 MyClash") { NSApp.terminate(nil) }
            }
        }
        .padding(16)
        .frame(width: 340)
        .background(Color(hex: 0x161A22))
        .foregroundStyle(Theme.text)
    }

    /// 当前选中的节点放第一个，其余按延迟排序，最多 6 个。
    private func topNodes(_ g: ProxyGroup) -> [ProxyNode] {
        let sorted = g.nodes.sorted { a, b in
            if a.name == g.now { return true }
            if b.name == g.now { return false }
            let da = a.delayMs.flatMap { $0 == 0 ? nil : $0 } ?? .max
            let db = b.delayMs.flatMap { $0 == 0 ? nil : $0 } ?? .max
            return da < db
        }
        return Array(sorted.prefix(6))
    }

    private func menuRow(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack { Text(title); Spacer() }
                .padding(.horizontal, 8)
                .frame(height: 32)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
