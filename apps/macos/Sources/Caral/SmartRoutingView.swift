import CaralCore
import SwiftUI

/// 节点页的「智能选路」标签：总开关、找最快节点、候选对比与参数，都在这里管理。
struct SmartRoutingView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            masterSwitch
            current
            finder
            if let r = model.speedReports.first { SpeedResultCard(report: r) }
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

    /// 选分组、自动或固定、自动选择的范围，以及 24 小时时间线。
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
                if model.autoBest, let leaf, let policy, !leaf.regions.isEmpty {
                    HStack(spacing: Space.l) {
                        VStack(alignment: .leading, spacing: Space.xxs) {
                            Text(L("smart.group_auto")).font(.system(size: FontSize.body, weight: .medium)).foregroundStyle(Theme.text)
                            Text(L("smart.group_auto_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                        }
                        Spacer()
                        Toggle(L("smart.group_auto"), isOn: Binding(
                            get: { !policy.pinned }, set: { model.setGroupPolicy(leaf.name, pinned: !$0, region: policy.region) }
                        ))
                        .labelsHidden().toggleStyle(.switch).tint(Theme.accent).pointer()
                    }
                    if !policy.pinned, leaf.regions.count > 1 {
                        HStack(spacing: Space.l) {
                            Text(L("smart.auto_range")).font(.system(size: FontSize.footnote, weight: .medium)).foregroundStyle(Theme.text3)
                            RegionChips(leading: [("", L("region.current")), ("*", L("region.all"))], regions: leaf.regions, selected: policy.region) {
                                model.setGroupPolicy(leaf.name, pinned: false, region: $0)
                            }
                        }
                    }
                }
                if model.smart.enabled {
                    Rectangle().fill(Theme.stroke).frame(height: 1)
                    SmartTimeline()
                }
            }
        }
    }

    // MARK: - 找最快节点

    /// 找最快节点可选的地区
    private var regions: [RegionCount] { model.leafGroup(model.currentGroup)?.regions ?? [] }

    /// 比较范围；指定的国家在这个分组里没有时，回到当前地区。
    private var region: String {
        model.smartRegion == "*" || regions.contains { $0.code == model.smartRegion } ? model.smartRegion : ""
    }

    private var finder: some View {
        Card {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: .gauge, title: L("smart.find_title"))
                HStack(spacing: Space.l) {
                    Text(L("smart.find_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    Spacer(minLength: Space.l)
                    if model.findingFastest {
                        Button(L("common.cancel")) { model.cancelFindFastest() }.buttonStyle(SecondaryButtonStyle())
                    } else {
                        Button { if let g = model.currentGroup { model.findFastest(group: g.name, region: region) } } label: {
                            IconLabel(icon: .gauge, text: L("smart.find"))
                        }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(model.currentGroup == nil || model.savingSmart)
                    }
                }
                if regions.count > 1 {
                    HStack(spacing: Space.l) {
                        Text(L("smart.region")).font(.system(size: FontSize.footnote, weight: .medium)).foregroundStyle(Theme.text3)
                        RegionChips(leading: [("", L("region.current")), ("*", L("region.all"))], regions: regions, selected: region) { model.smartRegion = $0 }
                    }
                    .disabled(model.findingFastest)
                }
                if model.findingFastest { progress }
            }
        }
    }

    private var groupMenu: some View {
        Menu {
            ForEach(model.selectableGroups, id: \.name) { g in
                Button(g.name) { model.selectedGroup = g.name }
            }
        } label: {
            Text(model.currentGroup?.name ?? "").lineLimit(1)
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
        return VStack(alignment: .leading, spacing: Space.s) {
            SpeedBar(fraction: frac)
            Text(text).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).lineLimit(1)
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

/// 最近一次测速的候选对比。
private struct SpeedResultCard: View {
    @Environment(AppModel.self) private var model
    let report: SpeedReportInfo

    var body: some View {
        let best = report.nodes.first?.speed ?? 0
        let now = model.groups.first { $0.name == report.group }?.now
        Card {
            VStack(alignment: .leading, spacing: Space.l) {
                CardHeader(icon: .activity, title: L("smart.result_title")) {
                    Text(([report.group] + (report.region.isEmpty ? [] : [regionName(report.region)]) + [Fmt.relative(report.testedAt)]).joined(separator: " · "))
                        .font(.system(size: FontSize.footnote))
                        .foregroundStyle(Theme.text3)
                        .lineLimit(1)
                }
                Text(report.verdict).font(.system(size: FontSize.callout, weight: .semibold)).foregroundStyle(Theme.text)
                VStack(spacing: Space.xs) {
                    ForEach(report.nodes, id: \.name) { n in
                        row(n, best: best, inUse: n.name == now)
                    }
                }
                Text(footnote).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }
        }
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
            Text(n.speed.map(Fmt.speed) ?? L("smart.failed"))
                .font(Theme.mono)
                .foregroundStyle(n.speed == nil ? Theme.red : Theme.text)
                .frame(width: ui(84), alignment: .trailing)
            Group {
                if inUse {
                    Tag(text: L("smart.in_use"), tint: Theme.accentText, background: Theme.accentSoft)
                } else {
                    Button(L("smart.use")) { model.useFastest(group: report.group, node: n.name) }
                        .buttonStyle(LinkButtonStyle())
                        .disabled(n.speed == nil)
                        .opacity(n.speed == nil ? 0.4 : 1)
                }
            }
            .frame(width: ui(64), alignment: .trailing)
        }
        .frame(height: RowHeight.compact)
    }

    private var footnote: String {
        let faster = model.speedReports.filter { ($0.gain ?? 0) >= 0.3 }.count
        let warning = report.unstable ? L("smart.unstable") + " " : ""
        return warning + L("smart.result_note", report.screened, Fmt.bytes(report.bytes)) + " " + L("smart.history", model.speedReports.count, faster)
    }
}

extension SpeedReportInfo {
    /// 最快节点比测速时正在用的节点快多少（0.3 = 快 30%）。没有正在用的节点时为 nil；它连不上时为无穷大。
    var gain: Double? {
        guard let cur = nodes.first(where: \.current), let best = nodes.first?.speed else { return nil }
        guard let s = cur.speed, s > 0 else { return .infinity }
        return Double(best) / Double(s) - 1
    }

    @MainActor var verdict: String {
        let name = NodeFlag.displayName(nodes.first?.name ?? "")
        guard let gain else { return L("smart.verdict_best", name) }
        if gain.isInfinite { return L("smart.verdict_current_down", name) }
        // 差距在波动范围内，不值得换
        if gain < 0.15 { return L("smart.verdict_fine") }
        return L("smart.verdict_faster", name, Int((gain * 100).rounded()))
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
