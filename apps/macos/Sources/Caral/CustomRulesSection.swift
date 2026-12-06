import CaralCore
import SwiftUI

/// 规则页上的「自定义规则」：独立于订阅保存，插在订阅规则之前（优先级最高），订阅更新不会覆盖。
struct CustomRulesSection: View {
    @Environment(AppModel.self) private var model
    /// 正在编辑的规则：index 为 nil 表示新增
    @State private var editing: Draft?

    struct Draft: Equatable {
        var index: Int?
        var rule: CustomRuleItem
    }

    private var rules: [CustomRuleItem] { model.customRules.rules }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack {
                SectionLabel(text: L("custom.title", rules.count))
                Spacer()
                Button {
                    withAnimation(.easeOut(duration: 0.18)) {
                        editing = Draft(index: nil, rule: CustomRuleItem(kind: .domainSuffix, value: "", target: .proxy, enabled: true))
                    }
                } label: {
                    IconLabel(icon: .plus, text: L("custom.add"), size: ui(13))
                }
                .buttonStyle(SecondaryButtonStyle())
                .disabled(editing != nil || model.profiles.isEmpty)
            }

            VStack(alignment: .leading, spacing: 0) {
                Text(hint).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                    .padding(.horizontal, Space.xl).padding(.top, Space.l).padding(.bottom, Space.l)
                if !model.customRules.fallback.isEmpty {
                    HStack(spacing: Space.s) {
                        Icon(.info, size: IconSize.s).foregroundStyle(Theme.amber)
                        Text(L("custom.fallback", model.customRules.fallback.joined(separator: "、"), mainGroup))
                            .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.amber)
                    }
                    .padding(.horizontal, Space.xl).padding(.bottom, Space.l)
                }

                if let draft = editing, draft.index == nil {
                    RowDivider(inset: 0)
                    CustomRuleEditor(draft: draft, onCancel: closeEditor, onSave: save)
                }

                if rules.isEmpty && editing == nil {
                    RowDivider(inset: 0)
                    Text(L("custom.empty"))
                        .font(.system(size: FontSize.footnote))
                        .foregroundStyle(Theme.text2)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(Space.xl)
                }

                ForEach(Array(rules.enumerated()), id: \.offset) { i, r in
                    RowDivider(inset: 0)
                    if let draft = editing, draft.index == i {
                        CustomRuleEditor(draft: draft, onCancel: closeEditor, onSave: save)
                    } else {
                        CustomRuleRow(
                            rule: r,
                            mainGroup: mainGroup,
                            missing: groupName(r.target).map { model.customRules.fallback.contains($0) } ?? false,
                            canMoveUp: i > 0,
                            canMoveDown: i < rules.count - 1,
                            onToggle: { var l = rules; l[i].enabled.toggle(); model.saveCustomRules(l) },
                            onEdit: { withAnimation(.easeOut(duration: 0.18)) { editing = Draft(index: i, rule: r) } },
                            onMove: { d in var l = rules; l.swapAt(i, i + d); model.saveCustomRules(l) },
                            onDelete: { var l = rules; l.remove(at: i); model.saveCustomRules(l) }
                        )
                        .disabled(editing != nil || model.savingCustomRules)
                    }
                }
            }
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        }
        .onAppear(perform: takePendingDraft)
        .onChange(of: model.pendingRuleDraft != nil) { takePendingDraft() }
    }

    /// 从连接记录跳转过来时，打开预填好的新增表单。
    private func takePendingDraft() {
        guard let d = model.pendingRuleDraft else { return }
        model.pendingRuleDraft = nil
        withAnimation(.easeOut(duration: 0.18)) { editing = Draft(index: nil, rule: d) }
    }

    private var mainGroup: String { model.customRules.mainGroup ?? "—" }

    private var hint: String {
        L("custom.hint", mainGroup)
    }

    private func groupName(_ t: RuleTarget) -> String? {
        if case let .group(name) = t { return name }
        return nil
    }

    private func closeEditor() {
        withAnimation(.easeOut(duration: 0.18)) { editing = nil }
    }

    private func save(_ draft: Draft) {
        var l = rules
        if let i = draft.index { l[i] = draft.rule } else { l.append(draft.rule) }
        model.saveCustomRules(l)
        closeEditor()
    }
}

// MARK: - 文案

