import AppKit
import CaralCore
import SwiftUI

/// 规则页的「兜底域名」：没有命中任何具体规则、走了默认策略的域名（来自连接记录）。
/// 可以让 AI 批量判断该走代理 / 直连 / 拒绝，勾选后一次性加入自定义规则。
struct FallbackSection: View {
    @Environment(AppModel.self) private var model

    /// 一次最多列出的行数
    private let limit = 50
    @State private var confirmingClear = false
    /// 两张表各自的排序，默认按次数从多到少
    @State private var pendingSort = TableSort(key: BatchSortKey.count, ascending: false)
    @State private var aiSort = TableSort(key: BatchSortKey.count, ascending: false)

    var body: some View {
        let list = model.pendingFallbackDomains
        // 已有 AI 建议的单独成表，原表只留还没判断的
        let judged = list.filter { model.batchResults[$0.domain] != nil }
        let unjudged = sorted(list.filter { model.batchResults[$0.domain] == nil }, by: pendingSort)
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.m) {
                SectionLabel(text: L("batch.title", list.count))
                Spacer()
                Button { model.refreshFallbackDomains() } label: { Icon(.refresh, size: IconSize.m) }
                    .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                    .help(L("rules.reload"))
                    .accessibilityLabel(L("rules.reload"))
                Button { confirmingClear = true } label: { Icon(.trash, size: IconSize.m) }
                    .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                    .disabled(model.fallbackDomains.isEmpty)
                    .help(L("batch.clear"))
                    .accessibilityLabel(L("batch.clear"))
                if model.aiConfig.enabled {
                    Button { model.requestBatch() } label: {
                        HStack(spacing: Space.s) {
                            if model.batchJudging { ProgressView().controlSize(.small) } else { Icon(.sparkles, size: IconSize.m) }
                            Text(model.batchJudging ? L("batch.judging") : L("batch.ask"))
                        }
                    }
                    .buttonStyle(SecondaryButtonStyle())
                    .disabled(unjudged.isEmpty || model.batchJudging || !model.aiConfig.hasKey || model.batchPending != nil)
                    .help(model.aiConfig.hasKey ? "" : L("error.ai_no_key"))
                }
            }

            VStack(alignment: .leading, spacing: 0) {
                VStack(alignment: .leading, spacing: Space.s) {
                    Text(model.aiConfig.enabled ? L("batch.hint") : L("batch.hint_off"))
                    HStack(alignment: .firstTextBaseline, spacing: Space.s) {
                        Icon(.lock, size: IconSize.xs)
                        Text(L("batch.storage"))
                    }
                }
                .font(.system(size: FontSize.footnote))
                .foregroundStyle(Theme.text3)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, Space.xl)
                .padding(.vertical, Space.l)

                if let pending = model.batchPending {
                    RowDivider(inset: 0)
                    BatchConfirmBox(queries: pending).padding(Space.l)
                }

