import CaralCore
import SwiftUI

/// 分流页：每个应用走哪条线路。订阅自带的用途分组、用户添加的应用、最近发现的应用都在这里；
/// 手写规则、规则测试和完整规则表收在最下面的「高级」。
struct RoutingView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var filter = Filter.all
    @State private var adding = false
    @State private var detail: String?
    /// 刚添加的应用：等添加窗口完全关闭后再打开它的详情，两个窗口不能同时出现
    @State private var added: String?
    @State private var addClosed = true
    @State private var showUnknown = false
    @State private var openPrograms: Set<String> = []
    @State private var showAi = false

    enum Filter: Hashable { case all, configured, discovered }

    var body: some View {
        @Bindable var model = model
        VStack(alignment: .leading, spacing: Space.xl) {
            PageHeader(title: L("routing.title"), subtitle: L("routing.subtitle")) {
                Button { addClosed = false; adding = true } label: { IconLabel(icon: .plus, text: L("routing.add")) }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(model.routing == nil)
            }

            if model.mode != .rule {
                IconLabel(icon: .info, text: L("routing.mode_note"), size: IconSize.m, spacing: Space.m)
                    .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.amber)
            }

            mainLine

            if let r = model.routing {
                HStack(spacing: Space.l) {
                    FieldBox(icon: .search, height: ControlHeight.regular) { TextField(L("routing.search"), text: $query) }
                    Segmented(
                        items: [
                            .init(value: Filter.all, title: L("routing.filter_all")),
                            .init(value: .configured, title: L("routing.filter_set")),
                            .init(value: .discovered, title: L("routing.filter_new")),
                        ],
                        selection: filter, compact: true
                    ) { filter = $0 }
                    .frame(width: ui(260))
                }
                if filter != .discovered { section(r.apps, title: L("routing.configured", r.apps.count), empty: L("routing.no_match")) }
                if filter != .configured { discovered(r) }
                rest(r)
            }
            AdvancedRules()
        }
        .task(id: "\(model.connected)-\(model.status?.profileId ?? "")") {
            model.refreshRules()
            // 页面显示期间定期刷新次数与新发现的应用
            while !Task.isCancelled {
                model.refreshRouting()
                try? await Task.sleep(for: .seconds(5))
            }
        }
        .onDisappear { model.routingSelection.removeAll() }
        .sheet(isPresented: $adding, onDismiss: { addClosed = true; openAdded() }) {
            AddAppSheet { id in added = id; openAdded() }
        }
        .sheet(item: Binding(get: { detail.map(AppRef.init) }, set: { detail = $0?.id })) { ref in
            AppDetailSheet(id: ref.id)
        }
    }

    private func openAdded() {
        guard addClosed, let id = added else { return }
        added = nil
        detail = id
    }

    private struct AppRef: Identifiable { let id: String }

    // MARK: 主线路

    private var mainLine: some View {
        HStack(spacing: Space.l) {
            IconTile(icon: .route, tint: Theme.accentText, background: Theme.accentSoft)
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(L("routing.main")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                Text(model.mainGroup.map { NodeFlag.displayName($0.now) } ?? "—").font(.system(size: FontSize.title3, weight: .semibold)).lineLimit(1)
            }
            Spacer()
            SmartTag(policy: model.smartGroup(model.mainGroup))
            Button { model.tab = .nodes } label: { IconLabel(icon: .chevronRight, text: L("routing.change"), size: IconSize.xs) }
                .buttonStyle(LinkButtonStyle())
        }
        .padding(Space.xl)
        .cardSurface()
    }

    // MARK: 应用列表

    private func matches(_ a: RoutingAppInfo) -> Bool {
        let q = query.trimmingCharacters(in: .whitespaces)
        return q.isEmpty || a.name.localizedCaseInsensitiveContains(q) || a.id.localizedCaseInsensitiveContains(q)
    }

    private func section(_ list: [RoutingAppInfo], title: String, empty: String) -> some View {
        let shown = list.filter(matches)
        return VStack(alignment: .leading, spacing: Space.m) {
            SectionLabel(text: title)
            appCard(shown, empty: empty)
        }
    }

    private func discovered(_ r: RoutingInfo) -> some View {
        let shown = r.discovered.filter(matches)
        return VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.m) {
                SectionLabel(text: L("routing.discovered", r.discovered.count))
                Text(L("routing.discovered_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                Spacer()
                if !shown.isEmpty {
                    Button(L("routing.keep_all")) { model.dismissApps(shown.map(\.id)) }.buttonStyle(LinkButtonStyle())
                }
            }
            appCard(shown, empty: query.isEmpty ? L("routing.discovered_empty") : L("routing.no_match"))
        }
    }

    private func appCard(_ list: [RoutingAppInfo], empty: String) -> some View {
        VStack(spacing: 0) {
            if list.isEmpty {
                Text(empty).font(.system(size: FontSize.body)).foregroundStyle(Theme.text2)
                    .frame(maxWidth: .infinity).padding(Space.xl)
            }
            ForEach(Array(list.enumerated()), id: \.element.id) { i, a in
                if i > 0 { RowDivider(inset: 0) }
                AppRow(app: a) { detail = a.id }
            }
        }
        .cardSurface()
    }

    // MARK: 其余流量

    private func rest(_ r: RoutingInfo) -> some View {
        VStack(alignment: .leading, spacing: Space.m) {
            SectionLabel(text: L("routing.rest"))
            VStack(spacing: 0) {
                HStack(spacing: Space.l) {
                    DisclosureRow(icon: .search, title: L("routing.unknown"), hint: L("routing.unknown_hint"), open: $showUnknown)
                    visits(r.unknownToday)
                }
                .padding(.trailing, Space.xl)
                if showUnknown { unknown(r) }
                if !r.domains.isEmpty {
                    RowDivider(inset: 0)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(L("routing.own_domains")).font(.system(size: FontSize.footnote, weight: .medium)).foregroundStyle(Theme.text2).padding(.top, Space.l)
                        ForEach(r.domains, id: \.domain) { DomainRow(domain: $0, app: "", follow: L("route.follow_other")) }
                    }
                    .padding(.horizontal, Space.xl)
                }
                RowDivider(inset: 0)
                HStack(spacing: Space.l) {
                    IconTile(icon: .globe)
                    VStack(alignment: .leading, spacing: Space.xxs) {
                        Text(L("routing.other")).font(.system(size: FontSize.body, weight: .medium))
                        let s = regionStatus(r.other, r)
                        Text(s?.text ?? L("routing.other_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(s.map { $0.down ? Theme.red : Theme.accentText } ?? Theme.text3)
                    }
                    Spacer()
                    RouteMenu(
                        route: r.other, allowReject: false,
                        reset: r.otherChanged ? (L("route.restore_sub"), { model.setOtherRoute(nil) }) : nil
                    ) { model.setOtherRoute($0) }
                }
                .padding(.horizontal, Space.xl)
                .frame(minHeight: RowHeight.double)
            }
            .cardSurface()
        }
    }

    private func unknown(_ r: RoutingInfo) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if r.unknown.isEmpty {
                Text(L("routing.unknown_empty")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).padding(.vertical, Space.l)
            }
            ForEach(r.unknown, id: \.program) { u in
                let open = openPrograms.contains(u.program)
                HStack(spacing: Space.m) {
                    Button {
                        if open { openPrograms.remove(u.program) } else { openPrograms.insert(u.program) }
                    } label: {
                        HStack(spacing: Space.m) {
                            Icon(.chevronRight, size: IconSize.xs).rotationEffect(.degrees(open ? 90 : 0)).foregroundStyle(Theme.text3)
                            Text(u.program.isEmpty ? L("routing.unknown_program") : u.program).font(.system(size: FontSize.body, weight: .medium)).lineLimit(1)
                            Text(L("routing.domains_count", u.domains.count)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                            Spacer()
                        }
                        .frame(height: RowHeight.single).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).pointer()
                    // 不知道来源的不能按程序设置
                    if !u.program.isEmpty {
                        RouteMenu(route: nil, placeholder: L("route.follow_other")) { model.setAppRoute(["prog:\(u.program)"], name: u.program, route: $0) }
                    }
                }
                if open {
                    ForEach(u.domains.prefix(50), id: \.domain) { DomainRow(domain: $0, app: "", follow: L("route.follow_other")).padding(.leading, Space.xxl) }
                    if u.domains.count > 50 {
                        Text(L("conns.more", u.domains.count - 50)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).padding(.leading, Space.xxl).padding(.vertical, Space.m)
                    }
                }
            }
            if model.aiConfig.enabled, !r.unknown.isEmpty {
                Button { withAnimation(.easeOut(duration: 0.15)) { showAi.toggle() } } label: { IconLabel(icon: .sparkles, text: L("routing.ask_ai")) }
                    .buttonStyle(SecondaryButtonStyle(compact: true))
                    .padding(.vertical, Space.l)
                if showAi { FallbackSection().padding(.bottom, Space.l) }
            }
        }
        .padding(.leading, Space.xl).padding(.trailing, Space.xl)
    }

    private func visits(_ n: UInt32) -> some View {
        Text(n > 0 ? L("routing.today", n) : "")
            .font(.system(size: FontSize.footnote).monospacedDigit()).foregroundStyle(Theme.text3)
    }
}

