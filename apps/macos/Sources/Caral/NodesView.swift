import CaralCore
import SwiftUI

struct NodesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var sortByDelay = false
    /// 按延迟排序时的名次快照。只在切到延迟排序、换策略组、全部测速结束、节点列表变化时重排；
    /// 单节点测速只更新数值不挪位置，免得刚点的那一行跳走找不到。
    @State private var delayRank: [String: Int] = [:]
    /// 布局与网格卡片大小，记住用户的选择
    @AppStorage("nodes.layout") private var layout = Layout.list
    @AppStorage("nodes.gridSize") private var gridSize = 220.0

    enum Layout: String { case list, grid }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            PageHeader(title: L("nodes.title"), subtitle: model.nodesPane == .smart ? L("smart.subtitle") : subtitle) {
                Segmented(
                    items: [
                        .init(value: AppModel.NodesPane.list, title: L("nodes.pane_list"), icon: .listRows),
                        .init(value: .smart, title: L("smart.title"), icon: .route),
                    ],
                    selection: model.nodesPane
                ) { model.nodesPane = $0 }
                .fixedSize()
                if model.nodesPane == .list { testAllButton }
            }
            .padding(.bottom, Space.s)

            if model.nodesPane == .smart { SmartRoutingView() } else { nodeList }
        }
        .onChange(of: sortByDelay, initial: true) { rerankByDelay() }
        .onChange(of: model.currentGroup?.name) { rerankByDelay() }
        .onChange(of: model.currentGroup?.nodes.map(\.name)) { rerankByDelay() }
        .onChange(of: model.testing) { _, testing in
            if !testing { rerankByDelay() }
        }
    }

    private var testAllButton: some View {
        Button {
            model.testCurrentGroup()
        } label: {
            HStack(spacing: Space.s) {
                if model.testing {
                    ProgressView().controlSize(.small).tint(Theme.onPrimary)
                } else {
                    Icon(.gauge, size: IconSize.m, weight: IconWeight.bold)
                }
                Text(model.testing ? L("nodes.testing") : L("nodes.test_all"))
            }
        }
        .buttonStyle(PrimaryButtonStyle())
        .disabled(model.testing)
    }

    @ViewBuilder private var nodeList: some View {
        if model.selectableGroups.count > 1 {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: Space.s) {
                    ForEach(model.selectableGroups, id: \.name) { g in
                        FilterChip(text: g.name, count: g.nodes.count, selected: g.name == model.currentGroup?.name) {
                            withAnimation(.easeOut(duration: 0.15)) { model.selectedGroup = g.name }
                        }
                    }
                }
                .padding(.vertical, Space.xxs)
            }
        }

        if let g = model.currentGroup, g.regions.count > 1 {
            RegionChips(leading: [("*", L("region.all"))], regions: g.regions, selected: listRegion(g)) { model.listRegion = $0 }
        }

        toolbar

        if let g = model.currentGroup, model.autoBest, !g.regions.isEmpty, let p = model.smartGroup(g), p.name == g.name {
            AutoRow(policy: p, region: listRegion(g))
        }

        if let g = model.currentGroup {
            let nodes = visible(g)
            if layout == .list {
                VStack(spacing: 0) {
                    TableHeader(count: nodes.count)
                    if nodes.isEmpty {
                        EmptyState(icon: .search, text: L("nodes.no_match"))
                    } else {
                        LazyVStack(spacing: 0) {
                            ForEach(nodes, id: \.name) { n in
                                NodeRow(node: n, selected: n.name == g.now) {
                                    model.select(group: g.name, node: n.name)
                                }
                            }
                        }
                        .padding(.vertical, Space.s)
                    }
                }
                .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
            } else if nodes.isEmpty {
                Card { EmptyState(icon: .search, text: L("nodes.no_match")) }
            } else {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: ui(gridSize)), spacing: Space.l)], spacing: Space.l) {
                    ForEach(nodes, id: \.name) { n in
                        NodeCard(node: n, selected: n.name == g.now, size: gridSize) {
                            model.select(group: g.name, node: n.name)
                        }
                    }
                }
                .animation(.easeOut(duration: 0.2), value: gridSize)
            }
        } else {
            Card { EmptyState(icon: .globe, text: L("nodes.no_group")) }
        }
    }

    /// 按当前延迟重新计算名次快照；未测或超时的排在最后。
    private func rerankByDelay() {
        guard sortByDelay, let g = model.currentGroup else { return }
        let sorted = g.nodes.sorted { a, b in
            let da = a.delayMs.flatMap { $0 == 0 ? nil : $0 } ?? .max
            let db = b.delayMs.flatMap { $0 == 0 ? nil : $0 } ?? .max
            return da < db
        }
        delayRank = Dictionary(sorted.enumerated().map { ($1.name, $0) }, uniquingKeysWith: { first, _ in first })
    }

    /// 搜索、排序、布局切换；网格模式下多一个卡片大小滑块。
    private var toolbar: some View {
        HStack(spacing: Space.l) {
            FieldBox(icon: .search, height: ControlHeight.regular) {
                TextField(L("nodes.search"), text: $query)
            }
            Segmented(
                items: [
                    .init(value: false, title: L("nodes.sort_default")),
                    .init(value: true, title: L("nodes.sort_delay"), icon: .signal),
                ],
                selection: sortByDelay,
                compact: true
            ) { sortByDelay = $0 }
            .frame(width: ui(190))

            if layout == .grid {
                HStack(spacing: Space.s) {
                    Icon(.grid, size: IconSize.xs).foregroundStyle(Theme.text3)
                    Slider(value: $gridSize, in: 130 ... 340, step: 30)
                        .controlSize(.small)
                        .tint(Theme.accent)
                        .frame(width: ui(88))
                        .accessibilityLabel(L("nodes.card_size"))
                    Icon(.grid, size: IconSize.m).foregroundStyle(Theme.text3)
                }
                .padding(.horizontal, Space.l)
                .frame(height: ControlHeight.regular)
                .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                .transition(.opacity.combined(with: .scale(scale: 0.95)))
                .help(L("nodes.card_size"))
            }

            Segmented(
                items: [
                    .init(value: Layout.list, title: "", icon: .listRows),
                    .init(value: Layout.grid, title: "", icon: .grid),
                ],
                selection: layout,
                compact: true
            ) { l in withAnimation(.easeOut(duration: 0.18)) { layout = l } }
            .frame(width: ui(92))
            .help(L("nodes.layout"))
        }
    }

    private var subtitle: String {
        guard let g = model.currentGroup else { return "" }
        let base = L("nodes.subtitle", g.nodes.count)
        return model.connected ? base : base + " · " + L("nodes.connect_to_test")
    }

    /// 当前筛选的地区；换到没有这个地区的分组时回到全部。
    private func listRegion(_ g: ProxyGroup) -> String {
        g.regions.contains { $0.code == model.listRegion } ? model.listRegion : "*"
    }

    private func visible(_ g: ProxyGroup) -> [ProxyNode] {
        let region = listRegion(g)
        let q = query.trimmingCharacters(in: .whitespaces)
        var nodes = q.isEmpty ? g.nodes : g.nodes.filter { $0.name.localizedCaseInsensitiveContains(q) }
        if region != "*" { nodes.removeAll { $0.region != region } }
        if sortByDelay {
            nodes.sort { (delayRank[$0.name] ?? .max) < (delayRank[$1.name] ?? .max) }
        }
        return nodes
    }
}

