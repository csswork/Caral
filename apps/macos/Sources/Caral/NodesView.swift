import CaralCore
import SwiftUI

struct NodesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var sortByDelay = false

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            PageHeader(title: L("nodes.title"), subtitle: subtitle) {
                Button {
                    model.testCurrentGroup()
                } label: {
                    HStack(spacing: 6) {
                        if model.testing {
                            ProgressView().controlSize(.small).tint(Theme.onPrimary)
                        } else {
                            Icon(.gauge, size: 15, weight: 1.7)
                        }
                        Text(model.testing ? L("nodes.testing") : L("nodes.test_all"))
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.testing)
            }
            .padding(.bottom, 6)

            if model.selectableGroups.count > 1 {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(model.selectableGroups, id: \.name) { g in
                            GroupChip(group: g, selected: g.name == model.currentGroup?.name) {
                                withAnimation(.easeOut(duration: 0.15)) { model.selectedGroup = g.name }
                            }
                        }
                    }
                    .padding(.vertical, 2)
                }
            }

            HStack(spacing: 10) {
                FieldBox(icon: .search, height: 34) {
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
                .frame(width: 200)
            }

            if let g = model.currentGroup {
                let nodes = visible(g)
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
                        .padding(.vertical, 6)
                    }
                }
                .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous).strokeBorder(Theme.stroke))
            } else {
                Card { EmptyState(icon: .globe, text: L("nodes.no_group")) }
            }
        }
    }

    private var subtitle: String {
        guard let g = model.currentGroup else { return "" }
        let base = L("nodes.subtitle", g.nodes.count)
        return model.connected ? base : base + " · " + L("nodes.connect_to_test")
    }

    private func visible(_ g: ProxyGroup) -> [ProxyNode] {
        let q = query.trimmingCharacters(in: .whitespaces)
        var nodes = q.isEmpty ? g.nodes : g.nodes.filter { $0.name.localizedCaseInsensitiveContains(q) }
        if sortByDelay {
            nodes.sort { a, b in
                let da = a.delayMs.flatMap { $0 == 0 ? nil : $0 } ?? .max
                let db = b.delayMs.flatMap { $0 == 0 ? nil : $0 } ?? .max
                return da < db
            }
        }
        return nodes
    }
}

/// 列宽：表头与行共用。
private enum Col {
    static let kind: CGFloat = 96
    static let delay: CGFloat = 132
    static let mark: CGFloat = 28
}

private struct TableHeader: View {
    let count: Int

    var body: some View {
        HStack(spacing: 12) {
            Text(L("nodes.col_name", count)).frame(maxWidth: .infinity, alignment: .leading)
            Text(L("nodes.col_kind")).frame(width: Col.kind, alignment: .leading)
            Text(L("nodes.col_delay")).frame(width: Col.delay, alignment: .trailing)
            Color.clear.frame(width: Col.mark)
        }
        .font(.system(size: 11.5, weight: .semibold))
        .tracking(0.8)
        .foregroundStyle(Theme.text3)
        .padding(.leading, 33) // 与行内名称对齐：外边距 6 + 内边距 12 + 指示条 3 + 间距 12
        .padding(.trailing, 16)
        .frame(height: 38)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.stroke).frame(height: 1) }
    }
}

private struct GroupChip: View {
    let group: ProxyGroup
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Text(group.name).font(.system(size: 12.5, weight: selected ? .semibold : .medium)).lineLimit(1)
                Text("\(group.nodes.count)")
                    .font(.system(size: 11, weight: .semibold).monospacedDigit())
                    .foregroundStyle(selected ? Theme.onInverse.opacity(0.6) : Theme.text3)
            }
            .foregroundStyle(selected ? Theme.onInverse : (hovering ? Theme.text : Theme.text2))
            .padding(.horizontal, 12)
            .frame(height: 30)
            .background(selected ? Theme.inverse : (hovering ? Theme.inset : Theme.surface), in: Capsule())
            .overlay(Capsule().strokeBorder(selected ? .clear : Theme.stroke))
            .contentShape(Capsule())
            .animation(.easeOut(duration: 0.12), value: hovering)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// 节点行：左侧延迟指示条 + 名称 + 协议 + 延迟条与数值 + 选中标记。
private struct NodeRow: View {
    let node: ProxyNode
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Capsule()
                    .fill(selected ? Theme.accent : Theme.delayFill(node.delayMs).opacity(node.delayMs == nil ? 0.6 : 1))
                    .frame(width: 3, height: 16)
                Text(node.name)
                    .font(.system(size: 13.5, weight: selected ? .semibold : .regular))
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Text(Fmt.nodeKind(node.kind))
                    .font(.system(size: 12))
                    .foregroundStyle(Theme.text2)
                    .lineLimit(1)
                    .frame(width: Col.kind, alignment: .leading)
                HStack(spacing: 10) {
                    DelayBar(ms: node.delayMs, width: 48)
                    Text(Fmt.delay(node.delayMs))
                        .font(.system(size: 12, weight: .semibold, design: .monospaced))
                        .foregroundStyle(Theme.delayColor(node.delayMs))
                        .frame(width: 62, alignment: .trailing)
                }
                .frame(width: Col.delay, alignment: .trailing)
                SelectionMark(selected: selected, size: 17)
                    .opacity(selected || hovering ? 1 : 0.55)
                    .frame(width: Col.mark)
            }
            .padding(.leading, 12)
            .padding(.trailing, 10)
            .frame(height: 40)
            .background(
                selected ? Theme.accentSoft : (hovering ? Theme.inset.opacity(0.7) : .clear),
                in: RoundedRectangle(cornerRadius: 9, style: .continuous)
            )
            .padding(.horizontal, 6)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
