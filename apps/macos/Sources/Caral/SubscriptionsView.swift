import CaralCore
import SwiftUI

struct SubscriptionsView: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""
    @State private var renaming: ProfileInfo?
    @State private var newName = ""
    @State private var deleting: ProfileInfo?

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xxl) {
            PageHeader(title: L("subs.title"), subtitle: L("subs.subtitle"))

            AddSubscriptionField(url: $url)

            if model.vergeCount > 0 {
                Card(padding: ui(16)) {
                    HStack(spacing: Space.l) {
                        IconTile(icon: .download, tint: Theme.accentText, background: Theme.accentSoft)
                        VStack(alignment: .leading, spacing: Space.xxs) {
                            Text(L("subs.verge_found", model.vergeCount)).font(.system(size: FontSize.body, weight: .medium))
                            Text(L("subs.verge_hint")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                        }
                        Spacer()
                        Button(L("subs.import")) { model.importFromVerge() }
                            .buttonStyle(PrimaryButtonStyle())
                            .disabled(model.busy)
                    }
                }
            }

            VStack(spacing: Space.l) {
                ForEach(model.profiles, id: \.id) { p in
                    ProfileCard(
                        profile: p,
                        current: p.id == model.status?.profileId,
                        rename: { newName = p.name; renaming = p },
                        delete: { deleting = p }
                    )
                }
            }
        }
        .alert(L("subs.rename"), isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField(L("subs.name"), text: $newName)
            Button(L("common.save")) {
                if let r = renaming { model.renameProfile(r.id, to: newName) }
                renaming = nil
            }
            Button(L("common.cancel"), role: .cancel) { renaming = nil }
        }
        .alert(L("subs.delete_confirm", deleting?.name ?? ""), isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } })) {
            Button(L("common.delete"), role: .destructive) {
                if let d = deleting { model.removeProfile(d.id) }
                deleting = nil
            }
            Button(L("common.cancel"), role: .cancel) { deleting = nil }
        } message: {
            Text(L("subs.delete_hint"))
        }
    }
}

private struct ProfileCard: View {
    @Environment(AppModel.self) private var model
    let profile: ProfileInfo
    let current: Bool
    let rename: () -> Void
    let delete: () -> Void
    @State private var hovering = false

