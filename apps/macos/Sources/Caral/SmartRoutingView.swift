import CaralCore
import SwiftUI

/// 节点页的「智能选路」标签：总开关、当前节点（选节点方式、范围、时间线、测速与结果）与参数，都在这里管理。
struct SmartRoutingView: View {
    @Environment(AppModel.self) private var model
    /// 测速结果是否展开完整对比（README 截图时直接展开）
    @State private var showCompare = AppModel.shared.frozen

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            masterSwitch
            current
            if model.smart.enabled { SwitchEventsCard() }
            options
        }
    }

    // MARK: - 总开关

    private var masterSwitch: some View {
        panel {
            VStack(spacing: 0) {
                ToggleRow(
                    icon: .route,
                    title: L("smart.title"),
                    hint: model.smart.enabled ? L("smart.on_hint") : L("smart.off_hint"),
                    isOn: Binding(get: { model.smart.enabled }, set: { on in model.saveSmart { $0.enabled = on } })
                )
                if model.smart.enabled {
                    RowDivider()
                    ToggleRow(icon: .bolt, title: L("smart.auto_best"), hint: L("smart.auto_best_hint"), isOn: Binding(
                        get: { model.smart.autoBest }, set: { on in model.saveSmart { $0.autoBest = on } }
                    ))
                    if model.smart.autoBest {
                        RowDivider()
                        ToggleRow(icon: .wifi, title: L("smart.remember"), hint: L("smart.remember_hint"), isOn: Binding(
                            get: { model.smart.remember }, set: { on in model.saveSmart { $0.remember = on } }
                        ))
                        if model.smart.remember, model.smartStatus.networks > 0 {
                            HStack(spacing: Space.l) {
                                Text(L("smart.remembered", model.smartStatus.networks)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
                                Button(L("smart.clear")) { model.clearNetworkMemory() }.buttonStyle(LinkButtonStyle())
                                Spacer()
                            }
                            .padding(.leading, Space.xl + ControlHeight.regular + Space.l)
                            .padding(.bottom, Space.l)
                        }
                    }
                    RowDivider()
                    ToggleRow(icon: .shieldCheck, title: L("smart.failover"), hint: L("smart.failover_hint"), isOn: Binding(
                        get: { model.smart.failover }, set: { on in model.saveSmart { $0.failover = on } }
                    ))
                    RowDivider()
                    ToggleRow(icon: .link, title: L("smart.keep_idle"), hint: L("smart.keep_idle_hint"), isOn: Binding(
                        get: { model.smart.keepIdle }, set: { on in model.saveSmart { $0.keepIdle = on } }
                    ))
                    RowDivider()
                    ToggleRow(icon: .gauge, title: L("smart.slow_direct"), hint: L("smart.slow_direct_hint"), isOn: Binding(
                        get: { model.smart.slowDirect }, set: { on in model.saveSmart { $0.slowDirect = on } }
                    ))
                    if model.smart.slowDirect { SlowSites() }
                    RowDivider()
                    ToggleRow(icon: .layers, title: L("smart.parallel"), hint: L("smart.parallel_hint"), isOn: Binding(
                        get: { model.smart.parallel }, set: { on in model.saveSmart { $0.parallel = on } }
                    ))
                    if model.smart.parallel { ParallelSites() }
                }
            }
            .disabled(model.savingSmart)
        }
    }

    // MARK: - 当前节点

    /// 一张卡片：当前节点、选节点方式（自动 / 固定）、范围、24 小时时间线，以及在同一范围里测速与结果。
    private var current: some View {
        let leaf = model.leafGroup(model.currentGroup)
        let policy = model.smartGroup(model.currentGroup)
        return Card {
            VStack(alignment: .leading, spacing: Space.l) {
                HStack(spacing: Space.m) {
                    if let now = leaf?.now, !now.isEmpty {
                        FlagView(name: now)
                        Text(NodeFlag.displayName(now))
                            .font(.system(size: FontSize.callout, weight: .semibold))
                            .foregroundStyle(Theme.text)
                            .lineLimit(1)
                    } else {
                        Text(L("smart.current")).font(.system(size: FontSize.callout)).foregroundStyle(Theme.text3)
                    }
                    SmartTag(policy: policy)
                    Spacer(minLength: Space.l)
                    if model.selectableGroups.count > 1 { groupMenu }
                }
                if model.smart.enabled, let leaf, let policy {
                    modeRow(leaf, policy)
                    if leaf.regions.count > 1 { rangeRow(leaf, policy) }
                }
                if model.smart.enabled {
                    divider
                    SmartTimeline()
                    divider
                    tester(leaf, policy)
                }
            }
        }
    }

    private var divider: some View {
        Rectangle().fill(Theme.stroke).frame(height: 1)
    }

    private func fieldLabel(_ text: String) -> some View {
        Text(text)
            .font(.system(size: FontSize.footnote, weight: .medium))
            .foregroundStyle(Theme.text3)
            .lineLimit(1)
            .frame(width: ui(76), alignment: .leading)
    }

    /// 这个分组是否由自动选路管理（全局「自动优选」关闭时一律算固定）
    private func isAuto(_ policy: SmartGroupInfo?) -> Bool {
        model.autoBest && policy?.pinned == false
    }

    /// 选节点方式：自动 / 固定。全局「自动优选」关闭时锁在固定。
    private func modeRow(_ leaf: ProxyGroup, _ policy: SmartGroupInfo) -> some View {
        let auto = isAuto(policy)
        let hint = !model.autoBest ? "smart.mode_locked_hint" : auto ? "smart.mode_auto_hint" : "smart.mode_fixed_hint"
        return HStack(spacing: Space.l) {
            fieldLabel(L("smart.mode"))
            Segmented(
                items: [.init(value: false, title: L("smart.mode_auto")), .init(value: true, title: L("smart.mode_fixed"))],
                selection: !auto,
                compact: true
            ) { pinned in
                model.setGroupPolicy(leaf.name, pinned: pinned, region: policy.region)
            }
            .fixedSize()
            .disabled(!model.autoBest || model.findingFastest)
            .opacity(model.autoBest ? 1 : 0.55)
            Text(L(hint))
                .font(.system(size: FontSize.footnote))
                .foregroundStyle(Theme.text3)
                .lineLimit(2)
            Spacer(minLength: 0)
        }
    }

    /// 范围：自动选路在这里选，测速也在这里测。指定的国家在这个分组里没有时，按当前地区算。
    private func region(_ leaf: ProxyGroup?, _ policy: SmartGroupInfo?) -> String {
        guard let leaf, let r = policy?.region else { return "" }
        return r == "*" || leaf.regions.contains { $0.code == r } ? r : ""
    }

    private func rangeRow(_ leaf: ProxyGroup, _ policy: SmartGroupInfo) -> some View {
        HStack(spacing: Space.l) {
            fieldLabel(L(isAuto(policy) ? "smart.range" : "smart.range_test"))
            RegionChips(leading: [("", L("region.current")), ("*", L("region.all"))], regions: leaf.regions, selected: region(leaf, policy)) {
                model.setGroupPolicy(leaf.name, pinned: policy.pinned, region: $0)
            }
        }
        .disabled(model.findingFastest)
    }

    // MARK: - 测速

    /// 测速按钮、进度，以及这个分组最近一次的结果。
    @ViewBuilder
    private func tester(_ leaf: ProxyGroup?, _ policy: SmartGroupInfo?) -> some View {
        let auto = isAuto(policy)
        let report = model.speedReports.first.flatMap { r in
            r.group == leaf?.name || r.group == model.currentGroup?.name ? r : nil
        }
        if model.findingFastest {
            progress
        } else {
            VStack(alignment: .leading, spacing: Space.l) {
                HStack(spacing: Space.l) {
                    let title = L(report != nil ? "smart.test_again" : auto ? "smart.test_now" : "smart.find")
                    let label = IconLabel(icon: .gauge, text: title)
                    let find = { if let g = model.currentGroup { model.findFastest(group: g.name, region: region(leaf, policy)) } }
                    Group {
                        if auto {
                            Button(action: find) { label }.buttonStyle(SecondaryButtonStyle())
                        } else {
                            Button(action: find) { label }.buttonStyle(PrimaryButtonStyle())
                        }
                    }
                    .disabled(model.currentGroup == nil || model.savingSmart)
                    Text(L("smart.test_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(2)
                    Spacer(minLength: 0)
                }
                if let report {
                    SpeedResult(report: report, auto: auto, now: leaf?.now, expanded: $showCompare)
                }
            }
        }
    }

    private var groupMenu: some View {
        Menu {
            ForEach(model.selectableGroups, id: \.name) { g in
                Button(g.name) { model.selectedGroup = g.name }
            }
        } label: {
            Text("\(L("smart.group_label")) · \(model.currentGroup?.name ?? "")").lineLimit(1)
        }
        .menuStyle(.button)
        .fixedSize()
        .disabled(model.findingFastest)
        .help(L("smart.group"))
        .accessibilityLabel(L("smart.group"))
    }

    private var progress: some View {
        let p = model.speedProgress
        let text = switch p?.stage {
        case .screening?: L("smart.screening", p?.done ?? 0, p?.total ?? 0)
        case .downloading?: L("smart.downloading", (p?.done ?? 0) + 1, p?.total ?? 0, NodeFlag.displayName(p?.node ?? ""))
        default: L("nodes.testing")
        }
        let frac = p.map { $0.total == 0 ? 0 : Double($0.done) / Double($0.total) } ?? 0
        return VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.l) {
                Button(L("common.cancel")) { model.cancelFindFastest() }.buttonStyle(SecondaryButtonStyle())
                Text(text).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).lineLimit(1)
                Spacer(minLength: 0)
            }
            SpeedBar(fraction: frac)
        }
    }

    // MARK: - 参数

    private var options: some View {
        panel { SpeedUrlRow() }
    }

    private func panel(@ViewBuilder _ content: () -> some View) -> some View {
        content()
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }
}

