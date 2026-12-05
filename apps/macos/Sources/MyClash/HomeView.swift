import Charts
import MyClashCore
import SwiftUI

struct HomeView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            PageHeader(title: model.connected ? L("home.connected") : L("home.disconnected"), subtitle: subtitle) {
                if let p = model.currentProfile {
                    Button { model.tab = .subscriptions } label: {
                        Label(p.name, systemImage: "square.stack.3d.up").lineLimit(1)
                    }
                    .buttonStyle(SecondaryButtonStyle())
                }
            }

            // 主控区：连接按钮 + 模式 + 接管方式
            Card(padding: 28) {
                HStack(spacing: 36) {
                    PowerButton()
                    VStack(alignment: .leading, spacing: 22) {
                        control(L("home.mode"), hint: modeHint) {
                            Segmented(
                                items: [
                                    .init(value: ProxyMode.rule, title: L("mode.rule"), icon: "arrow.triangle.branch"),
                                    .init(value: .global, title: L("mode.global"), icon: "globe"),
                                    .init(value: .direct, title: L("mode.direct"), icon: "arrow.right"),
                                ],
                                selection: model.mode
                            ) { model.setMode($0) }
                        }
                        control(L("home.takeover"), hint: takeHint) {
                            Segmented(
                                items: [
                                    .init(value: TakeOver.systemProxy, title: L("take.system"), icon: "network"),
                                    .init(value: .tun, title: L("take.tun"), icon: "point.3.connected.trianglepath.dotted"),
                                ],
                                selection: model.takeOver == .portOnly ? nil : model.takeOver
                            ) { model.setTakeOver($0) }
                        }
                    }
                    Spacer(minLength: 0)
                }
            }

            HStack(alignment: .top, spacing: 16) {
                Button { model.tab = .nodes } label: { NodeSummary() }
                    .buttonStyle(CardButtonStyle())
                Button { model.tab = .subscriptions } label: { SubscriptionSummary(profile: model.currentProfile) }
                    .buttonStyle(CardButtonStyle())
            }
            .fixedSize(horizontal: false, vertical: true) // 两张卡片等高

            TrafficCard()
        }
    }

    private func control(_ title: String, hint: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            SectionLabel(text: title)
            content()
            Text(hint).font(.system(size: 12)).foregroundStyle(Theme.text3)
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

/// 大号连接按钮：连接后显示呼吸光环。
struct PowerButton: View {
    @Environment(AppModel.self) private var model
    @State private var hovering = false
    @State private var pulse = false

    var body: some View {
        let on = model.connected
        Button { model.toggleConnect() } label: {
            ZStack {
                if on {
                    Circle()
                        .stroke(Theme.accent.opacity(0.35), lineWidth: 2)
                        .scaleEffect(pulse ? 1.18 : 1)
                        .opacity(pulse ? 0 : 1)
                        .animation(.easeOut(duration: 2).repeatForever(autoreverses: false), value: pulse)
                }
                Circle()
                    .fill(on ? Theme.accentSoft : Theme.inset)
                Circle()
                    .strokeBorder(on ? Theme.accent.opacity(0.8) : Theme.strokeStrong, lineWidth: on ? 2 : 1)
                VStack(spacing: 8) {
                    if model.busy {
                        ProgressView().controlSize(.regular)
                    } else {
                        Image(systemName: "power")
                            .font(.system(size: 38, weight: .medium))
                            .foregroundStyle(on ? Theme.accentText : Theme.text2)
                    }
                    Text(model.busy ? (on ? L("home.disconnecting") : L("home.connecting")) : (on ? L("home.tap_disconnect") : L("home.tap_connect")))
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(Theme.text2)
                }
            }
            .frame(width: 164, height: 164)
            .scaleEffect(hovering ? 1.03 : 1)
            .shadow(color: on ? Theme.accent.opacity(0.35) : Theme.shadow, radius: hovering ? 26 : 18, y: 6)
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

private struct NodeSummary: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                IconTile(icon: "globe.asia.australia", tint: Theme.accentText, background: Theme.accentSoft)
                Spacer()
                Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Theme.text3)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(L("home.current_node")).font(.system(size: 12, weight: .medium)).foregroundStyle(Theme.text3)
                Text(model.mainGroup?.now ?? "—").font(.system(size: 17, weight: .semibold)).lineLimit(1)
            }
            HStack(spacing: 6) {
                DelayBadge(ms: model.currentNode?.delayMs)
                if let k = model.currentNode?.kind { Tag(text: Fmt.nodeKind(k)) }
                if let g = model.mainGroup { Tag(text: g.name).lineLimit(1) }
            }
        }
    }
}

