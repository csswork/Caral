import CaralCore
import Charts
import SwiftUI

struct HomeView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            PageHeader(title: model.connected ? L("home.connected") : L("home.disconnected"), subtitle: subtitle) {
                if let p = model.currentProfile {
                    Button { model.tab = .subscriptions } label: {
                        IconLabel(icon: .layers, text: subscriptionText(p))
                    }
                    .buttonStyle(SecondaryButtonStyle())
                    .help(L("home.open_subscriptions"))
                }
            }
            .padding(.bottom, Space.s)

            ControlCard()
            TrafficCard()

            HStack(alignment: .top, spacing: Space.l) {
                SiteTestCard()
                IpInfoCard()
            }
            .fixedSize(horizontal: false, vertical: true)

            HStack(alignment: .top, spacing: Space.l) {
                CoreInfoCard()
                SystemInfoCard()
            }
            .fixedSize(horizontal: false, vertical: true)
        }
        .onAppear {
            model.refreshLanAddresses()
            model.refreshFakeIp()
            if model.rules.isEmpty, !model.profiles.isEmpty { model.refreshRules() }
        }
        .onChange(of: model.connected) { if !model.profiles.isEmpty { model.refreshRules() } }
    }

    private var subtitle: String {
        guard model.connected else { return L("home.subtitle_idle") }
        return L("home.subtitle_running", Fmt.uptime(model.uptime))
    }

    /// 订阅名 + 剩余流量；几个订阅一起使用时为主订阅名 + 其余数量
    private func subscriptionText(_ p: ProfileInfo) -> String {
        let more = model.activeProfiles.count - 1
        if more > 0 { return "\(p.name) +\(more)" }
        guard p.totalBytes > 0 else { return p.name }
        return L("home.sub_left", p.name, Fmt.bytes(p.totalBytes - min(p.usedBytes, p.totalBytes)))
    }
}

// MARK: - 主控