                if list.isEmpty || unjudged.isEmpty {
                    RowDivider(inset: 0)
                    Text(list.isEmpty ? (model.connected ? L("batch.empty") : L("batch.empty_idle")) : L("batch.all_judged"))
                        .font(.system(size: FontSize.body))
                        .foregroundStyle(Theme.text2)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(Space.xl)
                } else {
                    PendingHeader(sort: $pendingSort)
                    ForEach(unjudged.prefix(limit), id: \.domain) { d in
                        PendingRow(domain: d)
                    }
                    if unjudged.count > limit {
                        Text(L("conns.more", unjudged.count - limit))
                            .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, Space.l)
                    }
                }
            }
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))

            if !judged.isEmpty {
                suggestions(sorted(judged, by: aiSort))
                    .padding(.top, Space.m)
            }
        }
        .task(id: model.connected) { model.refreshFallbackDomains() }
        .alert(L("batch.clear_confirm"), isPresented: $confirmingClear) {
            Button(L("batch.clear"), role: .destructive) { model.clearFallbackDomains() }
            Button(L("common.cancel"), role: .cancel) {}
        } message: {
            Text(L("batch.clear_hint"))
        }
    }

    // MARK: - AI 建议表

    /// 已有 AI 判断结果的域名：每行建议后面直接给出操作，也可勾选后批量添加。
    private func suggestions(_ list: [FallbackDomainInfo]) -> some View {
        let selectable = list.filter { d in
            guard let v = model.batchResults[d.domain] else { return false }
            return v.suggestion != .keep && v.ruleKind != nil && !model.aiMatchesCurrent(d.domain, v)
        }
        let selected = selectable.filter { model.batchSelected.contains($0.domain) }.count
        return VStack(alignment: .leading, spacing: Space.l) {
            SectionLabel(text: L("batch.ai_title", list.count))
            VStack(alignment: .leading, spacing: 0) {
                Text(L("batch.ai_hint"))
                    .font(.system(size: FontSize.footnote))
                    .foregroundStyle(Theme.text3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, Space.xl)
                    .padding(.vertical, Space.l)
                SuggestionHeader(
                    sort: $aiSort,
                    allSelected: !selectable.isEmpty && selected == selectable.count,
                    canSelect: !selectable.isEmpty,
                    onToggleAll: {
                        if selected == selectable.count {
                            model.batchSelected.subtract(selectable.map(\.domain))
                        } else {
                            model.batchSelected.formUnion(selectable.map(\.domain))
                        }
                    }
                )
                ForEach(list, id: \.domain) { d in
                    if let v = model.batchResults[d.domain] {
                        SuggestionRow(domain: d, verdict: v)
                    }
                }
                if selected > 0 {
                    RowDivider(inset: 0)
                    HStack(spacing: Space.m) {
                        Text(L("batch.selected", selected)).font(.system(size: FontSize.body, weight: .medium))
                        Button(L("batch.clear_selection")) { model.batchSelected.removeAll() }.buttonStyle(LinkButtonStyle())
                        Spacer()
                        Button { model.applyBatch() } label: {
                            IconLabel(icon: .plus, text: L("batch.apply", selected))
                        }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(model.savingCustomRules)
                    }
                    .padding(.horizontal, Space.xl)
                    .padding(.vertical, Space.l)
                }
            }
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        }
    }

    // MARK: - 排序

    private func sorted(_ list: [FallbackDomainInfo], by s: TableSort<BatchSortKey>) -> [FallbackDomainInfo] {
        list.stableSorted { a, b in
            switch s.key {
            case .domain: s.order(a.domain, b.domain)
            case .count: s.order(a.count, b.count) ?? s.order(a.lastSeen, b.lastSeen)
            case .route: s.order(BatchText.route(a), BatchText.route(b)) ?? s.order(b.count, a.count)
            case .seen: s.order(a.lastSeen, b.lastSeen)
            case .ai: aiOrder(a, b, s)
            }
        }
    }
    /// 按建议（代理、直连、拒绝、保持）排，同类再按把握
    private func aiOrder(_ a: FallbackDomainInfo, _ b: FallbackDomainInfo, _ s: TableSort<BatchSortKey>) -> Bool? {
        guard let va = model.batchResults[a.domain], let vb = model.batchResults[b.domain] else { return nil }
        return s.order(BatchText.rank(va.suggestion), BatchText.rank(vb.suggestion)) ?? s.order(va.confidence, vb.confidence)
    }
}

enum BatchSortKey: Hashable { case domain, count, route, seen, ai }

// MARK: - 文案与配色

@MainActor
private enum BatchText {
    /// 当前大致走向（不显示节点名）
    static func route(_ d: FallbackDomainInfo) -> String {
        let exit = d.exit.uppercased()
        if exit == "DIRECT" { return L("custom.target_direct") }
        if exit.hasPrefix("REJECT") { return L("custom.target_reject") }
        return exit.isEmpty ? "—" : L("custom.target_proxy")
    }

    static func suggestion(_ s: AiSuggestion) -> String {
        switch s {
        case .proxy: L("custom.target_proxy")
        case .direct: L("custom.target_direct")
        case .reject: L("custom.target_reject")
        case .keep: L("ai.keep")
        }
    }

    /// 排序用：代理、直连、拒绝、保持
    static func rank(_ s: AiSuggestion) -> Int {
        switch s {
        case .proxy: 0
        case .direct: 1
        case .reject: 2
        case .keep: 3
        }
    }

    static func tint(_ s: AiSuggestion) -> (Color, Color) {
        switch s {
        case .direct: (Theme.mint, Theme.mintSoft)
        case .reject: (Theme.red, Theme.redSoft)
        case .proxy: (Theme.accentText, Theme.accentSoft)
        case .keep: (Theme.text2, Theme.inset)
        }
    }

    static func rule(_ v: AiVerdictInfo) -> String {
        guard v.suggestion != .keep, let kind = v.ruleKind else { return v.reason }
        return "\(CustomRuleText.kind(kind)) \(v.ruleValue) · \(v.reason)"
    }
}

private enum BatchCol {
    static var check: CGFloat { IconSize.l }
    static var count: CGFloat { ui(52) }
    static var route: CGFloat { ui(64) }
    static var seen: CGFloat { ui(96) }
    static var verdict: CGFloat { ui(250) }
    static var action: CGFloat { ui(116) }
}

