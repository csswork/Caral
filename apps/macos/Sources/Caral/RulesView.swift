import CaralCore
import SwiftUI

/// 规则页：规则集（rule-providers）+ 按顺序排列的规则。连接时显示内核中实际生效的规则，未连接时显示订阅里的规则。
struct RulesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var policy = Policy.all
    /// 默认按匹配顺序（序号）
    @State private var sort = TableSort(key: SortKey.index, ascending: true)

    /// 按命中后的去向筛选
    enum Policy: Hashable { case all, proxy, direct, reject }
    enum SortKey: Hashable { case index, kind, payload, proxy }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xl) {
            PageHeader(title: L("rules.title"), subtitle: subtitle) {
                Button { model.refreshRules() } label: {
                    if model.loadingRules {
                        ProgressView().controlSize(.small)
                    } else {
                        Icon(.refresh, size: IconSize.m)
                    }
                }
                .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                .disabled(model.loadingRules)
                .help(L("rules.reload"))
                .accessibilityLabel(L("rules.reload"))
            }
            .padding(.bottom, Space.s)

            RuleTester()

            FallbackSection()

            CustomRulesSection()

            if !model.ruleProviders.isEmpty { providers }

            HStack(spacing: Space.l) {
                FieldBox(icon: .search, height: ControlHeight.regular) {
                    TextField(L("rules.search"), text: $query)
                }
                Segmented(
                    items: [
                        .init(value: Policy.all, title: L("rules.filter_all")),
                        .init(value: .proxy, title: L("rules.filter_proxy")),
                        .init(value: .direct, title: L("rules.filter_direct")),
                        .init(value: .reject, title: L("rules.filter_reject")),
                    ],
                    selection: policy,
                    compact: true
                ) { policy = $0 }
                .frame(width: ui(280))
            }

            rulesTable
        }
        .task(id: "\(model.connected)-\(model.status?.profileId ?? "")") { model.refreshRules() }
    }

    private var subtitle: String {
        let base = L("rules.subtitle", model.rules.count)
        return model.connected ? base : base + " · " + L("rules.from_profile")
    }

    // MARK: - 规则集

    private var providers: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack {
                SectionLabel(text: L("rules.providers", model.ruleProviders.count))
                Spacer()
                Button {
                    model.updateRuleProviders(model.ruleProviders.map(\.name))
                } label: {
                    IconLabel(icon: .refresh, text: L("rules.update_all"), size: ui(13))
                }
                .buttonStyle(SecondaryButtonStyle())
                .disabled(!model.connected || !model.updatingProviders.isEmpty)
                .help(model.connected ? "" : L("rules.connect_to_update"))
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: ui(230)), spacing: Space.l)], spacing: Space.l) {
                ForEach(model.ruleProviders, id: \.name) { p in
                    ProviderCard(provider: p)
                }
            }
        }
    }

    // MARK: - 规则表

    private var rulesTable: some View {
        let list = visible
        return VStack(spacing: 0) {
            RuleHeader(count: list.count, sort: $sort)
            if model.rules.isEmpty {
                EmptyState(icon: .filter, text: model.loadingRules ? L("rules.loading") : L("rules.empty"))
            } else if list.isEmpty {
                EmptyState(icon: .search, text: L("rules.no_match"))
            } else {
                LazyVStack(spacing: 0) {
                    ForEach(list, id: \.index) { item in
                        RuleRow(index: item.index, rule: item.rule)
                    }
                }
                .padding(.vertical, Space.s)
            }
        }
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }

    /// 保留原始序号（规则按顺序匹配，序号有意义），再按搜索与去向筛选，最后按所选列排序。
    private var visible: [(index: Int, rule: RuleItem)] {
        let q = query.trimmingCharacters(in: .whitespaces)
        let list: [(index: Int, rule: RuleItem)] = model.rules.enumerated().compactMap { i, r in
            if policy != .all, RuleStyle.policy(of: r.proxy) != policy { return nil }
            if !q.isEmpty,
               !(r.payload.localizedCaseInsensitiveContains(q) || r.kind.localizedCaseInsensitiveContains(q) || r.proxy.localizedCaseInsensitiveContains(q)) {
                return nil
            }
            return (i + 1, r)
        }
        let s = sort
        return list.stableSorted { a, b in
            switch s.key {
            case .index: s.order(a.index, b.index)
            case .kind: s.order(a.rule.kind, b.rule.kind) ?? s.order(a.index, b.index)
            case .payload: s.order(a.rule.payload, b.rule.payload) ?? s.order(a.index, b.index)
            case .proxy: s.order(a.rule.proxy, b.rule.proxy) ?? s.order(a.index, b.index)
            }
        }
    }
}

/// 策略的归类与配色：直连薄荷、拒绝玫瑰、其余（代理分组）紫色。
enum RuleStyle {
    /// 内置策略精确判断；分组按名称关键词判断（订阅常把直连做成「🎯 Direct」「全球直连」这样的分组）。
    static func policy(of proxy: String) -> RulesView.Policy {
        switch proxy.uppercased() {
        case "DIRECT": return .direct
        case "REJECT", "REJECT-DROP", "REJECT-TINYGIF", "PASS": return .reject
        default: break
        }
        let n = proxy.lowercased()
        if ["direct", "直连", "直連"].contains(where: n.contains) { return .direct }
        if ["reject", "block", "拦截", "攔截", "广告", "廣告"].contains(where: n.contains) { return .reject }
        return .proxy
    }