    var body: some View {
        let p = profile
        let shape = RoundedRectangle(cornerRadius: Radius.card, style: .continuous)
        VStack(alignment: .leading, spacing: Space.l) {
            HStack(alignment: .center, spacing: Space.l) {
                Avatar(name: p.name)
                VStack(alignment: .leading, spacing: Space.xs) {
                    HStack(spacing: Space.m) {
                        Text(p.name).font(.system(size: FontSize.callout, weight: .semibold)).lineLimit(1)
                        if current { StatusPill(text: L("subs.in_use"), on: true) }
                    }
                    HStack(spacing: Space.l) {
                        meta(.server, L("subs.nodes", p.nodes))
                        meta(.clock, L("subs.updated", Fmt.relative(p.updatedAt)))
                        if p.remote { meta(.sync, L("subs.every_hours", p.updateIntervalHours)) } else { meta(.drive, L("subs.local")) }
                    }
                }
                Spacer(minLength: ui(8))
                if p.remote {
                    Button { model.updateSubscription(p.id) } label: {
                        if model.updatingId == p.id {
                            ProgressView().controlSize(.small)
                        } else {
                            Icon(.refresh, size: IconSize.l)
                        }
                    }
                    .buttonStyle(IconButtonStyle())
                    .disabled(model.updatingId != nil)
                    .help(L("subs.update_now"))
                    .accessibilityLabel(L("subs.update_now"))
                }
                if !current {
                    Button(L("subs.use")) { model.useProfile(p.id) }.buttonStyle(PrimaryButtonStyle())
                }
                Menu {
                    Button(L("subs.rename"), action: rename)
                    Divider()
                    Button(L("common.delete"), role: .destructive, action: delete)
                } label: {
                    Icon(.more, size: IconSize.l).foregroundStyle(Theme.text2).frame(width: ControlHeight.small, height: ControlHeight.small).contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .pointer()
                .accessibilityLabel(L("common.more"))
            }
            if p.totalBytes > 0 {
                let frac = Double(p.usedBytes) / Double(p.totalBytes)
                VStack(spacing: Space.m) {
                    UsageBar(fraction: frac, height: ui(5))
                    HStack(spacing: 0) {
                        Text(L("subs.used", Fmt.bytes(p.usedBytes), Fmt.bytes(p.totalBytes)))
                        Text("  ·  \(Int(frac * 100))%").foregroundStyle(Theme.text3)
                        Spacer()
                        Text(p.expireAt.map { L("subs.expires_in", Fmt.date($0), Fmt.daysLeft($0)) } ?? L("subs.forever"))
                    }
                    .font(.system(size: FontSize.footnote).monospacedDigit())
                    .foregroundStyle(Theme.text2)
                }
                .padding(.leading, Space.huge)
            }
        }
        .padding(Space.xl)
        .background(current ? Theme.accentSoft : (hovering ? Theme.surfaceHover : Theme.surface), in: shape)
        .overlay(shape.strokeBorder(current ? Theme.accentLine : (hovering ? Theme.strokeStrong : Theme.stroke), lineWidth: current ? 1.5 : 1))
        .animation(.easeOut(duration: 0.15), value: hovering)
        .onHover { hovering = $0 }
        .contextMenu {
            if !current { Button(L("subs.use")) { model.useProfile(p.id) } }
            if p.remote { Button(L("subs.update_now")) { model.updateSubscription(p.id) } }
            Button(L("subs.rename"), action: rename)
            Divider()
            Button(L("common.delete"), role: .destructive, action: delete)
        }
    }

    private func meta(_ icon: IconName, _ text: String) -> some View {
        IconLabel(icon: icon, text: text, size: ui(13), spacing: Space.xs)
            .font(.system(size: FontSize.footnote))
            .foregroundStyle(Theme.text3)
    }
}

/// 订阅头像：名称首字 + 按名称哈希取色。
private struct Avatar: View {
    let name: String

    /// 低饱和色板，与石墨底协调
    private static let palette: [UInt32] = [0x7A9A2E, 0x4F7BD1, 0x8A6BD1, 0xC98A2E, 0xC4607A, 0x3C9A8C]

    var body: some View {
        let hue = Self.palette[abs(name.unicodeScalars.reduce(0) { $0 &+ Int($1.value) }) % Self.palette.count]
        Text(String(name.prefix(1)).uppercased())
            .font(.system(size: FontSize.callout, weight: .bold, design: .rounded))
            .foregroundStyle(.white)
            .frame(width: ControlHeight.large, height: ControlHeight.large)
            .background(Color(nsColor: NSColor(hex: hue)).gradient, in: RoundedRectangle(cornerRadius: ui(11), style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).strokeBorder(Color.white.opacity(0.12)))
            .accessibilityHidden(true)
    }
}

struct AddSubscriptionField: View {
    @Environment(AppModel.self) private var model
    @Binding var url: String
    var large = false

    var body: some View {
        HStack(spacing: Space.l) {
            FieldBox(icon: .link, height: large ? ControlHeight.large : ControlHeight.regular) {
                TextField(L("subs.placeholder"), text: $url)
                    .onSubmit(submit)
                    .accessibilityLabel(L("subs.link"))
            }
            Button {
                if let s = NSPasteboard.general.string(forType: .string) { url = s.trimmingCharacters(in: .whitespacesAndNewlines) }
            } label: {
                IconLabel(icon: .clipboard, text: L("subs.paste"))
            }
            .buttonStyle(SecondaryButtonStyle())
            Button(model.busy ? L("subs.adding") : (large ? L("welcome.start") : L("subs.add")), action: submit)
                .buttonStyle(PrimaryButtonStyle(large: large))
                .disabled(model.busy || url.trimmingCharacters(in: .whitespaces).isEmpty)
        }
    }

    private func submit() {
        model.addSubscription(url)
        url = ""
    }
}
