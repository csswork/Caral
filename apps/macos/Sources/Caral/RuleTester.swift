import CaralCore
import SwiftUI

/// 规则测试：输入域名或网址，经代理试连一次，显示内核命中的规则、走的线路、能否连通，并可一键改成自定义规则。
/// 结果来自内核本身（包括 GEOSITE、RULE-SET、GEOIP 这类本地难以模拟的规则），所以需要已连接。
struct RuleTester: View {
    @Environment(AppModel.self) private var model
    @State private var target = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            SectionLabel(text: L("probe.title"))
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: Space.l) {
                    FieldBox(icon: .search, height: ControlHeight.regular) {
                        TextField(L("probe.placeholder"), text: $target)
                            .onSubmit { model.probe(target) }
                    }
                    Button { model.probe(target) } label: {
                        HStack(spacing: Space.s) {
                            if model.probing { ProgressView().controlSize(.small).tint(Theme.onPrimary) }
                            Text(model.probing ? L("probe.testing") : L("probe.test"))
                        }
                    }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(model.probing || !model.connected || target.trimmingCharacters(in: .whitespaces).isEmpty)
                }
                .padding(Space.l)

                if let r = model.probeResult {
                    RowDivider(inset: 0)
                    ProbeResultView(result: r)
                } else {
                    Text(model.connected ? L("probe.hint") : L("probe.connect_first"))
                        .font(.system(size: FontSize.footnote))
                        .foregroundStyle(Theme.text3)
                        .padding(.horizontal, Space.xl)
                        .padding(.bottom, Space.l)
                }
            }
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        }
        .onAppear(perform: takePendingTarget)
        .onChange(of: model.pendingProbeTarget != nil) { takePendingTarget() }
    }

    /// 从连接记录跳转过来时，填入目标并立即测试。
    private func takePendingTarget() {
        guard let t = model.pendingProbeTarget else { return }
        model.pendingProbeTarget = nil
        target = t
        model.probe(t)
    }
}

private struct ProbeResultView: View {
    @Environment(AppModel.self) private var model
    let result: ProbeInfo

    var body: some View {
        let r = result
        VStack(alignment: .leading, spacing: Space.l) {
            // 连通情况
            HStack(spacing: Space.l) {
                Icon(r.ok ? .checkCircle : .info, size: IconSize.l)
                    .foregroundStyle(r.ok ? Theme.mint : Theme.red)
                HStack(spacing: 0) {
                    Text(r.host).font(.system(size: FontSize.callout, weight: .semibold))
                    Text(":\(r.port)").font(.system(size: FontSize.body)).foregroundStyle(Theme.text3)
                }
                .textSelection(.enabled)
                if r.ok {
                    Tag(text: L("probe.ok", r.latencyMs ?? 0), tint: Theme.mint, background: Theme.mintSoft)
                        .help(L("probe.latency_help"))
                } else {
                    Text(errorText).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.red).lineLimit(2).help(r.error ?? "")
                }
                Spacer(minLength: 0)
            }

            // 命中规则与线路
            Grid(alignment: .leading, horizontalSpacing: Space.l, verticalSpacing: Space.m) {
                GridRow {
                    Text(L("probe.rule")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    ruleView
                }
                GridRow {
                    Text(L("probe.route")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    routeView
                }
            }

            // 一键改规则
            HStack(spacing: Space.m) {
                Text(L("probe.change_to")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
                ForEach([RuleTarget.proxy, .direct, .reject], id: \.self) { t in
                    Button(CustomRuleText.targetShort(t)) { model.addRule(host: r.host, target: t) }
                        .buttonStyle(SecondaryButtonStyle())
                }
                Spacer(minLength: 0)
                Text(L("probe.note")).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3).lineLimit(1)
            }

            RowDivider(inset: 0)
            AiJudgeArea(probe: r)
        }
        .padding(Space.xl)
    }

    private var errorText: String {
        switch result.error {
        case "timeout": L("probe.timeout")
        case "rejected": L("probe.rejected")
        case "remote_closed": L("probe.remote_closed")
        case "proxy_port": L("probe.proxy_port")
        case let e?: L("probe.failed", e)
        case nil: L("probe.rejected")
        }
    }

    /// 命中规则：类型 + 内容 +「自定义」标记 + 第几条
    @ViewBuilder private var ruleView: some View {
        let r = result
        if !r.matched {
            Text(L("probe.no_log")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
        } else if r.rule.isEmpty {
            Text(L("probe.no_rule", modeName)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
        } else {
            HStack(spacing: Space.m) {
                Text(r.rule)
                    .font(.system(size: FontSize.caption, weight: .semibold, design: .monospaced))
                    .foregroundStyle(r.custom ? Theme.accentText : (r.rule == "MATCH" ? Theme.amber : Theme.text2))
                    .padding(.horizontal, Space.m)
                    .frame(height: ControlHeight.tag)
                    .background(r.custom ? Theme.accentSoft : (r.rule == "MATCH" ? Theme.amberSoft : Theme.inset),
                                in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
                if !r.rulePayload.isEmpty {
                    Text(r.rulePayload).font(.system(size: FontSize.body, weight: .medium)).lineLimit(1).textSelection(.enabled)
                }
                if r.custom { Tag(text: L("custom.badge"), tint: Theme.accentText, background: Theme.accentSoft) }
                if let i = ruleIndex { Text(L("probe.index", i)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3) }
                if r.rule == "MATCH" { Text(L("conns.match_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.amber).lineLimit(1) }
            }
        }
    }

    @ViewBuilder private var routeView: some View {
        let chain = result.chain
        if chain.isEmpty {
            Text("—").foregroundStyle(Theme.text3)
        } else {
            HStack(spacing: Space.xs) {
                ForEach(Array(chain.enumerated()), id: \.offset) { i, p in
                    if i > 0 { Icon(.chevronRight, size: IconSize.xs).foregroundStyle(Theme.text3) }
                    Text(p)
                        .font(.system(size: FontSize.body, weight: i == chain.count - 1 ? .semibold : .regular))
                        .foregroundStyle(i == chain.count - 1 ? Theme.text : Theme.text2)
                        .lineLimit(1)
                }
            }
        }
    }

    /// 在规则列表里的序号（从 1 开始），找不到时为 nil
    private var ruleIndex: Int? {
        model.rules.firstIndex { $0.kind == result.rule && $0.payload == result.rulePayload }.map { $0 + 1 }
    }

    private var modeName: String {
        switch model.mode {
        case .rule: L("mode.rule")
        case .global: L("mode.global")
        case .direct: L("mode.direct")
        }
    }
}
