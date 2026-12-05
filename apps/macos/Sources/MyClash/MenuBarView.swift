import MyClashCore
import SwiftUI

/// 菜单栏面板：开关、切模式、切接管方式、换节点都在这里完成，不用打开主窗口。
struct MenuBarView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                LogoMark(size: 34)
                VStack(alignment: .leading, spacing: 2) {
                    Text(model.connected ? L("status.connected") : L("status.disconnected"))
                        .font(.system(size: 15, weight: .semibold))
                    Text(model.connected ? (model.mainGroup?.now ?? "") : L("menu.idle_hint"))
                        .font(.system(size: 12))
                        .foregroundStyle(Theme.text3)
                        .lineLimit(1)
                }
                Spacer()
                Toggle(L("home.tap_connect"), isOn: Binding(get: { model.connected }, set: { _ in model.toggleConnect() }))
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .tint(Theme.accent)
                    .disabled(model.busy || model.profiles.isEmpty)
                    .pointer()
            }

            VStack(spacing: 8) {
                Segmented(
                    items: [
                        .init(value: ProxyMode.rule, title: L("mode.rule")),
                        .init(value: .global, title: L("mode.global_short")),
                        .init(value: .direct, title: L("mode.direct")),
                    ],
                    selection: model.mode,
                    compact: true
                ) { model.setMode($0) }
                Segmented(
                    items: [
                        .init(value: TakeOver.systemProxy, title: L("take.system"), icon: "network"),
                        .init(value: .tun, title: L("take.tun"), icon: "point.3.connected.trianglepath.dotted"),
                    ],
                    selection: model.takeOver == .portOnly ? nil : model.takeOver,
                    compact: true
                ) { t in
                    if t == .tun, model.helperState != .ready { openMain() }
                    model.setTakeOver(t)
                }
            }

            HStack {
                Label(model.connected ? Fmt.speed(model.traffic.down) : "—", systemImage: "arrow.down")
                Spacer()
                Label(model.connected ? Fmt.speed(model.traffic.up) : "—", systemImage: "arrow.up")
            }
            .font(Theme.mono)
            .foregroundStyle(Theme.text2)
            .padding(.horizontal, 12)
            .frame(height: 34)
            .background(Theme.inset, in: RoundedRectangle(cornerRadius: 10, style: .continuous))

            if let g = model.mainGroup {
                VStack(alignment: .leading, spacing: 2) {
                    Text(L("menu.quick_nodes", g.name)).font(.system(size: 11, weight: .semibold)).foregroundStyle(Theme.text3).padding(.horizontal, 6).padding(.bottom, 4)
                    ForEach(topNodes(g), id: \.name) { n in
                        MenuNodeRow(node: n, selected: n.name == g.now) { model.select(group: g.name, node: n.name) }
                    }
                }
            }

            Divider().overlay(Theme.stroke)

            VStack(spacing: 0) {
                MenuRow(icon: "macwindow", title: L("menu.open_main"), shortcut: "⌘O") { openMain() }
                MenuRow(icon: "terminal", title: L("menu.copy_terminal"), shortcut: nil) { model.copyTerminalCommand() }
                MenuRow(icon: "power", title: L("menu.quit"), shortcut: "⌘Q") { NSApp.terminate(nil) }
            }
        }
        .padding(16)
        .frame(width: 340)
        .background(Theme.bg)
        .foregroundStyle(Theme.text)
    }

    private func openMain() {
        openWindow(id: "main")
        NSApp.activate(ignoringOtherApps: true)
    }

    /// 当前节点放第一个，其余按延迟排序，最多 6 个。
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
}

private struct MenuNodeRow: View {
    let node: ProxyNode
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 12))
                    .foregroundStyle(selected ? Theme.accent : Theme.strokeStrong)
                Text(node.name).font(.system(size: 13)).lineLimit(1)
                Spacer()
                DelayBadge(ms: node.delayMs)
            }
            .padding(.horizontal, 8)
            .frame(height: 34)
            .background(selected ? Theme.accentSoft : (hovering ? Theme.inset : .clear), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
    }
}

private struct MenuRow: View {
    let icon: String
    let title: String
    let shortcut: String?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 10) {
                Image(systemName: icon).font(.system(size: 12, weight: .medium)).foregroundStyle(Theme.text2).frame(width: 18)
                Text(title).font(.system(size: 13))
                Spacer()
                if let shortcut { Text(shortcut).font(.system(size: 12)).foregroundStyle(Theme.text3) }
            }
            .padding(.horizontal, 8)
            .frame(height: 32)
            .background(hovering ? Theme.inset : .clear, in: RoundedRectangle(cornerRadius: 8, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
    }
}
