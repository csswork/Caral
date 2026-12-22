import AppKit
import CaralCore
import SwiftUI

/// 连接记录：每个请求命中了哪条规则、走了哪条线路、传了多少、是否失败。诊断「为什么打不开 / 为什么慢」的入口。
struct ConnectionsView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var filter = Filter.all
    /// 默认按时间从新到旧
    @State private var sort = TableSort(key: SortKey.time, ascending: false)

    enum Filter: Hashable { case all, active, closed, failed }
    enum SortKey: Hashable { case host, route, traffic, time }

    /// 一次最多渲染的行数（记录本身最多约 700 条）
    private let limit = 300

    var body: some View {
        let all = model.connections
        let active = all.filter { $0.state == .active }.count
        let failed = all.filter { $0.state == .failed }.count
        VStack(alignment: .leading, spacing: Space.xl) {
            PageHeader(title: L("conns.title"), subtitle: subtitle(active: active, failed: failed, total: all.count)) {
                HStack(spacing: Space.m) {
                    Button {
                        model.closeAllConnections()
                    } label: {
                        IconLabel(icon: .close, text: L("conns.close_all"), size: ui(13))
                    }
                    .buttonStyle(SecondaryButtonStyle())
                    .disabled(active == 0)
                    Button { model.clearConnectionHistory() } label: { Icon(.trash, size: IconSize.m) }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                        .disabled(all.count == active)
                        .help(L("conns.clear"))
                        .accessibilityLabel(L("conns.clear"))
                }
            }
            .padding(.bottom, Space.s)

            HStack(spacing: Space.l) {
                FieldBox(icon: .search, height: ControlHeight.regular) {
                    TextField(L("conns.search"), text: $query)
                }
                Segmented(
                    items: [
                        .init(value: Filter.all, title: L("conns.filter_all")),
                        .init(value: .active, title: L("conns.filter_active")),
                        .init(value: .closed, title: L("conns.filter_closed")),
                        .init(value: .failed, title: L("conns.filter_failed")),
                    ],
                    selection: filter,
                    compact: true
                ) { filter = $0 }
                .frame(width: ui(300))
            }

            table
        }
        .onAppear { model.refreshConnections() }
    }

    private func subtitle(active: Int, failed: Int, total: Int) -> String {
        if total == 0 && !model.connected { return L("conns.subtitle_idle") }
        return L("conns.subtitle", active, total - active - failed, failed)
    }

    private var visible: [ConnectionInfo] {
        let q = query.trimmingCharacters(in: .whitespaces)
        let list = model.connections.filter { c in
            switch filter {
            case .all: break
            case .active: if c.state != .active { return false }
            case .closed: if c.state != .closed { return false }
            case .failed: if c.state != .failed { return false }
            }
            guard !q.isEmpty else { return true }
            return [c.host, c.process, c.rule, c.rulePayload, c.chain.joined(separator: " "), c.error ?? ""]
                .contains { $0.localizedCaseInsensitiveContains(q) }
        }
        let s = sort
        return list.stableSorted { a, b in
            switch s.key {
            case .host: s.order(a.host, b.host) ?? s.order(a.port, b.port)
            case .route: s.order(a.rule, b.rule) ?? s.order(a.rulePayload, b.rulePayload) ?? s.order(a.chain.last ?? "", b.chain.last ?? "")
            case .traffic: s.order(a.download + a.upload, b.download + b.upload)
            case .time: s.order(a.start, b.start)
            }
        }
    }

    private var table: some View {
        let list = visible
        return VStack(spacing: 0) {
            ConnHeader(sort: $sort)
            if model.connections.isEmpty {
                EmptyState(icon: .activity, text: model.connected ? L("conns.waiting") : L("conns.empty"))
            } else if list.isEmpty {
                EmptyState(icon: .search, text: L("conns.no_match"))
            } else {
                LazyVStack(spacing: 0) {
                    ForEach(list.prefix(limit), id: \.id) { c in
                        ConnRow(conn: c, onSearch: { query = $0 })
                    }
                }
                .padding(.vertical, Space.s)
                if list.count > limit {
                    Text(L("conns.more", list.count - limit))
                        .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                        .padding(.bottom, Space.l)
                }
            }
        }
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }
}