/// 主控区：连接按钮 | 当前节点与代理地址 | 代理模式、接管方式。说明文字收进悬停提示。
/// 宽度够时三栏并排；放不下（窗口窄或界面放大）时，模式与接管方式换到第二行，保证节点名完整显示。
private struct ControlCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Card(padding: Space.xl) {
            ControlLayout(spacing: Space.xxl, rowSpacing: Space.xl, nodeMinWidth: ui(200)) {
                PowerButton(diameter: ui(104), showsLabel: false)
                nodeColumn
                controls
            }
        }
    }

    /// 当前节点：小标题、节点名（独占一行，过长时换行而不是截断）、延迟 / 分组 / 代理地址。
    private var nodeColumn: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            Text(L("home.current_node")).font(Theme.label).tracking(ui(0.6)).foregroundStyle(Theme.text3)
            Button { model.tab = .nodes } label: { NodeLine() }
                .buttonStyle(.plain)
                .pointer()
                .help(L("home.open_nodes"))
            if model.mainGroup != nil {
                HStack(spacing: Space.s) {
                    if model.mainGroup?.now != nil { DelayBadge(ms: model.currentNode?.delayMs) }
                    // 只有一个线路分组时，它的名字（多为「手动选择」）没有信息量
                    if model.selectableGroups.count > 1, let g = model.mainGroup { Tag(text: g.name) }
                    SmartTag(policy: model.smartGroup(model.mainGroup))
                }
            }
            HStack(spacing: Space.s) {
                Icon(.hash, size: IconSize.s).foregroundStyle(Theme.text3)
                Text("127.0.0.1:\(String(model.settings?.mixedPort ?? 7890))")
                    .font(.system(size: FontSize.footnote, design: .monospaced))
                    .foregroundStyle(Theme.text2)
                    .lineLimit(1)
                    .textSelection(.enabled)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var controls: some View {
        Grid(alignment: .leading, horizontalSpacing: Space.l, verticalSpacing: Space.l) {
            GridRow {
                Text(L("home.mode")).font(Theme.label).tracking(ui(0.6)).foregroundStyle(Theme.text3)
                Segmented(
                    items: [
                        .init(value: ProxyMode.rule, title: L("mode.rule"), icon: .split),
                        .init(value: .global, title: L("mode.global"), icon: .globe),
                        .init(value: .direct, title: L("mode.direct"), icon: .arrowRight),
                    ],
                    selection: model.mode,
                    compact: true
                ) { model.setMode($0) }
                .help(modeHint)
            }
            GridRow {
                Text(L("home.takeover")).font(Theme.label).tracking(ui(0.6)).foregroundStyle(Theme.text3)
                Segmented(
                    items: [
                        .init(value: TakeOver.systemProxy, title: L("take.system"), icon: .monitor),
                        .init(value: .tun, title: L("take.tun"), icon: .route),
                    ],
                    selection: model.takeOver == .portOnly ? nil : model.takeOver,
                    compact: true
                ) { model.setTakeOver($0) }
                .help(takeHint)
            }
            // 只在虚拟网卡模式下起作用，其他接管方式不显示；排除域名在设置页
            if model.takeOver == .tun, let f = model.fakeIp {
                GridRow {
                    Text(L("fakeip.title")).font(Theme.label).tracking(ui(0.6)).foregroundStyle(Theme.text3)
                    HStack(spacing: Space.m) {
                        Toggle(L("fakeip.title"), isOn: Binding(get: { f.enabled }, set: { model.saveFakeIp(enabled: $0, exclude: f.exclude) }))
                            .labelsHidden().toggleStyle(.switch).controlSize(.small).tint(Theme.accent).pointer()
                            .disabled(model.savingFakeIp)
                        Text(L(f.enabled ? "fakeip.home_on" : "fakeip.home_off")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
                    }
                    .help(L("fakeip.hint"))
                }
            }
        }
        .fixedSize()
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

/// 主控区布局：连接按钮 | 当前节点 | 模式与接管方式。
/// 节点栏能分到足够宽度（名字本身宽度，最多要求 nodeMinWidth）时三栏并排，否则模式与接管方式换到第二行（左对齐）。
private struct ControlLayout: Layout {
    var spacing: CGFloat
    var rowSpacing: CGFloat
    var nodeMinWidth: CGFloat

    private func measure(_ s: Subviews, width: CGFloat?) -> (power: CGSize, controls: CGSize, row: Bool, nodeWidth: CGFloat) {
        let power = s[0].sizeThatFits(.unspecified)
        let controls = s[2].sizeThatFits(.unspecified)
        let nodeIdeal = s[1].sizeThatFits(.unspecified).width
        guard let width else { return (power, controls, true, nodeIdeal) }
        let rowNode = width - power.width - controls.width - spacing * 2
        // 节点名短时只需它本身的宽度；名字长时至少留 nodeMinWidth，超出部分换行
        if rowNode >= min(nodeIdeal, nodeMinWidth) { return (power, controls, true, rowNode) }
        return (power, controls, false, max(0, width - power.width - spacing))
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let m = measure(subviews, width: proposal.width)
        let node = subviews[1].sizeThatFits(ProposedViewSize(width: m.nodeWidth, height: nil))
        let top = max(m.power.height, node.height)
        if m.row {
            return CGSize(width: proposal.width ?? (m.power.width + m.nodeWidth + m.controls.width + spacing * 2), height: max(top, m.controls.height))
        }
        return CGSize(width: proposal.width ?? 0, height: top + rowSpacing + m.controls.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let m = measure(subviews, width: bounds.width)
        let nodeProposal = ProposedViewSize(width: m.nodeWidth, height: nil)
        let node = subviews[1].sizeThatFits(nodeProposal)
        let rowHeight = m.row ? max(m.power.height, node.height, m.controls.height) : max(m.power.height, node.height)
        let midY = bounds.minY + rowHeight / 2
        subviews[0].place(at: CGPoint(x: bounds.minX, y: midY), anchor: .leading, proposal: .unspecified)
        subviews[1].place(at: CGPoint(x: bounds.minX + m.power.width + spacing, y: midY), anchor: .leading, proposal: nodeProposal)
        if m.row {
            subviews[2].place(at: CGPoint(x: bounds.maxX, y: midY), anchor: .trailing, proposal: .unspecified)
        } else {
            subviews[2].place(at: CGPoint(x: bounds.minX, y: bounds.minY + rowHeight + rowSpacing), anchor: .topLeading, proposal: .unspecified)
        }
    }
}

/// 当前节点名：国旗 + 名称 + 箭头。名称不截断，过长时最多换成两行。
private struct NodeLine: View {
    @Environment(AppModel.self) private var model
    @State private var hovering = false

    var body: some View {
        let name = model.mainGroup?.now
        HStack(alignment: .firstTextBaseline, spacing: Space.m) {
            if let n = name, let f = model.nodeFlag(n) { Text(f).font(.system(size: FontSize.title3)) }
            Text(name.map(NodeFlag.displayName) ?? "—")
                .font(.system(size: FontSize.title3, weight: .semibold))
                .tracking(ui(-0.2))
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
                .multilineTextAlignment(.leading)
            Icon(.chevronRight, size: IconSize.s).foregroundStyle(hovering ? Theme.text : Theme.text3)
        }
        .contentShape(Rectangle())
        .onHover { hovering = $0 }
    }
}

/// 大号连接按钮：未连接为墨色圆盘，连接后变为薰衣草紫实心并带呼吸光环。
struct PowerButton: View {
    @Environment(AppModel.self) private var model
    var diameter: CGFloat = ui(168)
    /// 圆盘内是否显示「点击连接」等文字（小尺寸时只留图标）
    var showsLabel = true
    @State private var hovering = false

    var body: some View {
        let on = model.connected
        let ring = diameter >= ui(140) ? Space.l : Space.m
        Button { model.toggleConnect() } label: {
            ZStack {
                Circle().strokeBorder(on ? Theme.accentLine : Theme.stroke, lineWidth: 1)
                if on { PulseRing().padding(ring).allowsHitTesting(false) }
                Circle()
                    .fill(on
                        ? AnyShapeStyle(LinearGradient(colors: [Theme.accentTop, Theme.accent], startPoint: .top, endPoint: .bottom))
                        : AnyShapeStyle(Theme.inset))
                    .overlay(Circle().strokeBorder(on ? Color.white.opacity(0.35) : Theme.strokeStrong, lineWidth: 1))
                    .padding(ring)
                    .shadow(color: on ? Theme.accent.opacity(0.4) : .clear, radius: hovering ? 20 : 14, y: ui(4))
                VStack(spacing: Space.m) {
                    if model.busy {
                        ProgressView().controlSize(diameter >= ui(140) ? .regular : .small).tint(on ? Theme.onAccent : Theme.text2)
                    } else {
                        Icon(.power, size: diameter >= ui(140) ? IconSize.hero : IconSize.xl + ui(4), weight: IconWeight.bold)
                            .foregroundStyle(on ? Theme.onAccent : Theme.text2)
                    }
                    if showsLabel {
                        Text(actionText)
                            .font(.system(size: FontSize.footnote, weight: .semibold))
                            .foregroundStyle(on ? Theme.onAccent.opacity(0.85) : Theme.text2)
                    }
                }
            }
            .frame(width: diameter, height: diameter)
            .scaleEffect(hovering ? 1.02 : 1)
            .contentShape(Circle())
            .animation(.spring(response: 0.3, dampingFraction: 0.7), value: hovering)
            .animation(.easeOut(duration: 0.3), value: on)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .disabled(model.busy)
        .help(actionText)
        .accessibilityLabel(actionText)
    }

    private var actionText: String {
        let on = model.connected
        if model.busy { return on ? L("home.disconnecting") : L("home.connecting") }
        return on ? L("home.tap_disconnect") : L("home.tap_connect")
    }
}

/// 连接后的呼吸光环。用 Core Animation，由系统合成：SwiftUI 的循环动画要 App 自己跟着屏幕刷新率（最高 120 次/秒）逐帧计算。
private struct PulseRing: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView { RingView() }
    func updateNSView(_ nsView: NSView, context: Context) {}

    private final class RingView: NSView {
        private let ring = CAShapeLayer()

        override init(frame: NSRect) {
            super.init(frame: frame)
            wantsLayer = true
            ring.fillColor = nil
            ring.lineWidth = ui(1.5)
            layer?.addSublayer(ring)
        }

        required init?(coder: NSCoder) { nil }

        override var wantsUpdateLayer: Bool { true }

        /// 外观或屏幕缩放变化时系统会再调用一次
        override func updateLayer() {
            still {
                ring.strokeColor = NSColor(Theme.accent).withAlphaComponent(0.45).cgColor
                ring.contentsScale = window?.backingScaleFactor ?? 2
            }
        }

        override func layout() {
            super.layout()
            still {
                ring.frame = bounds
                ring.path = CGPath(ellipseIn: bounds, transform: nil)
            }
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            guard window != nil else { return }
            let scale = CABasicAnimation(keyPath: "transform.scale")
            (scale.fromValue, scale.toValue) = (1, 1.16)
            let fade = CABasicAnimation(keyPath: "opacity")
            (fade.fromValue, fade.toValue) = (1, 0)
            let pulse = CAAnimationGroup()
            pulse.animations = [scale, fade]
            pulse.duration = 2.2
            pulse.timingFunction = CAMediaTimingFunction(name: .easeOut)
            pulse.repeatCount = .infinity
            pulse.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
            ring.add(pulse, forKey: "pulse")
        }

        private func still(_ change: () -> Void) {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            change()
            CATransaction.commit()
        }
    }
}

// MARK: - 流量统计

private struct TrafficCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let t = model.traffic
        let on = model.connected
        Card(padding: Space.xl) {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: .activity, title: L("home.traffic")) {
                    Legend(color: Theme.accent, text: L("home.download"))
                    Legend(color: Theme.amberFill, text: L("home.upload"))
                    Tag(text: L("home.traffic_range", trafficHistorySeconds / 60))
                }
                TrafficChart(samples: model.history, active: on)
                    .frame(height: ui(132))

                Grid(horizontalSpacing: Space.m, verticalSpacing: Space.m) {
                    GridRow {
                        StatTile(icon: .arrowDown, tint: Theme.accentText, soft: Theme.accentSoft, label: L("home.down_speed"), parts: on ? Fmt.speedParts(t.down) : ("—", ""))
                        StatTile(icon: .arrowUp, tint: Theme.amber, soft: Theme.amberSoft, label: L("home.up_speed"), parts: on ? Fmt.speedParts(t.up) : ("—", ""))
                        StatTile(icon: .link, tint: Theme.mint, soft: Theme.mintSoft, label: L("home.active_conns"), parts: (on ? "\(t.activeConnections)" : "—", ""))
                    }
                    GridRow {
                        StatTile(icon: .download, tint: Theme.accentText, soft: Theme.accentSoft, label: L("home.down_total"), parts: Fmt.bytesParts(t.totalDown))
                        StatTile(icon: .arrowUp, tint: Theme.amber, soft: Theme.amberSoft, label: L("home.up_total"), parts: Fmt.bytesParts(t.totalUp))
                        StatTile(icon: .chip, tint: Theme.blue, soft: Theme.blue.opacity(0.12), label: L("home.core_memory"), parts: on && t.memory > 0 ? Fmt.bytesParts(t.memory) : ("—", ""))
                    }
                }
            }
        }
    }
}

