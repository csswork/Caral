import AppKit
import CaralCore
import SwiftUI

/// 连接记录：每个请求命中了哪条规则、走了哪条线路、传了多少、是否失败。诊断「为什么打不开 / 为什么慢」的入口。
struct ConnectionsView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var filter = Filter.all

    enum Filter: Hashable { case all, active, closed, failed }

    /// 一次最多渲染的行数（记录本身最多约 700 条）
    private let limit = 300

    var body: some View {
        let all = model.connections
        let active = all.filter { $0.state == .active }.count
        let failed = all.filter { $0.state == .failed }.count
        VStack(alignment: .leading, spacing: 18) {
            PageHeader(title: L("conns.title"), subtitle: subtitle(active: active, failed: failed, total: all.count)) {
                HStack(spacing: 8) {
                    Button {
                        model.closeAllConnections()
                    } label: {
                        IconLabel(icon: .close, text: L("conns.close_all"), size: 13)
                    }
                    .buttonStyle(SecondaryButtonStyle())
                    .disabled(active == 0)
                    Button { model.clearConnectionHistory() } label: { Icon(.trash, size: 15) }
                        .buttonStyle(IconButtonStyle(size: 32))
                        .disabled(all.count == active)
                        .help(L("conns.clear"))
                        .accessibilityLabel(L("conns.clear"))
                }
            }
            .padding(.bottom, 6)

            HStack(spacing: 10) {
                FieldBox(icon: .search, height: 34) {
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
                .frame(width: 300)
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
        return model.connections.filter { c in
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
    }

    private var table: some View {
        let list = visible
        return VStack(spacing: 0) {
            ConnHeader()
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
                .padding(.vertical, 6)
                if list.count > limit {
                    Text(L("conns.more", list.count - limit))
                        .font(.system(size: 12)).foregroundStyle(Theme.text3)
                        .padding(.bottom, 12)
                }
            }
        }
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous).strokeBorder(Theme.stroke))
    }
}

private enum ConnCol {
    /// 规则与线路合为一列（两行），给目标列留出空间
    static let route: CGFloat = 250
    static let traffic: CGFloat = 118
    static let time: CGFloat = 60
    static let actions: CGFloat = 58
}

private struct ConnHeader: View {
    var body: some View {
        HStack(spacing: 14) {
            Text(L("conns.col_host")).frame(maxWidth: .infinity, alignment: .leading)
            Text(L("conns.col_route")).frame(width: ConnCol.route, alignment: .leading)
            Text(L("conns.col_traffic")).frame(width: ConnCol.traffic, alignment: .trailing)
            Text(L("conns.col_time")).frame(width: ConnCol.time, alignment: .trailing)
            Color.clear.frame(width: ConnCol.actions)
        }
        .font(.system(size: 11.5, weight: .semibold))
        .tracking(0.8)
        .foregroundStyle(Theme.text3)
        .padding(.leading, 33) // 与行内状态条后的内容对齐：外边距 6 + 内边距 12 + 状态条 3 + 间距 12
        .padding(.trailing, 16)
        .frame(height: 38)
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
        HStack(spacing: 12) {
            Capsule().fill(stateColor).frame(width: 3, height: 26)

            HStack(spacing: 14) {
                // 目标：主机 + 进程 / 协议，失败时第二行为原因
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 0) {
                        Text(c.host.isEmpty ? "—" : c.host).font(.system(size: 13, weight: .medium)).foregroundStyle(Theme.text)
                        if !c.port.isEmpty { Text(":\(c.port)").font(.system(size: 12)).foregroundStyle(Theme.text3) }
                    }
                    .lineLimit(1)
                    if let e = c.error {
                        Text(e).font(.system(size: 11.5)).foregroundStyle(Theme.red).lineLimit(1).help(e)
                    } else {
                        Text(meta).font(.system(size: 11.5)).foregroundStyle(Theme.text3).lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)

                // 规则与线路：第一行命中的规则，第二行「分组 → 节点」
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 6) {
                        if !c.rule.isEmpty {
                            Text(c.rule)
                                .font(.system(size: 10.5, weight: .semibold, design: .monospaced))
                                .foregroundStyle(c.rule == "MATCH" ? Theme.amber : Theme.text2)
                                .padding(.horizontal, 6)
                                .frame(height: 19)
                                .background(c.rule == "MATCH" ? Theme.amberSoft : Theme.inset, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                                .help(c.rule == "MATCH" ? L("conns.match_hint") : "")
                        }
                        Text(c.rulePayload.isEmpty ? (c.rule.isEmpty ? "—" : "") : c.rulePayload)
                            .font(.system(size: 12)).foregroundStyle(Theme.text2).lineLimit(1).truncationMode(.middle)
                    }
                    chain
                }
                .frame(width: ConnCol.route, alignment: .leading)

                VStack(alignment: .trailing, spacing: 3) {
                    HStack(spacing: 4) {
                        if c.state == .active && c.downSpeed > 0 {
                            Text(Fmt.speed(c.downSpeed)).foregroundStyle(Theme.accentText)
                        }
                        Text("↓ " + Fmt.bytes(c.download)).foregroundStyle(Theme.text)
                    }
                    Text("↑ " + Fmt.bytes(c.upload)).foregroundStyle(Theme.text3)
                }
                .font(.system(size: 11.5).monospacedDigit())
                .lineLimit(1)
                .frame(width: ConnCol.traffic, alignment: .trailing)

                Text(timeText)
                    .font(.system(size: 11.5).monospacedDigit())
                    .foregroundStyle(Theme.text3)
                    .lineLimit(1)
                    .frame(width: ConnCol.time, alignment: .trailing)

                HStack(spacing: 2) {
                    if c.state == .active {
                        Button { model.closeConnection(c.id) } label: { Icon(.close, size: 12, weight: 1.8) }
                            .buttonStyle(IconButtonStyle(size: 26))
                            .help(L("conns.close"))
                            .accessibilityLabel(L("conns.close"))
                    } else {
                        Color.clear.frame(width: 26, height: 26)
                    }
                    actionsMenu
                }
                .frame(width: ConnCol.actions, alignment: .trailing)
                .opacity(hovering ? 1 : 0.55)
            }
        }
        .padding(.leading, 12)
        .padding(.trailing, 10)
        .frame(height: 50)
        .background(hovering ? Theme.inset.opacity(0.7) : .clear, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
        .padding(.horizontal, 6)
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
        return HStack(spacing: 4) {
            if parts.isEmpty {
                Text("—").foregroundStyle(Theme.text3)
            } else {
                ForEach(Array(parts.enumerated()), id: \.offset) { i, p in
                    if i > 0 { Icon(.chevronRight, size: 9).foregroundStyle(Theme.text3) }
                    Text(p)
                        .fontWeight(i == parts.count - 1 ? .semibold : .regular)
                        .foregroundStyle(i == parts.count - 1 ? Theme.text : Theme.text2)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            }
        }
        .font(.system(size: 11.5))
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
            Icon(.more, size: 14).foregroundStyle(Theme.text2).frame(width: 26, height: 26).contentShape(Circle())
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
                Button(L("custom.target_proxy")) { model.addRule(for: conn, target: .proxy) }
                Button(L("custom.target_direct")) { model.addRule(for: conn, target: .direct) }
                Button(L("custom.target_reject")) { model.addRule(for: conn, target: .reject) }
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