/// 测速地址：回车保存，留空恢复默认。
private struct SpeedUrlRow: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.l) {
                IconTile(icon: .link)
                VStack(alignment: .leading, spacing: Space.xxs) {
                    Text(L("smart.speed_url")).font(.system(size: FontSize.body, weight: .medium)).foregroundStyle(Theme.text)
                    Text(L("smart.speed_url_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                }
                Spacer()
            }
            HStack(spacing: Space.m) {
                FieldBox {
                    TextField("https://", text: $url)
                        .font(.system(size: FontSize.footnote, design: .monospaced))
                        .onSubmit(save)
                }
                Button(L("common.save"), action: save)
                    .buttonStyle(SecondaryButtonStyle())
                    .disabled(url == model.smart.speedUrl || model.savingSmart)
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
        .onChange(of: model.smart.speedUrl, initial: true) { url = model.smart.speedUrl }
    }

    private func save() { model.saveSmart { $0.speedUrl = url } }
}

/// 测速结果：先给一句结论和一个按钮，完整对比默认收起。
private struct SpeedResult: View {
    @Environment(AppModel.self) private var model
    let report: SpeedReportInfo
    /// 分组由自动选路管理：按钮是「换过去」，否则是「固定到它」
    let auto: Bool
    /// 分组正在用的节点
    let now: String?
    @Binding var expanded: Bool

    private struct Verdict {
        let title: String
        var note: String?
        /// 不用换：显示对勾、不给按钮
        var ok = false
    }

    var body: some View {
        let v = verdict
        let best = report.nodes.first
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.l) {
                if v.ok {
                    Icon(.check, size: IconSize.s)
                        .foregroundStyle(Theme.mint)
                        .frame(width: ui(20), height: ui(20))
                        .background(Theme.mintSoft, in: Circle())
                }
                VStack(alignment: .leading, spacing: Space.xxs) {
                    Text(v.title).font(.system(size: FontSize.callout, weight: .semibold)).foregroundStyle(Theme.text).lineLimit(2)
                    if let note = v.note {
                        Text(note).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(2)
                    }
                }
                Spacer(minLength: Space.l)
                if !v.ok, let best {
                    Button(L(auto ? "smart.switch_to" : "smart.pin_to")) { model.useFastest(group: report.group, node: best.name) }
                        .buttonStyle(PrimaryButtonStyle())
                }
            }
            HStack(spacing: Space.l) {
                Text(meta).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3).lineLimit(1)
                Spacer(minLength: Space.l)
                Button(L(expanded ? "smart.hide_compare" : "smart.show_compare")) { expanded.toggle() }
                    .buttonStyle(LinkButtonStyle())
            }
            if expanded {
                let fastest = best?.speed ?? 0
                VStack(spacing: Space.xs) {
                    ForEach(report.nodes, id: \.name) { n in
                        row(n, best: fastest, inUse: n.name == now)
                    }
                }
            }
        }
        .padding(.horizontal, Space.l + Space.xxs)
        .padding(.vertical, Space.l)
        .background(Theme.inset, in: RoundedRectangle(cornerRadius: ui(10), style: .continuous))
    }

    private var verdict: Verdict {
        guard let best = report.nodes.first else { return Verdict(title: "", ok: true) }
        let name = NodeFlag.displayName(best.name)
        if best.name == now { return Verdict(title: L("smart.verdict_in_use", name), ok: true) }
        // 当前节点下完时还在提速，没有拖后腿：数字上的差别多半来自连接的新旧
        if report.nodes.contains(where: { $0.current && $0.atLeast }) {
            return Verdict(title: L("smart.verdict_fine"), note: L("smart.verdict_fine_rising"), ok: true)
        }
        let note = L(auto ? "smart.switch_note" : "smart.pin_note")
        guard let gain = report.gain else { return Verdict(title: L("smart.verdict_best", name), note: note) }
        if gain.isInfinite { return Verdict(title: L("smart.verdict_current_down", name), note: note) }
        let percent = Int((gain * 100).rounded())
        // 差距在波动范围内，不值得换
        if gain < 0.15 { return Verdict(title: L("smart.verdict_fine"), note: L("smart.verdict_fine_note", name, percent), ok: true) }
        return Verdict(title: L("smart.verdict_faster", name, percent), note: note)
    }

    private var meta: String {
        let tested = report.nodes.filter { $0.delayMs != nil }.count
        let warning = report.unstable ? L("smart.unstable") + " " : ""
        return warning + L("smart.result_meta", report.screened, tested, Fmt.bytes(report.bytes), Fmt.relative(report.testedAt))
    }

    private func row(_ n: SpeedNodeInfo, best: UInt64, inUse: Bool) -> some View {
        HStack(spacing: Space.l) {
            FlagView(name: n.name)
            Text(NodeFlag.displayName(n.name))
                .font(.system(size: FontSize.body, weight: inUse ? .semibold : .regular))
                .foregroundStyle(Theme.text)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            DelayBadge(ms: n.delayMs ?? 0).frame(width: ui(72), alignment: .trailing)
            SpeedBar(fraction: best > 0 ? Double(n.speed ?? 0) / Double(best) : 0).frame(width: ui(150))
            Text(n.speed.map { (n.atLeast ? "≥ " : "") + Fmt.speed($0) } ?? L("smart.failed"))
                .font(Theme.mono)
                .foregroundStyle(n.speed == nil ? Theme.red : Theme.text)
                .frame(width: ui(98), alignment: .trailing)
            Group {
                if inUse {
                    Tag(text: L("smart.in_use"), tint: Theme.accentText, background: Theme.accentSoft)
                } else {
                    Button(L(auto ? "smart.switch_to" : "smart.pin_to")) { model.useFastest(group: report.group, node: n.name) }
                        .buttonStyle(LinkButtonStyle())
                        .disabled(n.speed == nil)
                        .opacity(n.speed == nil ? 0.4 : 1)
                }
            }
            .frame(width: ui(72), alignment: .trailing)
        }
        .frame(height: RowHeight.compact)
    }
}

