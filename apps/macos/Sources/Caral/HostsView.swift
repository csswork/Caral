import CaralCore
import SwiftUI

/// hosts 方案：左侧方案列表（可同时启用多个），右侧表格 / 文本两种方式编辑。
/// 启用的方案合并后经特权助手写入系统 hosts 中由 Caral 管理的一段。
struct HostsView: View {
    @Environment(AppModel.self) private var model
    /// 选中的方案 ID；nil 表示系统 hosts（只读）
    @State private var selected: String?
    @State private var didSelectInitial = false

    var body: some View {
        let st = model.hostsState
        VStack(alignment: .leading, spacing: Space.l) {
            PageHeader(title: L("hosts.title"), subtitle: subtitle(st)) {
                if let st, st.switchhostsAvailable, !st.tookOverSwitchhosts {
                    Button { model.importSwitchHosts() } label: { IconLabel(icon: .download, text: L("hosts.import_switchhosts")) }
                        .buttonStyle(SecondaryButtonStyle())
                        .help(L("hosts.import_switchhosts_help"))
                }
                Button { newProfile() } label: { IconLabel(icon: .plus, text: L("hosts.new")) }
                    .buttonStyle(PrimaryButtonStyle())
            }
            .padding(.bottom, Space.s)

            if let st, st.pending, !st.profiles.isEmpty {
                Banner(icon: .info, tint: Theme.amber, soft: Theme.amberSoft, text: L("hosts.pending")) {
                    Button(L("hosts.apply")) { model.applyHosts() }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(model.hostsSaving)
                }
            }
            if let st, !st.conflicts.isEmpty { ConflictBanner(conflicts: st.conflicts) }

            HStack(alignment: .top, spacing: Space.l) {
                ProfileList(selected: $selected)
                    .frame(width: ui(240))
                if let id = selected, let p = st?.profiles.first(where: { $0.id == id }) {
                    HostsEditor(profile: p).id(p.id)
                } else {
                    SystemHostsCard(text: st?.system ?? "")
                }
            }
        }
        .onAppear {
            model.refreshHosts()
            if !didSelectInitial, let first = model.hostsState?.profiles.first?.id { selected = first; didSelectInitial = true }
        }
        .onChange(of: model.hostsState?.profiles.map(\.id)) { _, ids in
            // 首次进入选中第一个方案；当前方案被删除时回到系统 hosts
            if !didSelectInitial, let first = ids?.first { selected = first; didSelectInitial = true }
            if let s = selected, ids?.contains(s) == false { selected = ids?.first }
        }
    }

    private func subtitle(_ st: HostsStateInfo?) -> String {
        guard let st else { return L("hosts.subtitle_empty") }
        if st.profiles.isEmpty { return L("hosts.subtitle_empty") }
        let enabled = st.profiles.filter(\.enabled).count
        let when = st.appliedAt.map { L("hosts.applied_at", Fmt.relative($0)) } ?? L("hosts.never_applied")
        return L("hosts.subtitle", enabled, Int(st.activeHosts)) + " · " + when
    }

    private func newProfile() {
        let n = (model.hostsState?.profiles.count ?? 0) + 1
        model.saveHosts(id: nil, name: L("hosts.new_name", n), content: "") { selected = $0 }
    }
}

// MARK: - 方案列表

private struct ProfileList: View {
    @Environment(AppModel.self) private var model
    @Binding var selected: String?

    var body: some View {
        let profiles = model.hostsState?.profiles ?? []
        VStack(alignment: .leading, spacing: Space.xxs) {
            row(id: nil) {
                Icon(.lock, size: IconSize.m).foregroundStyle(Theme.text3).frame(width: ui(30))
                VStack(alignment: .leading, spacing: ui(1)) {
                    Text(L("hosts.system")).font(.system(size: FontSize.body, weight: .medium))
                    Text(L("hosts.readonly")).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3)
                }
            }
            RowDivider(inset: 0).padding(.vertical, Space.xs)
            if profiles.isEmpty {
                Text(L("hosts.no_profiles")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3).padding(Space.m)
            }
            ForEach(Array(profiles.enumerated()), id: \.element.id) { i, p in
                row(id: p.id) {
                    Toggle("", isOn: Binding(get: { p.enabled }, set: { model.setHostsEnabled(p.id, $0) }))
                        .labelsHidden()
                        .toggleStyle(.switch)
                        .controlSize(.mini)
                        .tint(Theme.accent)
                        .frame(width: ui(30))
                        .help(p.enabled ? L("hosts.disable") : L("hosts.enable"))
                    VStack(alignment: .leading, spacing: ui(1)) {
                        Text(p.name).font(.system(size: FontSize.body, weight: .medium)).lineLimit(1)
                        Text(L("hosts.entries", entryCount(p.content)))
                            .font(.system(size: FontSize.caption))
                            .foregroundStyle(Theme.text3)
                    }
                }
                .contextMenu {
                    Button(L("hosts.move_up")) { model.moveHosts(p.id, to: i - 1) }.disabled(i == 0)
                    Button(L("hosts.move_down")) { model.moveHosts(p.id, to: i + 1) }.disabled(i == profiles.count - 1)
                    Divider()
                    Button(L("common.delete"), role: .destructive) { model.removeHosts(p.id) }
                }
            }
            if profiles.count > 1 {
                Text(L("hosts.order_hint")).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3)
                    .padding(.horizontal, Space.m).padding(.top, Space.s)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(Space.s)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }

