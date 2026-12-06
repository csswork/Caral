import CaralCore
import SwiftUI

/// 设置页的「系统代理排除」：这些地址不走系统代理（浏览器等直接访问）。
/// 由三部分组成：默认的本机与局域网地址、hosts 方案里的域名、自定义条目；另有系统代理守卫。
struct ProxyBypassSection: View {
    @Environment(AppModel.self) private var model
    @State private var input = ""
    @State private var invalid: [String] = []
    @State private var showAll = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            SectionLabel(text: L("bypass.section"))
            if let b = model.proxyBypass {
                VStack(spacing: 0) {
                    ToggleRow(icon: .monitor, title: L("bypass.defaults"), hint: L("bypass.defaults_hint", b.defaults.prefix(4).joined(separator: "、")), isOn: Binding(
                        get: { b.includeDefaults }, set: { model.saveProxyBypass(custom: b.custom, includeDefaults: $0, hostsDirect: b.hostsDirect) }
                    ))
                    RowDivider()
                    ToggleRow(icon: .server, title: L("bypass.hosts"), hint: L("bypass.hosts_hint", b.hosts.count), isOn: Binding(
                        get: { b.hostsDirect }, set: { model.saveProxyBypass(custom: b.custom, includeDefaults: b.includeDefaults, hostsDirect: $0) }
                    ))
                    RowDivider()
                    customEditor(b)
                    RowDivider()
                    guardRow(b)
                    RowDivider(inset: 0)
                    footer(b)
                }
                .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
            }
        }
        .onAppear { model.refreshProxyBypass() }
    }

    // MARK: 自定义条目

    private func customEditor(_ b: ProxyBypassInfo) -> some View {
        HStack(alignment: .top, spacing: Space.l) {
            IconTile(icon: .filter)
            VStack(alignment: .leading, spacing: Space.m) {
                VStack(alignment: .leading, spacing: Space.xxs) {
                    Text(L("bypass.custom")).font(.system(size: FontSize.body, weight: .medium))
                    Text(L("bypass.custom_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                }
                if !b.custom.isEmpty {
                    FlowLayout(spacing: Space.s) {
                        ForEach(b.custom, id: \.self) { e in
                            Chip(text: e) { remove(e, b) }
                        }
                    }
                }
                HStack(spacing: Space.m) {
                    FieldBox(icon: .plus, height: ControlHeight.regular) {
                        TextField(L("bypass.add_placeholder"), text: $input)
                            .font(.system(size: FontSize.body, design: .monospaced))
                            .onSubmit { add(b) }
                    }
                    Button(L("common.add")) { add(b) }
                        .buttonStyle(SecondaryButtonStyle())
                        .disabled(input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
                if !invalid.isEmpty {
                    Text(L("bypass.invalid", invalid.joined(separator: "、")))
                        .font(.system(size: FontSize.footnote))
                        .foregroundStyle(Theme.red)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
    }

    /// 一次可以粘贴多个，按逗号、分号、空白或换行分开；合法的加入，不合法的列出来。
    private func add(_ b: ProxyBypassInfo) {
        let parts = input.split(whereSeparator: { ",;，；".contains($0) || $0.isWhitespace }).map(String.init)
        var ok: [String] = []
        var bad: [String] = []
        for p in parts {
            if let v = try? checkBypassEntry(entry: p) { ok.append(v) } else { bad.append(p) }
        }
        invalid = bad
        input = bad.joined(separator: " ")
        guard !ok.isEmpty else { return }
        let merged = b.custom + ok.filter { !b.custom.contains($0) }
        model.saveProxyBypass(custom: merged, includeDefaults: b.includeDefaults, hostsDirect: b.hostsDirect)
    }

    private func remove(_ e: String, _ b: ProxyBypassInfo) {
        model.saveProxyBypass(custom: b.custom.filter { $0 != e }, includeDefaults: b.includeDefaults, hostsDirect: b.hostsDirect)
    }

    // MARK: 守卫

    private func guardRow(_ b: ProxyBypassInfo) -> some View {
        HStack(spacing: Space.l) {
            IconTile(icon: .shieldCheck)
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(L("bypass.guard")).font(.system(size: FontSize.body, weight: .medium))
                Text(L("bypass.guard_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }
            Spacer()
            if b.guard {
                Segmented(items: [10, 30, 60].map { .init(value: UInt32($0), title: L("bypass.every_secs", $0)) },
                          selection: b.guardSecs, compact: true) { model.setProxyGuard(true, secs: $0) }
                    .fixedSize()
            }
            Toggle(L("bypass.guard"), isOn: Binding(get: { b.guard }, set: { model.setProxyGuard($0, secs: b.guardSecs) }))
                .labelsHidden().toggleStyle(.switch).tint(Theme.accent).pointer()
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
    }

    // MARK: 实际生效

    private func footer(_ b: ProxyBypassInfo) -> some View {
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.m) {
                Icon(.info, size: IconSize.s).foregroundStyle(Theme.text3)
                Text(L("bypass.effective", b.effective.count)).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                Spacer()
                Button(showAll ? L("hosts.collapse") : L("bypass.show_all")) { showAll.toggle() }.buttonStyle(LinkButtonStyle())
            }
            if showAll {
                Text(b.effective.joined(separator: ", "))
                    .font(.system(size: FontSize.footnote, design: .monospaced))
                    .foregroundStyle(Theme.text2)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(Space.m)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Theme.inset.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
    }
}

/// 可删除的小标签
private struct Chip: View {
    let text: String
    let onRemove: () -> Void
    @State private var hovering = false

    var body: some View {
        HStack(spacing: Space.xs) {
            Text(text).font(.system(size: FontSize.footnote, design: .monospaced)).lineLimit(1)
            Button(action: onRemove) { Icon(.close, size: IconSize.xs) }
                .buttonStyle(.plain)
                .foregroundStyle(hovering ? Theme.red : Theme.text3)
                .pointer()
                .accessibilityLabel(L("common.delete"))
        }
        .padding(.leading, Space.m)
        .padding(.trailing, Space.s)
        .frame(height: ControlHeight.tag + ui(2))
        .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
        .onHover { hovering = $0 }
    }
}

/// 自动换行的横向排列
struct FlowLayout: Layout {
    var spacing: CGFloat = ui(6)

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0, y: CGFloat = 0, rowH: CGFloat = 0, maxX: CGFloat = 0
        for v in subviews {
            let s = v.sizeThatFits(.unspecified)
            if x > 0, x + s.width > width { x = 0; y += rowH + spacing; rowH = 0 }
            x += s.width + spacing
            maxX = max(maxX, x - spacing)
            rowH = max(rowH, s.height)
        }
        return CGSize(width: maxX, height: y + rowH)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX, y = bounds.minY, rowH: CGFloat = 0
        for v in subviews {
            let s = v.sizeThatFits(.unspecified)
            if x > bounds.minX, x + s.width > bounds.maxX { x = bounds.minX; y += rowH + spacing; rowH = 0 }
            v.place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(s))
            x += s.width + spacing
            rowH = max(rowH, s.height)
        }
    }
}
