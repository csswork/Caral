import CaralCore
import SwiftUI

struct MainView: View {
    @Environment(AppModel.self) private var model
    @Environment(Localizer.self) private var i18n
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        @Bindable var model = model
        HStack(spacing: 0) {
            Sidebar()
            Group {
                if model.profiles.isEmpty, model.tab != .share { // 互传与代理无关，没有订阅也能用（还能把订阅同步过来）
                    WelcomeView()
                } else {
                    ScrollView {
                        content
                            .frame(maxWidth: ui(960), alignment: .leading)
                            .padding(.horizontal, Space.xxxl)
                            .padding(.top, Space.l)
                            .padding(.bottom, Space.huge)
                            .frame(maxWidth: .infinity)
                    }
                    .scrollIndicators(.automatic)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Theme.bg)
        }
        .onAppear {
            model.openMain = {
                openWindow(id: "main")
                NSApp.activate(ignoringOtherApps: true)
            }
        }
        .foregroundStyle(Theme.text)
        .background(TitlebarBehavior())
        .overlay(alignment: .bottom) {
            VStack(spacing: 0) {
                MessageBanner()
                RoutingBulkBar()
            }
        }
        .sheet(isPresented: $model.showHelperSheet) { HelperSheet() }
        .frame(minWidth: ui(900), minHeight: ui(620))
        .id("\(i18n.code)-\(UIScale.shared.factor)") // 切换语言或界面大小时整体刷新
        .onChange(of: UIScale.shared.factor) { old, new in MainWindow.rescale(from: old, to: new) }
    }

    @ViewBuilder private var content: some View {
        switch model.tab {
        case .home: HomeView()
        case .nodes: NodesView()
        case .subscriptions: SubscriptionsView()
        case .rules: RoutingView()
        case .connections: ConnectionsView()
        case .share: ShareView()
        case .hosts: HostsView()
        case .settings: SettingsView()
        }
    }
}

private struct Sidebar: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xxs) {
            HStack(spacing: Space.l) {
                LogoMark(size: ui(34))
                Text("Caral").font(.system(size: ui(19), weight: .bold, design: .rounded)) // 品牌字样：圆体，与圆角猫头图标呼应
            }
            .padding(.horizontal, Space.m)
            .padding(.top, Space.xxl)
            .padding(.bottom, Space.xxl)

            NavItem(tab: .home, title: L("nav.home"), icon: .power)
            NavItem(tab: .nodes, title: L("nav.nodes"), icon: .globe)
            NavItem(tab: .rules, title: L("nav.rules"), icon: .split)
            NavItem(tab: .connections, title: L("nav.connections"), icon: .activity)
            NavItem(tab: .subscriptions, title: L("nav.subscriptions"), icon: .layers)
            NavItem(tab: .share, title: L("nav.share"), icon: .send)
            NavItem(tab: .hosts, title: L("nav.hosts"), icon: .server)
            NavItem(tab: .settings, title: L("nav.settings"), icon: .sliders)

            Spacer()

            SidebarStatus()
        }
        .padding(.horizontal, Space.l)
        .padding(.bottom, Space.l)
        .frame(width: ui(228))
        .background(Theme.sidebar.ignoresSafeArea())
        .overlay(alignment: .trailing) { Rectangle().fill(Theme.stroke).frame(width: 1).ignoresSafeArea() }
    }
}

/// 侧栏底部的连接状态小卡片：状态 + 模式角标 + 实时速度 + 下载曲线。
/// 侧栏底部的连接状态小卡片：状态 + 模式、实时速度（连接时带下载曲线）、累计流量。
/// 四边内边距统一 14，状态点与箭头共用一列 14pt 宽的前导列，保证左侧对齐。
private struct SidebarStatus: View {
    @Environment(AppModel.self) private var model
    private var lead: CGFloat { ui(14) }

    var body: some View {
        let on = model.connected
        let t = model.traffic
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.m) {
                StatusDot(on: on).frame(width: lead)
                Text(on ? L("status.connected") : L("status.disconnected"))
                    .font(.system(size: FontSize.footnote, weight: .semibold))
                    .foregroundStyle(on ? Theme.text : Theme.text2)
                Spacer(minLength: ui(4))
                Tag(text: modeName)
            }