    private func row(id: String?, @ViewBuilder content: () -> some View) -> some View {
        let on = selected == id
        return HStack(spacing: Space.m) { content(); Spacer(minLength: 0) }
            .padding(.horizontal, Space.m)
            .frame(height: RowHeight.double)
            .background(on ? Theme.inset : .clear, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .contentShape(Rectangle())
            .onTapGesture { selected = id }
            .pointer()
    }

    /// 启用中的条目数
    private func entryCount(_ content: String) -> Int {
        hostsParse(text: content).rows.filter { $0.note == nil && $0.enabled }.count
    }
}

// MARK: - 编辑器

/// 表格里的一行。字段允许暂时不合法（正在输入），渲染成文本时才组合。
private struct EditRow: Identifiable, Equatable {
    let id = UUID()
    var enabled = true
    var ip = ""
    var hosts = ""
    var comment = ""
    /// 不为 nil 时是注释 / 无法识别的行，原样保留
    var note: String?

    var line: String {
        if let note { return note }
        let body = "\(ip.trimmingCharacters(in: .whitespaces)) \(hosts.split(whereSeparator: \.isWhitespace).joined(separator: " "))"
        let c = comment.trimmingCharacters(in: .whitespaces)
        return (enabled ? "" : "# ") + body + (c.isEmpty ? "" : " # \(c)")
    }

    var isBlank: Bool { note == nil && ip.trimmingCharacters(in: .whitespaces).isEmpty && hosts.trimmingCharacters(in: .whitespaces).isEmpty }

    static func from(_ text: String) -> [EditRow] {
        hostsParse(text: text).rows.map { r in
            if let n = r.note { return EditRow(note: n) }
            return EditRow(enabled: r.enabled, ip: r.ip, hosts: r.hosts.joined(separator: " "), comment: r.comment)
        }
    }

    static func render(_ rows: [EditRow]) -> String {
        let lines = rows.filter { !$0.isBlank }.map(\.line)
        var s = lines.joined(separator: "\n")
        while s.hasSuffix("\n") { s.removeLast() }
        return s.isEmpty ? "" : s + "\n"
    }
}

private struct HostsEditor: View {
    @Environment(AppModel.self) private var model
    let profile: HostsProfileInfo

    enum Mode: Hashable { case table, text }
    @State private var mode: Mode = .table
    @State private var name = ""
    @State private var text = ""
    @State private var rows: [EditRow] = []
    @State private var loaded = false

    var body: some View {
        let content = mode == .table ? EditRow.render(rows) : text
        let dirty = name != profile.name || content != profile.content
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Space.m) {
                FieldBox(height: ControlHeight.regular) {
                    TextField(L("hosts.name"), text: $name).font(.system(size: FontSize.body, weight: .semibold))
                }
                .frame(maxWidth: ui(240))
                Spacer()
                Segmented(items: [.init(value: Mode.table, title: L("hosts.mode_table"), icon: .listRows),
                                  .init(value: .text, title: L("hosts.mode_text"), icon: .terminal)],
                          selection: mode, compact: true) { switchMode($0) }
                    .fixedSize()
                if dirty {
                    Button(L("hosts.revert")) { load() }.buttonStyle(SecondaryButtonStyle())
                }
                Button { save(content) } label: {
                    HStack(spacing: Space.s) {
                        if model.hostsSaving { ProgressView().controlSize(.small).tint(Theme.onPrimary) }
                        Text(profile.enabled ? L("hosts.save_apply") : L("common.save"))
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(!dirty || model.hostsSaving)
                .keyboardShortcut("s", modifiers: .command)
            }
            .padding(Space.l)

            RowDivider(inset: 0)
            if mode == .table { table } else { textEditor }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        .onAppear { if !loaded { load(); loaded = true } }
    }

    // MARK: 表格

    private var table: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Space.m) {
                Color.clear.frame(width: IconSize.l)
                Text(L("hosts.col_ip")).frame(width: ui(150), alignment: .leading)
                Text(L("hosts.col_hosts")).frame(maxWidth: .infinity, alignment: .leading)
                Text(L("hosts.col_comment")).frame(width: ui(150), alignment: .leading)
                Color.clear.frame(width: ControlHeight.small)
            }
            .font(.system(size: FontSize.caption, weight: .semibold))
            .tracking(ui(0.6))
            .foregroundStyle(Theme.text3)
            .padding(.horizontal, Space.l)
            .frame(height: RowHeight.compact)