    static func tint(_ proxy: String) -> (Color, Color) {
        switch policy(of: proxy) {
        case .direct: (Theme.mint, Theme.mintSoft)
        case .reject: (Theme.red, Theme.redSoft)
        default: (Theme.accentText, Theme.accentSoft)
        }
    }
}

private enum RuleCol {
    static var index: CGFloat { ui(44) }
    static var kind: CGFloat { ui(132) }
    static var proxy: CGFloat { ui(170) }
}

private struct RuleHeader: View {
    let count: Int
    @Binding var sort: TableSort<RulesView.SortKey>

    var body: some View {
        HStack(spacing: Space.l) {
            SortHeaderCell(title: "#", key: .index, sort: $sort, alignment: .trailing)
                .frame(width: RuleCol.index, alignment: .trailing)
            SortHeaderCell(title: L("rules.col_kind"), key: .kind, sort: $sort)
                .frame(width: RuleCol.kind, alignment: .leading)
            SortHeaderCell(title: L("rules.col_payload", count), key: .payload, sort: $sort)
                .frame(maxWidth: .infinity, alignment: .leading)
            SortHeaderCell(title: L("rules.col_proxy"), key: .proxy, sort: $sort)
                .frame(width: RuleCol.proxy, alignment: .leading)
        }
        .font(.system(size: FontSize.caption, weight: .semibold))
        .tracking(ui(0.8))
        .foregroundStyle(Theme.text3)
        .padding(.horizontal, Space.xl)
        .frame(height: RowHeight.compact)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.stroke).frame(height: 1) }
    }
}

private struct RuleRow: View {
    let index: Int
    let rule: RuleItem
    @State private var hovering = false

    var body: some View {
        let (fg, bg) = RuleStyle.tint(rule.proxy)
        HStack(spacing: Space.l) {
            Text("\(index)")
                .font(.system(size: FontSize.caption, weight: .medium, design: .monospaced))
                .foregroundStyle(Theme.text3)
                .frame(width: RuleCol.index, alignment: .trailing)
            // 自定义规则：类型标签用紫色，与订阅规则区分
            Text(rule.kind)
                .font(.system(size: FontSize.caption, weight: .semibold, design: .monospaced))
                .foregroundStyle(rule.custom ? Theme.accentText : Theme.text2)
                .lineLimit(1)
                .padding(.horizontal, Space.m)
                .frame(height: ControlHeight.tag)
                .background(rule.custom ? Theme.accentSoft : Theme.inset, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
                .help(rule.custom ? L("custom.badge") : "")
                .frame(width: RuleCol.kind, alignment: .leading)
            Text(rule.payload.isEmpty ? "—" : rule.payload)
                .font(.system(size: FontSize.body))
                .foregroundStyle(rule.payload.isEmpty ? Theme.text3 : Theme.text)
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(rule.proxy)
                .font(.system(size: FontSize.footnote, weight: .semibold))
                .foregroundStyle(fg)
                .lineLimit(1)
                .padding(.horizontal, Space.m)
                .frame(height: ControlHeight.tag)
                .background(bg, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
                .frame(width: RuleCol.proxy, alignment: .leading)
        }
        .padding(.horizontal, Space.l)
        .frame(height: RowHeight.compact)
        .background(hovering ? Theme.inset.opacity(0.7) : .clear, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        .padding(.horizontal, Space.s)
        .onHover { hovering = $0 }
    }
}

/// 规则集卡片：名称、类型、条数、更新时间与更新按钮。
private struct ProviderCard: View {
    @Environment(AppModel.self) private var model
    let provider: RuleProviderInfo

    var body: some View {
        let p = provider
        let updating = model.updatingProviders.contains(p.name)
        Card(padding: ui(14)) {
            VStack(alignment: .leading, spacing: Space.l) {
                HStack(spacing: Space.m) {
                    Icon(.layers, size: IconSize.m).foregroundStyle(Theme.accentText)
                    Text(p.name).font(.system(size: FontSize.body, weight: .semibold)).lineLimit(1)
                    Spacer(minLength: ui(4))
                    if p.vehicle == "http" {
                        Button { model.updateRuleProviders([p.name]) } label: {
                            if updating { ProgressView().controlSize(.mini) } else { Icon(.refresh, size: IconSize.s) }
                        }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.small))
                        .disabled(updating || !model.connected)
                        .help(model.connected ? L("rules.update") : L("rules.connect_to_update"))
                        .accessibilityLabel(L("rules.update"))
                    }
                }
                HStack(spacing: Space.s) {
                    if !p.behavior.isEmpty { Tag(text: p.behavior) }
                    if !p.vehicle.isEmpty { Tag(text: p.vehicle) }
                    Spacer(minLength: ui(4))
                    if let c = p.count { Text(L("rules.count", c)).font(.system(size: FontSize.footnote, weight: .medium).monospacedDigit()).foregroundStyle(Theme.text) }
                }
                MetaLine(items: [p.updatedAt.map { L("subs.updated", Fmt.relative($0)) } ?? L("rules.not_loaded")])
            }
        }
    }
}