@MainActor
enum CustomRuleText {
    static func kind(_ k: CustomRuleKind) -> String {
        switch k {
        case .domainSuffix: L("custom.kind_suffix")
        case .domain: L("custom.kind_domain")
        case .domainKeyword: L("custom.kind_keyword")
        case .ipCidr: L("custom.kind_ip")
        case .processName: L("custom.kind_process")
        }
    }

    static func placeholder(_ k: CustomRuleKind) -> String {
        switch k {
        case .domainSuffix: L("custom.ph_suffix")
        case .domain: L("custom.ph_domain")
        case .domainKeyword: L("custom.ph_keyword")
        case .ipCidr: L("custom.ph_ip")
        case .processName: L("custom.ph_process")
        }
    }

    static func target(_ t: RuleTarget, main: String) -> String {
        switch t {
        case .proxy: L("custom.target_proxy_to", main)
        case .direct: L("custom.target_direct")
        case .reject: L("custom.target_reject")
        case let .group(name): name
        }
    }

    /// 不带分组名的简称（代理 / 直连 / 拒绝 / 分组名）
    static func targetShort(_ t: RuleTarget) -> String {
        switch t {
        case .proxy: L("custom.target_proxy")
        case .direct: L("custom.target_direct")
        case .reject: L("custom.target_reject")
        case let .group(name): name
        }
    }

    static func tint(_ t: RuleTarget) -> (Color, Color) {
        switch t {
        case .direct: (Theme.mint, Theme.mintSoft)
        case .reject: (Theme.red, Theme.redSoft)
        default: (Theme.accentText, Theme.accentSoft)
        }
    }

    static let kinds: [CustomRuleKind] = [.domainSuffix, .domain, .domainKeyword, .ipCidr, .processName]
}

// MARK: - 行

private struct CustomRuleRow: View {
    let rule: CustomRuleItem
    let mainGroup: String
    let missing: Bool
    let canMoveUp: Bool
    let canMoveDown: Bool
    let onToggle: () -> Void
    let onEdit: () -> Void
    let onMove: (Int) -> Void
    let onDelete: () -> Void
    @State private var hovering = false

    var body: some View {
        let (fg, bg) = CustomRuleText.tint(rule.target)
        HStack(spacing: Space.l) {
            Toggle("", isOn: Binding(get: { rule.enabled }, set: { _ in onToggle() }))
                .labelsHidden().toggleStyle(.switch).controlSize(.mini).tint(Theme.accent)
                .accessibilityLabel(L("custom.enabled"))
            Text(CustomRuleText.kind(rule.kind))
                .font(.system(size: FontSize.caption, weight: .semibold))
                .foregroundStyle(Theme.text2)
                .padding(.horizontal, Space.m)
                .frame(height: ControlHeight.tag)
                .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
                .frame(width: ui(96), alignment: .leading)
            Text(rule.value)
                .font(.system(size: FontSize.body, weight: .medium))
                .foregroundStyle(Theme.text)
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: Space.xs) {
                if missing { Icon(.info, size: IconSize.s).foregroundStyle(Theme.amber).help(L("custom.missing_group", mainGroup)) }
                Text(CustomRuleText.target(rule.target, main: mainGroup))
                    .font(.system(size: FontSize.footnote, weight: .semibold))
                    .foregroundStyle(fg)
                    .lineLimit(1)
                    .padding(.horizontal, Space.m)
                    .frame(height: ControlHeight.tag)
                    .background(bg, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
            }
            .frame(width: ui(190), alignment: .leading)
            Menu {
                Button(L("custom.edit"), action: onEdit)
                Button(L("custom.move_up")) { onMove(-1) }.disabled(!canMoveUp)
                Button(L("custom.move_down")) { onMove(1) }.disabled(!canMoveDown)
                Divider()
                Button(L("common.delete"), role: .destructive, action: onDelete)
            } label: {
                Icon(.more, size: IconSize.m).foregroundStyle(Theme.text2).frame(width: ControlHeight.small, height: ControlHeight.small).contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .pointer()
            .accessibilityLabel(L("common.more"))
        }
        .padding(.horizontal, Space.xl)
        .frame(height: RowHeight.single)
        .opacity(rule.enabled ? 1 : 0.5)
        .background(hovering ? Theme.inset.opacity(0.5) : .clear)
        .onHover { hovering = $0 }
        .contextMenu {
            Button(L("custom.edit"), action: onEdit)
            Button(L("custom.move_up")) { onMove(-1) }.disabled(!canMoveUp)
            Button(L("custom.move_down")) { onMove(1) }.disabled(!canMoveDown)
            Divider()
            Button(L("common.delete"), role: .destructive, action: onDelete)
        }
    }
}

// MARK: - 编辑

struct CustomRuleEditor: View {
    @Environment(AppModel.self) private var model
    @State var draft: CustomRulesSection.Draft
    let onCancel: () -> Void
    let onSave: (CustomRulesSection.Draft) -> Void
    @State private var error: String?
    @FocusState private var focused: Bool