private enum ConnCol {
    /// 规则与线路合为一列（两行），给目标列留出空间
    static var route: CGFloat { ui(250) }
    static var traffic: CGFloat { ui(118) }
    static var time: CGFloat { ui(60) }
    static var actions: CGFloat { ui(58) }
}

private struct ConnHeader: View {
    @Binding var sort: TableSort<ConnectionsView.SortKey>

    var body: some View {
        HStack(spacing: Space.l) {
            SortHeaderCell(title: L("conns.col_host"), key: .host, sort: $sort)
                .frame(maxWidth: .infinity, alignment: .leading)
            SortHeaderCell(title: L("conns.col_route"), key: .route, sort: $sort)
                .frame(width: ConnCol.route, alignment: .leading)
            SortHeaderCell(title: L("conns.col_traffic"), key: .traffic, sort: $sort, defaultAscending: false, alignment: .trailing)
                .frame(width: ConnCol.traffic, alignment: .trailing)
            SortHeaderCell(title: L("conns.col_time"), key: .time, sort: $sort, defaultAscending: false, alignment: .trailing)
                .frame(width: ConnCol.time, alignment: .trailing)
            Color.clear.frame(width: ConnCol.actions)
        }
        .font(.system(size: FontSize.caption, weight: .semibold))
        .tracking(ui(0.8))
        .foregroundStyle(Theme.text3)
        .padding(.leading, Space.s + Space.l + ui(3) + Space.l) // 与行内状态条后的内容对齐：外边距 + 内边距 + 状态条宽 3 + 间距
        .padding(.trailing, Space.xl)
        .frame(height: RowHeight.compact)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.stroke).frame(height: 1) }
    }
}

private struct ConnRow: View {
    @Environment(AppModel.self) private var model
    let conn: ConnectionInfo
    let onSearch: (String) -> Void
    @State private var hovering = false