private struct TableHeaderStyle: ViewModifier {
    func body(content: Content) -> some View {
        content
            .font(.system(size: FontSize.caption, weight: .semibold))
            .tracking(ui(0.8))
            .foregroundStyle(Theme.text3)
            .padding(.horizontal, Space.xl)
            .frame(height: RowHeight.compact)
            .overlay(alignment: .top) { Rectangle().fill(Theme.stroke).frame(height: 1) }
            .overlay(alignment: .bottom) { Rectangle().fill(Theme.stroke).frame(height: 1) }
    }
}

// MARK: - 待判断表

private struct PendingHeader: View {
    @Binding var sort: TableSort<BatchSortKey>

    var body: some View {
        HStack(spacing: Space.l) {
            SortHeaderCell(title: L("batch.col_domain"), key: .domain, sort: $sort)
                .frame(maxWidth: .infinity, alignment: .leading)
            SortHeaderCell(title: L("batch.col_count"), key: .count, sort: $sort, defaultAscending: false, alignment: .trailing)
                .frame(width: BatchCol.count, alignment: .trailing)
            SortHeaderCell(title: L("batch.col_route"), key: .route, sort: $sort)
                .frame(width: BatchCol.route, alignment: .leading)
            SortHeaderCell(title: L("batch.col_seen"), key: .seen, sort: $sort, defaultAscending: false, alignment: .trailing)
                .frame(width: BatchCol.seen, alignment: .trailing)
        }
        .modifier(TableHeaderStyle())
    }
}

private struct PendingRow: View {
    let domain: FallbackDomainInfo
    @State private var hovering = false

    var body: some View {
        let d = domain
        HStack(spacing: Space.l) {
            Text(d.domain)
                .font(.system(size: FontSize.body, weight: .medium))
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text("×\(d.count)")
                .font(.system(size: FontSize.footnote).monospacedDigit())
                .foregroundStyle(Theme.text3)
                .frame(width: BatchCol.count, alignment: .trailing)
            Text(BatchText.route(d))
                .font(.system(size: FontSize.footnote))
                .foregroundStyle(Theme.text2)
                .lineLimit(1)
                .frame(width: BatchCol.route, alignment: .leading)
                .help(d.exit)
            Text(Fmt.relative(d.lastSeen))
                .font(.system(size: FontSize.footnote).monospacedDigit())
                .foregroundStyle(Theme.text3)
                .lineLimit(1)
                .frame(width: BatchCol.seen, alignment: .trailing)
        }
        .padding(.horizontal, Space.xl)
        .frame(height: RowHeight.single)
        .background(hovering ? Theme.inset.opacity(0.5) : .clear)
        .onHover { hovering = $0 }
    }
}

// MARK: - AI 建议表

private struct SuggestionHeader: View {
    @Binding var sort: TableSort<BatchSortKey>
    let allSelected: Bool
    let canSelect: Bool
    let onToggleAll: () -> Void

    var body: some View {
        HStack(spacing: Space.l) {
            Group {
                if canSelect {
                    CheckBox(checked: allSelected, action: onToggleAll).help(L("batch.select_all"))
                } else {
                    Color.clear
                }
            }
            .frame(width: BatchCol.check, height: BatchCol.check)
            SortHeaderCell(title: L("batch.col_domain"), key: .domain, sort: $sort)
                .frame(maxWidth: .infinity, alignment: .leading)
            SortHeaderCell(title: L("batch.col_count"), key: .count, sort: $sort, defaultAscending: false, alignment: .trailing)
                .frame(width: BatchCol.count, alignment: .trailing)
            SortHeaderCell(title: L("batch.col_ai"), key: .ai, sort: $sort)
                .frame(width: BatchCol.verdict, alignment: .leading)
            Text(L("batch.col_action")).frame(width: BatchCol.action, alignment: .leading)
        }
        .modifier(TableHeaderStyle())
    }
}

private struct SuggestionRow: View {
    @Environment(AppModel.self) private var model
    let domain: FallbackDomainInfo
    let verdict: AiVerdictInfo
    @State private var hovering = false