/// 「自动选择」一行：点一下让这个分组在当前筛选的国家里自动选节点；点下面的节点则固定用它。
private struct AutoRow: View {
    @Environment(AppModel.self) private var model
    let policy: SmartGroupInfo
    let region: String

    var body: some View {
        // 没按国家筛选时显示并保持现有的范围
        let shown = region == "*" ? policy.region : region
        let on = !policy.pinned && policy.region == shown
        Button { model.setGroupPolicy(policy.name, pinned: false, region: shown) } label: {
            HStack(spacing: Space.l) {
                Icon(.bolt, size: IconSize.m).foregroundStyle(on ? Theme.accentText : Theme.text3)
                Text(L("smart.row_auto", shown.isEmpty ? L("region.current") : regionName(shown)))
                    .font(.system(size: FontSize.body, weight: on ? .semibold : .medium))
                    .foregroundStyle(Theme.text)
                if on || policy.pinned {
                    Text(on ? L("smart.row_on") : L("smart.row_off")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
                }
                Spacer()
                SelectionMark(selected: on)
            }
        }
        .buttonStyle(CardButtonStyle(selected: on, padding: Space.l))
        .fixedSize(horizontal: false, vertical: true)
        .disabled(on)
    }
}

/// 列宽：表头与行共用。
private enum Col {
    static var kind: CGFloat { ui(96) }
    static var delay: CGFloat { ui(132) }
    static var test: CGFloat { ui(26) }
    static var mark: CGFloat { ui(28) }
}

private struct TableHeader: View {
    let count: Int

