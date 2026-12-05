import MyClashCore
import SwiftUI

struct MainView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        HStack(spacing: 0) {
            Sidebar()
            Divider().overlay(Color.white.opacity(0.06))
            Group {
                if model.profiles.isEmpty {
                    WelcomeView()
                } else {
                    ScrollView {
                        content
                            .frame(maxWidth: 880, alignment: .leading)
                            .padding(.horizontal, 48)
                            .padding(.top, 40)
                            .padding(.bottom, 48)
                            .frame(maxWidth: .infinity)
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Theme.bg)
        .foregroundStyle(Theme.text)
        .overlay(alignment: .bottom) { MessageBanner() }
        .frame(minWidth: 860, minHeight: 600)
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
                RoundedRectangle(cornerRadius: 8)
                    .fill(Theme.accent)
                    .frame(width: 28, height: 28)
                    .overlay(Text("M").font(.system(size: 15, weight: .semibold)).foregroundStyle(Theme.bg))
                Text("MyClash").font(.system(size: 19, weight: .semibold, design: .serif))
            }
            .padding(.horizontal, 12)
            .padding(.top, 36)
            .padding(.bottom, 24)

            item(.home, "连接", "power")
            item(.nodes, "节点", "globe")
            item(.subscriptions, "订阅", "square.stack.3d.up")
            item(.settings, "设置", "slider.horizontal.3")

            Spacer()

            VStack(spacing: 6) {
                row("↓ 下载", model.connected ? Fmt.speed(model.traffic.down) : "—")
                row("↑ 上传", model.connected ? Fmt.speed(model.traffic.up) : "—")
            }
            .font(Theme.mono)
            .padding(14)
            .background(Theme.panel, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Color.white.opacity(0.06)))
            .padding(4)
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 24)
        .frame(width: 220)
        .background(Theme.sidebar)
    }

    private func item(_ tab: AppModel.Tab, _ title: String, _ icon: String) -> some View {
        let on = model.tab == tab
        return Button {
            model.tab = tab
        } label: {
            HStack(spacing: 12) {
                Image(systemName: icon).frame(width: 18)
                Text(title)
                Spacer()
            }
            .padding(.horizontal, 12)
            .frame(height: 44)
            .foregroundStyle(on ? Theme.text : Theme.text2)
            .background(on ? Color.white.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: 10))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private func row(_ k: String, _ v: String) -> some View {
        HStack {
            Text(k).foregroundStyle(Theme.text2)
            Spacer()
            Text(v).foregroundStyle(Theme.text)
        }
    }
}

/// 底部提示条：错误或操作结果，几秒后自动消失。
private struct MessageBanner: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if let m = model.message {
            HStack(spacing: 12) {
                Text(m).font(.system(size: 13)).lineLimit(3)
                Button("知道了") { model.message = nil }.buttonStyle(SecondaryButtonStyle())
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            .background(Color(hex: 0x1C212B), in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(Theme.stroke))
            .padding(.bottom, 24)
            .task(id: m) {
                try? await Task.sleep(for: .seconds(6))
                if model.message == m { model.message = nil }
            }
        }
    }
}