    var body: some View {
        let d = domain
        let v = verdict
        let unchanged = v.suggestion == .keep || model.aiMatchesCurrent(d.domain, v)
        let actionable = !unchanged && v.ruleKind != nil
        HStack(spacing: Space.l) {
            Group {
                if actionable {
                    CheckBox(checked: model.batchSelected.contains(d.domain)) {
                        if model.batchSelected.contains(d.domain) { model.batchSelected.remove(d.domain) } else { model.batchSelected.insert(d.domain) }
                    }
                } else {
                    Color.clear
                }
            }
            .frame(width: BatchCol.check, height: BatchCol.check)

            Text(d.domain)
                .font(.system(size: FontSize.body, weight: .medium))
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)

            Text("×\(d.count)")
                .font(.system(size: FontSize.footnote).monospacedDigit())
                .foregroundStyle(Theme.text3)
                .frame(width: BatchCol.count, alignment: .trailing)

            // 建议：服务名、当前 → 建议、把握；第二行为规则与理由
            VStack(alignment: .leading, spacing: Space.xxs) {
                HStack(spacing: Space.s) {
                    Text(v.service).font(.system(size: FontSize.footnote, weight: .semibold)).lineLimit(1)
                    Text(BatchText.route(d))
                        .font(.system(size: FontSize.caption))
                        .foregroundStyle(Theme.text3)
                        .help(d.exit)
                    Icon(.arrowRight, size: IconSize.xs).foregroundStyle(Theme.text3)
                    let (fg, bg) = BatchText.tint(v.suggestion)
                    Tag(text: BatchText.suggestion(v.suggestion), tint: fg, background: bg)
                    Text(L("ai.confidence", Int((v.confidence * 100).rounded())))
                        .font(.system(size: FontSize.caption).monospacedDigit())
                        .foregroundStyle(Theme.text3)
                        .lineLimit(1)
                }
                Text(BatchText.rule(v))
                    .font(.system(size: FontSize.caption))
                    .foregroundStyle(Theme.text3)
                    .lineLimit(1)
                    .help(v.reason)
            }
            .frame(width: BatchCol.verdict, alignment: .leading)

            action(unchanged: unchanged, actionable: actionable)
                .frame(width: BatchCol.action, alignment: .leading)
        }
        .padding(.horizontal, Space.xl)
        .frame(height: RowHeight.double)
        .background(hovering ? Theme.inset.opacity(0.5) : .clear)
        .onHover { hovering = $0 }
        .contextMenu { menuItems(actionable: actionable) }
    }

    /// 建议后面的操作：直接添加，或修改后添加；与当前一致时提示无需修改。
    @ViewBuilder private func action(unchanged: Bool, actionable: Bool) -> some View {
        if actionable {
            HStack(spacing: Space.xxs) {
                Button { model.applyAiSuggestion(domain.domain) } label: {
                    IconLabel(icon: .plus, text: L("batch.add_one"), size: IconSize.s, spacing: Space.xs)
                }
                .buttonStyle(SecondaryButtonStyle(compact: true))
                .disabled(model.savingCustomRules)
                .help(L("batch.add_one_hint"))
                Menu { menuItems(actionable: actionable) } label: {
                    Icon(.more, size: IconSize.m).foregroundStyle(Theme.text2)
                        .frame(width: ControlHeight.small, height: ControlHeight.small)
                        .contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .pointer()
                .accessibilityLabel(L("common.more"))
            }
        } else {
            Text(unchanged ? L("batch.no_change") : "—")
                .font(.system(size: FontSize.footnote))
                .foregroundStyle(unchanged ? Theme.mint : Theme.text3)
                .lineLimit(1)
        }
    }

    @ViewBuilder private func menuItems(actionable: Bool) -> some View {
        if actionable {
            Button(L("batch.add_one")) { model.applyAiSuggestion(domain.domain) }
            Button(L("batch.edit_add")) { model.addRule(from: verdict, host: domain.domain) }
            Divider()
        }
        Button(L("conns.test_host")) {
            model.pendingProbeTarget = domain.port.isEmpty ? domain.domain : "\(domain.domain):\(domain.port)"
        }
        Button(L("conns.copy_host")) {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(domain.domain, forType: .string)
        }
    }
}

/// 批量发送前确认：原样展示将要发送的全部内容。
private struct BatchConfirmBox: View {
    @Environment(AppModel.self) private var model
    let queries: [AiQueryInfo]

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            Text(L("batch.confirm_title", queries.count, host, model.aiConfig.model))
                .font(.system(size: FontSize.footnote, weight: .semibold))
            ScrollView {
                Text(model.batchPreview(queries))
                    .font(.system(size: FontSize.footnote, design: .monospaced))
                    .foregroundStyle(Theme.text2)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(Space.l)
            }
            .frame(maxHeight: ui(200))
            .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            HStack(spacing: Space.m) {
                Text(L("batch.confirm_note")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                Spacer(minLength: Space.m)
                Button(L("common.cancel")) { model.batchPending = nil }.buttonStyle(SecondaryButtonStyle())
                Button(L("ai.send")) { model.confirmBatch() }.buttonStyle(PrimaryButtonStyle()).disabled(model.batchJudging)
            }
        }
        .padding(Space.l)
        .background(Theme.accentSoft.opacity(0.5), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }

    private var host: String {
        let s = model.aiConfig.baseUrl
        let rest = s.components(separatedBy: "://").last ?? s
        return rest.split(separator: "/").first.map(String.init) ?? rest
    }
}