extension SpeedReportInfo {
    /// 最快节点比测速时正在用的节点快多少（0.3 = 快 30%）。没有正在用的节点时为 nil；它连不上时为无穷大。
    var gain: Double? {
        guard let cur = nodes.first(where: \.current), let best = nodes.first?.speed else { return nil }
        guard let s = cur.speed, s > 0 else { return .infinity }
        return Double(best) / Double(s) - 1
    }
}

/// 速度条 / 进度条。
private struct SpeedBar: View {
    let fraction: Double

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.inset)
                Capsule().fill(Theme.accent).frame(width: geo.size.width * min(max(fraction, 0), 1))
            }
        }
        .frame(height: ui(6))
        .animation(.easeOut(duration: 0.25), value: fraction)
        .accessibilityHidden(true)
    }
}

/// 走直连却很慢的网站：只列出来，要不要改走代理由用户决定。
private struct SlowSites: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let sites = model.smartStatus.slowSites
        VStack(alignment: .leading, spacing: Space.m) {
            if sites.isEmpty {
                Text(L("smart.slow_empty")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }
            ForEach(sites, id: \.domain) { s in
                HStack(spacing: Space.m) {
                    VStack(alignment: .leading, spacing: Space.xxs) {
                        Text(s.domain).font(.system(size: FontSize.body)).foregroundStyle(Theme.text).lineLimit(1).truncationMode(.middle)
                        Text(detail(s)).font(.system(size: FontSize.footnote)).foregroundStyle(s.switched ? Theme.accentText : Theme.text3).lineLimit(1)
                    }
                    Spacer(minLength: Space.m)
                    if s.switched {
                        Button(L("smart.slow_back")) { model.setDomainRoute(s.domain, app: "", route: nil) }.buttonStyle(LinkButtonStyle())
                    } else {
                        Button(L("smart.slow_switch")) { model.setDomainRoute(s.domain, app: "", route: .main) }.buttonStyle(SecondaryButtonStyle(compact: true))
                    }
                    Button { model.ignoreSlowSite(s.domain) } label: { Icon(.close, size: IconSize.s) }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.tag))
                        .help(L("smart.slow_ignore"))
                        .accessibilityLabel(L("smart.slow_ignore"))
                }
                .padding(.horizontal, Space.l)
                .padding(.vertical, Space.m)
                .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            }
            if !sites.isEmpty {
                Text(L("smart.slow_note")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }
        }
        .padding(.leading, Space.xl + ControlHeight.regular + Space.l)
        .padding(.trailing, Space.xl)
        .padding(.bottom, Space.l)
        .disabled(model.savingRouting)
    }

    private func detail(_ s: SlowSiteInfo) -> String {
        if let p = s.proxied { return L("smart.slow_compare", Fmt.speed(s.direct), Fmt.speed(p)) }
        return s.switched ? L("smart.slow_switched") : L("smart.slow_speed", Fmt.speed(s.direct), Fmt.relative(s.at))
    }
}