private struct Legend: View {
    let color: Color
    let text: String

    var body: some View {
        HStack(spacing: Space.xs) {
            RoundedRectangle(cornerRadius: ui(1.5)).fill(color).frame(width: ui(10), height: ui(3))
            Text(text).font(.system(size: FontSize.caption, weight: .medium)).foregroundStyle(Theme.text2)
        }
        .padding(.trailing, Space.s)
    }
}

/// 上下行曲线，共用一个刻度。
/// Swift Charts 只画坐标轴，曲线自己画：几百个点都交给它，每秒重排一次再加动画，要占四分之一个 CPU 核心。
private struct TrafficChart: View {
    let samples: [TrafficSample]
    let active: Bool

    var body: some View {
        let peak = max(16 * 1024, samples.map { max($0.up, $0.down) }.max() ?? 0) * 1.15
        let start = samples.first?.time ?? .now
        let end = max(samples.last?.time ?? .now, start.addingTimeInterval(1))
        let margin = ui(1)
        Chart {
            RuleMark(y: .value("v", 0)).foregroundStyle(.clear).accessibilityHidden(true) // 看不见；空的 Chart 要 macOS 27 才支持
        }
        .chartXScale(domain: start ... end)
        .chartYScale(domain: 0 ... peak)
        .chartYAxis {
            AxisMarks(position: .leading, values: .automatic(desiredCount: 3)) { v in
                AxisGridLine(stroke: StrokeStyle(lineWidth: ui(0.5), dash: [3, 3])).foregroundStyle(Theme.stroke)
                AxisValueLabel {
                    if let d = v.as(Double.self) {
                        Text(d <= 0 ? "0" : Fmt.speed(UInt64(d)))
                            .font(.system(size: FontSize.caption).monospacedDigit())
                            .foregroundStyle(Theme.text3)
                    }
                }
            }
        }
        .chartXAxis {
            AxisMarks(values: .stride(by: .minute)) { _ in
                AxisGridLine(stroke: StrokeStyle(lineWidth: ui(0.5), dash: [3, 3])).foregroundStyle(Theme.stroke)
                AxisValueLabel(format: .dateTime.hour().minute())
                    .font(.system(size: FontSize.caption).monospacedDigit())
                    .foregroundStyle(Theme.text3)
            }
        }
        .chartPlotStyle { plot in
            plot.overlay {
                Canvas { ctx, canvas in
                    // 画布上下各多出一点，贴着底边的线才不会被裁掉一半
                    let size = CGSize(width: canvas.width, height: canvas.height - 2 * margin)
                    ctx.translateBy(x: 0, y: margin)
                    let curve = { (value: KeyPath<TrafficSample, Double>) in
                        monotoneCurve(samples.map {
                            CGPoint(
                                x: size.width * $0.time.timeIntervalSince(start) / end.timeIntervalSince(start),
                                y: size.height * (1 - $0[keyPath: value] / peak)
                            )
                        })
                    }
                    let down = curve(\.down)
                    var area = down
                    area.addLine(to: CGPoint(x: size.width, y: size.height))
                    area.addLine(to: CGPoint(x: 0, y: size.height))
                    area.closeSubpath()
                    ctx.fill(area, with: .linearGradient(
                        Gradient(colors: [Theme.accent.opacity(0.28), Theme.accent.opacity(0.02)]),
                        startPoint: CGPoint(x: 0, y: area.boundingRect.minY), endPoint: CGPoint(x: 0, y: size.height)
                    ))
                    ctx.stroke(down, with: .color(active ? Theme.accent : Theme.strokeStrong), lineWidth: ui(1.6))
                    ctx.stroke(curve(\.up), with: .color(active ? Theme.amberFill : Theme.strokeStrong), lineWidth: ui(1.4))
                }
                .padding(.vertical, -margin)
            }
        }
    }
}

