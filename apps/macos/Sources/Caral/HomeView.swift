import CaralCore
import SwiftUI

struct HomeView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            PageHeader(title: model.connected ? L("home.connected") : L("home.disconnected"), subtitle: subtitle) {
                if let p = model.currentProfile {
                    Button { model.tab = .subscriptions } label: {
                        IconLabel(icon: .layers, text: p.name)
                    }
                    .buttonStyle(SecondaryButtonStyle())
                }
            }
            .padding(.bottom, Space.m)

            // 主控区：连接按钮 + 模式 + 接管方式
            Card(padding: 24) {
                HStack(spacing: Space.xxxl) {
                    PowerButton()
                    VStack(alignment: .leading, spacing: Space.xxl) {
                        control(L("home.mode"), hint: modeHint) {
                            Segmented(
                                items: [
                                    .init(value: ProxyMode.rule, title: L("mode.rule"), icon: .split),
                                    .init(value: .global, title: L("mode.global"), icon: .globe),
                                    .init(value: .direct, title: L("mode.direct"), icon: .arrowRight),
                                ],
                                selection: model.mode
                            ) { model.setMode($0) }
                        }
                        control(L("home.takeover"), hint: takeHint) {
                            Segmented(
                                items: [
                                    .init(value: TakeOver.systemProxy, title: L("take.system"), icon: .monitor),
                                    .init(value: .tun, title: L("take.tun"), icon: .route),
                                ],
                                selection: model.takeOver == .portOnly ? nil : model.takeOver
                            ) { model.setTakeOver($0) }
                        }
                    }
                    Spacer(minLength: 0)
                }
            }

            // 实时数据
            HStack(alignment: .top, spacing: Space.l) {
                SpeedCard(down: true)
                SpeedCard(down: false)
                SessionCard()
            }
            .fixedSize(horizontal: false, vertical: true)

            HStack(alignment: .top, spacing: Space.l) {
                Button { model.tab = .nodes } label: { NodeSummary() }
                    .buttonStyle(CardButtonStyle(padding: 18))
                Button { model.tab = .subscriptions } label: { SubscriptionSummary(profile: model.currentProfile) }
                    .buttonStyle(CardButtonStyle(padding: 18))
            }
            .fixedSize(horizontal: false, vertical: true) // 两张卡片等高
        }
    }

    private func control(_ title: String, hint: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: Space.m) {
            SectionLabel(text: title)
            content()
            Text(hint).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
        }
    }

    private var subtitle: String {
        guard let s = model.status, s.connected else { return L("home.subtitle_idle") }
        return L("home.subtitle_running", Fmt.uptime(s.uptimeSecs))
    }

    private var modeHint: String {
        switch model.mode {
        case .rule: L("mode.rule_hint")
        case .global: L("mode.global_hint")
        case .direct: L("mode.direct_hint")
        }
    }

    private var takeHint: String {
        switch model.takeOver {
        case .systemProxy: L("take.system_hint")
        case .tun: L("take.tun_hint")
        case .portOnly: L("take.port_hint", model.settings?.mixedPort ?? 7890)
        }
    }
}

/// 大号连接按钮：未连接为墨色圆盘，连接后变为薰衣草紫实心并带呼吸光环。
struct PowerButton: View {
    @Environment(AppModel.self) private var model
    @State private var hovering = false
    @State private var pulse = false

    var body: some View {
        let on = model.connected
        Button { model.toggleConnect() } label: {
            ZStack {
                // 外圈轨道
                Circle().strokeBorder(on ? Theme.accentLine : Theme.stroke, lineWidth: 1)
                if on {
                    Circle()
                        .stroke(Theme.accent.opacity(0.45), lineWidth: 1.5)
                        .padding(Space.l)
                        .scaleEffect(pulse ? 1.16 : 1)
                        .opacity(pulse ? 0 : 1)
                        .animation(.easeOut(duration: 2.2).repeatForever(autoreverses: false), value: pulse)
                }
                Circle()
                    .fill(on
                        ? AnyShapeStyle(LinearGradient(colors: [Theme.accentTop, Theme.accent], startPoint: .top, endPoint: .bottom))
                        : AnyShapeStyle(Theme.inset))
                    .overlay(Circle().strokeBorder(on ? Color.white.opacity(0.35) : Theme.strokeStrong, lineWidth: 1))
                    .padding(Space.l)
                    .shadow(color: on ? Theme.accent.opacity(0.4) : .clear, radius: hovering ? 26 : 18, y: 4)
                VStack(spacing: Space.m) {
                    if model.busy {
                        ProgressView().controlSize(.regular).tint(on ? Theme.onAccent : Theme.text2)
                    } else {
                        Icon(.power, size: IconSize.hero, weight: IconWeight.bold)
                            .foregroundStyle(on ? Theme.onAccent : Theme.text2)
                    }
                    Text(model.busy ? (on ? L("home.disconnecting") : L("home.connecting")) : (on ? L("home.tap_disconnect") : L("home.tap_connect")))
                        .font(.system(size: FontSize.footnote, weight: .semibold))
                        .foregroundStyle(on ? Theme.onAccent.opacity(0.85) : Theme.text2)
                }
            }
            .frame(width: 168, height: 168)
            .scaleEffect(hovering ? 1.02 : 1)
            .contentShape(Circle())
            .animation(.spring(response: 0.3, dampingFraction: 0.7), value: hovering)
            .animation(.easeOut(duration: 0.3), value: on)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .disabled(model.busy)
        .onAppear { pulse = true }
        .accessibilityLabel(on ? L("home.tap_disconnect") : L("home.tap_connect"))
    }
}

/// 实时速度卡片：大号速度 + 最近 60 秒曲线。
private struct SpeedCard: View {
    @Environment(AppModel.self) private var model
    let down: Bool

