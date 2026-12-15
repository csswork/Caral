import CaralCore
import SwiftUI

/// 菜单栏面板：开关、切模式、切接管方式、换节点都在这里完成，不用打开主窗口。
/// 层次自上而下：状态卡（开关 + 实时速度）→ 代理模式 / 接管方式 → 常用节点 → 底部图标工具栏。
struct MenuBarView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.openWindow) private var openWindow
    @State private var copied = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            statusCard
            controls
            if let g = model.mainGroup { nodes(g) }
            footer
        }
        .padding(Space.l)
        .frame(width: ui(340))
        .background(Theme.bg)
        .foregroundStyle(Theme.text)
        .id(UIScale.shared.factor) // 界面大小变化时整体刷新
    }

    // MARK: - 状态卡

    private var statusCard: some View {
        VStack(spacing: 0) {
            HStack(spacing: Space.l) {
                LogoMark(size: ControlHeight.regular)
                VStack(alignment: .leading, spacing: Space.xxs) {
                    HStack(spacing: Space.s) {
                        StatusDot(on: model.connected, size: ui(6))
                        Text(model.connected ? L("status.connected") : L("status.disconnected"))
                            .font(.system(size: FontSize.callout, weight: .semibold))
                    }
                    Text(model.connected ? (model.mainGroup?.now ?? "") : L("menu.idle_hint"))
                        .font(.system(size: FontSize.footnote))
                        .foregroundStyle(Theme.text3)
                        .lineLimit(1)
                }
                Spacer(minLength: Space.m)
                Toggle(L("home.tap_connect"), isOn: Binding(get: { model.connected }, set: { _ in model.toggleConnect() }))
                    .labelsHidden()
                    .toggleStyle(.switch)
                    .tint(Theme.accent)
                    .disabled(model.busy || model.profiles.isEmpty)
                    .pointer()
            }
            .padding(Space.l)

            Rectangle().fill(Theme.stroke).frame(height: 1)

            HStack(spacing: 0) {
                speed(.arrowDown, model.traffic.down, Theme.accentText)
                Rectangle().fill(Theme.stroke).frame(width: 1, height: Space.l)
                speed(.arrowUp, model.traffic.up, Theme.amber)
            }
            .frame(height: ControlHeight.regular)
        }
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }

    private func speed(_ icon: IconName, _ bytes: UInt64, _ tint: Color) -> some View {
        HStack(spacing: Space.s) {
            Icon(icon, size: IconSize.s, weight: IconWeight.bold).foregroundStyle(model.connected ? tint : Theme.text3)
            Text(model.connected ? Fmt.speed(bytes) : "—")
                .font(Theme.mono)
                .foregroundStyle(model.connected ? Theme.text : Theme.text3)
                .contentTransition(.numericText())
        }
        .frame(maxWidth: .infinity)
    }

    // MARK: - 模式与接管方式

    private var controls: some View {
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

            // 接管方式改动不频繁，降一级：左侧小标题，右侧紧凑分段
            HStack(spacing: Space.m) {
                Text(L("home.takeover"))
                    .font(.system(size: FontSize.footnote, weight: .medium))
                    .foregroundStyle(Theme.text3)
                    .lineLimit(1)
                    .layoutPriority(1)
                    .padding(.leading, Space.xs)
                Spacer(minLength: Space.m)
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
                .fixedSize()
            }
        }
    }

    // MARK: - 常用节点

    private func nodes(_ g: ProxyGroup) -> some View {
        VStack(alignment: .leading, spacing: Space.xxs) {
            HStack(spacing: Space.s) {
                Text(L("menu.quick_nodes", g.name))
                    .font(.system(size: FontSize.caption, weight: .semibold))
                    .tracking(ui(0.6))
                    .foregroundStyle(Theme.text3)
                    .lineLimit(1)
                Spacer(minLength: Space.m)
                ToolbarIcon(
                    icon: .gauge,
                    tip: model.testing ? L("nodes.testing") : L("nodes.test_all"),
                    tipAlignment: .trailing,
                    size: ControlHeight.tag + Space.xs,
                    iconSize: IconSize.s,
                    tint: model.testing ? Theme.accentText : nil
                ) { model.testGroup(g) }
                .disabled(!model.connected || model.testing)
                .opacity(model.connected ? 1 : 0.4)
            }
            .padding(.leading, Space.m)
            .padding(.bottom, Space.xxs)

            ForEach(topNodes(g), id: \.name) { n in
                MenuNodeRow(node: n, selected: n.name == g.now, testing: model.testing || model.testingNodes.contains(n.name)) {
                    model.select(group: g.name, node: n.name)
                }
            }
        }
    }

    // MARK: - 底部工具栏

    /// 低频操作收成一排图标，悬停显示说明；退出单独放右侧，避免误点。
    private var footer: some View {
        VStack(spacing: Space.m) {
            Rectangle().fill(Theme.stroke).frame(height: 1)
            HStack(spacing: Space.xs) {
                ToolbarIcon(icon: .window, tip: L("menu.open_main"), shortcut: "⌘O", tipAlignment: .leading) { openMain() }
                    .keyboardShortcut("o", modifiers: .command)
                ToolbarIcon(icon: .sliders, tip: L("nav.settings"), shortcut: "⌘,") { openMain(tab: .settings) }
                    .keyboardShortcut(",", modifiers: .command)
                ToolbarIcon(
                    icon: copied ? .check : .terminal,
                    tip: copied ? L("menu.copied") : L("menu.copy_terminal"),
                    tint: copied ? Theme.mint : nil
                ) { copyTerminal() }
                ToolbarIcon(
                    icon: .route,
                    tip: model.smart.enabled ? L("smart.menu_on") : L("smart.menu_off"),
                    tint: model.smart.enabled ? Theme.accentText : nil
                ) { model.saveSmart { $0.enabled.toggle() } }
                .disabled(model.savingSmart)
                Spacer()
                ToolbarIcon(icon: .power, tip: L("menu.quit"), shortcut: "⌘Q", tipAlignment: .trailing, hoverTint: Theme.red) { NSApp.terminate(nil) }
                    .keyboardShortcut("q", modifiers: .command)
            }
        }
    }

    // MARK: - 动作

    private func openMain(tab: AppModel.Tab? = nil) {
        if let tab { model.tab = tab }
        openWindow(id: "main")
        NSApp.activate(ignoringOtherApps: true)
    }

    private func copyTerminal() {
        model.copyTerminalCommand()
        withAnimation(.easeOut(duration: 0.15)) { copied = true }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(1.6))
            withAnimation(.easeOut(duration: 0.2)) { copied = false }
        }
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

