import MyClashCore
import SwiftUI

struct HomeView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 32) {
            PageHeader(title: model.connected ? "已连接" : "未连接", subtitle: subtitle)

            VStack(spacing: 20) {
                PowerButton()
                ModePicker()
                Text(modeHint).font(.system(size: 13)).foregroundStyle(Theme.text3)
            }
            .frame(maxWidth: .infinity)

            HStack(alignment: .top, spacing: 16) {
                Button { model.tab = .nodes } label: {
                    Card {
                        VStack(alignment: .leading, spacing: 10) {
                            Text("当前节点 · 点击切换").font(.system(size: 12)).foregroundStyle(Theme.text3)
                            Text(model.mainGroup?.now ?? "—").font(.system(size: 17, weight: .semibold)).lineLimit(1)
                            HStack(spacing: 4) {
                                Text(Theme.delayText(model.currentNode?.delayMs))
                                    .font(Theme.mono)
                                    .foregroundStyle(Theme.delayColor(model.currentNode?.delayMs))
                                Text("· " + Fmt.nodeKind(model.currentNode?.kind ?? ""))
                                    .font(.system(size: 12))
                                    .foregroundStyle(Theme.text2)
                            }
                        }
                    }
                }
                .buttonStyle(.plain)

                Card {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("实时速率").font(.system(size: 12)).foregroundStyle(Theme.text3)
                        Text("↓ " + (model.connected ? Fmt.speed(model.traffic.down) : "—"))
                            .font(.system(size: 17, weight: .semibold, design: .monospaced))
                        Text("↑ " + (model.connected ? Fmt.speed(model.traffic.up) : "—") + " · 本次 " + Fmt.bytes(model.traffic.totalDown + model.traffic.totalUp))
                            .font(Theme.mono)
                            .foregroundStyle(Theme.text2)
                    }
                }

                Button { model.tab = .subscriptions } label: {
                    Card {
                        SubscriptionSummary(profile: model.currentProfile)
                    }
                }
                .buttonStyle(.plain)
            }
        }
    }

    private var subtitle: String {
        guard let s = model.status, s.connected else {
            return "点击下方按钮开始，节点和模式会沿用上次的选择"
        }
        let how: String = switch s.takeOver {
        case .systemProxy: "通过系统代理接管"
        case .tun: "通过增强模式接管"
        case .portOnly: "本地端口 \(s.mixedPort)，未修改系统设置"
        }
        return "已运行 \(Fmt.uptime(s.uptimeSecs)) · \(how)"
    }

    private var modeHint: String {
        switch model.mode {
        case .rule: "国内网站直连，其余自动走代理"
        case .global: "所有流量都经过当前节点"
        case .direct: "暂停代理，但保持应用运行"
        }
    }
}

struct PowerButton: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let on = model.connected
        Button { model.toggleConnect() } label: {
            VStack(spacing: 10) {
                if model.busy {
                    ProgressView().controlSize(.large).tint(Theme.accent)
                } else {
                    Image(systemName: "power").font(.system(size: 40, weight: .light))
                }
                Text(model.busy ? (on ? "正在断开…" : "正在连接…") : (on ? "点击断开" : "点击连接"))
                    .font(.system(size: 13))
                    .foregroundStyle(Color(hex: 0xC9CED6))
            }
            .foregroundStyle(on ? Theme.accent : Theme.text2)
            .frame(width: 196, height: 196)
            .background(Circle().fill(on ? Theme.accent.opacity(0.10) : Color.white.opacity(0.04)))
            .overlay(Circle().strokeBorder(on ? Theme.accent.opacity(0.6) : Color.white.opacity(0.14)))
            .shadow(color: on ? Theme.accent.opacity(0.25) : .clear, radius: 30)
            .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .animation(.easeOut(duration: 0.3), value: on)
        .accessibilityLabel(on ? "断开连接" : "连接")
    }
}

struct ModePicker: View {
    @Environment(AppModel.self) private var model
    var compact = false

    var body: some View {
        HStack(spacing: 0) {
            item(.rule, compact ? "智能分流" : "智能分流")
            item(.global, compact ? "全局" : "全局代理")
            item(.direct, "直连")
        }
        .padding(compact ? 3 : 4)
        .background(Color.white.opacity(0.05), in: Capsule())
        .overlay(Capsule().strokeBorder(Theme.stroke))
    }

    private func item(_ m: ProxyMode, _ title: String) -> some View {
        let on = model.mode == m
        return Button { model.setMode(m) } label: {
            Text(title)
                .font(.system(size: compact ? 12 : 13, weight: .medium))
                .foregroundStyle(on ? Theme.buttonText : Theme.text2)
                .padding(.horizontal, compact ? 12 : 20)
                .frame(maxWidth: compact ? .infinity : nil)
                .frame(height: compact ? 28 : 36)
                .background(on ? Theme.button : .clear, in: Capsule())
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

struct SubscriptionSummary: View {
    let profile: ProfileInfo?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(profile?.name ?? "订阅").font(.system(size: 12)).foregroundStyle(Theme.text3).lineLimit(1)
            if let p = profile, p.totalBytes > 0 {
                Text("剩余 " + Fmt.bytes(p.totalBytes - min(p.usedBytes, p.totalBytes)))
                    .font(.system(size: 17, weight: .semibold))
                UsageBar(fraction: Double(p.usedBytes) / Double(p.totalBytes))
            } else {
                Text(profile == nil ? "—" : "不限流量").font(.system(size: 17, weight: .semibold))
            }
            Text(expireText).font(.system(size: 12)).foregroundStyle(Theme.text2)
        }
    }

    private var expireText: String {
        guard let p = profile else { return "" }
        if let e = p.expireAt { return Fmt.date(e) + " 到期" }
        return "\(p.nodes) 个节点 · 长期有效"
    }
}

struct UsageBar: View {
    let fraction: Double

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.white.opacity(0.1))
                Capsule().fill(Theme.accent).frame(width: geo.size.width * min(max(fraction, 0), 1))
            }
        }
        .frame(height: 4)
    }
}
