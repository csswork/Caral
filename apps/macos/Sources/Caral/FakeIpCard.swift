import CaralCore
import SwiftUI

/// 设置页「接管方式」下的 FakeIP 选项，只在选中虚拟网卡时显示（其他接管方式不接管系统 DNS，开了也没有作用）。
/// 打开后才显示排除域名。
struct FakeIpCard: View {
    @Environment(AppModel.self) private var model
    @State private var input = ""
    @State private var invalid: [String] = []

    var body: some View {
        VStack(spacing: 0) {
            if let f = model.fakeIp {
                ToggleRow(icon: .bolt, title: L("fakeip.title"), hint: L("fakeip.hint"), isOn: Binding(
                    get: { f.enabled }, set: { model.saveFakeIp(enabled: $0, exclude: f.exclude) }
                ))
                .disabled(model.savingFakeIp)
                if f.enabled {
                    RowDivider()
                    excludeEditor(f)
                }
            }
        }
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        .onAppear { model.refreshFakeIp() }
    }

    private func excludeEditor(_ f: FakeIpInfo) -> some View {
        HStack(alignment: .top, spacing: Space.l) {
            IconTile(icon: .filter)
            VStack(alignment: .leading, spacing: Space.m) {
                VStack(alignment: .leading, spacing: Space.xxs) {
                    Text(L("fakeip.exclude")).font(.system(size: FontSize.body, weight: .medium))
                    Text(L("fakeip.exclude_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                }
                if !f.exclude.isEmpty {
                    FlowLayout(spacing: Space.s) {
                        ForEach(f.exclude, id: \.self) { d in
                            Chip(text: d) { model.saveFakeIp(enabled: f.enabled, exclude: f.exclude.filter { $0 != d }) }
                        }
                    }
                }
                HStack(spacing: Space.m) {
                    FieldBox(icon: .plus, height: ControlHeight.regular) {
                        TextField(L("fakeip.add_placeholder"), text: $input)
                            .font(.system(size: FontSize.body, design: .monospaced))
                            .onSubmit { add(f) }
                    }
                    Button(L("common.add")) { add(f) }
                        .buttonStyle(SecondaryButtonStyle())
                        .disabled(model.savingFakeIp || input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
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
    private func add(_ f: FakeIpInfo) {
        guard !model.savingFakeIp else { return }
        let parts = input.split(whereSeparator: { ",;，；".contains($0) || $0.isWhitespace }).map(String.init)
        var ok: [String] = []
        var bad: [String] = []
        for p in parts {
            if let d = try? checkFakeIpDomain(entry: p) { ok.append(d) } else { bad.append(p) }
        }
        invalid = bad
        input = bad.joined(separator: " ")
        let new = ok.filter { !f.exclude.contains($0) }
        guard !new.isEmpty else { return }
        model.saveFakeIp(enabled: f.enabled, exclude: f.exclude + new)
    }
}
