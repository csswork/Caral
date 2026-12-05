import MyClashCore
import SwiftUI

struct NodesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            HStack(alignment: .bottom) {
                PageHeader(
                    title: "节点",
                    subtitle: "\(model.currentProfile?.name ?? "") · 点击即切换" + (model.connected ? "" : "，连接后可测速")
                )
                Spacer()
                Button(model.testing ? "测速中…" : "全部测速") { model.testCurrentGroup() }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(model.testing)
            }

            if model.selectableGroups.count > 1 {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(model.selectableGroups, id: \.name) { g in
                            chip(g.name, on: g.name == model.currentGroup?.name) { model.selectedGroup = g.name }
                        }
                    }
                }
            }

            TextField("搜索节点", text: $query)
                .textFieldStyle(.plain)
                .padding(.horizontal, 14)
                .frame(height: 36)
                .background(Color.white.opacity(0.05), in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(Color.white.opacity(0.1)))

            if let g = model.currentGroup {
                if !g.selectable || g.kind.lowercased().contains("url") {
                    Text("这个分组由内核自动选择最快节点").foregroundStyle(Theme.text3)
                }
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 220), spacing: 12)], spacing: 12) {
                    ForEach(filtered(g), id: \.name) { n in
                        NodeCell(node: n, selected: n.name == g.now) {
                            model.select(group: g.name, node: n.name)
                        }
                    }
                }
            } else {
                Text("当前订阅没有可手动选择的分组").foregroundStyle(Theme.text3)
            }
        }
    }

    private func filtered(_ g: ProxyGroup) -> [ProxyNode] {
        let q = query.trimmingCharacters(in: .whitespaces)
        return q.isEmpty ? g.nodes : g.nodes.filter { $0.name.localizedCaseInsensitiveContains(q) }
    }

    private func chip(_ title: String, on: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 13))
                .foregroundStyle(on ? Theme.text : Theme.text2)
                .padding(.horizontal, 14)
                .frame(height: 32)
                .background(on ? Color.white.opacity(0.08) : .clear, in: Capsule())
                .overlay(Capsule().strokeBorder(on ? Color.white.opacity(0.5) : Color.white.opacity(0.1)))
                .contentShape(Capsule())
        }
        .buttonStyle(.plain)
    }
}

private struct NodeCell: View {
    let node: ProxyNode
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 10) {
                HStack {
                    Text(node.name).font(.system(size: 14, weight: .medium)).lineLimit(1)
                    Spacer()
                    if selected { Text("使用中 ✓").font(.system(size: 12)).foregroundStyle(Theme.accent) }
                }
                HStack {
                    Text(Fmt.nodeKind(node.kind)).foregroundStyle(Theme.text3)
                    Spacer()
                    Text(Theme.delayText(node.delayMs)).font(Theme.mono).foregroundStyle(Theme.delayColor(node.delayMs))
                }
                .font(.system(size: 12))
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 14)
            .frame(maxWidth: .infinity, minHeight: 76, alignment: .leading)
            .background(selected ? Theme.accent.opacity(0.08) : Theme.panel, in: RoundedRectangle(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(selected ? Theme.accent.opacity(0.7) : Theme.stroke))
            .contentShape(RoundedRectangle(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