            ForEach($rows) { $row in
                if let note = row.note {
                    if !note.trimmingCharacters(in: .whitespaces).isEmpty { NoteRow(text: $row.note, onDelete: { delete(row.id) }) }
                } else {
                    EntryRow(row: $row, onDelete: { delete(row.id) })
                }
            }

            HStack(spacing: Space.m) {
                Button { rows.append(EditRow()) } label: { IconLabel(icon: .plus, text: L("hosts.add_entry")) }
                    .buttonStyle(SecondaryButtonStyle())
                Button { rows.append(EditRow(note: "# ")) } label: { IconLabel(icon: .hash, text: L("hosts.add_note")) }
                    .buttonStyle(LinkButtonStyle())
                Spacer()
                Text(L("hosts.table_hint")).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3)
            }
            .padding(Space.l)
        }
    }

    // MARK: 文本

    private var textEditor: some View {
        let issues = hostsParse(text: text).issues
        return VStack(alignment: .leading, spacing: Space.m) {
            TextEditor(text: $text)
                .font(.system(size: FontSize.body, design: .monospaced))
                .scrollContentBackground(.hidden)
                .padding(Space.m)
                .frame(minHeight: ui(320))
                .background(Theme.inset.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            if issues.isEmpty {
                Text(L("hosts.text_hint")).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3)
            } else {
                VStack(alignment: .leading, spacing: Space.xs) {
                    ForEach(issues.prefix(8), id: \.line) { i in
                        Text(L("hosts.issue_line", Int(i.line), issueText(i.kind)))
                            .font(.system(size: FontSize.footnote))
                            .foregroundStyle(Theme.red)
                    }
                    Text(L("hosts.issue_note")).font(.system(size: FontSize.caption)).foregroundStyle(Theme.text3)
                }
            }
        }
        .padding(Space.l)
    }

    private func issueText(_ k: HostsIssueKind) -> String {
        switch k {
        case .badIp: L("hosts.issue_bad_ip")
        case .noHost: L("hosts.issue_no_host")
        case .badHost: L("hosts.issue_bad_host")
        }
    }

    // MARK: 动作

    private func load() {
        name = profile.name
        text = profile.content
        rows = EditRow.from(profile.content)
        if rows.allSatisfy({ $0.note != nil }) { rows.append(EditRow()) } // 空方案给一行可直接填写
    }

    private func switchMode(_ m: Mode) {
        guard m != mode else { return }
        if m == .text { text = EditRow.render(rows) } else { rows = EditRow.from(text) }
        mode = m
    }

    private func delete(_ id: UUID) {
        rows.removeAll { $0.id == id }
    }

    private func save(_ content: String) {
        model.saveHosts(id: profile.id, name: name, content: content)
    }
}

private struct EntryRow: View {
    @Binding var row: EditRow
    let onDelete: () -> Void
    @State private var hovering = false

    var body: some View {
        let issue = hostsParse(text: row.line).issues.first?.kind
        HStack(spacing: Space.m) {
            CheckBox(checked: row.enabled) { row.enabled.toggle() }
                .frame(width: IconSize.l)
                .help(row.enabled ? L("hosts.entry_disable") : L("hosts.entry_enable"))
            cell(text: $row.ip, placeholder: "10.0.0.2", mono: true, bad: issue == .badIp && !row.ip.isEmpty)
                .frame(width: ui(150))
            cell(text: $row.hosts, placeholder: L("hosts.hosts_placeholder"), mono: true, bad: (issue == .badHost || issue == .noHost) && !row.hosts.isEmpty)
            cell(text: $row.comment, placeholder: L("hosts.comment_placeholder"), mono: false, bad: false)
                .frame(width: ui(150))
            Button(action: onDelete) { Icon(.close, size: IconSize.s) }
                .buttonStyle(IconButtonStyle(size: ControlHeight.small))
                .opacity(hovering ? 1 : 0)
                .accessibilityLabel(L("common.delete"))
        }
        .opacity(row.enabled ? 1 : 0.55)
        .padding(.horizontal, Space.l)
        .padding(.vertical, Space.xs)
        .background(hovering ? Theme.inset.opacity(0.5) : .clear)
        .onHover { hovering = $0 }
    }