    var body: some View {
        let c = conn
        HStack(spacing: Space.l) {
            Capsule().fill(stateColor).frame(width: ui(3), height: ui(26))

            HStack(spacing: Space.l) {
                // 目标：主机 + 进程 / 协议，失败时第二行为原因
                VStack(alignment: .leading, spacing: Space.xs) {
                    HStack(spacing: 0) {
                        Text(c.host.isEmpty ? "—" : c.host).font(.system(size: FontSize.body, weight: .medium)).foregroundStyle(Theme.text)
                        if !c.port.isEmpty { Text(":\(c.port)").font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3) }
                    }
                    .lineLimit(1)
                    if let e = c.error {
                        Text(e).font(.system(size: FontSize.caption)).foregroundStyle(Theme.red).lineLimit(1).help(e)
                    } else {
                        Text(meta).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3).lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                // 规则与线路：第一行命中的规则，第二行「分组 → 节点」
                VStack(alignment: .leading, spacing: Space.xs) {
                    HStack(spacing: Space.s) {
                        if !c.rule.isEmpty {
                            Text(c.rule)
                                .font(.system(size: FontSize.caption, weight: .semibold, design: .monospaced))
                                .foregroundStyle(c.rule == "MATCH" ? Theme.amber : Theme.text2)
                                .padding(.horizontal, Space.s)
                                .frame(height: ControlHeight.tag)
                                .background(c.rule == "MATCH" ? Theme.amberSoft : Theme.inset, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
                                .help(c.rule == "MATCH" ? L("conns.match_hint") : "")
                        }
                        Text(c.rulePayload.isEmpty ? (c.rule.isEmpty ? "—" : "") : c.rulePayload)
                            .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).lineLimit(1).truncationMode(.middle)
                    }
                    chain
                }
                .frame(width: ConnCol.route, alignment: .leading)

                VStack(alignment: .trailing, spacing: Space.xs) {
                    HStack(spacing: Space.xs) {
                        if c.state == .active && c.downSpeed > 0 {
                            Text(Fmt.speed(c.downSpeed)).foregroundStyle(Theme.accentText)
                        }
                        Text("↓ " + Fmt.bytes(c.download)).foregroundStyle(Theme.text)
                    }
                    Text("↑ " + Fmt.bytes(c.upload)).foregroundStyle(Theme.text3)
                }
                .font(.system(size: FontSize.caption).monospacedDigit())
                .lineLimit(1)
                .frame(width: ConnCol.traffic, alignment: .trailing)

                Text(timeText)
                    .font(.system(size: FontSize.caption).monospacedDigit())
                    .foregroundStyle(Theme.text3)
                    .lineLimit(1)
                    .frame(width: ConnCol.time, alignment: .trailing)

                HStack(spacing: Space.xxs) {
                    if c.state == .active {
                        Button { model.closeConnection(c.id) } label: { Icon(.close, size: IconSize.s, weight: IconWeight.bold) }
                            .buttonStyle(IconButtonStyle(size: ControlHeight.small))
                            .help(L("conns.close"))
                            .accessibilityLabel(L("conns.close"))
                    } else {
                        Color.clear.frame(width: ControlHeight.small, height: ControlHeight.small)
                    }
                    actionsMenu
                }
                .frame(width: ConnCol.actions, alignment: .trailing)
                .opacity(hovering ? 1 : 0.55)
            }
        }
        .padding(.leading, Space.l)
        .padding(.trailing, Space.l)
        .frame(height: RowHeight.double)
        .background(hovering ? Theme.inset.opacity(0.7) : .clear, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        .padding(.horizontal, Space.s)
        .onHover { hovering = $0 }
        .contextMenu { menuItems }
    }

    private var stateColor: Color {
        switch conn.state {
        case .active: Theme.accent
        case .closed: Theme.strokeStrong
        case .failed: Theme.red
        }
    }

    private var meta: String {
        [conn.process, conn.network.uppercased()].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// 线路：策略分组 → 最终节点（中间的嵌套分组省略，悬停可看完整路径），节点加粗
    private var chain: some View {
        let parts = conn.chain.count > 2 ? [conn.chain[0], conn.chain[conn.chain.count - 1]] : conn.chain
        return HStack(spacing: Space.xs) {
            if parts.isEmpty {
                Text("—").foregroundStyle(Theme.text3)
            } else {
                ForEach(Array(parts.enumerated()), id: \.offset) { i, p in
                    if i > 0 { Icon(.chevronRight, size: IconSize.xs).foregroundStyle(Theme.text3) }
                    Text(p)
                        .fontWeight(i == parts.count - 1 ? .semibold : .regular)
                        .foregroundStyle(i == parts.count - 1 ? Theme.text : Theme.text2)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }
        }
        .font(.system(size: FontSize.caption))
        .help(conn.chain.joined(separator: " → "))
    }

    private var timeText: String {
        if conn.state == .active {
            return Fmt.shortDuration(max(0, Int64(Date().timeIntervalSince1970) - conn.start))
        }
        return Fmt.relative(conn.start)
    }

    private var actionsMenu: some View {
        Menu { menuItems } label: {
            Icon(.more, size: IconSize.m).foregroundStyle(Theme.text2).frame(width: ControlHeight.small, height: ControlHeight.small).contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .pointer()
        .accessibilityLabel(L("common.more"))
    }

    @ViewBuilder private var menuItems: some View {
        if !conn.host.isEmpty {
            Menu(L("conns.add_rule")) {
                if model.isDomain(conn.host) {
                    // 直接生效，不离开当前页面；底部可以撤销
                    RouteMenuItems(route: nil) { model.setDomainRoute(conn.host, app: "", route: $0) }
                } else {
                    Button(L("custom.target_proxy")) { model.addRule(for: conn, target: .proxy) }
                    Button(L("custom.target_direct")) { model.addRule(for: conn, target: .direct) }
                    Button(L("custom.target_reject")) { model.addRule(for: conn, target: .reject) }
                }
            }
            Button(L("conns.test_host")) {
                model.pendingProbeTarget = conn.port.isEmpty ? conn.host : "\(conn.host):\(conn.port)"
                model.tab = .rules
            }
            Button(L("conns.copy_host")) {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(conn.host, forType: .string)
            }
            Button(L("conns.filter_host")) { onSearch(conn.host) }
        }
        if conn.state == .active {
            Divider()
            Button(L("conns.close"), role: .destructive) { model.closeConnection(conn.id) }
        }
    }
}
