import SwiftUI

/// 首页卡片：标题行 + 内容。
struct Card<Content: View, Trailing: View>: View {
    let title: String
    let icon: String
    @ViewBuilder var trailing: Trailing
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.m) {
                Image(systemName: icon).font(.footnote.weight(.semibold)).foregroundStyle(Theme.text2)
                Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(Theme.text)
                Spacer(minLength: Space.m)
                trailing
            }
            content
        }
        .padding(Space.xl)
        .cardBackground()
    }
}

extension View {
    func cardBackground() -> some View {
        background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }

    /// 列表页的统一底色。
    func listStyling() -> some View {
        listStyle(.insetGrouped).scrollContentBackground(.hidden).background(Theme.bg)
    }
}

struct Tag: View {
    let text: String
    var tint = Theme.text2
    var background = Theme.inset

    var body: some View {
        Text(text).font(.caption2.weight(.semibold)).lineLimit(1).foregroundStyle(tint)
            .padding(.horizontal, Space.s).padding(.vertical, 3)
            .background(background, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
    }
}

/// 可横向滚动的筛选按钮。
struct Chip: View {
    let text: String
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(text).font(.footnote.weight(.medium)).lineLimit(1)
                .foregroundStyle(selected ? Theme.onAccent : Theme.text2)
                .padding(.horizontal, Space.l).frame(minHeight: 34)
                .background(selected ? Theme.primary : Theme.surface, in: Capsule())
                .overlay(Capsule().strokeBorder(selected ? .clear : Theme.stroke))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// 名称首字头像。
struct LetterAvatar: View {
    let name: String
    private static let palette: [UInt32] = [0x7A9A2E, 0x4F7BD1, 0x8A6BD1, 0xC98A2E, 0xC4607A, 0x3C9A8C]

    var body: some View {
        let hue = Self.palette[name.unicodeScalars.reduce(0) { $0 + Int($1.value) } % Self.palette.count]
        Text(name.prefix(1).uppercased()).font(.system(size: 15, weight: .bold, design: .rounded)).foregroundStyle(.white)
            .frame(width: 34, height: 34)
            .background(Color(uiColor: UIColor(hex: hue)), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            .accessibilityHidden(true)
    }
}

/// 粘贴订阅链接并添加，欢迎页和订阅页共用。
struct AddSubscriptionForm: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""
    var onAdded: () -> Void = {}

    var body: some View {
        VStack(spacing: Space.l) {
            HStack(spacing: Space.m) {
                TextField(L("subs.placeholder"), text: $url)
                    .keyboardType(.URL).textInputAutocapitalization(.never).autocorrectionDisabled()
                    .submitLabel(.done).onSubmit(add)
                PasteButton(payloadType: String.self) { s in
                    Task { @MainActor in url = s.first?.trimmingCharacters(in: .whitespacesAndNewlines) ?? "" }
                }
                .labelStyle(.iconOnly).buttonBorderShape(.capsule).tint(Theme.primary)
            }
            .padding(.leading, Space.l).padding(.trailing, Space.s).frame(minHeight: 50)
            .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control + 2, style: .continuous))
            Button(action: add) {
                HStack(spacing: Space.m) {
                    if model.addingSubscription { ProgressView().tint(Theme.onAccent) }
                    Text(model.addingSubscription ? L("subs.adding") : L("subs.add")).fontWeight(.semibold)
                }
                .foregroundStyle(Theme.onAccent).frame(maxWidth: .infinity, minHeight: 34)
            }
            .buttonStyle(.borderedProminent).buttonBorderShape(.roundedRectangle(radius: Radius.control + 2))
            .disabled(url.trimmingCharacters(in: .whitespaces).isEmpty || model.addingSubscription)
        }
    }

    private func add() {
        model.addSubscription(url.trimmingCharacters(in: .whitespacesAndNewlines)) { url = ""; onAdded() }
    }
}