// MARK: - 节点行

private struct MenuNodeRow: View {
    let node: ProxyNode
    let selected: Bool
    let testing: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: Space.m) {
                Capsule().fill(selected ? Theme.accent : Theme.delayFill(node.delayMs)).frame(width: ui(3), height: ui(14))
                Text(node.name)
                    .font(.system(size: FontSize.body, weight: selected ? .semibold : .regular))
                    .foregroundStyle(selected ? Theme.text : (hovering ? Theme.text : Theme.text2))
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: Space.m)
                if testing {
                    ProgressView().controlSize(.mini)
                } else if node.delayMs != nil {
                    DelayBadge(ms: node.delayMs)
                }
            }
            .padding(.horizontal, Space.m)
            .frame(height: ControlHeight.regular)
            .hoverFill(hovering, selected: selected, selection: Theme.accentSoft)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
    }
}

// MARK: - 图标按钮 + 悬停提示

/// 只有图标的工具栏按钮：悬停片刻后在上方浮出文字说明（含快捷键）。
/// 菜单栏面板里系统 tooltip 不稳定，所以自绘提示气泡；靠边的按钮把气泡对齐到同侧，避免被面板边缘裁掉。
private struct ToolbarIcon: View {
    let icon: IconName
    let tip: String
    var shortcut: String?
    var tipAlignment: HorizontalAlignment = .center
    var size: CGFloat = ControlHeight.regular
    var iconSize: CGFloat = IconSize.l
    var tint: Color?
    var hoverTint: Color?
    let action: () -> Void

    @Environment(\.menuTipPreview) private var previewTip
    @State private var hovering = false
    @State private var showTip = false
    @State private var hoverTask: Task<Void, Never>?

    var body: some View {
        Button(action: action) {
            Icon(icon, size: iconSize, weight: IconWeight.bold)
                .foregroundStyle(tint ?? (hovering ? (hoverTint ?? Theme.text) : Theme.text2))
        }
        .buttonStyle(IconButtonStyle(size: size))
        .onHover(perform: hover)
        .overlay(alignment: Alignment(horizontal: tipAlignment, vertical: .top)) {
            if showTip || previewTip == tip {
                TipBubble(text: tip, shortcut: shortcut)
                    .fixedSize()
                    .offset(y: -(TipBubble.height + Space.s))
                    .transition(.opacity.combined(with: .offset(y: Space.xs)))
                    .allowsHitTesting(false)
            }
        }
        .zIndex(showTip || previewTip == tip ? 1 : 0)
        .accessibilityLabel(tip)
    }

    private func hover(_ inside: Bool) {
        hovering = inside
        hoverTask?.cancel()
        if inside {
            hoverTask = Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(350))
                guard !Task.isCancelled else { return }
                withAnimation(.easeOut(duration: 0.12)) { showTip = true }
            }
        } else {
            withAnimation(.easeOut(duration: 0.08)) { showTip = false }
        }
    }
}

private struct TipBubble: View {
    static let height = ControlHeight.tag + Space.xs
    let text: String
    let shortcut: String?

    var body: some View {
        HStack(spacing: Space.m) {
            Text(text).font(.system(size: FontSize.footnote, weight: .medium))
            if let shortcut {
                Text(shortcut).font(.system(size: FontSize.caption)).opacity(0.6)
            }
        }
        .foregroundStyle(Theme.onInverse)
        .padding(.horizontal, Space.m)
        .frame(height: Self.height)
        .background(Theme.inverse, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
        .shadow(color: Theme.shadow, radius: ui(6), y: ui(2))
    }
}

/// 开发截图用：让说明文字等于该值的图标按钮常驻显示提示气泡（悬停状态无法离屏渲染）。
extension EnvironmentValues {
    @Entry var menuTipPreview: String? = nil
}