    private enum TargetChoice: Hashable { case proxy, direct, reject, group }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            // 类型只有 5 种，用分段控件一眼看全
            Segmented(
                items: CustomRuleText.kinds.map { .init(value: $0, title: CustomRuleText.kind($0)) },
                selection: draft.rule.kind,
                compact: true
            ) { k in draft.rule.kind = k; error = nil }
            .frame(width: ui(620))

            FieldBox(height: ControlHeight.regular) {
                TextField(CustomRuleText.placeholder(draft.rule.kind), text: $draft.rule.value)
                    .focused($focused)
                    .onSubmit(submit)
                    .onChange(of: draft.rule.value) { error = nil }
            }

            HStack(spacing: Space.l) {
                Segmented(
                    items: [
                        .init(value: TargetChoice.proxy, title: L("custom.target_proxy")),
                        .init(value: .direct, title: L("custom.target_direct")),
                        .init(value: .reject, title: L("custom.target_reject")),
                        .init(value: .group, title: L("custom.target_group")),
                    ],
                    selection: choice,
                    compact: true
                ) { c in
                    switch c {
                    case .proxy: draft.rule.target = .proxy
                    case .direct: draft.rule.target = .direct
                    case .reject: draft.rule.target = .reject
                    case .group: draft.rule.target = .group(name: groupNames.first ?? "")
                    }
                }
                .frame(width: ui(300))

                if case let .group(name) = draft.rule.target {
                    Menu {
                        ForEach(groupNames, id: \.self) { g in
                            Button(g) { draft.rule.target = .group(name: g) }
                        }
                    } label: {
                        HStack(spacing: Space.s) {
                            Text(name.isEmpty ? "—" : name).font(.system(size: FontSize.body, weight: .medium)).lineLimit(1)
                            Icon(.chevronRight, size: IconSize.xs).rotationEffect(.degrees(90)).foregroundStyle(Theme.text3)
                        }
                        .padding(.horizontal, Space.l)
                        .frame(height: ControlHeight.small)
                        .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                        .contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                    }
                    .menuStyle(.button)
                    .buttonStyle(.plain)
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .pointer()
                } else if case .proxy = draft.rule.target {
                    Text(L("custom.proxy_means", model.customRules.mainGroup ?? "—"))
                        .font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).lineLimit(1)
                }
                Spacer(minLength: 0)
            }

            HStack(spacing: Space.m) {
                if let error {
                    Icon(.info, size: IconSize.s).foregroundStyle(Theme.red)
                    Text(error).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.red)
                } else if draft.rule.kind == .processName {
                    Text(L("custom.process_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                }
                Spacer()
                Button(L("common.cancel"), action: onCancel)
                    .buttonStyle(SecondaryButtonStyle())
                    .keyboardShortcut(.cancelAction)
                Button(L("common.save"), action: submit)
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(draft.rule.value.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(Space.xl)
        .background(Theme.accentSoft.opacity(0.5))
        .onAppear { focused = true }
    }

    private var choice: TargetChoice {
        switch draft.rule.target {
        case .proxy: .proxy
        case .direct: .direct
        case .reject: .reject
        case .group: .group
        }
    }

    /// 当前订阅的所有分组（含自动测速等类型，都可以作为目标）
    private var groupNames: [String] {
        var names = model.groups.map(\.name).filter { $0 != "GLOBAL" }
        if case let .group(name) = draft.rule.target, !name.isEmpty, !names.contains(name) { names.insert(name, at: 0) }
        return names
    }

    /// 先校验（得到规范化后的内容，如从网址中提取域名），通过后再保存。
    private func submit() {
        switch model.checkCustomRule(draft.rule) {
        case let .ok(normalized):
            var d = draft
            d.rule = normalized
            onSave(d)
        case let .invalid(message):
            error = message
        }
    }
}
