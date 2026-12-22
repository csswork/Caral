import SwiftUI

struct NodesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var region = "*"
    @State private var byDelay = false

    var body: some View {
        NavigationStack {
            Group {
                if let g = model.currentGroup { list(g) } else {
                    ContentUnavailableView(model.profiles.isEmpty ? L("error.no_profile") : L("nodes.no_group"), systemImage: "globe")
                        .background(Theme.bg)
                }
            }
            .navigationTitle(L("nodes.title"))
        }
    }

    private func list(_ g: ProxyGroup) -> some View {
        let regions = regions(of: g)
        let current = regions.contains { $0.code == region } ? region : "*"
        let shown = nodes(g, current)
        return List {
            if model.selectableGroups.count > 1 || regions.count > 1 {
                Section {
                    VStack(alignment: .leading, spacing: Space.m) {
                        if model.selectableGroups.count > 1 {
                            chips { ForEach(model.selectableGroups, id: \.name) { x in Chip(text: x.name, selected: x.name == g.name) { model.selectedGroup = x.name } } }
                        }
                        if regions.count > 1 {
                            chips {
                                Chip(text: L("region.all"), selected: current == "*") { region = "*" }
                                ForEach(regions, id: \.code) { r in
                                    let flag = NodeFlag.flag(countryCode: r.code).map { $0 + " " } ?? ""
                                    Chip(text: "\(flag)\(regionName(r.code)) \(r.count)", selected: current == r.code) { region = r.code }
                                }
                            }
                        }
                    }
                    .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                }
            }
            Section {
                ForEach(shown, id: \.name) { row($0, g) }
            } header: {
                Text(L("nodes.subtitle", g.nodes.count)).textCase(nil)
            } footer: {
                Text(L("ios.delay_demo"))
            }
            .listRowBackground(Theme.surface)
        }
        .listStyling()
        .overlay { if shown.isEmpty { ContentUnavailableView(L("nodes.no_match"), systemImage: "magnifyingglass") } }
        .searchable(text: $query, prompt: L("nodes.search"))
        .toolbar {
            ToolbarItem(placement: .topBarLeading) {
                Menu {
                    Picker("", selection: $byDelay) {
                        Text(L("nodes.sort_default")).tag(false)
                        Text(L("nodes.sort_delay")).tag(true)
                    }
                } label: { Image(systemName: "arrow.up.arrow.down") }
                .accessibilityLabel(L("nodes.sort_delay"))
            }
            ToolbarItem(placement: .topBarTrailing) {
                Button { model.test(shown.map(\.name)) } label: { Image(systemName: "gauge.with.needle") }
                    .disabled(!model.testingNodes.isEmpty).accessibilityLabel(L("nodes.test_all"))
            }
        }
    }

    private func chips(@ViewBuilder _ content: () -> some View) -> some View {
        ScrollView(.horizontal) { HStack(spacing: Space.m, content: content) }.scrollIndicators(.hidden).scrollClipDisabled()
    }

    private func row(_ n: ProxyNode, _ g: ProxyGroup) -> some View {
        let selected = n.name == g.now
        return Button { model.select(n.name, in: g.name) } label: {
            HStack(spacing: Space.l) {
                Group { if let f = model.flag(n) { Text(f).font(.title3) } else { Image(systemName: "globe").foregroundStyle(Theme.text3) } }.frame(width: 28)
                VStack(alignment: .leading, spacing: 2) {
                    Text(NodeFlag.displayName(n.name)).font(.body.weight(selected ? .semibold : .regular)).foregroundStyle(Theme.text).lineLimit(1)
                    Text(Fmt.nodeKind(n.kind)).font(.caption).foregroundStyle(Theme.text3)
                }
                Spacer(minLength: Space.m)
                if model.testingNodes.contains(n.name) { ProgressView().controlSize(.small) } else if let d = model.delays[n.name] {
                    Text(Fmt.delay(d)).font(.footnote.weight(.medium).monospacedDigit()).foregroundStyle(Theme.delay(d))
                }
                Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(Theme.accentText).opacity(selected ? 1 : 0)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .swipeActions { Button(L("nodes.test_one"), systemImage: "gauge.with.needle") { model.test([n.name]) }.tint(Theme.primary) }
    }

    /// 节点多的地区在前，「其他」在最后。
    private func regions(of g: ProxyGroup) -> [(code: String, count: Int)] {
        Dictionary(grouping: g.nodes.filter { !$0.region.isEmpty }, by: \.region)
            .map { (code: $0.key, count: $0.value.count) }
            .sorted { a, b in
                if (a.code == "other") != (b.code == "other") { return b.code == "other" }
                return a.count != b.count ? a.count > b.count : a.code < b.code
            }
    }

    private func nodes(_ g: ProxyGroup, _ region: String) -> [ProxyNode] {
        let q = query.trimmingCharacters(in: .whitespaces)
        let list = g.nodes.filter {
            (region == "*" || $0.region == region) && (q.isEmpty || $0.name.localizedCaseInsensitiveContains(q) || $0.kind.localizedCaseInsensitiveContains(q))
        }
        guard byDelay else { return list }
        // 超时、未测的排在最后；同值保持原来的顺序
        func key(_ n: ProxyNode) -> UInt32 { model.delays[n.name].map { $0 == 0 ? .max - 1 : $0 } ?? .max }
        return list.enumerated().sorted { (key($0.element), $0.offset) < (key($1.element), $1.offset) }.map(\.element)
    }
}