extension View {
    /// 卡片表面：底色、圆角与细描边
    func cardSurface() -> some View {
        background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }
}

// MARK: - 去向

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

    static func tint(_ r: AppRoute?) -> (Color, Color) {
        switch r {
        case .none, .main: (Theme.text2, Theme.inset)
        case .direct: (Theme.mint, Theme.mintSoft)
        case .reject: (Theme.red, Theme.redSoft)
        default: (Theme.accentText, Theme.accentSoft)
        }
    }
}

/// 选择去向的菜单。`route` 为 nil 时显示 `placeholder`（跟随）。
struct RouteMenu: View {
    @Environment(AppModel.self) private var model
    let route: AppRoute?
    var placeholder = ""
    var allowReject = true
    var width: CGFloat = ui(172)
    /// 恢复 / 移除 / 跟随：文字与操作
    var reset: (String, () -> Void)?
    let onSelect: (AppRoute) -> Void

    var body: some View {
        let (fg, bg) = RouteText.tint(route)
        Menu {
            RouteMenuItems(route: route, allowReject: allowReject, reset: reset, onSelect: onSelect)
        } label: {
            HStack(spacing: Space.s) {
                Text(route.map(RouteText.label) ?? placeholder).font(.system(size: FontSize.footnote, weight: .semibold)).lineLimit(1)
                Spacer(minLength: 0)
                Icon(.chevronRight, size: IconSize.xs, weight: IconWeight.bold).rotationEffect(.degrees(90))
            }
            .foregroundStyle(fg)
            .padding(.horizontal, Space.m)
            .frame(width: width, height: ControlHeight.small)
            .background(bg, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize().pointer()
        .disabled(model.savingRouting)
        .accessibilityLabel(L("routing.route_title"))
    }
}

struct RouteMenuItems: View {
    @Environment(AppModel.self) private var model
    let route: AppRoute?
    var allowReject = true
    var reset: (String, () -> Void)?
    let onSelect: (AppRoute) -> Void

    var body: some View {
        if let reset {
            Button(reset.0, action: reset.1)
            Divider()
        }
        item(.main)
        if let r = model.routing, !r.regions.isEmpty {
            Menu(L("route.pick_region")) { ForEach(r.regions, id: \.code) { item(.region(code: $0.code)) } }
        }
        if let r = model.routing, !r.nodes.isEmpty {
            Menu(L("route.pick_node")) {
                let groups = Dictionary(grouping: r.nodes, by: \.region)
                ForEach(r.regions.map(\.code) + (groups["other"] == nil ? [] : ["other"]), id: \.self) { code in
                    Menu(regionName(code)) { ForEach(groups[code] ?? [], id: \.name) { item(.node(name: $0.name)) } }
                }
            }
        }
        Divider()
        item(.direct)
        if allowReject { item(.reject) }
    }

    private func item(_ r: AppRoute) -> some View {
        Toggle(RouteText.label(r), isOn: Binding(get: { r == route }, set: { _ in onSelect(r) }))
    }
}

// MARK: - 行

/// 应用头像：名称首字 + 按名称取色。
struct AppAvatar: View {
    let name: String
    var size: CGFloat = ui(32)
    private static let palette: [UInt32] = [0x7A9A2E, 0x4F7BD1, 0x8A6BD1, 0xC98A2E, 0xC4607A, 0x3C9A8C]

    var body: some View {
        let hue = Self.palette[abs(name.unicodeScalars.reduce(0) { $0 &+ Int($1.value) }) % Self.palette.count]
        Text(String(name.prefix(1)).uppercased())
            .font(.system(size: size * 0.44, weight: .bold, design: .rounded)).foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(Color(nsColor: NSColor(hex: hue)), in: RoundedRectangle(cornerRadius: size * 0.28, style: .continuous))
            .accessibilityHidden(true)
    }
}

/// 选了国家时：现在自动用的是哪个节点，或这个国家的节点都连不上。
@MainActor
func regionStatus(_ route: AppRoute, _ r: RoutingInfo?) -> (text: String, down: Bool)? {
    guard case let .region(code) = route, let x = r?.regions.first(where: { $0.code == code }) else { return nil }
    if x.down { return (L("route.region_down"), true) }
    return x.current.map { (L("route.region_now", NodeFlag.displayName($0)), false) }
}

@MainActor
func appSummary(_ a: RoutingAppInfo) -> String {
    var parts: [String] = []
    if a.category { parts.append(L("routing.category")) }
    if let d = a.defaultRoute {
        parts.append(L("routing.modified", RouteText.label(d)))
    } else {
        parts.append(a.fromSubscription ? L("routing.from_sub") : a.configured ? L("routing.mine") : L("routing.not_set"))
    }
    if a.exceptions > 0 { parts.append(L("routing.exceptions", a.exceptions)) }
    if a.whole { parts.append(L("routing.whole")) }
    return parts.joined(separator: " · ")
}

private struct AppRow: View {
    @Environment(AppModel.self) private var model
    let app: RoutingAppInfo
    let open: () -> Void
    @State private var hovering = false

    var body: some View {
        let selected = model.routingSelection.contains(app.id)
        HStack(spacing: Space.l) {
            CheckBox(checked: selected) {
                if selected { model.routingSelection.remove(app.id) } else { model.routingSelection.insert(app.id) }
            }
            .accessibilityLabel(app.name)
            Button(action: open) {
                HStack(spacing: Space.l) {
                    AppAvatar(name: app.name)
                    VStack(alignment: .leading, spacing: Space.xxs) {
                        Text(app.name).font(.system(size: FontSize.body, weight: .semibold)).lineLimit(1)
                        if let s = regionStatus(app.route, model.routing) {
                            Text(s.text).font(.system(size: FontSize.footnote)).foregroundStyle(s.down ? Theme.red : Theme.accentText).lineLimit(1)
                        } else {
                            Text(appSummary(app)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
                        }
                    }
                    Spacer(minLength: Space.m)
                    Text(app.today > 0 ? L("routing.today", app.today) : app.lastSeen.map(Fmt.relative) ?? "")
                        .font(.system(size: FontSize.footnote).monospacedDigit()).foregroundStyle(Theme.text3)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).pointer()
            RouteMenu(route: app.route, reset: model.resetAction(app)) { model.setAppRoute([app.id], name: app.name, route: $0) }
        }
        .padding(.horizontal, Space.xl)
        .frame(minHeight: ui(56))
        .background(selected ? Theme.accentSoft : hovering ? Theme.inset.opacity(0.5) : .clear)
        .onHover { hovering = $0 }
    }
}

/// 一个域名与它单独的去向。
struct DomainRow: View {
    @Environment(AppModel.self) private var model
    let domain: SeenDomainInfo
    let app: String
    let follow: String

    var body: some View {
        HStack(spacing: Space.l) {
            Text(domain.domain).font(Theme.mono).lineLimit(1).truncationMode(.middle).textSelection(.enabled)
            Spacer(minLength: Space.m)
            if domain.count > 0 {
                Text("×\(domain.count)").font(.system(size: FontSize.footnote).monospacedDigit()).foregroundStyle(Theme.text3)
            }
            RouteMenu(
                route: domain.route, placeholder: follow,
                reset: domain.route == nil ? nil : (follow, { model.setDomainRoute(domain.domain, app: app, route: nil) })
            ) { model.setDomainRoute(domain.domain, app: app, route: $0) }
        }
        .frame(height: RowHeight.single)
    }
}

struct DisclosureRow: View {
    let icon: IconName
    let title: String
    let hint: String
    @Binding var open: Bool

    var body: some View {
        Button { withAnimation(.easeOut(duration: 0.15)) { open.toggle() } } label: {
            HStack(spacing: Space.l) {
                IconTile(icon: icon)
                VStack(alignment: .leading, spacing: Space.xxs) {
                    Text(title).font(.system(size: FontSize.body, weight: .medium)).foregroundStyle(Theme.text)
                    Text(hint).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
                }
                Spacer()
                Icon(.chevronRight, size: IconSize.s).rotationEffect(.degrees(open ? 90 : 0)).foregroundStyle(Theme.text3)
            }
            .padding(.horizontal, Space.xl)
            .frame(minHeight: RowHeight.double)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).pointer()
        .accessibilityValue(open ? L("routing.expanded") : L("routing.collapsed"))
    }
}

/// 选中多个应用时，窗口底部的批量操作条。
struct RoutingBulkBar: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        if model.tab == .rules, !model.routingSelection.isEmpty {
            HStack(spacing: Space.l) {
                Text(L("routing.selected", model.routingSelection.count)).font(.system(size: FontSize.body, weight: .semibold))
                RouteMenu(route: nil, placeholder: L("routing.set_route")) { r in
                    let ids = Array(model.routingSelection)
                    model.setAppRoute(ids, name: L("routing.selected", ids.count), route: r)
                    model.routingSelection.removeAll()
                }
                Button(L("common.cancel")) { model.routingSelection.removeAll() }.buttonStyle(SecondaryButtonStyle())
            }
            .padding(.leading, Space.xl).padding(.trailing, Space.m).padding(.vertical, Space.m)
            .cardSurface()
            .shadow(color: Theme.shadow, radius: ui(18), y: ui(6))
            .padding(.bottom, Space.xl)
        }
    }
}

// MARK: - 应用详情

private struct AppDetailSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let id: String

    private var app: RoutingAppInfo? { model.routing.flatMap { r in (r.apps + r.discovered).first { $0.id == id } } }

    var body: some View {
        VStack(spacing: 0) {
            if let a = app {
                HStack(spacing: Space.l) {
                    AppAvatar(name: a.name, size: ui(44))
                    VStack(alignment: .leading, spacing: Space.xxs) {
                        Text(a.name).font(.system(size: FontSize.title3, weight: .semibold)).lineLimit(1)
                        Text(appSummary(a)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
                    }
                    Spacer()
                    Button(L("common.done")) { dismiss() }.buttonStyle(SecondaryButtonStyle()).keyboardShortcut(.defaultAction)
                }
                .padding(Space.xl)
                ScrollView { content(a).padding(.horizontal, Space.xl).padding(.bottom, Space.xl) }
            } else {
                Color.clear.onAppear { dismiss() }
            }
        }
        .frame(width: ui(560), height: ui(560))
        .background(Theme.bg)
        .foregroundStyle(Theme.text)
        .overlay(alignment: .bottom) { MessageBanner() }
        .task(id: id) { model.refreshRoutingDomains(id) }
    }

    private func content(_ a: RoutingAppInfo) -> some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            VStack(spacing: 0) {
                HStack {
                    VStack(alignment: .leading, spacing: Space.xxs) {
                        Text(L("routing.route_title")).font(.system(size: FontSize.body, weight: .medium))
                        if let s = regionStatus(a.route, model.routing) { Text(s.text).font(.system(size: FontSize.footnote)).foregroundStyle(s.down ? Theme.red : Theme.accentText) }
                        if a.today > 0 { Text(L("routing.today", a.today)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3) }
                    }
                    Spacer()
                    RouteMenu(route: a.route, reset: model.resetAction(a)) { model.setAppRoute([a.id], name: a.name, route: $0) }
                }
                .padding(.horizontal, Space.xl).frame(minHeight: RowHeight.double)
                if let p = a.program {
                    RowDivider(inset: 0)
                    ToggleRow(icon: .window, title: L("routing.whole_title"), hint: L("routing.whole_hint", p), isOn: Binding(
                        get: { a.whole }, set: { model.setAppWhole(a, on: $0) }
                    ))
                }
            }
            .cardSurface()

            VStack(alignment: .leading, spacing: Space.m) {
                HStack(spacing: Space.m) {
                    SectionLabel(text: L("routing.recent_domains"))
                    Text(L("routing.recent_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                }
                VStack(spacing: 0) {
                    if model.routingDomains.isEmpty {
                        Text(L("routing.no_domains")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).frame(maxWidth: .infinity).padding(Space.xl)
                    }
                    ForEach(Array(model.routingDomains.enumerated()), id: \.element.domain) { i, d in
                        if i > 0 { RowDivider(inset: 0) }
                        DomainRow(domain: d, app: a.id, follow: L("route.follow_app"))
                    }
                }
                .padding(.horizontal, Space.xl)
                .cardSurface()
            }

            VStack(alignment: .leading, spacing: Space.xs) {
                if a.category { Text(L("routing.category_note")) }
                if a.size > 0 { Text(L("routing.basis", a.size)) }
            }
            .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
        }
    }
}

// MARK: - 添加

private struct AddAppSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let onAdded: (String) -> Void
    @State private var query = ""
    @State private var results: [CatalogAppInfo] = []
    @State private var custom = false
    @State private var name = ""
    @State private var entries = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text(custom ? L("routing.custom_new") : L("routing.add_title")).font(.system(size: FontSize.title3, weight: .semibold))
                Spacer()
                Button(L("common.cancel")) { dismiss() }.buttonStyle(SecondaryButtonStyle()).keyboardShortcut(.cancelAction)
            }
            .padding(Space.xl)
            if custom { form } else { catalog }
        }
        .frame(width: ui(520), height: ui(560))
        .background(Theme.bg)
        .foregroundStyle(Theme.text)
        .task(id: query) { results = await model.searchCatalog(query) }
    }

    private var catalog: some View {
        VStack(alignment: .leading, spacing: 0) {
            FieldBox(icon: .search, height: ControlHeight.regular) { TextField(L("routing.add_search"), text: $query) }.padding(.horizontal, Space.xl)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    group(L("routing.categories"), results.filter(\.category))
                    group(L("routing.apps"), results.filter { !$0.category })
                    if results.isEmpty { EmptyState(icon: .search, text: L("routing.not_found", query)) }
                }
                .padding(.horizontal, Space.l).padding(.vertical, Space.m)
            }
            Rectangle().fill(Theme.stroke).frame(height: 1)
            Button { name = query; custom = true } label: { IconLabel(icon: .plus, text: L("routing.custom_new"), size: IconSize.s) }
                .buttonStyle(LinkButtonStyle()).padding(Space.xl)
        }
    }

    @ViewBuilder private func group(_ title: String, _ list: [CatalogAppInfo]) -> some View {
        if !list.isEmpty {
            SectionLabel(text: title).padding(.horizontal, Space.m).padding(.top, Space.m).padding(.bottom, Space.xs)
            ForEach(list, id: \.id) { c in
                Button {
                    model.setAppRoute([c.id], name: c.name, route: .main, message: L("routing.added", c.name)) { onAdded(c.id) }
                    dismiss()
                } label: {
                    HStack(spacing: Space.l) {
                        AppAvatar(name: c.name)
                        VStack(alignment: .leading, spacing: Space.xxs) {
                            Text(c.name).font(.system(size: FontSize.body, weight: .medium)).foregroundStyle(Theme.text)
                            Text(L("routing.domain_rules", c.size)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                        }
                        Spacer()
                        if c.configured {
                            Text(L("routing.already")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                        } else {
                            Icon(.plus, size: IconSize.m).foregroundStyle(Theme.text2)
                        }
                    }
                    .padding(.horizontal, Space.m).frame(height: RowHeight.double).contentShape(Rectangle())
                }
                .buttonStyle(.plain).pointer().disabled(c.configured)
            }
        }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            FieldBox(height: ControlHeight.regular) { TextField(L("routing.custom_name"), text: $name) }
            Text(L("routing.custom_entries")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
            RuleTextEditor(text: $entries).frame(height: ui(200))
            HStack {
                Button(L("routing.back")) { custom = false }.buttonStyle(SecondaryButtonStyle())
                Spacer()
                Button(L("routing.create")) {
                    let list = entries.split(whereSeparator: \.isNewline).map(String.init)
                    model.addCustomApp(name, entries: list) { onAdded($0); dismiss() }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || entries.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || model.savingRouting)
            }
            Spacer()
        }
        .padding(.horizontal, Space.xl)
        .overlay(alignment: .bottom) { MessageBanner() }
    }
}

/// 等宽的多行输入框
struct RuleTextEditor: View {
    @Binding var text: String

    var body: some View {
        TextEditor(text: $text)
            .font(.system(size: FontSize.footnote, design: .monospaced))
            .scrollContentBackground(.hidden)
            .padding(Space.m)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(Theme.stroke))
    }
}