            VStack(spacing: Space.m) {
                speedRow(.arrowDown, L("home.download"), on ? Fmt.speed(t.down) : "—", Theme.accentText)
                speedRow(.arrowUp, L("home.upload"), on ? Fmt.speed(t.up) : "—", Theme.amber)
            }

            if on {
                Sparkline(values: model.history.suffix(60).map(\.down), color: Theme.accent)
                    .frame(height: ui(22))
                    .transition(.opacity)
            }

            Rectangle().fill(Theme.stroke).frame(height: 1)

            VStack(alignment: .leading, spacing: Space.xs) {
                HStack(alignment: .firstTextBaseline) {
                    Text(L("sidebar.used")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
                    Spacer()
                    Text(Fmt.bytes(t.totalDown + t.totalUp))
                        .font(.system(size: FontSize.body, weight: .semibold).monospacedDigit())
                        .foregroundStyle(Theme.text)
                        .contentTransition(.numericText())
                }
                HStack(spacing: Space.l) {
                    total(.arrowDown, t.totalDown, Theme.accentText)
                    total(.arrowUp, t.totalUp, Theme.amber)
                }
            }
        }
        .padding(Space.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        .animation(.easeOut(duration: 0.2), value: on)
    }

    private var modeName: String {
        switch model.mode {
        case .rule: L("mode.rule")
        case .global: L("mode.global_short")
        case .direct: L("mode.direct")
        }
    }

    private func speedRow(_ icon: IconName, _ label: String, _ v: String, _ tint: Color) -> some View {
        HStack(spacing: Space.m) {
            Icon(icon, size: IconSize.s, weight: IconWeight.bold).foregroundStyle(tint).frame(width: lead)
            Text(label).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
            Spacer(minLength: ui(4))
            Text(v).font(Theme.mono).foregroundStyle(Theme.text).contentTransition(.numericText())
        }
    }

    private func total(_ icon: IconName, _ bytes: UInt64, _ tint: Color) -> some View {
        HStack(spacing: Space.xs) {
            Icon(icon, size: IconSize.xs, weight: IconWeight.bold).foregroundStyle(tint)
            Text(Fmt.bytes(bytes)).font(.system(size: FontSize.caption).monospacedDigit()).foregroundStyle(Theme.text3)
        }
    }
}

private struct NavItem: View {
    @Environment(AppModel.self) private var model
    let tab: AppModel.Tab
    let title: String
    let icon: IconName
    @State private var hovering = false

    var body: some View {
        let on = model.tab == tab
        Button {
            withAnimation(.easeOut(duration: 0.18)) { model.tab = tab }
        } label: {
            HStack(spacing: Space.l) {
                Icon(icon, size: IconSize.l, weight: on ? IconWeight.bold : IconWeight.regular)
                Text(title).font(.system(size: FontSize.body, weight: on ? .semibold : .medium))
                Spacer()
            }
            .padding(.horizontal, Space.l)
            .frame(height: RowHeight.compact)
            .foregroundStyle(on ? Theme.onInverse : (hovering ? Theme.text : Theme.text2))
            .hoverFill(hovering, selected: on)
            .contentShape(Rectangle())
            .animation(.easeOut(duration: 0.12), value: hovering)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// 底部提示条：错误或操作结果，几秒后自动消失。
struct MessageBanner: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if let m = model.message {
            HStack(spacing: Space.l) {
                Icon(.info, size: IconSize.l).foregroundStyle(Theme.accentText)
                Text(m).font(.system(size: FontSize.body)).lineLimit(3).fixedSize(horizontal: false, vertical: true)
                if model.routingUndo?.message == m {
                    Button(L("routing.undo")) { model.undoRouting() }.buttonStyle(LinkButtonStyle())
                }
                Button { model.message = nil } label: { Icon(.close, size: IconSize.s, weight: IconWeight.bold) }
                    .buttonStyle(IconButtonStyle(size: ControlHeight.small))
                    .accessibilityLabel(L("common.close"))
            }
            .padding(.leading, Space.xl)
            .padding(.trailing, Space.m)
            .padding(.vertical, Space.m)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(Theme.stroke))
            .shadow(color: Theme.shadow, radius: ui(18), y: ui(6))
            .padding(.bottom, Space.xxl)
            .transition(.move(edge: .bottom).combined(with: .opacity))
            .task(id: m) {
                try? await Task.sleep(for: .seconds(6))
                if model.message == m { withAnimation { model.message = nil } }
            }
        }
    }
}