struct SubscriptionSummary: View {
    let profile: ProfileInfo?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                IconTile(icon: "square.stack.3d.up", tint: Theme.accentText, background: Theme.accentSoft)
                Spacer()
                Image(systemName: "chevron.right").font(.system(size: 12, weight: .semibold)).foregroundStyle(Theme.text3)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(profile?.name ?? L("nav.subscriptions")).font(.system(size: 12, weight: .medium)).foregroundStyle(Theme.text3).lineLimit(1)
                if let p = profile, p.totalBytes > 0 {
                    Text(L("subs.remaining", Fmt.bytes(p.totalBytes - min(p.usedBytes, p.totalBytes))))
                        .font(.system(size: 17, weight: .semibold))
                } else {
                    Text(profile == nil ? "—" : L("subs.unlimited")).font(.system(size: 17, weight: .semibold))
                }
            }
            if let p = profile, p.totalBytes > 0 {
                UsageBar(fraction: Double(p.usedBytes) / Double(p.totalBytes))
            }
            Text(expireText).font(.system(size: 12)).foregroundStyle(Theme.text2)
        }
    }

    private var expireText: String {
        guard let p = profile else { return "" }
        if let e = p.expireAt { return L("subs.expires_in", Fmt.date(e), Fmt.daysLeft(e)) }
        return L("subs.nodes_forever", p.nodes)
    }
}

/// 最近 60 秒的实时流量曲线。
private struct TrafficCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: 16) {
                HStack(alignment: .firstTextBaseline, spacing: 22) {
                    VStack(alignment: .leading, spacing: 4) {
                        SectionLabel(text: L("home.traffic"))
                        Text(L("home.traffic_hint")).font(.system(size: 12)).foregroundStyle(Theme.text3)
                    }
                    Spacer()
                    metric(L("home.download"), model.connected ? Fmt.speed(model.traffic.down) : "—", Theme.accent)
                    metric(L("home.upload"), model.connected ? Fmt.speed(model.traffic.up) : "—", Theme.amber)
                    metric(L("home.session_total"), Fmt.bytes(model.traffic.totalDown + model.traffic.totalUp), nil)
                }
                Chart(model.history) { s in
                    AreaMark(x: .value("t", s.id), y: .value("down", s.down), series: .value("k", "down"))
                        .foregroundStyle(LinearGradient(colors: [Theme.accent.opacity(0.35), Theme.accent.opacity(0.02)], startPoint: .top, endPoint: .bottom))
                        .interpolationMethod(.monotone)
                    LineMark(x: .value("t", s.id), y: .value("down", s.down), series: .value("k", "down-line"))
                        .foregroundStyle(Theme.accent)
                        .lineStyle(StrokeStyle(lineWidth: 1.8))
                        .interpolationMethod(.monotone)
                    LineMark(x: .value("t", s.id), y: .value("up", s.up), series: .value("k", "up-line"))
                        .foregroundStyle(Theme.amber)
                        .lineStyle(StrokeStyle(lineWidth: 1.4, dash: [4, 3]))
                        .interpolationMethod(.monotone)
                }
                .chartXAxis(.hidden)
                .chartYAxis {
                    AxisMarks(position: .trailing, values: .automatic(desiredCount: 3)) { v in
                        AxisGridLine().foregroundStyle(Theme.stroke)
                        AxisValueLabel {
                            if let d = v.as(Double.self) { Text(Fmt.speed(UInt64(d))).font(.system(size: 10)).foregroundStyle(Theme.text3) }
                        }
                    }
                }
                .chartYScale(domain: 0 ... max(1024 * 64, (model.history.map { max($0.up, $0.down) }.max() ?? 0) * 1.2))
                .frame(height: 140)
                .animation(.easeOut(duration: 0.4), value: model.history.last?.id)
            }
        }
    }

    private func metric(_ title: String, _ value: String, _ color: Color?) -> some View {
        VStack(alignment: .trailing, spacing: 4) {
            HStack(spacing: 5) {
                if let color { Circle().fill(color).frame(width: 6, height: 6) }
                Text(title).font(.system(size: 11, weight: .medium)).foregroundStyle(Theme.text3)
            }
            Text(value).font(.system(size: 15, weight: .semibold, design: .monospaced)).contentTransition(.numericText())
        }
    }
}
