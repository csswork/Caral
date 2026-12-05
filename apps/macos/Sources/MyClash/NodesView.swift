import MyClashCore
import SwiftUI

struct NodesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var sortByDelay = false

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            PageHeader(title: L("nodes.title"), subtitle: subtitle) {
                Button {
                    model.testCurrentGroup()
                } label: {
                    HStack(spacing: 6) {
                        if model.testing {
                            ProgressView().controlSize(.small).tint(Theme.onPrimary)
                        } else {
                            Image(systemName: "bolt.horizontal")
                        }
                        Text(model.testing ? L("nodes.testing") : L("nodes.test_all"))
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.testing)
            }

            if model.selectableGroups.count > 1 {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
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
                FieldBox(icon: "magnifyingglass", height: 36) {
                    TextField(L("nodes.search"), text: $query)
                }
                Segmented(
                    items: [
                        .init(value: false, title: L("nodes.sort_default")),
                        .init(value: true, title: L("nodes.sort_delay")),
                    ],
                    selection: sortByDelay,
                    compact: true
                ) { sortByDelay = $0 }
                .frame(width: 190)
            }

            if let g = model.currentGroup {
                let nodes = visible(g)
                if nodes.isEmpty {
                    EmptyState(icon: "magnifyingglass", text: L("nodes.no_match"))
                } else {
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 236), spacing: 12)], spacing: 12) {
                        ForEach(nodes, id: \.name) { n in
                            Button { model.select(group: g.name, node: n.name) } label: {
                                NodeCell(node: n, selected: n.name == g.now)
                            }
                            .buttonStyle(CardButtonStyle(selected: n.name == g.now, radius: 14, padding: 14))
                            .accessibilityAddTraits(n.name == g.now ? .isSelected : [])
                        }
                    }
                }
            } else {
                EmptyState(icon: "globe", text: L("nodes.no_group"))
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

private struct GroupChip: View {
    let group: ProxyGroup
    let selected: Bool
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Text(group.name).font(.system(size: 13, weight: selected ? .semibold : .medium)).lineLimit(1)
                Text("\(group.nodes.count)")
                    .font(.system(size: 11, weight: .semibold, design: .rounded))
                    .foregroundStyle(selected ? Theme.onPrimary.opacity(0.75) : Theme.text3)
            }
            .foregroundStyle(selected ? Theme.onPrimary : Theme.text)
            .padding(.horizontal, 14)
            .frame(height: 32)
            .background(selected ? Theme.primary : (hovering ? Theme.surfaceHover : Theme.surface), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 16, style: .continuous).strokeBorder(selected ? .clear : (hovering ? Theme.strokeStrong : Theme.stroke)))
            .contentShape(Capsule())
            .animation(.easeOut(duration: 0.12), value: hovering)
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

private struct NodeCell: View {
    let node: ProxyNode
    let selected: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .top, spacing: 8) {
                Text(node.name)
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(Theme.text)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                Spacer(minLength: 4)
                Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 15))
                    .foregroundStyle(selected ? Theme.accent : Theme.strokeStrong)
            }
            HStack(spacing: 6) {
                Tag(text: Fmt.nodeKind(node.kind))
                Spacer()
                DelayBadge(ms: node.delayMs)
            }
        }
        .frame(minHeight: 58, alignment: .top)
    }
}

struct EmptyState: View {
    let icon: String
    let text: String

    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: icon).font(.system(size: 26)).foregroundStyle(Theme.text3)
            Text(text).font(.system(size: 13)).foregroundStyle(Theme.text2)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 48)
    }
}