    private func cell(text: Binding<String>, placeholder: String, mono: Bool, bad: Bool) -> some View {
        TextField(placeholder, text: text)
            .textFieldStyle(.plain)
            .font(.system(size: FontSize.body, design: mono ? .monospaced : .default))
            .padding(.horizontal, Space.m)
            .frame(height: ControlHeight.small + ui(2))
            .background(Theme.inset.opacity(0.7), in: RoundedRectangle(cornerRadius: Radius.control - ui(2), style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.control - ui(2), style: .continuous).strokeBorder(bad ? Theme.red : .clear))
    }
}

/// 注释行：灰色、可编辑，常用作分组标题。
private struct NoteRow: View {
    @Binding var text: String?
    let onDelete: () -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: Space.m) {
            Icon(.hash, size: IconSize.s).foregroundStyle(Theme.text3).frame(width: IconSize.l)
            // 注释行显示时去掉开头的 #（左侧已有 # 图标），保存时补回
            TextField("", text: Binding(
                get: { isComment ? String((text ?? "").drop { $0 == " " }.dropFirst()).trimmingCharacters(in: .whitespaces) : (text ?? "") },
                set: { text = isComment ? "# " + $0 : $0 }
            ))
                .textFieldStyle(.plain)
                .font(.system(size: FontSize.footnote, design: .monospaced))
                .foregroundStyle(isComment ? Theme.text3 : Theme.red)
                .help(isComment ? "" : L("hosts.unrecognized"))
            Button(action: onDelete) { Icon(.close, size: IconSize.s) }
                .buttonStyle(IconButtonStyle(size: ControlHeight.small))
                .opacity(hovering ? 1 : 0)
                .accessibilityLabel(L("common.delete"))
        }
        .padding(.horizontal, Space.l)
        .frame(height: ControlHeight.small + Space.s)
        .background(hovering ? Theme.inset.opacity(0.5) : .clear)
        .onHover { hovering = $0 }
    }

    private var isComment: Bool { (text ?? "").trimmingCharacters(in: .whitespaces).hasPrefix("#") }
}

// MARK: - 系统 hosts 与提示

private struct SystemHostsCard: View {
    let text: String

    var body: some View {
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.m) {
                Icon(.lock, size: IconSize.m).foregroundStyle(Theme.text3)
                Text(L("hosts.system")).font(.system(size: FontSize.callout, weight: .semibold))
                Spacer()
            }
            Text(L("hosts.system_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                .fixedSize(horizontal: false, vertical: true)
            ScrollView {
                Text(text.isEmpty ? "—" : text)
                    .font(.system(size: FontSize.body, design: .monospaced))
                    .foregroundStyle(Theme.text2)
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(Space.l)
            }
            .frame(minHeight: ui(200), maxHeight: ui(420))
            .background(Theme.inset.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        }
        .padding(Space.l)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }
}

/// 横幅提示：图标 + 文字 + 右侧操作。
private struct Banner<Trailing: View>: View {
    let icon: IconName
    let tint: Color
    let soft: Color
    let text: String
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(spacing: Space.m) {
            Icon(icon, size: IconSize.m).foregroundStyle(tint)
            Text(text).font(.system(size: FontSize.body)).foregroundStyle(Theme.text).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: Space.m)
            trailing
        }
        .padding(.horizontal, Space.l)
        .padding(.vertical, Space.m)
        .background(soft, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }
}

/// 同一域名在多个地方指向不同地址：列出来，并说明哪个生效（系统按先出现的生效）。
private struct ConflictBanner: View {
    let conflicts: [HostsConflictInfo]
    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s) {
            HStack(spacing: Space.m) {
                Icon(.info, size: IconSize.m).foregroundStyle(Theme.amber)
                Text(L("hosts.conflicts", conflicts.count)).font(.system(size: FontSize.body, weight: .medium))
                Spacer()
                if conflicts.count > 3 {
                    Button(expanded ? L("hosts.collapse") : L("hosts.expand")) { expanded.toggle() }.buttonStyle(LinkButtonStyle())
                }
            }
            ForEach(conflicts.prefix(expanded ? conflicts.count : 3), id: \.host) { c in
                HStack(spacing: Space.s) {
                    Text(c.host).font(.system(size: FontSize.footnote, weight: .semibold, design: .monospaced))
                    Text("→").foregroundStyle(Theme.text3)
                    Text(c.targets.map { "\($0.profile.isEmpty ? L("hosts.system") : $0.profile) \($0.ip)" }.joined(separator: "、"))
                        .font(.system(size: FontSize.footnote))
                        .foregroundStyle(Theme.text2)
                        .lineLimit(1)
                    if let first = c.targets.first {
                        Tag(text: L("hosts.wins", first.profile.isEmpty ? L("hosts.system") : first.profile), tint: Theme.amber, background: Theme.amberSoft)
                    }
                }
                .padding(.leading, IconSize.m + Space.m)
            }
        }
        .padding(.horizontal, Space.l)
        .padding(.vertical, Space.m)
        .background(Theme.amberSoft.opacity(0.7), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }
}