    var body: some View {
        HStack(spacing: Space.l) {
            Text(L("nodes.col_name", count)).frame(maxWidth: .infinity, alignment: .leading)
            Text(L("nodes.col_kind")).frame(width: Col.kind, alignment: .leading)
            Text(L("nodes.col_delay")).frame(width: Col.delay, alignment: .trailing)
            Color.clear.frame(width: Col.test)
            Color.clear.frame(width: Col.mark)
        }
        .font(.system(size: FontSize.caption, weight: .semibold))
        .tracking(ui(0.8))
        .foregroundStyle(Theme.text3)
        .padding(.leading, Space.s + Space.l + ui(3) + Space.l) // 与行内指示条后的内容对齐：外边距 + 内边距 + 指示条宽 3 + 间距
        .padding(.trailing, Space.xl)
        .frame(height: RowHeight.compact)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.stroke).frame(height: 1) }
    }
}

/// 胶囊按钮：文字 + 可选的数量，选中为反色块（分组、国家共用）。
struct FilterChip: View {
    let text: String
    var count: Int?
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: Space.s) {
                Text(text).font(.system(size: FontSize.footnote, weight: selected ? .semibold : .medium)).lineLimit(1)
                if let count {
                    Text("\(count)")
                        .font(.system(size: FontSize.caption, weight: .semibold).monospacedDigit())
                        .foregroundStyle(selected ? Theme.onInverse.opacity(0.6) : Theme.text3)
                }
            }
            .foregroundStyle(selected ? Theme.onInverse : (hovering ? Theme.text : Theme.text2))
            .padding(.horizontal, Space.l)
            .frame(height: ControlHeight.small)
            .background(selected ? Theme.inverse : (hovering ? Theme.inset : Theme.surface), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(selected ? .clear : Theme.stroke))
            .contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .animation(.easeOut(duration: 0.12), value: hovering)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// 国旗（查过出口 IP 的按实际所在地区）：识别不出国家时用地球图标占位，保持对齐。
struct FlagView: View {
    @Environment(AppModel.self) private var model
    let name: String
    var size: CGFloat = ui(16)

    var body: some View {
        Group {
            if let f = model.nodeFlag(name) {
                Text(f).font(.system(size: size))
            } else {
                Icon(.globe, size: size * 0.9).foregroundStyle(Theme.text3)
            }
        }
        .frame(width: size * 1.3, height: size * 1.2)
        .accessibilityHidden(true)
    }
}

/// 单节点测速按钮：测速中显示转圈。
private struct TestButton: View {
    @Environment(AppModel.self) private var model
    let node: String
    var size: CGFloat = ui(26)