// MARK: - 高级

/// 规则测试、手写规则与完整规则表。
private struct AdvancedRules: View {
    @Environment(AppModel.self) private var model
    @State private var pasted = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            SectionLabel(text: L("routing.advanced"))
            VStack(spacing: 0) {
                DisclosureRow(icon: .gauge, title: L("routing.tester"), hint: L("routing.tester_hint"), open: open(.tester))
                if model.routingAdvanced.contains(.tester) { RuleTester().padding([.horizontal, .bottom], Space.xl) }
                RowDivider(inset: 0)
                DisclosureRow(icon: .terminal, title: L("routing.manual"), hint: manualHint, open: open(.manual))
                if model.routingAdvanced.contains(.manual) {
                    VStack(alignment: .leading, spacing: Space.xl) {
                        paste
                        CustomRulesSection()
                    }
                    .padding([.horizontal, .bottom], Space.xl)
                }
                RowDivider(inset: 0)
                DisclosureRow(icon: .listRows, title: L("routing.full"), hint: L("routing.full_hint", model.rules.count), open: open(.full))
                if model.routingAdvanced.contains(.full) { RulesTableView().padding([.horizontal, .bottom], Space.xl) }
            }
            .cardSurface()
        }
        .onAppear(perform: reveal)
        .onChange(of: model.pendingRuleDraft != nil) { reveal() }
        .onChange(of: model.pendingProbeTarget != nil) { reveal() }
    }

    /// 从其他页面跳过来时展开对应的部分。
    private func reveal() {
        if model.pendingRuleDraft != nil { model.routingAdvanced.insert(.manual) }
        if model.pendingProbeTarget != nil { model.routingAdvanced.insert(.tester) }
    }

    private var manualHint: String {
        let n = model.customRules.rules.count
        return n > 0 ? L("routing.manual_count", n) : L("routing.manual_hint")
    }

    private func open(_ s: AppModel.AdvancedSection) -> Binding<Bool> {
        Binding(get: { model.routingAdvanced.contains(s) }, set: { if $0 { model.routingAdvanced.insert(s) } else { model.routingAdvanced.remove(s) } })
    }

    private var paste: some View {
        let parsed = parseCustomRules(text: pasted)
        return VStack(alignment: .leading, spacing: Space.m) {
            Text(L("routing.paste_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            RuleTextEditor(text: $pasted).frame(height: ui(96))
            HStack(spacing: Space.l) {
                Button(L("routing.paste_save", parsed.rules.count)) {
                    model.appendCustomRules(parsed.rules)
                    pasted = parsed.invalid.joined(separator: "\n")
                }
                .buttonStyle(SecondaryButtonStyle())
                .disabled(parsed.rules.isEmpty || model.savingCustomRules)
                if !parsed.invalid.isEmpty {
                    Text(L("routing.paste_bad", parsed.invalid.count)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.red)
                }
            }
        }
    }
}
