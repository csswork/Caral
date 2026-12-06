import CaralCore
import SwiftUI

/// 规则页的「兜底域名」：没有命中任何具体规则、走了默认策略的域名（来自连接记录）。
/// 可以让 AI 批量判断该走代理 / 直连 / 拒绝，勾选后一次性加入自定义规则。
struct FallbackSection: View {
    @Environment(AppModel.self) private var model

    /// 一次最多列出的行数
    private let limit = 50
    @State private var confirmingClear = false

    var body: some View {
        let list = model.pendingFallbackDomains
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
                    .disabled(list.isEmpty || model.batchJudging || !model.aiConfig.hasKey || model.batchPending != nil)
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

                if list.isEmpty {
                    RowDivider(inset: 0)
                    Text(model.connected ? L("batch.empty") : L("batch.empty_idle"))
                        .font(.system(size: FontSize.body))
                        .foregroundStyle(Theme.text2)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(Space.xl)
                } else {
                    BatchHeader()
                    ForEach(list.prefix(limit), id: \.domain) { d in
                        BatchRow(domain: d, verdict: model.batchResults[d.domain])
                    }
                    if !model.batchSelected.isEmpty {
                        RowDivider(inset: 0)
                        HStack(spacing: Space.m) {
                            Text(L("batch.selected", model.batchSelected.count)).font(.system(size: FontSize.body, weight: .medium))
                            Button(L("batch.clear_selection")) { model.batchSelected.removeAll() }.buttonStyle(LinkButtonStyle())
                            Spacer()
                            Button { model.applyBatch() } label: {
                                IconLabel(icon: .plus, text: L("batch.apply", model.batchSelected.count))
                            }
                            .buttonStyle(PrimaryButtonStyle())
                            .disabled(model.savingCustomRules)
                        }
                        .padding(.horizontal, Space.xl)
                        .padding(.vertical, Space.l)
                    }
                }
            }
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        }
        .task(id: model.connected) { model.refreshFallbackDomains() }
        .alert(L("batch.clear_confirm"), isPresented: $confirmingClear) {
            Button(L("batch.clear"), role: .destructive) { model.clearFallbackDomains() }
            Button(L("common.cancel"), role: .cancel) {}
        } message: {
            Text(L("batch.clear_hint"))
        }
    }
}

private enum BatchCol {
    static var check: CGFloat { IconSize.l }
    static var count: CGFloat { ui(44) }
    static var route: CGFloat { ui(64) }
    static var verdict: CGFloat { ui(300) }
}

private struct BatchHeader: View {
    var body: some View {
        HStack(spacing: Space.l) {
            Color.clear.frame(width: BatchCol.check)
            Text(L("batch.col_domain")).frame(maxWidth: .infinity, alignment: .leading)
            Text(L("batch.col_count")).frame(width: BatchCol.count, alignment: .trailing)
            Text(L("batch.col_route")).frame(width: BatchCol.route, alignment: .leading)
            Text(L("batch.col_ai")).frame(width: BatchCol.verdict, alignment: .leading)
        }
        .font(.system(size: FontSize.caption, weight: .semibold))
        .tracking(ui(0.8))
        .foregroundStyle(Theme.text3)
        .padding(.horizontal, Space.xl)
        .frame(height: RowHeight.compact)
        .overlay(alignment: .top) { Rectangle().fill(Theme.stroke).frame(height: 1) }
        .overlay(alignment: .bottom) { Rectangle().fill(Theme.stroke).frame(height: 1) }
    }
}

private struct BatchRow: View {
    @Environment(AppModel.self) private var model
    let domain: FallbackDomainInfo
    let verdict: AiVerdictInfo?
    @State private var hovering = false

    var body: some View {
        let d = domain
        let selectable = verdict.map { $0.suggestion != .keep && $0.ruleKind != nil } ?? false
        HStack(spacing: Space.l) {
            Group {
                if selectable {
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

            Text(routeText)
                .font(.system(size: FontSize.footnote))
                .foregroundStyle(Theme.text2)
                .lineLimit(1)
                .frame(width: BatchCol.route, alignment: .leading)
                .help(d.exit)

            verdictView.frame(width: BatchCol.verdict, alignment: .leading)
        }
        .padding(.horizontal, Space.xl)
        // 有判断结果时两行（建议 + 规则），没有时单行
        .frame(height: verdict == nil ? RowHeight.single : RowHeight.double)
        .background(hovering ? Theme.inset.opacity(0.5) : .clear)
        .onHover { hovering = $0 }
    }

    /// 当前大致走向（不显示节点名，悬停可看）
    private var routeText: String {
        let exit = domain.exit.uppercased()
        if exit == "DIRECT" { return L("custom.target_direct") }
        if exit.hasPrefix("REJECT") { return L("custom.target_reject") }
        return exit.isEmpty ? "—" : L("custom.target_proxy")
    }

    @ViewBuilder private var verdictView: some View {
        if let v = verdict {
            VStack(alignment: .leading, spacing: Space.xxs) {
                HStack(spacing: Space.s) {
                    Text(v.service).font(.system(size: FontSize.footnote, weight: .semibold)).lineLimit(1)
                    let (fg, bg) = tint(v.suggestion)
                    Tag(text: suggestionText(v.suggestion), tint: fg, background: bg)
                    Text(L("ai.confidence", Int((v.confidence * 100).rounded())))
                        .font(.system(size: FontSize.caption).monospacedDigit())
                        .foregroundStyle(Theme.text3)
                }
                Text(ruleText(v))
                    .font(.system(size: FontSize.caption))
                    .foregroundStyle(Theme.text3)
                    .lineLimit(1)
                    .help(v.reason)
            }
        } else {
            Text("—").font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
        }
    }

    private func ruleText(_ v: AiVerdictInfo) -> String {
        guard v.suggestion != .keep, let kind = v.ruleKind else { return v.reason }
        return "\(CustomRuleText.kind(kind)) \(v.ruleValue) · \(v.reason)"
    }

    private func suggestionText(_ s: AiSuggestion) -> String {
        switch s {
        case .proxy: L("custom.target_proxy")
        case .direct: L("custom.target_direct")
        case .reject: L("custom.target_reject")
        case .keep: L("ai.keep")
        }
    }

    private func tint(_ s: AiSuggestion) -> (Color, Color) {
        switch s {
        case .direct: (Theme.mint, Theme.mintSoft)
        case .reject: (Theme.red, Theme.redSoft)
        case .proxy: (Theme.accentText, Theme.accentSoft)
        case .keep: (Theme.text2, Theme.inset)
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