/// 多节点并行用于哪些网站。
private struct ParallelSites: View {
    @Environment(AppModel.self) private var model
    @State private var text = ""
    /// 可能用得上的下载网站，点一下添加
    private static let suggested = ["githubusercontent.com", "dl.google.com", "gvt1.com", "steamcontent.com", "hf.co"]

    var body: some View {
        let sites = model.smart.parallelSites
        let more = Self.suggested.filter { !sites.contains($0) }
        VStack(alignment: .leading, spacing: Space.m) {
            Text(L("smart.parallel_sites")).font(.system(size: FontSize.footnote, weight: .medium)).foregroundStyle(Theme.text3)
            if sites.isEmpty {
                Text(L("smart.parallel_empty")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }
            ForEach(sites, id: \.self) { s in
                HStack {
                    Text(s).font(.system(size: FontSize.body)).foregroundStyle(Theme.text).lineLimit(1)
                    Spacer()
                    Button { model.saveSmart { $0.parallelSites.removeAll { $0 == s } } } label: { Icon(.close, size: IconSize.s) }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.tag))
                        .help(L("common.delete"))
                        .accessibilityLabel(L("common.delete"))
                }
                .padding(.horizontal, Space.l)
                .frame(height: ControlHeight.regular)
                .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            }
            HStack(spacing: Space.m) {
                FieldBox { TextField(L("smart.parallel_placeholder"), text: $text).onSubmit { add(text) } }
                Button(L("common.add")) { add(text) }
                    .buttonStyle(SecondaryButtonStyle())
                    .disabled(text.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if !more.isEmpty {
                HStack(spacing: Space.m) {
                    Text(L("smart.parallel_suggest")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: Space.s) {
                            ForEach(more, id: \.self) { s in FilterChip(text: "+ \(s)", selected: false) { add(s) } }
                        }
                        .padding(.vertical, Space.xxs)
                    }
                }
            }
            if !model.smartStatus.parallel.isEmpty {
                Text(L("smart.parallel_nodes", model.smartStatus.parallel.map(NodeFlag.displayName).joined(separator: " · ")))
                    .font(.system(size: FontSize.footnote))
                    .foregroundStyle(Theme.accentText)
            }
        }
        .padding(.leading, Space.xl + ControlHeight.regular + Space.l)
        .padding(.trailing, Space.xl)
        .padding(.bottom, Space.l)
        .onChange(of: sites) { text = "" }
    }