    var body: some View {
        let on = model.connected
        let speed = down ? model.traffic.down : model.traffic.up
        let parts = Fmt.speedParts(speed)
        let tint = down ? Theme.accent : Theme.amber
        Card(padding: 18) {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: down ? .arrowDown : .arrowUp, title: down ? L("home.download") : L("home.upload"), tint: down ? Theme.accentText : Theme.amber) {
                    Tag(text: L("home.traffic_hint"))
                }
                BigValue(value: on ? parts.0 : "—", unit: on ? parts.1 : nil)
                Sparkline(
                    values: model.history.map { down ? $0.down : $0.up },
                    color: on ? tint : Theme.strokeStrong,
                    maxValue: on ? max(1024 * 16, peak * 1.2) : 1
                )
                .frame(height: 40)
                .animation(.easeOut(duration: 0.4), value: model.history.last?.id)
                MetaLine(items: [L(down ? "home.total_down" : "home.total_up", Fmt.bytes(down ? model.traffic.totalDown : model.traffic.totalUp))])
            }
        }
    }

    /// 上下行共用一个刻度，便于对比。
    private var peak: Double { model.history.map { max($0.up, $0.down) }.max() ?? 0 }
}

/// 本次会话：合计流量、运行时长、代理入口。
private struct SessionCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let total = Fmt.bytesParts(model.traffic.totalDown + model.traffic.totalUp)
        let port = model.settings?.mixedPort ?? 7890
        Card(padding: 18) {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: .activity, title: L("home.session_total")) {
                    if model.connected { Tag(text: Fmt.uptime(model.status?.uptimeSecs ?? 0)) }
                }
                BigValue(value: total.0, unit: total.1)
                VStack(alignment: .leading, spacing: Space.m) {
                    infoRow(.split, modeName)
                    infoRow(.hash, "127.0.0.1:\(port)")
                }
                .frame(height: 40, alignment: .center)
                MetaLine(items: [takeName])
            }
        }
    }

    private func infoRow(_ icon: IconName, _ text: String) -> some View {
        HStack(spacing: Space.m) {
            Icon(icon, size: IconSize.s).foregroundStyle(Theme.text3)
            Text(text).font(.system(size: FontSize.footnote, weight: .medium)).foregroundStyle(Theme.text).lineLimit(1)
        }
    }

    private var modeName: String {
        switch model.mode {
        case .rule: L("mode.rule")
        case .global: L("mode.global")
        case .direct: L("mode.direct")
        }
    }

    private var takeName: String {
        switch model.takeOver {
        case .systemProxy: L("take.system")
        case .tun: L("take.tun")
        case .portOnly: L("take.port")
        }
    }
}

private struct NodeSummary: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            CardHeader(icon: .globe, title: L("home.current_node")) {
                if let g = model.mainGroup { Tag(text: g.name) }
                Icon(.chevronRight, size: IconSize.m).foregroundStyle(Theme.text3)
            }
            Text(model.mainGroup?.now ?? "—")
                .font(.system(size: FontSize.title3, weight: .semibold))
                .tracking(-0.2)
                .lineLimit(1)
            HStack(spacing: Space.s) {
                DelayBadge(ms: model.currentNode?.delayMs)
                if let k = model.currentNode?.kind { Tag(text: Fmt.nodeKind(k)) }
            }
            Spacer(minLength: 0)
            MetaLine(items: [model.mainGroup.map { L("nodes.subtitle", $0.nodes.count) } ?? ""])
        }
    }
}

struct SubscriptionSummary: View {
    let profile: ProfileInfo?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            CardHeader(icon: .layers, title: profile?.name ?? L("nav.subscriptions")) {
                if let e = profile?.expireAt { Tag(text: L("subs.days_left", Fmt.daysLeft(e))) }
                Icon(.chevronRight, size: IconSize.m).foregroundStyle(Theme.text3)
            }
            if let p = profile, p.totalBytes > 0 {
                let left = Fmt.bytesParts(p.totalBytes - min(p.usedBytes, p.totalBytes))
                HStack(alignment: .firstTextBaseline, spacing: Space.m) {
                    BigValue(value: left.0, unit: left.1, size: FontSize.displaySmall)
                    Text(L("subs.left_label")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                }
                UsageBar(fraction: Double(p.usedBytes) / Double(p.totalBytes))
            } else {
                Text(profile == nil ? "—" : L("subs.unlimited")).font(.system(size: FontSize.title3, weight: .semibold))
            }
            Spacer(minLength: 0)
            MetaLine(items: meta)
        }
    }

    private var meta: [String] {
        guard let p = profile else { return [] }
        var items: [String] = []
        if p.totalBytes > 0 { items.append(L("subs.used", Fmt.bytes(p.usedBytes), Fmt.bytes(p.totalBytes))) }
        if let e = p.expireAt { items.append(L("subs.expires_on", Fmt.date(e))) } else { items.append(L("subs.nodes_forever", p.nodes)) }
        return items
    }
}