/// 单调三次曲线：经过每个点，尖峰两侧不会冲过头。
private func monotoneCurve(_ pts: [CGPoint]) -> Path {
    var p = Path()
    guard pts.count > 1 else { return p }
    let slopes = zip(pts, pts.dropFirst()).map { a, b in (b.y - a.y) / max(b.x - a.x, 0.001) }
    // 每个点的切线：两侧斜率的调和平均；一升一降的地方（峰、谷）取水平
    let tangents = pts.indices.map { i -> CGFloat in
        let a = slopes[max(i - 1, 0)], b = slopes[min(i, slopes.count - 1)]
        return a * b > 0 ? 2 * a * b / (a + b) : 0
    }
    p.move(to: pts[0])
    for i in slopes.indices {
        let a = pts[i], b = pts[i + 1], dx = (b.x - a.x) / 3
        p.addCurve(to: b, control1: CGPoint(x: a.x + dx, y: a.y + dx * tangents[i]), control2: CGPoint(x: b.x - dx, y: b.y - dx * tangents[i + 1]))
    }
    return p
}

/// 数据小格：图标 + 名称 + 数值。
private struct StatTile: View {
    let icon: IconName
    let tint: Color
    let soft: Color
    let label: String
    let parts: (String, String)

    var body: some View {
        HStack(spacing: Space.l) {
            Icon(icon, size: IconSize.m)
                .foregroundStyle(tint)
                .frame(width: ui(32), height: ui(32))
                .background(soft, in: Circle())
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(label).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
                HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
                    Text(parts.0)
                        .font(.system(size: FontSize.callout + ui(3), weight: .semibold).monospacedDigit())
                        .contentTransition(.numericText())
                    if !parts.1.isEmpty {
                        Text(parts.1).font(.system(size: FontSize.footnote, weight: .medium)).foregroundStyle(Theme.text3)
                    }
                }
                .lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, Space.l)
        .padding(.vertical, Space.m)
        .frame(maxWidth: .infinity)
        .background(Theme.inset.opacity(0.55), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }
}