    private func add(_ site: String) {
        let s = site.trimmingCharacters(in: .whitespaces)
        if !s.isEmpty { model.saveSmart { $0.parallelSites.append(s) } }
    }
}

/// 「自动 / 已固定 / 临时使用」角标。
struct SmartTag: View {
    @Environment(AppModel.self) private var model
    let policy: SmartGroupInfo?

    var body: some View {
        if let policy, model.smart.enabled {
            if policy.temporary, policy.pinned || !model.smart.autoBest {
                Tag(text: L("smart.tag_temporary"), tint: Theme.amber, background: Theme.amberSoft)
            } else if model.autoBest {
                if policy.pinned {
                    Tag(text: L("smart.tag_pinned"))
                } else {
                    Tag(text: L("smart.tag_auto"), tint: Theme.accentText, background: Theme.accentSoft)
                }
            }
        }
    }
}

/// 最近 24 小时主分组用过的节点：深浅区分相邻的节点，故障或变慢时换上的用琥珀色；悬停显示节点与时间。
private struct SmartTimeline: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let st = model.smartStatus
        VStack(alignment: .leading, spacing: Space.s) {
            HStack {
                Text(L("smart.timeline")).foregroundStyle(Theme.text2)
                Spacer()
                if !st.timeline.isEmpty {
                    Text(st.rescued > 0 ? L("smart.rescued", st.rescued) : L("smart.rescued_none")).foregroundStyle(Theme.text3)
                }
            }
            .font(.system(size: FontSize.footnote))
            if st.timeline.isEmpty {
                Text(L("smart.timeline_empty")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            } else {
                bar(st.timeline)
                HStack(spacing: Space.s) {
                    Text("-24h")
                    Spacer()
                    if st.timeline.contains(where: \.rescued) {
                        RoundedRectangle(cornerRadius: 1).fill(Theme.amberFill).frame(width: ui(8), height: ui(8))
                        Text(L("smart.timeline_rescued"))
                        Spacer()
                    }
                    Text(L("smart.timeline_now"))
                }
                .font(.system(size: FontSize.caption))
                .foregroundStyle(Theme.text3)
            }
        }
    }

    private func bar(_ segments: [TimelineSegmentInfo]) -> some View {
        let now = Date().timeIntervalSince1970
        let from = now - 86400
        var order: [String: Int] = [:]
        for s in segments where order[s.node] == nil { order[s.node] = order.count }
        return GeometryReader { geo in
            ZStack(alignment: .leading) {
                Theme.inset
                ForEach(Array(segments.enumerated()), id: \.offset) { i, s in
                    let end = i == segments.count - 1 && model.connected ? now : Double(s.end)
                    let w = max(ui(2), geo.size.width * (end - Double(s.start)) / 86400)
                    let x = min(geo.size.width * max(0, Double(s.start) - from) / 86400, geo.size.width - w)
                    Rectangle()
                        .fill(s.rescued ? Theme.amberFill : Theme.accent.opacity((order[s.node] ?? 0).isMultiple(of: 2) ? 1 : 0.5))
                        .frame(width: w)
                        .offset(x: x)
                        .help("\(NodeFlag.displayName(s.node))  \(Self.clock(s.start)) – \(Self.clock(Int64(end)))")
                }
            }
        }
        .frame(height: ui(18))
        .clipShape(RoundedRectangle(cornerRadius: Radius.check, style: .continuous))
    }

    private static func clock(_ unix: Int64) -> String {
        Date(timeIntervalSince1970: Double(unix)).formatted(date: .omitted, time: .shortened)
    }
}

