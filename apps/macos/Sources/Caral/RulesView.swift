import CaralCore
import SwiftUI

/// 规则页：规则集（rule-providers）+ 按顺序排列的规则。连接时显示内核中实际生效的规则，未连接时显示订阅里的规则。
struct RulesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var policy = Policy.all

    /// 按命中后的去向筛选
    enum Policy: Hashable { case all, proxy, direct, reject }

    var body: some View {
        VStack(alignment: .leading, spacing: 18) {
            PageHeader(title: L("rules.title"), subtitle: subtitle) {
                Button { model.refreshRules() } label: {
                    if model.loadingRules {
                        ProgressView().controlSize(.small)
                    } else {
                        Icon(.refresh, size: 15)
                    }
                }
                .buttonStyle(IconButtonStyle(size: 32))
                .disabled(model.loadingRules)
                .help(L("rules.reload"))
                .accessibilityLabel(L("rules.reload"))
            }
            .padding(.bottom, 6)

            RuleTester()

            CustomRulesSection()

            if !model.ruleProviders.isEmpty { providers }

            HStack(spacing: 10) {
                FieldBox(icon: .search, height: 34) {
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
                .frame(width: 280)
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
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                SectionLabel(text: L("rules.providers", model.ruleProviders.count))
                Spacer()
                Button {
                    model.updateRuleProviders(model.ruleProviders.map(\.name))
                } label: {
                    IconLabel(icon: .refresh, text: L("rules.update_all"), size: 13)
                }
                .buttonStyle(SecondaryButtonStyle())
                .disabled(!model.connected || !model.updatingProviders.isEmpty)
                .help(model.connected ? "" : L("rules.connect_to_update"))
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 230), spacing: 12)], spacing: 12) {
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
            RuleHeader(count: list.count)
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
                .padding(.vertical, 6)
            }
        }
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous).strokeBorder(Theme.stroke))
    }

    /// 保留原始序号（规则按顺序匹配，序号有意义），再按搜索与去向筛选。
    private var visible: [(index: Int, rule: RuleItem)] {
        let q = query.trimmingCharacters(in: .whitespaces)
        return model.rules.enumerated().compactMap { i, r in
            if policy != .all, RuleStyle.policy(of: r.proxy) != policy { return nil }
            if !q.isEmpty,
               !(r.payload.localizedCaseInsensitiveContains(q) || r.kind.localizedCaseInsensitiveContains(q) || r.proxy.localizedCaseInsensitiveContains(q)) {
                return nil
            }
            return (i + 1, r)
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
    static let index: CGFloat = 44
    static let kind: CGFloat = 132
    static let proxy: CGFloat = 170
}

private struct RuleHeader: View {
    let count: Int

    var body: some View {
        HStack(spacing: 12) {
            Text("#").frame(width: RuleCol.index, alignment: .trailing)
            Text(L("rules.col_kind")).frame(width: RuleCol.kind, alignment: .leading)
            Text(L("rules.col_payload", count)).frame(maxWidth: .infinity, alignment: .leading)
            Text(L("rules.col_proxy")).frame(width: RuleCol.proxy, alignment: .leading)
        }
        .font(.system(size: 11.5, weight: .semibold))
        .tracking(0.8)
        .foregroundStyle(Theme.text3)
        .padding(.horizontal, 18)
        .frame(height: 38)
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.stroke).frame(height: 1) }
    }
}

private struct RuleRow: View {
    let index: Int
    let rule: RuleItem
    @State private var hovering = false

    var body: some View {
        let (fg, bg) = RuleStyle.tint(rule.proxy)
        HStack(spacing: 12) {
            Text("\(index)")
                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
                .foregroundStyle(Theme.text3)
                .frame(width: RuleCol.index, alignment: .trailing)
            // 自定义规则：类型标签用紫色，与订阅规则区分
            Text(rule.kind)
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .foregroundStyle(rule.custom ? Theme.accentText : Theme.text2)
                .lineLimit(1)
                .padding(.horizontal, 7)
                .frame(height: 21)
                .background(rule.custom ? Theme.accentSoft : Theme.inset, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
                .help(rule.custom ? L("custom.badge") : "")
                .frame(width: RuleCol.kind, alignment: .leading)
            Text(rule.payload.isEmpty ? "—" : rule.payload)
                .font(.system(size: 13))
                .foregroundStyle(rule.payload.isEmpty ? Theme.text3 : Theme.text)
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(rule.proxy)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(fg)
                .lineLimit(1)
                .padding(.horizontal, 8)
                .frame(height: 22)
                .background(bg, in: Capsule())
                .frame(width: RuleCol.proxy, alignment: .leading)
        }
        .padding(.horizontal, 12)
        .frame(height: 36)
        .background(hovering ? Theme.inset.opacity(0.7) : .clear, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
        .padding(.horizontal, 6)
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
        Card(padding: 14) {
            VStack(alignment: .leading, spacing: 10) {
                HStack(spacing: 8) {
                    Icon(.layers, size: 14).foregroundStyle(Theme.accentText)
                    Text(p.name).font(.system(size: 13.5, weight: .semibold)).lineLimit(1)
                    Spacer(minLength: 4)
                    if p.vehicle == "http" {
                        Button { model.updateRuleProviders([p.name]) } label: {
                            if updating { ProgressView().controlSize(.mini) } else { Icon(.refresh, size: 13) }
                        }
                        .buttonStyle(IconButtonStyle(size: 26))
                        .disabled(updating || !model.connected)
                        .help(model.connected ? L("rules.update") : L("rules.connect_to_update"))
                        .accessibilityLabel(L("rules.update"))
                    }
                }
                HStack(spacing: 6) {
                    if !p.behavior.isEmpty { Tag(text: p.behavior) }
                    if !p.vehicle.isEmpty { Tag(text: p.vehicle) }
                    Spacer(minLength: 4)
                    if let c = p.count { Text(L("rules.count", c)).font(.system(size: 12, weight: .medium).monospacedDigit()).foregroundStyle(Theme.text) }
                }
                MetaLine(items: [p.updatedAt.map { L("subs.updated", Fmt.relative($0)) } ?? L("rules.not_loaded")])
            }
        }
    }
}
