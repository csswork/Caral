import CaralCore
import SwiftUI

/// 菜单栏面板：开关、切模式、切接管方式、换节点都在这里完成，不用打开主窗口。
struct MenuBarView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.l) {
                LogoMark(size: ControlHeight.regular)
                VStack(alignment: .leading, spacing: Space.xxs) {
                    Text(model.connected ? L("status.connected") : L("status.disconnected"))
                        .font(.system(size: FontSize.callout, weight: .semibold))
                    Text(model.connected ? (model.mainGroup?.now ?? "") : L("menu.idle_hint"))
                        .font(.system(size: FontSize.footnote))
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

            VStack(spacing: Space.m) {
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
                        .init(value: TakeOver.systemProxy, title: L("take.system"), icon: .monitor),
                        .init(value: .tun, title: L("take.tun"), icon: .route),
                    ],
                    selection: model.takeOver == .portOnly ? nil : model.takeOver,
                    compact: true
                ) { t in
                    if t == .tun, model.helperState != .ready { openMain() }
                    model.setTakeOver(t)
                }
            }

            HStack(spacing: 0) {
                speed(.arrowDown, model.connected ? Fmt.speed(model.traffic.down) : "—", Theme.accentText)
                Rectangle().fill(Theme.stroke).frame(width: 1, height: 18)
                speed(.arrowUp, model.connected ? Fmt.speed(model.traffic.up) : "—", Theme.amber)
            }
            .frame(height: RowHeight.compact)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(Theme.stroke))

            if let g = model.mainGroup {
                VStack(alignment: .leading, spacing: Space.xxs) {
                    Text(L("menu.quick_nodes", g.name)).font(.system(size: FontSize.caption, weight: .semibold)).tracking(0.6).foregroundStyle(Theme.text3).lineLimit(1).padding(.horizontal, Space.m).padding(.bottom, Space.xs)
                    ForEach(topNodes(g), id: \.name) { n in
                        MenuNodeRow(node: n, selected: n.name == g.now) { model.select(group: g.name, node: n.name) }
                    }
                }
            }

            Rectangle().fill(Theme.stroke).frame(height: 1)

            VStack(spacing: 0) {
                MenuRow(icon: .window, title: L("menu.open_main"), shortcut: "⌘O") { openMain() }
                MenuRow(icon: .terminal, title: L("menu.copy_terminal"), shortcut: nil) { model.copyTerminalCommand() }
                MenuRow(icon: .power, title: L("menu.quit"), shortcut: "⌘Q") { NSApp.terminate(nil) }
            }
        }
        .padding(Space.xl)
        .frame(width: 340)
        .background(Theme.bg)
        .foregroundStyle(Theme.text)
    }

    private func speed(_ icon: IconName, _ v: String, _ tint: Color) -> some View {
        HStack(spacing: Space.s) {
            Icon(icon, size: IconSize.s, weight: IconWeight.bold).foregroundStyle(tint)
            Text(v).font(Theme.mono).foregroundStyle(Theme.text).contentTransition(.numericText())
        }
        .frame(maxWidth: .infinity)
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
            HStack(spacing: Space.l) {
                Capsule().fill(selected ? Theme.accent : Theme.delayFill(node.delayMs)).frame(width: 3, height: 14)
                Text(node.name).font(.system(size: FontSize.body, weight: selected ? .semibold : .regular)).lineLimit(1)
                Spacer()
                DelayBadge(ms: node.delayMs)
            }
            .padding(.horizontal, Space.m)
            .frame(height: ControlHeight.regular)
            .background(selected ? Theme.accentSoft : (hovering ? Theme.inset : .clear), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
    }
}

private struct MenuRow: View {
    let icon: IconName
    let title: String
    let shortcut: String?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: Space.l) {
                Icon(icon, size: IconSize.m).foregroundStyle(Theme.text2).frame(width: 18)
                Text(title).font(.system(size: FontSize.body))
                Spacer()
                if let shortcut { Text(shortcut).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3) }
            }
            .padding(.horizontal, Space.m)
            .frame(height: ControlHeight.regular)
            .background(hovering ? Theme.inset : .clear, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
    }
}