/// 自动切换的记录。
private struct SwitchEventsCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Card {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: .clock, title: L("smart.events")) {
                    if !model.smartStatus.events.isEmpty {
                        Button(L("smart.clear")) { model.clearSmartLog() }.buttonStyle(LinkButtonStyle())
                    }
                }
                if model.smartStatus.events.isEmpty {
                    Text(L("smart.events_empty")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                }
                ForEach(Array(model.smartStatus.events.prefix(20).enumerated()), id: \.offset) { _, e in row(e) }
            }
        }
    }

    private func row(_ e: SwitchEventInfo) -> some View {
        let (icon, tint, reason): (IconName, Color, String) = switch e.reason {
        case .failed: (.bolt, Theme.amber, "smart.reason_failed")
        case .slow: (.bolt, Theme.amber, "smart.reason_slow")
        case .faster: (.route, Theme.accentText, "smart.reason_faster")
        case .recovered: (.checkCircle, Theme.mint, "smart.reason_recovered")
        case .remembered: (.wifi, Theme.accentText, "smart.reason_remembered")
        case .region: (.route, Theme.accentText, "smart.reason_region")
        case .manual: (.route, Theme.accentText, "smart.reason_manual")
        }
        return HStack(spacing: Space.l) {
            Icon(icon, size: IconSize.m).foregroundStyle(tint)
            Text("\(NodeFlag.displayName(e.fromNode)) → \(NodeFlag.displayName(e.toNode))")
                .font(.system(size: FontSize.body))
                .foregroundStyle(Theme.text)
                .lineLimit(1)
            Spacer(minLength: Space.l)
            Text("\(L(reason)) · \(e.group) · \(Fmt.relative(e.at))")
                .font(.system(size: FontSize.footnote))
                .foregroundStyle(Theme.text3)
                .lineLimit(1)
        }
    }
}
