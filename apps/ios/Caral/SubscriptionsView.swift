import SwiftUI

struct SubscriptionsView: View {
    @Environment(AppModel.self) private var model
    @State private var adding = false
    @State private var renaming: ProfileInfo?
    @State private var newName = ""
    @State private var deleting: ProfileInfo?

    var body: some View {
        let active = model.activeIds
        // 正在使用的排在最前，主订阅第一
        let list = model.profiles.enumerated().sorted {
            (active.firstIndex(of: $0.element.id) ?? .max, $0.offset) < (active.firstIndex(of: $1.element.id) ?? .max, $1.offset)
        }.map(\.element)
        NavigationStack {
            ScrollView {
                VStack(spacing: Space.l) {
                    if list.isEmpty { AddSubscriptionForm() }
                    ForEach(list, id: \.id, content: card)
                    Text(active.count > 1 ? L("subs.merged_hint", model.mainProfile?.name ?? "") : L("subs.subtitle"))
                        .font(.caption).foregroundStyle(Theme.text3).frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(Space.xl)
            }
            .background(Theme.bg)
            .navigationTitle(L("subs.title"))
            .toolbar { if !list.isEmpty { Button(L("subs.add"), systemImage: "plus") { adding = true } } }
            .sheet(isPresented: $adding) {
                NavigationStack {
                    VStack { AddSubscriptionForm { adding = false }; Spacer() }.padding(Space.xl)
                        .navigationTitle(L("subs.link")).navigationBarTitleDisplayMode(.inline)
                        .toolbar { ToolbarItem(placement: .cancellationAction) { Button(L("common.cancel")) { adding = false } } }
                }
                .presentationDetents([.height(260)])
            }
            .alert(L("subs.rename"), isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } }), presenting: renaming) { p in
                TextField(L("subs.name"), text: $newName)
                Button(L("common.save")) {
                    let n = newName.trimmingCharacters(in: .whitespaces)
                    if !n.isEmpty { model.renameSubscription(p.id, to: n) }
                }
                Button(L("common.cancel"), role: .cancel) {}
            }
            .alert(deleting.map { L("subs.delete_confirm", $0.name) } ?? "", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }), presenting: deleting) { p in
                Button(L("common.delete"), role: .destructive) { model.removeSubscription(p.id) }
                Button(L("common.cancel"), role: .cancel) {}
            } message: { _ in Text(L("subs.delete_hint")) }
        }
    }

    private func card(_ p: ProfileInfo) -> some View {
        let active = model.activeIds
        let inUse = active.contains(p.id), together = inUse && active.count > 1, main = active.first == p.id
        return VStack(alignment: .leading, spacing: Space.l) {
            HStack(spacing: Space.l) {
                LetterAvatar(name: p.name)
                VStack(alignment: .leading, spacing: 2) {
                    Text(p.name).font(.body.weight(.semibold)).foregroundStyle(Theme.text).lineLimit(1)
                    Text(L("subs.nodes", p.nodes) + (p.updatedAt > 0 ? " · " + L("subs.updated", Fmt.relative(p.updatedAt)) : "")).font(.caption).foregroundStyle(Theme.text2)
                }
                Spacer(minLength: Space.m)
                if inUse { Tag(text: L(!together ? "subs.in_use" : main ? "subs.main" : "subs.merged"), tint: Theme.accentText, background: Theme.accentSoft) }
                if model.updatingId == p.id { ProgressView() } else { menu(p, inUse: inUse, together: together, main: main) }
            }
            if p.totalBytes > 0 {
                let ratio = min(1, Double(p.usedBytes) / Double(p.totalBytes))
                VStack(alignment: .leading, spacing: Space.s) {
                    ProgressView(value: ratio).tint(ratio > 0.9 ? Theme.red : Theme.accent)
                    Text(L("subs.used", Fmt.bytes(p.usedBytes), Fmt.bytes(p.totalBytes))).font(.caption).foregroundStyle(Theme.text2)
                }
            }
            if let e = p.expireAt {
                let days = Fmt.daysLeft(e)
                Text(L("subs.expires_in", Fmt.date(e), days)).font(.caption).foregroundStyle(days < 7 ? Theme.red : Theme.text2)
            }
            if !inUse {
                HStack(spacing: Space.m) {
                    if !active.isEmpty { Button(L("subs.use_together")) { model.addActive(p.id) }.buttonStyle(.bordered) }
                    Button(L(active.count > 1 ? "subs.use_only" : "subs.use")) { model.useProfile(p.id) }.buttonStyle(.bordered)
                }
                .font(.footnote.weight(.semibold))
            }
        }
        .padding(Space.xl).cardBackground()
        .overlay { if inUse { RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.accentLine) } }
    }

    private func menu(_ p: ProfileInfo, inUse: Bool, together: Bool, main: Bool) -> some View {
        Menu {
            if p.remote { Button(L("subs.update_now"), systemImage: "arrow.clockwise") { model.updateSubscription(p.id) } }
            if together {
                if !main { Button(L("subs.make_main"), systemImage: "star") { model.makeMain(p.id) } }
                Button(L("subs.use_only"), systemImage: "checkmark") { model.useProfile(p.id) }
                Button(L("subs.stop"), systemImage: "pause") { model.removeActive(p.id) }
            }
            Button(L("subs.rename"), systemImage: "pencil") { newName = p.name; renaming = p }
            Button(L("common.delete"), systemImage: "trash", role: .destructive) { deleting = p }
        } label: {
            Image(systemName: "ellipsis").frame(width: 32, height: 32).contentShape(Rectangle())
        }
        .accessibilityLabel(L("common.more"))
    }
}