// MARK: - 网站测试

private struct SiteTestCard: View {
    @Environment(AppModel.self) private var model
    @State private var adding = false
    @State private var newName = ""
    @State private var newURL = ""

    private let columns = [GridItem(.adaptive(minimum: ui(116)), spacing: Space.m)]

    var body: some View {
        Card(padding: Space.xl) {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: .bolt, title: L("home.site_test")) {
                    Button { model.testAllSites() } label: { Icon(.refresh, size: IconSize.m) }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.tag + ui(4)))
                        .help(L("home.site_test_all"))
                        .accessibilityLabel(L("home.site_test_all"))
                    Button { adding.toggle() } label: { Icon(.plus, size: IconSize.m) }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.tag + ui(4)))
                        .help(L("home.site_add"))
                        .accessibilityLabel(L("home.site_add"))
                        .popover(isPresented: $adding, arrowEdge: .bottom) { addForm }
                }
                if model.testSites.isEmpty {
                    Text(L("home.site_empty")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                } else {
                    LazyVGrid(columns: columns, alignment: .leading, spacing: Space.m) {
                        ForEach(model.testSites, id: \.self) { s in SiteTile(site: s) }
                    }
                }
                Spacer(minLength: 0)
                Text(model.connected ? L("home.site_hint_proxy") : L("home.site_hint_direct"))
                    .font(.system(size: FontSize.caption))
                    .foregroundStyle(Theme.text3)
            }
        }
    }

    private var addForm: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            Text(L("home.site_add")).font(.system(size: FontSize.body, weight: .semibold))
            FieldBox(height: ControlHeight.regular) { TextField(L("home.site_name"), text: $newName) }
            FieldBox(height: ControlHeight.regular) {
                TextField("https://example.com", text: $newURL).onSubmit(add)
            }
            HStack {
                Spacer()
                Button(L("common.cancel")) { adding = false }.buttonStyle(SecondaryButtonStyle())
                Button(L("common.add")) { add() }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(newURL.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(Space.l)
        .frame(width: ui(280))
    }

    private func add() {
        model.addTestSite(name: newName, url: newURL)
        newName = ""
        newURL = ""
        adding = false
    }
}