    var body: some View {
        let busy = model.testingNodes.contains(node) || model.testing
        Button { model.testNode(node) } label: {
            if busy {
                ProgressView().controlSize(.mini)
            } else {
                Icon(.gauge, size: size * 0.56)
            }
        }
        .buttonStyle(IconButtonStyle(size: size))
        .disabled(busy)
        .help(L("nodes.test_one"))
        .accessibilityLabel(L("nodes.test_one"))
    }
}

/// 列表行：左侧延迟指示条 + 国旗 + 名称 + 协议 + 延迟条与数值 + 测速 + 选中标记。
private struct NodeRow: View {
    let node: ProxyNode
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: Space.l) {
                Capsule()
                    .fill(selected ? Theme.accent : Theme.delayFill(node.delayMs).opacity(node.delayMs == nil ? 0.6 : 1))
                    .frame(width: ui(3), height: ui(16))
                HStack(spacing: Space.m) {
                    FlagView(name: node.name)
                    Text(NodeFlag.displayName(node.name))
                        .font(.system(size: FontSize.body, weight: selected ? .semibold : .regular))
                        .foregroundStyle(Theme.text)
                        .lineLimit(1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                Text(Fmt.nodeKind(node.kind))
                    .font(.system(size: FontSize.footnote))
                    .foregroundStyle(Theme.text2)
                    .lineLimit(1)
                    .frame(width: Col.kind, alignment: .leading)
                HStack(spacing: Space.l) {
                    DelayBar(ms: node.delayMs, width: ui(48))
                    Text(Fmt.delay(node.delayMs))
                        .font(.system(size: FontSize.footnote, weight: .semibold, design: .monospaced))
                        .foregroundStyle(Theme.delayColor(node.delayMs))
                        .frame(width: ui(62), alignment: .trailing)
                }
                .frame(width: Col.delay, alignment: .trailing)
                TestButton(node: node.name)
                    .frame(width: Col.test)
                    .opacity(hovering ? 1 : 0.5)
                SelectionMark(selected: selected)
                    .opacity(selected || hovering ? 1 : 0.55)
                    .frame(width: Col.mark)
            }
            .padding(.leading, Space.l)
            .padding(.trailing, Space.l)
            .frame(height: RowHeight.single)
            .background(
                selected ? Theme.accentSoft : (hovering ? Theme.inset.opacity(0.7) : .clear),
                in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous)
            )
            .padding(.horizontal, Space.s)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// 网格卡片：国旗与选中标记在上，名称居中，协议、延迟与测速在下。随滑块变大时国旗与字号一起放大；最小两档时不显示协议。
private struct NodeCard: View {
    let node: ProxyNode
    let selected: Bool
    let size: Double
    let action: () -> Void

    var body: some View {
        // 130 → 0.9，340 → 1.35
        let k = 0.9 + (min(max(size, 130), 340) - 130) / 210 * 0.45
        let compact = size < 175
        Button(action: action) {
            VStack(alignment: .leading, spacing: ui(10 * k)) {
                HStack(alignment: .top) {
                    FlagView(name: node.name, size: ui(20 * k))
                    Spacer()
                    SelectionMark(selected: selected)
                }
                Text(NodeFlag.displayName(node.name))
                    .font(.system(size: FontSize.body * k, weight: selected ? .semibold : .medium))
                    .foregroundStyle(Theme.text)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                    .frame(maxWidth: .infinity, minHeight: ui(34 * k), alignment: .topLeading)
                HStack(spacing: Space.s) {
                    if !compact { Tag(text: Fmt.nodeKind(node.kind)) }
                    Spacer(minLength: ui(4))
                    DelayBadge(ms: node.delayMs)
                    TestButton(node: node.name, size: ui(24))
                }
            }
        }
        .buttonStyle(CardButtonStyle(selected: selected, radius: ui(14), padding: ui(14)))
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
