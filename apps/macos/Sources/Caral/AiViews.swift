import CaralCore
import SwiftUI

// MARK: - 设置

/// 设置页的「AI 判断」：开关、服务商、接口地址、模型、API Key（存钥匙串）。默认关闭。
struct AiSettingsSection: View {
    @Environment(AppModel.self) private var model
    @State private var provider = "deepseek"
    @State private var baseUrl = ""
    @State private var aiModel = ""
    @State private var apiKey = ""

    private static let deepseek = (url: "https://api.deepseek.com", model: "deepseek-chat")

    var body: some View {
        let c = model.aiConfig
        VStack(alignment: .leading, spacing: Space.l) {
            SectionLabel(text: L("ai.section"))
            VStack(spacing: 0) {
                ToggleRow(icon: .sparkles, title: L("ai.enable"), hint: L("ai.enable_hint"), isOn: Binding(
                    get: { c.enabled }, set: { save(enabled: $0, key: nil) }
                ))
                if c.enabled {
                    RowDivider()
                    row(L("ai.provider")) {
                        Segmented(
                            items: [.init(value: "deepseek", title: "DeepSeek"), .init(value: "custom", title: L("ai.custom"))],
                            selection: provider,
                            compact: true
                        ) { p in
                            provider = p
                            if p == "deepseek" { baseUrl = Self.deepseek.url; aiModel = Self.deepseek.model }
                        }
                        .frame(width: ui(220))
                    }
                    RowDivider(inset: Space.xl)
                    row(L("ai.base_url")) {
                        FieldBox(height: ControlHeight.regular) {
                            TextField(L("ai.base_url_hint"), text: $baseUrl).disabled(provider == "deepseek")
                        }
                    }
                    RowDivider(inset: Space.xl)
                    row(L("ai.model")) {
                        FieldBox(height: ControlHeight.regular) { TextField("deepseek-chat", text: $aiModel) }
                    }
                    RowDivider(inset: Space.xl)
                    row(L("ai.key")) {
                        HStack(spacing: Space.m) {
                            FieldBox(height: ControlHeight.regular) {
                                SecureField(c.hasKey ? L("ai.key_saved") : "sk-…", text: $apiKey)
                            }
                            Button(L("common.save")) {
                                save(enabled: c.enabled, key: apiKey.isEmpty ? nil : apiKey)
                                apiKey = ""
                            }
                            .buttonStyle(PrimaryButtonStyle())
                        }
                    }
                    RowDivider(inset: 0)
                    HStack(alignment: .top, spacing: Space.m) {
                        Icon(.lock, size: IconSize.s).foregroundStyle(Theme.text3)
                        Text(L("ai.privacy")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: Space.m)
                        if c.hasKey {
                            Button(L("ai.remove_key")) { save(enabled: c.enabled, key: "") }.buttonStyle(SecondaryButtonStyle())
                        }
                        Button(L("ai.clear_cache")) { model.clearAiCache() }.buttonStyle(SecondaryButtonStyle())
                    }
                    .padding(Space.xl)
                }
            }
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        }
        .onAppear(perform: syncFields)
        .onChange(of: model.aiConfig) { syncFields() }
    }

    private func syncFields() {
        provider = model.aiConfig.provider
        baseUrl = model.aiConfig.baseUrl
        aiModel = model.aiConfig.model
    }

    private func save(enabled: Bool, key: String?) {
        model.saveAiConfig(enabled: enabled, provider: provider, baseUrl: baseUrl, model: aiModel, apiKey: key)
    }

    private func row(_ title: String, @ViewBuilder trailing: () -> some View) -> some View {
        HStack(spacing: Space.l) {
            Text(title).font(.system(size: FontSize.body, weight: .medium)).frame(width: ui(96), alignment: .leading)
            trailing()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.m)
    }
}

// MARK: - 规则测试里的 AI 判断

/// 规则测试结果下方的 AI 判断：入口 → 发送前确认 → 结果。
struct AiJudgeArea: View {
    @Environment(AppModel.self) private var model
    let probe: ProbeInfo

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            if !model.aiConfig.enabled {
                Button(L("ai.enable_cta")) { model.tab = .settings }.buttonStyle(LinkButtonStyle())
            } else if model.aiJudging {
                HStack(spacing: Space.m) {
                    ProgressView().controlSize(.small)
                    Text(L("ai.judging", model.aiConfig.model)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
                }
            } else if let q = model.aiPending, q.domain == probe.host {
                AiConfirmBox(query: q)
            } else if let v = model.aiVerdict, model.aiVerdictHost == probe.host {
                AiVerdictCard(verdict: v, probe: probe)
            } else {
                Button { model.requestAi(for: probe) } label: {
                    IconLabel(icon: .sparkles, text: L("ai.ask"))
                }
                .buttonStyle(SecondaryButtonStyle())
                .disabled(!model.aiConfig.hasKey)
                .help(model.aiConfig.hasKey ? "" : L("error.ai_no_key"))
            }
        }
    }
}