private struct SiteTile: View {
    @Environment(AppModel.self) private var model
    let site: TestSite
    @State private var hovering = false

    var body: some View {
        let r = model.siteResults[site.url]
        Button { model.testSite(site) } label: {
            VStack(spacing: Space.s) {
                SiteLogo(site: site)
                Text(site.name)
                    .font(.system(size: FontSize.footnote, weight: .medium))
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                result(r).frame(height: ControlHeight.tag)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, Space.l)
            .padding(.horizontal, Space.s)
            .background(hovering ? Theme.inset : Theme.inset.opacity(0.55), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .help(helpText(r))
        .onAppear { model.loadSiteIcon(site) }
        .contextMenu {
            Button(L("home.site_test_one")) { model.testSite(site) }
            Button(L("common.delete"), role: .destructive) { model.removeTestSite(site) }
        }
    }

    @ViewBuilder private func result(_ r: SiteResult?) -> some View {
        switch r {
        case .testing?: ProgressView().controlSize(.mini)
        case let .ok(ms)?: DelayBadge(ms: ms)
        case .failed?: Tag(text: L("home.site_failed"), tint: Theme.red, background: Theme.redSoft)
        case nil: Text(L("home.site_test_one")).font(.system(size: FontSize.caption, weight: .medium)).foregroundStyle(Theme.accentText)
        }
    }

    private func helpText(_ r: SiteResult?) -> String {
        if case let .failed(e)? = r { return "\(site.url)\n\(e)" }
        return site.url
    }
}

/// 网站图标：取到网站自己的图标就显示，否则用首字母。
private struct SiteLogo: View {
    @Environment(AppModel.self) private var model
    let site: TestSite

    var body: some View {
        Group {
            if let img = model.siteIcons[site.url] {
                Image(nsImage: img)
                    .resizable()
                    .interpolation(.high)
                    .aspectRatio(contentMode: .fit)
                    .frame(width: ui(22), height: ui(22))
                    .frame(width: ui(32), height: ui(32))
                    .background(Color.white, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(Theme.stroke))
            } else {
                Text(String(site.name.prefix(1)).uppercased())
                    .font(.system(size: FontSize.callout, weight: .bold, design: .rounded))
                    .foregroundStyle(Theme.accentText)
                    .frame(width: ui(32), height: ui(32))
                    .background(Theme.accentSoft, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            }
        }
        .animation(.easeOut(duration: 0.2), value: model.siteIcons[site.url] != nil)
    }
}

// MARK: - IP 信息

private struct IpInfoCard: View {
    @Environment(AppModel.self) private var model
    @State private var revealed = false

    /// 自动刷新间隔（仅在首页可见时）
    private let interval: Duration = .seconds(300)

    var body: some View {
        Card(padding: Space.xl) {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: .globe, title: L("home.ip_title")) {
                    if model.ipLoading {
                        ProgressView().controlSize(.small)
                    } else {
                        Button { model.refreshIpInfo() } label: { Icon(.refresh, size: IconSize.m) }
                            .buttonStyle(IconButtonStyle(size: ControlHeight.tag + ui(4)))
                            .help(L("home.ip_refresh"))
                            .accessibilityLabel(L("home.ip_refresh"))
                    }
                }
                if let i = model.ipInfo {
                    HStack(spacing: Space.m) {
                        if let f = NodeFlag.flag(countryCode: i.countryCode) { Text(f).font(.system(size: ui(22))) }
                        Text(i.country.isEmpty ? "—" : i.country).font(.system(size: FontSize.callout + ui(1), weight: .semibold)).lineLimit(1)
                        Spacer(minLength: 0)
                        Text(revealed ? i.ip : String(repeating: "•", count: 10))
                            .font(.system(size: FontSize.body, design: .monospaced))
                            .foregroundStyle(Theme.text2)
                            .textSelection(.enabled)
                            .lineLimit(1)
                        Button { revealed.toggle() } label: { Icon(revealed ? .eyeOff : .eye, size: IconSize.m) }
                            .buttonStyle(IconButtonStyle(size: ControlHeight.tag + ui(4)))
                            .help(revealed ? L("home.ip_hide") : L("home.ip_show"))
                            .accessibilityLabel(revealed ? L("home.ip_hide") : L("home.ip_show"))
                    }
                    Grid(alignment: .leading, horizontalSpacing: Space.l, verticalSpacing: Space.m) {
                        row(L("home.ip_asn"), i.asn)
                        row(L("home.ip_isp"), i.isp)
                        if i.org != i.isp { row(L("home.ip_org"), i.org) }
                        row(L("home.ip_location"), [i.city, i.region].filter { !$0.isEmpty }.reduce(into: [String]()) { if !$0.contains($1) { $0.append($1) } }.joined(separator: ", "))
                        row(L("home.ip_timezone"), i.timezone)
                    }
                    Spacer(minLength: 0)
                    MetaLine(items: [
                        L("home.ip_source", i.source),
                        model.ipUpdatedAt.map { L("home.ip_updated", Fmt.relative(Int64($0.timeIntervalSince1970))) } ?? "",
                    ])
                    .font(.system(size: FontSize.caption))
                } else if let e = model.ipError {
                    Text(e).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.red).fixedSize(horizontal: false, vertical: true)
                    Button(L("home.ip_retry")) { model.refreshIpInfo() }.buttonStyle(SecondaryButtonStyle())
                    Spacer(minLength: 0)
                } else {
                    Text(L("home.ip_loading")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    Spacer(minLength: 0)
                }
            }
        }
        // 连接状态变化时出口会变，立即刷新；之后每 5 分钟刷新一次（离开首页即停止）
        .task(id: model.connected) {
            while !Task.isCancelled {
                model.refreshIpInfo()
                try? await Task.sleep(for: interval)
            }
        }
    }

    private func row(_ label: String, _ value: String) -> some View {
        GridRow {
            Text(label).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            Text(value.isEmpty ? "—" : value)
                .font(.system(size: FontSize.body))
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
                .help(value)
        }
    }
}

// MARK: - 内核与系统

/// 两列信息表：左侧名称，右侧数值。
private struct InfoList: View {
    struct Item: Identifiable {
        /// 名称不变就是同一行；用随机值的话每次刷新都会整张重建，选中的文字也会丢
        var id: String { label }
        let label: String
        let value: AnyView
    }

