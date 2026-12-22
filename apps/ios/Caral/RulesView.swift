import SwiftUI

/// 分流页的「高级」：自定义规则与完整规则表。
struct RulesView: View {
    @Environment(AppModel.self) private var model
    @State private var query = ""
    @State private var editing: EditTarget?
    private static let limit = 300

    private struct EditTarget: Identifiable {
        let id: Int // -1 = 新建
    }

    var body: some View {
        let custom = model.customRules.rules
        let q = query.trimmingCharacters(in: .whitespaces)
        let matched = q.isEmpty ? model.rules : model.rules.filter {
            $0.payload.localizedCaseInsensitiveContains(q) || $0.kind.localizedCaseInsensitiveContains(q) || $0.proxy.localizedCaseInsensitiveContains(q)
        }
        List {
            if q.isEmpty {
                Section {
                    if custom.isEmpty { Text(L("custom.empty")).font(.footnote).foregroundStyle(Theme.text2) }
                    ForEach(Array(custom.enumerated()), id: \.offset) { i, r in customRow(i, r) }
                        .onDelete { s in var l = custom; l.remove(atOffsets: s); model.saveCustomRules(l) }
                    Button(L("custom.add"), systemImage: "plus") { editing = EditTarget(id: -1) }
                } header: {
                    Text(L("custom.title", custom.count)).textCase(nil)
                } footer: {
                    Text(L("custom.hint", model.customRules.mainGroup ?? "—"))
                }
                .listRowBackground(Theme.surface)
            }
            Section {
                ForEach(Array(matched.prefix(Self.limit).enumerated()), id: \.offset) { _, r in
                    HStack(spacing: Space.m) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(r.payload.isEmpty ? "—" : r.payload).font(.subheadline).foregroundStyle(Theme.text).lineLimit(1)
                            Text(r.kind).font(.caption2.monospaced()).foregroundStyle(Theme.text3)
                        }
                        Spacer(minLength: Space.m)
                        if r.custom { Tag(text: L("custom.badge"), tint: Theme.accentText, background: Theme.accentSoft) }
                        Text(r.proxy).font(.footnote.weight(.medium)).foregroundStyle(color(r.proxy)).lineLimit(1)
                    }
                }
            } header: {
                Text(L("routing.full_hint", model.rules.count)).textCase(nil)
            } footer: {
                if matched.count > Self.limit { Text(L("ios.rules_shown", Self.limit)) } else if matched.isEmpty { Text(L("rules.no_match")) }
            }
            .listRowBackground(Theme.surface)
        }
        .listStyling()
        .searchable(text: $query, prompt: L("rules.search"))
        .navigationTitle(L("routing.advanced")).navigationBarTitleDisplayMode(.inline)
        .sheet(item: $editing) { t in
            RuleEditor(initial: custom.indices.contains(t.id) ? custom[t.id] : nil) { rule in
                var l = custom
                if l.indices.contains(t.id) { l[t.id] = rule } else { l.insert(rule, at: 0) }
                model.saveCustomRules(l)
            }
        }
    }

    private func customRow(_ i: Int, _ r: CustomRuleItem) -> some View {
        HStack {
            Button { editing = EditTarget(id: i) } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(r.value).foregroundStyle(r.enabled ? Theme.text : Theme.text3).lineLimit(1)
                    Text(RuleText.kind(r.kind) + " · " + RuleText.target(r.target)).font(.caption).foregroundStyle(Theme.text3)
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            Toggle(L("custom.enabled"), isOn: Binding(get: { r.enabled }, set: { on in
                var l = model.customRules.rules
                guard l.indices.contains(i) else { return }
                l[i].enabled = on
                model.saveCustomRules(l)
            })).labelsHidden()
        }
    }

    private func color(_ proxy: String) -> Color {
        let p = proxy.uppercased()
        return p == "DIRECT" ? Theme.mint : p.hasPrefix("REJECT") ? Theme.red : Theme.accentText
    }
}

@MainActor
private enum RuleText {
    /// 进程名规则在 iOS 上无法生效，不提供新建
    static let kinds: [CustomRuleKind] = [.domainSuffix, .domain, .domainKeyword, .ipCidr]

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

    static func target(_ t: RuleTarget) -> String {
        switch t {
        case .proxy: L("custom.target_proxy")
        case .direct: L("custom.target_direct")
        case .reject: L("custom.target_reject")
        case let .group(name): name
        }
    }
}

private struct RuleEditor: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    let initial: CustomRuleItem?
    let onSave: (CustomRuleItem) -> Void
    @State private var kind: CustomRuleKind
    @State private var value: String
    @State private var target: RuleTarget
    @State private var error: String?

    init(initial: CustomRuleItem?, onSave: @escaping (CustomRuleItem) -> Void) {
        self.initial = initial
        self.onSave = onSave
        _kind = State(initialValue: initial?.kind ?? .domainSuffix)
        _value = State(initialValue: initial?.value ?? "")
        _target = State(initialValue: initial?.target ?? .proxy)
    }

    /// 编辑从其他设备同步来的规则时，保留 iOS 上不能新建的类型和指定分组。
    private var kinds: [CustomRuleKind] { RuleText.kinds.contains(kind) ? RuleText.kinds : RuleText.kinds + [kind] }
    private var targets: [RuleTarget] {
        let base: [RuleTarget] = [.proxy, .direct, .reject]
        return initial.map { base.contains($0.target) ? base : base + [$0.target] } ?? base
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Picker(L("rules.col_kind"), selection: $kind) { ForEach(kinds, id: \.self) { Text(RuleText.kind($0)) } }
                    TextField(RuleText.placeholder(kind), text: $value, axis: .vertical)
                        .textInputAutocapitalization(.never).autocorrectionDisabled().keyboardType(.URL)
                        .onChange(of: value) { error = nil }
                } footer: {
                    if let error { Text(error).foregroundStyle(Theme.red) }
                }
                .listRowBackground(Theme.surface)
                Section(L("rules.col_proxy")) {
                    Picker(L("rules.col_proxy"), selection: $target) { ForEach(targets, id: \.self) { Text(RuleText.target($0)) } }
                        .pickerStyle(.inline).labelsHidden()
                }
                .listRowBackground(Theme.surface)
            }
            .scrollContentBackground(.hidden).background(Theme.bg)
            .navigationTitle(initial == nil ? L("custom.add") : L("custom.edit")).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button(L("common.cancel")) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L("common.save"), action: save).disabled(value.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    private func save() {
        let rule = CustomRuleItem(kind: kind, value: value.trimmingCharacters(in: .whitespacesAndNewlines), target: target, enabled: initial?.enabled ?? true)
        Task {
            do {
                onSave(try await model.checkRule(rule))
                dismiss()
            } catch { self.error = model.describe(error) }
        }
    }
}