/// 发送前确认：原样展示将要发送的内容。
private struct AiConfirmBox: View {
    @Environment(AppModel.self) private var model
    let query: AiQueryInfo

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            Text(L("ai.confirm_title", host, model.aiConfig.model))
                .font(.system(size: FontSize.footnote, weight: .semibold))
            Text(model.aiPreview(query))
                .font(.system(size: FontSize.footnote, design: .monospaced))
                .foregroundStyle(Theme.text2)
                .textSelection(.enabled)
                .padding(Space.l)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            HStack(spacing: Space.m) {
                Text(L("ai.confirm_note")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                Spacer(minLength: Space.m)
                Button(L("common.cancel")) { model.aiPending = nil }.buttonStyle(SecondaryButtonStyle())
                Button(L("ai.send")) { model.confirmAi() }.buttonStyle(PrimaryButtonStyle())
            }
        }
        .padding(Space.l)
        .background(Theme.accentSoft.opacity(0.5), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }

    /// 接口地址里的主机名
    private var host: String {
        let s = model.aiConfig.baseUrl
        let rest = s.components(separatedBy: "://").last ?? s
        return rest.split(separator: "/").first.map(String.init) ?? rest
    }
}

/// AI 的判断结果与一键添加规则。
private struct AiVerdictCard: View {
    @Environment(AppModel.self) private var model
    let verdict: AiVerdictInfo
    let probe: ProbeInfo

    var body: some View {
        let v = verdict
        let (fg, bg) = tint
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.m) {
                Icon(.sparkles, size: IconSize.m).foregroundStyle(Theme.accentText)
                Text(v.service).font(.system(size: FontSize.body, weight: .semibold))
                if !v.category.isEmpty { Tag(text: v.category) }
                Tag(text: regionText)
                Spacer(minLength: Space.m)
                if model.aiFromCache {
                    Text(L("ai.cached")).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3)
                }
                Button(L("ai.ask_again")) { model.requestAi(for: probe, refresh: true) }.buttonStyle(LinkButtonStyle())
            }
            HStack(spacing: Space.m) {
                Text(L("ai.suggest")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                Tag(text: suggestionText, tint: fg, background: bg)
                Text(L("ai.confidence", Int((v.confidence * 100).rounded())))
                    .font(.system(size: FontSize.footnote).monospacedDigit()).foregroundStyle(Theme.text3)
            }
            if !v.reason.isEmpty {
                Text(v.reason).font(.system(size: FontSize.body)).foregroundStyle(Theme.text2).fixedSize(horizontal: false, vertical: true)
            }
            if v.suggestion == .keep || matchesCurrent {
                Text(L("ai.no_change")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.mint)
            } else if let kind = v.ruleKind {
                Button { model.addRule(from: v, host: probe.host) } label: {
                    IconLabel(icon: .plus, text: L("ai.apply", CustomRuleText.kind(kind), v.ruleValue, suggestionText))
                }
                .buttonStyle(PrimaryButtonStyle())
            }
        }
        .padding(Space.l)
        .background(Theme.inset.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }

    /// AI 的建议与当前走向一致
    private var matchesCurrent: Bool {
        switch (verdict.suggestion, model.aiQuery(for: probe).route) {
        case (.proxy, .proxy), (.direct, .direct), (.reject, .reject): true
        default: false
        }
    }

    private var suggestionText: String {
        switch verdict.suggestion {
        case .proxy: L("custom.target_proxy")
        case .direct: L("custom.target_direct")
        case .reject: L("custom.target_reject")
        case .keep: L("ai.keep")
        }
    }

    private var tint: (Color, Color) {
        switch verdict.suggestion {
        case .direct: (Theme.mint, Theme.mintSoft)
        case .reject: (Theme.red, Theme.redSoft)
        case .proxy: (Theme.accentText, Theme.accentSoft)
        case .keep: (Theme.text2, Theme.inset)
        }
    }

    private var regionText: String {
        switch verdict.region {
        case "cn": L("ai.region_cn")
        case "global": L("ai.region_global")
        case "mixed": L("ai.region_mixed")
        default: L("ai.region_unknown")
        }
    }
}