    let items: [Item]

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(items.enumerated()), id: \.element.id) { i, item in
                if i > 0 { RowDivider(inset: 0) }
                HStack(spacing: Space.l) {
                    Text(item.label).font(.system(size: FontSize.body)).foregroundStyle(Theme.text3).lineLimit(1)
                    Spacer(minLength: Space.m)
                    item.value
                }
                .frame(minHeight: RowHeight.single)
            }
        }
    }
}

private func valueText(_ s: String, mono: Bool = false) -> AnyView {
    AnyView(
        Text(s)
            .font(.system(size: FontSize.body, weight: .medium, design: mono ? .monospaced : .default))
            .lineLimit(1)
            .truncationMode(.middle)
            .textSelection(.enabled)
    )
}

/// 运行时长每秒都变，单独成一个视图，免得整张卡片跟着重算。
private struct UptimeText: View {
    @Environment(AppModel.self) private var model

    var body: some View { valueText(model.connected ? Fmt.clock(model.uptime) : "—", mono: true) }
}

private struct CoreInfoCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let port = model.settings?.mixedPort ?? 7890
        Card(padding: Space.xl) {
            VStack(alignment: .leading, spacing: Space.m) {
                CardHeader(icon: .chip, title: L("home.core_title"))
                InfoList(items: [
                    .init(label: L("home.core_version"), value: valueText(coreVersion)),
                    .init(label: L("home.local_proxy"), value: valueText("127.0.0.1:\(port)", mono: true)),
                    .init(label: L("home.lan_proxy"), value: lanValue(port)),
                    .init(label: L("home.uptime"), value: AnyView(UptimeText())),
                    .init(label: L("home.rule_count"), value: valueText(ruleCount)),
                ])
            }
        }
    }

    private var coreVersion: String {
        guard let v = model.status?.coreVersion, !v.isEmpty else { return L("settings.core_idle") }
        return "mihomo \(v)"
    }

    private var ruleCount: String {
        let custom = model.customRules.rules.filter(\.enabled).count
        guard !model.rules.isEmpty else { return "—" }
        return custom > 0 ? L("home.rule_count_value", model.rules.count, custom) : "\(model.rules.count)"
    }

    /// 允许局域网连接时列出本机地址，供手机等设备填写；未开启时给出入口。
    private func lanValue(_ port: UInt16) -> AnyView {
        guard model.settings?.allowLan == true else {
            return AnyView(Button(L("home.lan_proxy_off")) { model.tab = .settings }.buttonStyle(LinkButtonStyle()))
        }
        guard !model.lanAddresses.isEmpty else { return valueText(L("home.lan_proxy_no_ip")) }
        return valueText(model.lanAddresses.map { "\($0):\(port)" }.joined(separator: ", "), mono: true)
    }
}

