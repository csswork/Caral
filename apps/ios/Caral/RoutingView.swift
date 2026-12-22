import SwiftUI

/// 每个应用走哪条线路。
struct RoutingView: View {
    @Environment(AppModel.self) private var model
    @State private var adding = false

    var body: some View {
        NavigationStack {
            Group {
                if let r = model.routing { list(r) } else {
                    ContentUnavailableView(L("error.no_profile"), systemImage: "arrow.triangle.branch").background(Theme.bg)
                }
            }
            .navigationTitle(L("routing.title"))
        }
    }

    private func list(_ r: RoutingInfo) -> some View {
        List {
            if model.mode != .rule {
                Section { Label(L("routing.mode_note"), systemImage: "info.circle").font(.footnote).foregroundStyle(Theme.amber) }
                    .listRowBackground(Theme.surface)
            }
            if !r.apps.isEmpty {
                Section(L("routing.apps")) { ForEach(r.apps, id: \.id, content: row) }.listRowBackground(Theme.surface)
            }
            Section {
                HStack {
                    Text(L("routing.other")).foregroundStyle(Theme.text)
                    Spacer()
                    RouteMenu(route: r.other, reset: r.otherChanged ? L("route.restore_sub") : nil) { model.setOtherRoute($0) }
                }
            } footer: { Text(L("routing.other_hint")) }
                .listRowBackground(Theme.surface)
            Section {
                NavigationLink { RulesView() } label: { Label(L("routing.advanced"), systemImage: "list.bullet.rectangle") }
            }
            .listRowBackground(Theme.surface)
        }
        .listStyling()
        .toolbar { Button(L("routing.add"), systemImage: "plus") { adding = true } }
        .sheet(isPresented: $adding) { AddAppSheet() }
    }

    private func row(_ a: RoutingAppInfo) -> some View {
        HStack(spacing: Space.l) {
            LetterAvatar(name: a.name)
            VStack(alignment: .leading, spacing: 2) {
                Text(a.name).foregroundStyle(Theme.text).lineLimit(1)
                Text(summary(a)).font(.caption).foregroundStyle(Theme.text3).lineLimit(1)
            }
            Spacer(minLength: Space.m)
            RouteMenu(route: a.route, reset: a.configured ? L(a.fromSubscription ? "route.restore_sub" : "route.remove") : nil) { model.setRoute(a.id, $0) }
        }
    }

    private func summary(_ a: RoutingAppInfo) -> String {
        if let d = a.defaultRoute { return L("routing.modified", RouteText.label(d)) }
        return a.fromSubscription ? L("routing.from_sub") : a.configured ? L("routing.mine") : L("routing.not_set")
    }
}

@MainActor
enum RouteText {
    static func label(_ r: AppRoute) -> String {
        switch r {
        case .main: L("route.main")
        case let .region(code): L("route.region", regionName(code))
        case let .node(name): NodeFlag.displayName(name)
        case .direct: L("custom.target_direct")
        case .reject: L("custom.target_reject")
        case let .group(name): name.isEmpty ? "—" : name
        }
    }

    static func tint(_ r: AppRoute) -> (Color, Color) {
        switch r {
        case .main: (Theme.text2, Theme.inset)
        case .direct: (Theme.mint, Theme.mintSoft)
        case .reject: (Theme.red, Theme.redSoft)
        default: (Theme.accentText, Theme.accentSoft)
        }
    }
}

/// 选择去向。`reset` 为恢复 / 移除的文字，选它时回传 nil。
private struct RouteMenu: View {
    @Environment(AppModel.self) private var model
    let route: AppRoute
    let reset: String?
    let onSelect: (AppRoute?) -> Void

    var body: some View {
        let (fg, bg) = RouteText.tint(route)
        Menu {
            item(.main)
            if let r = model.routing {
                Menu(L("route.pick_region")) { ForEach(r.regions, id: \.code) { item(.region(code: $0.code)) } }
                Menu(L("route.pick_node")) {
                    let groups = Dictionary(grouping: r.nodes, by: \.region)
                    ForEach(groups.keys.sorted { ($0 == "other" ? 1 : 0, $0) < ($1 == "other" ? 1 : 0, $1) }, id: \.self) { code in
                        Menu(regionName(code)) { ForEach(groups[code] ?? [], id: \.name) { item(.node(name: $0.name)) } }
                    }
                }
            }
            Divider()
            item(.direct)
            item(.reject)
            if let reset {
                Divider()
                Button(reset) { onSelect(nil) }
            }
        } label: {
            HStack(spacing: Space.xs) {
                Text(RouteText.label(route)).lineLimit(1)
                Image(systemName: "chevron.up.chevron.down").imageScale(.small)
            }
            .font(.footnote.weight(.semibold)).foregroundStyle(fg)
            .padding(.horizontal, Space.l).frame(minHeight: 34).frame(maxWidth: 170)
            .background(bg, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .fixedSize()
        }
        .accessibilityLabel(L("routing.route_title")).accessibilityValue(RouteText.label(route))
    }

    private func item(_ r: AppRoute) -> some View {
        Toggle(RouteText.label(r), isOn: Binding(get: { r == route }, set: { _ in onSelect(r) }))
    }
}

/// 从内置分类库里挑应用，先按「跟随主线路」加进来，再在列表里改去向。
private struct AddAppSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""
    @State private var items: [CatalogAppInfo] = []

    var body: some View {
        NavigationStack {
            List(items, id: \.id) { a in
                Button {
                    model.setRoute(a.id, .main)
                    dismiss()
                } label: {
                    HStack(spacing: Space.l) {
                        LetterAvatar(name: a.name)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(a.name).foregroundStyle(Theme.text)
                            if a.size > 0 { Text(L("routing.domain_rules", a.size)).font(.caption).foregroundStyle(Theme.text3) }
                        }
                        Spacer()
                        if a.configured { Tag(text: L("routing.already")) }
                    }
                }
                .disabled(a.configured).listRowBackground(Theme.surface)
            }
            .listStyling()
            .overlay { if items.isEmpty, !query.isEmpty { ContentUnavailableView(L("routing.no_match"), systemImage: "magnifyingglass") } }
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: L("routing.add_search"))
            .navigationTitle(L("routing.add_title")).navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button(L("common.cancel")) { dismiss() } } }
            .task(id: query) {
                let r = await model.catalog(query)
                if !Task.isCancelled { items = r }
            }
        }
    }
}
