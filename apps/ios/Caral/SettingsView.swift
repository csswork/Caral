import SwiftUI

struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @State private var pairing: LanDeviceInfo?
    @State private var code = ""

    var body: some View {
        @Bindable var model = model
        @Bindable var loc = Localizer.shared
        NavigationStack {
            List {
                Section(L("settings.general")) {
                    Picker(L("settings.appearance"), selection: $model.appearance) { ForEach(AppearancePref.allCases, id: \.self) { Text($0.title) } }
                    Picker(L("settings.language"), selection: $loc.preference) {
                        Text(L("settings.follow_system")).tag(Localizer.system)
                        ForEach(Localizer.codes, id: \.self) { Text(loc.name($0)).tag($0) }
                    }
                    toggle(L("settings.auto_connect"), L("settings.auto_connect_hint"), model.autoConnect) { model.setAutoConnect($0) }
                    toggle(L("fakeip.title"), L("fakeip.hint"), model.fakeIp.enabled) { model.setFakeIp($0) }
                }
                .listRowBackground(Theme.surface)
                lan
                Section(L("ios.about")) {
                    LabeledContent("Caral", value: L("ios.version", Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "—"))
                }
                .listRowBackground(Theme.surface)
            }
            .listStyling()
            .navigationTitle(L("settings.title"))
            .alert(L("lan.enter_code"), isPresented: Binding(get: { pairing != nil }, set: { if !$0 { pairing = nil } }), presenting: pairing) { d in
                TextField("000000", text: $code).keyboardType(.numberPad)
                Button(L("lan.pair")) { model.pair(d.id, code: code.filter(\.isNumber)) }
                Button(L("common.cancel"), role: .cancel) {}
            } message: { Text($0.name) }
        }
    }

    @ViewBuilder private var lan: some View {
        let info = model.lan
        Section {
            toggle(L("lan.enable"), L("lan.enable_hint"), info?.enabled ?? false) { model.setLan($0) }.disabled(model.lanBusy || info == nil)
            if let info, info.enabled {
                Text(L("lan.this_device", info.deviceName)).font(.footnote).foregroundStyle(Theme.text2)
                if let c = info.pairingCode {
                    VStack(spacing: Space.m) {
                        Text(c).font(.system(.largeTitle, design: .monospaced).weight(.semibold)).kerning(6).foregroundStyle(Theme.accentText)
                        Text(L("lan.code_hint", info.pairingSecsLeft)).font(.caption).foregroundStyle(Theme.text2)
                        Button(L("common.cancel")) { model.cancelPairing() }.font(.footnote)
                    }
                    .frame(maxWidth: .infinity)
                } else {
                    Button(L("lan.pair_new"), systemImage: "plus") { model.beginPairing() }.disabled(model.lanBusy)
                    if info.pairingFailed { Text(L("lan.pair_failed_here")).font(.footnote).foregroundStyle(Theme.red) }
                    if let n = info.justPaired { Text(L("lan.paired_with", n)).font(.footnote).foregroundStyle(Theme.mint) }
                }
                if info.devices.isEmpty {
                    HStack(spacing: Space.m) { ProgressView(); Text(L("lan.searching")).font(.footnote).foregroundStyle(Theme.text3) }
                }
                ForEach(info.devices, id: \.id, content: device)
            }
        } header: { Text(L("lan.section")) } footer: { if info?.enabled == true { Text(L("lan.privacy")) } }
            .listRowBackground(Theme.surface)
    }

    private func device(_ d: LanDeviceInfo) -> some View {
        HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(d.name).foregroundStyle(Theme.text)
                Text(status(d)).font(.caption).foregroundStyle(d.errorCode == nil ? Theme.text3 : Theme.red)
            }
            Spacer()
            if d.syncing { ProgressView() } else if d.paired {
                Menu {
                    Button(L("lan.sync_now"), systemImage: "arrow.triangle.2.circlepath") { model.syncNow(d.id) }.disabled(!d.online)
                    Button(L("lan.unpair"), systemImage: "xmark", role: .destructive) { model.unpair(d.id) }
                } label: { Image(systemName: "ellipsis").frame(width: 32, height: 32) }
                .accessibilityLabel(L("common.more"))
            } else {
                Button(L("lan.pair")) { code = ""; pairing = d }.buttonStyle(.bordered).disabled(model.lanBusy)
            }
        }
    }

    private func status(_ d: LanDeviceInfo) -> String {
        if let c = d.errorCode { return L("error.\(c)", d.errorDetail) }
        if !d.paired { return L("lan.nearby_hint") }
        if !d.online { return L("lan.offline") }
        return d.lastSync.map { L("lan.last_sync", Fmt.relative($0)) } ?? L("lan.never_synced")
    }

    private func toggle(_ title: String, _ hint: String, _ value: Bool, _ set: @escaping (Bool) -> Void) -> some View {
        Toggle(isOn: Binding(get: { value }, set: set)) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).foregroundStyle(Theme.text)
                Text(hint).font(.caption).foregroundStyle(Theme.text3)
            }
        }
    }
}