private struct SystemInfoCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Card(padding: Space.xl) {
            VStack(alignment: .leading, spacing: Space.m) {
                CardHeader(icon: .monitor, title: L("home.system_title"))
                InfoList(items: [
                    .init(label: L("home.os"), value: valueText(osVersion)),
                    .init(label: L("settings.launch_at_login"), value: AnyView(
                        Tag(text: model.launchAtLogin ? L("home.on") : L("home.off"),
                            tint: model.launchAtLogin ? Theme.mint : Theme.text2,
                            background: model.launchAtLogin ? Theme.mintSoft : Theme.inset)
                    )),
                    .init(label: L("home.takeover"), value: valueText(takeName)),
                    .init(label: L("lan.section"), value: valueText(lanSync)),
                    .init(label: L("home.app_version"), value: valueText(appVersion)),
                ])
            }
        }
        .onAppear { if model.lanInfo == nil { model.refreshLan() } }
    }

    private var osVersion: String {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return "macOS \(v.majorVersion).\(v.minorVersion)" + (v.patchVersion > 0 ? ".\(v.patchVersion)" : "")
    }

    private var takeName: String {
        switch model.takeOver {
        case .systemProxy: L("take.system")
        case .tun: L("take.tun")
        case .portOnly: L("take.port")
        }
    }

    private var lanSync: String {
        guard let i = model.lanInfo, i.enabled else { return L("home.off") }
        let paired = i.devices.filter(\.paired).count
        return paired > 0 ? L("home.lan_sync_paired", paired) : L("home.on")
    }

    private var appVersion: String {
        let v = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "—"
        let b = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String
        return b.map { "\(v) (\($0))" } ?? v
    }
}
