import MyClashCore
import SwiftUI

struct MainView: View {
    @Environment(AppModel.self) private var model
    @Environment(Localizer.self) private var i18n

    var body: some View {
        @Bindable var model = model
        HStack(spacing: 0) {
            Sidebar()
            Group {
                if model.profiles.isEmpty {
                    WelcomeView()
                } else {
                    ScrollView {
                        content
                            .frame(maxWidth: 920, alignment: .leading)
                            .padding(.horizontal, 44)
                            .padding(.top, 44)
                            .padding(.bottom, 48)
                            .frame(maxWidth: .infinity)
                    }
                    .scrollIndicators(.automatic)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Theme.bg)
        }
        .foregroundStyle(Theme.text)
        .overlay(alignment: .bottom) { MessageBanner() }
        .sheet(isPresented: $model.showHelperSheet) { HelperSheet() }
        .frame(minWidth: 900, minHeight: 620)
        .id(i18n.code) // 切换语言时整体刷新
    }

    @ViewBuilder private var content: some View {
        switch model.tab {
        case .home: HomeView()
        case .nodes: NodesView()
        case .subscriptions: SubscriptionsView()
        case .settings: SettingsView()
        }
    }
}

private struct Sidebar: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 10) {
                LogoMark(size: 30)
                Text("MyClash").font(.system(size: 18, weight: .semibold, design: .serif))
            }
            .padding(.horizontal, 10)
            .padding(.top, 44)
            .padding(.bottom, 26)

            NavItem(tab: .home, title: L("nav.home"), icon: "power")
            NavItem(tab: .nodes, title: L("nav.nodes"), icon: "globe.asia.australia")
            NavItem(tab: .subscriptions, title: L("nav.subscriptions"), icon: "square.stack.3d.up")
            NavItem(tab: .settings, title: L("nav.settings"), icon: "gearshape")

            Spacer()

            VStack(alignment: .leading, spacing: 10) {
                StatusPill(text: model.connected ? L("status.connected") : L("status.disconnected"), on: model.connected)
                VStack(spacing: 6) {
                    speedRow("arrow.down", model.connected ? Fmt.speed(model.traffic.down) : "—")
                    speedRow("arrow.up", model.connected ? Fmt.speed(model.traffic.up) : "—")
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.surface.opacity(0.6), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 14, style: .continuous).strokeBorder(Theme.stroke))
        }
        .padding(.horizontal, 14)
        .padding(.bottom, 18)
        .frame(width: 224)
        .background(VisualEffect(material: .sidebar).ignoresSafeArea())
        .overlay(alignment: .trailing) { Rectangle().fill(Theme.stroke).frame(width: 1) }
    }

    private func speedRow(_ icon: String, _ v: String) -> some View {
        HStack(spacing: 6) {
            Image(systemName: icon).font(.system(size: 10, weight: .bold)).foregroundStyle(Theme.text3)
            Spacer()
            Text(v).font(Theme.mono).foregroundStyle(Theme.text).contentTransition(.numericText())
        }
    }
}

private struct NavItem: View {
    @Environment(AppModel.self) private var model
    let tab: AppModel.Tab
    let title: String
    let icon: String
    @State private var hovering = false

    var body: some View {
        let on = model.tab == tab
        Button {
            withAnimation(.easeOut(duration: 0.18)) { model.tab = tab }
        } label: {
            HStack(spacing: 12) {
                Image(systemName: icon)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundStyle(on ? Theme.accentText : Theme.text2)
                    .frame(width: 20)
                Text(title).font(.system(size: 14, weight: on ? .semibold : .medium))
                Spacer()
            }
            .padding(.horizontal, 12)
            .frame(height: 40)
            .foregroundStyle(on ? Theme.text : (hovering ? Theme.text : Theme.text2))
            .background(
                on ? Theme.surface : (hovering ? Theme.surface.opacity(0.5) : .clear),
                in: RoundedRectangle(cornerRadius: 11, style: .continuous)
            )
            .overlay(RoundedRectangle(cornerRadius: 11, style: .continuous).strokeBorder(on ? Theme.stroke : .clear))
            .shadow(color: on ? Theme.shadow : .clear, radius: 4, y: 1)
            .contentShape(Rectangle())
            .animation(.easeOut(duration: 0.14), value: hovering)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

/// 底部提示条：错误或操作结果，几秒后自动消失。
private struct MessageBanner: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if let m = model.message {
            HStack(spacing: 12) {
                Image(systemName: "info.circle.fill").foregroundStyle(Theme.accentText)
                Text(m).font(.system(size: 13)).lineLimit(3).fixedSize(horizontal: false, vertical: true)
                Button { model.message = nil } label: { Image(systemName: "xmark") }
                    .buttonStyle(IconButtonStyle(size: 26))
                    .accessibilityLabel(L("common.close"))
            }
            .padding(.leading, 16)
            .padding(.trailing, 8)
            .padding(.vertical, 8)
            .background(Theme.surface, in: Capsule())
            .overlay(Capsule().strokeBorder(Theme.stroke))
            .shadow(color: Theme.shadow, radius: 20, y: 8)
            .padding(.bottom, 24)
            .transition(.move(edge: .bottom).combined(with: .opacity))
            .task(id: m) {
                try? await Task.sleep(for: .seconds(6))
                if model.message == m { withAnimation { model.message = nil } }
            }
        }
    }
}
