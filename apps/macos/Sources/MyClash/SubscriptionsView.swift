import MyClashCore
import SwiftUI

struct SubscriptionsView: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""
    @State private var renaming: ProfileInfo?
    @State private var newName = ""
    @State private var deleting: ProfileInfo?

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            PageHeader(title: L("subs.title"), subtitle: L("subs.subtitle"))

            AddSubscriptionField(url: $url)

            if model.vergeCount > 0 {
                Card(padding: 16) {
                    HStack(spacing: 14) {
                        IconTile(icon: "arrow.down.doc", tint: Theme.accentText, background: Theme.accentSoft)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(L("subs.verge_found", model.vergeCount)).font(.system(size: 14, weight: .medium))
                            Text(L("subs.verge_hint")).font(.system(size: 12)).foregroundStyle(Theme.text3)
                        }
                        Spacer()
                        Button(L("subs.import")) { model.importFromVerge() }
                            .buttonStyle(PrimaryButtonStyle())
                            .disabled(model.busy)
                    }
                }
            }

            VStack(spacing: 12) {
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
        let shape = RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous)
        VStack(alignment: .leading, spacing: 16) {
            HStack(alignment: .center, spacing: 14) {
                Avatar(name: p.name)
                VStack(alignment: .leading, spacing: 5) {
                    HStack(spacing: 8) {
                        Text(p.name).font(.system(size: 15, weight: .semibold)).lineLimit(1)
                        if current { StatusPill(text: L("subs.in_use"), on: true) }
                    }
                    HStack(spacing: 14) {
                        meta("server.rack", L("subs.nodes", p.nodes))
                        meta("clock", L("subs.updated", Fmt.relative(p.updatedAt)))
                        if p.remote { meta("arrow.triangle.2.circlepath", L("subs.every_hours", p.updateIntervalHours)) } else { meta("internaldrive", L("subs.local")) }
                    }
                }
                Spacer(minLength: 8)
                if p.remote {
                    Button { model.updateSubscription(p.id) } label: {
                        if model.updatingId == p.id {
                            ProgressView().controlSize(.small)
                        } else {
                            Image(systemName: "arrow.clockwise")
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
                    Image(systemName: "ellipsis").frame(width: 32, height: 32).contentShape(Circle())
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
                .pointer()
                .accessibilityLabel(L("common.more"))
            }
            if p.totalBytes > 0 {
                let frac = Double(p.usedBytes) / Double(p.totalBytes)
                VStack(spacing: 8) {
                    UsageBar(fraction: frac)
                    HStack {
                        Text(L("subs.used", Fmt.bytes(p.usedBytes), Fmt.bytes(p.totalBytes)))
                        Text("· \(Int(frac * 100))%").foregroundStyle(Theme.text3)
                        Spacer()
                        Text(p.expireAt.map { L("subs.expires_in", Fmt.date($0), Fmt.daysLeft($0)) } ?? L("subs.forever"))
                    }
                    .font(.system(size: 12))
                    .foregroundStyle(Theme.text2)
                }
            }
        }
        .padding(20)
        .background(current ? Theme.accentSoft : (hovering ? Theme.surfaceHover : Theme.surface), in: shape)
        .overlay(shape.strokeBorder(current ? Theme.accent.opacity(0.6) : (hovering ? Theme.strokeStrong : Theme.stroke), lineWidth: current ? 1.5 : 1))
        .shadow(color: Theme.shadow, radius: hovering ? 14 : 8, y: hovering ? 5 : 3)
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

    private func meta(_ icon: String, _ text: String) -> some View {
        Label(text, systemImage: icon)
            .font(.system(size: 12))
            .foregroundStyle(Theme.text3)
            .labelStyle(.titleAndIcon)
            .lineLimit(1)
    }
}

/// 订阅头像：名称首字 + 按名称哈希取色。
private struct Avatar: View {
    let name: String

    private static let palette: [UInt32] = [0x10B981, 0x3B82F6, 0x8B5CF6, 0xF59E0B, 0xEC4899, 0x14B8A6]

    var body: some View {
        let hue = Self.palette[abs(name.unicodeScalars.reduce(0) { $0 &+ Int($1.value) }) % Self.palette.count]
        Text(String(name.prefix(1)).uppercased())
            .font(.system(size: 16, weight: .bold, design: .rounded))
            .foregroundStyle(.white)
            .frame(width: 40, height: 40)
            .background(Color(nsColor: NSColor(hex: hue)).gradient, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            .accessibilityHidden(true)
    }
}

struct AddSubscriptionField: View {
    @Environment(AppModel.self) private var model
    @Binding var url: String
    var large = false

    var body: some View {
        HStack(spacing: 10) {
            FieldBox(icon: "link", height: large ? 50 : 42) {
                TextField(L("subs.placeholder"), text: $url)
                    .onSubmit(submit)
                    .accessibilityLabel(L("subs.link"))
            }
            Button {
                if let s = NSPasteboard.general.string(forType: .string) { url = s.trimmingCharacters(in: .whitespacesAndNewlines) }
            } label: {
                Label(L("subs.paste"), systemImage: "doc.on.clipboard")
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
