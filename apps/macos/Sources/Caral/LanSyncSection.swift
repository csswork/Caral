import CaralCore
import SwiftUI

/// 设置页的「局域网同步」：开关、配对新设备、附近与已配对的设备、是否同步 AI Key。
/// 设备之间端到端加密直连，不经过任何服务器。
struct LanSyncSection: View {
    @Environment(AppModel.self) private var model
    /// 正在输入配对码的设备（同一时间只有一台）
    @State private var enteringFor: String?
    /// 点「输入配对码」后、还不能直接输入时的说明（没发现设备 / 发现了多台）
    @State private var enterHint: String?

    var body: some View {
        let info = model.lanInfo
        VStack(alignment: .leading, spacing: Space.l) {
            SectionLabel(text: L("lan.section"))
            VStack(spacing: 0) {
                ToggleRow(icon: .sync, title: L("lan.enable"), hint: L("lan.enable_hint"), isOn: Binding(
                    get: { info?.enabled ?? false }, set: { model.setLanEnabled($0) }
                ))
                if let info, info.enabled {
                    RowDivider()
                    ThisDeviceRow(info: info) { enterCode(info) }
                    if let code = info.pairingCode {
                        PairingCodeBox(code: code, secsLeft: info.pairingSecsLeft)
                            .padding(.horizontal, Space.xl)
                            .padding(.bottom, Space.l)
                    } else if info.pairingFailed {
                        notice(L("lan.pair_failed_here"), color: Theme.red)
                    } else if let name = info.justPaired {
                        notice(L("lan.paired_with", name), color: Theme.mint)
                    }
                    if let hint = enterHint, info.pairingCode == nil {
                        notice(hint, color: Theme.text2)
                    }

                    RowDivider(inset: 0)
                    if info.devices.isEmpty {
                        HStack(spacing: Space.m) {
                            ProgressView().controlSize(.small)
                            Text(L("lan.searching")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, Space.xl)
                        .padding(.vertical, Space.l)
                    } else {
                        ForEach(info.devices, id: \.id) { d in
                            DeviceRow(device: d, entering: Binding(
                                get: { enteringFor == d.id },
                                set: { enteringFor = $0 ? d.id : nil; if $0 { enterHint = nil } }
                            ))
                            if d.id != info.devices.last?.id { RowDivider(inset: Space.xl) }
                        }
                    }

                    RowDivider(inset: 0)
                    ToggleRow(icon: .key, title: L("lan.share_ai_key"), hint: L("lan.share_ai_key_hint"), isOn: Binding(
                        get: { info.shareAiKey }, set: { model.setLanShareAiKey($0) }
                    ))
                    RowDivider(inset: 0)
                    HStack(alignment: .top, spacing: Space.m) {
                        Icon(.lock, size: IconSize.s).foregroundStyle(Theme.text3)
                        Text(L("lan.privacy"))
                            .font(.system(size: FontSize.footnote))
                            .foregroundStyle(Theme.text3)
                            .fixedSize(horizontal: false, vertical: true)
                        Spacer(minLength: 0)
                    }
                    .padding(Space.xl)
                }
            }
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
        }
        .onAppear { model.refreshLan() }
        .onChange(of: model.lanInfo?.devices.filter { !$0.paired && $0.online }.map(\.id)) { _, ids in
            // 设备出现或配对完成后，之前的说明就过时了
            if enterHint != nil, let ids, ids.count == 1 { enterHint = nil; enteringFor = ids[0] }
        }
    }

    /// 「输入配对码」：附近只有一台未配对的设备时直接输入；否则说明下一步怎么做
    private func enterCode(_ info: LanSyncInfo) {
        let candidates = info.devices.filter { !$0.paired && $0.online }
        switch candidates.count {
        case 0:
            enteringFor = nil
            enterHint = L("lan.enter_code_none")
        case 1:
            enterHint = nil
            enteringFor = candidates[0].id
        default:
            enteringFor = nil
            enterHint = L("lan.enter_code_choose")
        }
    }

    private func notice(_ text: String, color: Color) -> some View {
        Text(text)
            .font(.system(size: FontSize.footnote, weight: .medium))
            .foregroundStyle(color)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.xl)
            .padding(.bottom, Space.l)
    }
}

/// 本机名称与设备 ID，以及「配对新设备」。
private struct ThisDeviceRow: View {
    @Environment(AppModel.self) private var model
    let info: LanSyncInfo
    let onEnterCode: () -> Void

    var body: some View {
        HStack(spacing: Space.l) {
            IconTile(icon: .monitor)
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(L("lan.this_device", info.deviceName)).font(.system(size: FontSize.body, weight: .medium))
                Text(L("lan.device_id", grouped(info.deviceId)))
                    .font(.system(size: FontSize.footnote, design: .monospaced))
                    .foregroundStyle(Theme.text3)
                    .textSelection(.enabled)
            }
            Spacer()
            if info.pairingCode == nil {
                Button(action: onEnterCode) { IconLabel(icon: .hash, text: L("lan.enter_code_button")) }
                    .buttonStyle(SecondaryButtonStyle())
                    .help(L("lan.enter_code_help"))
                Button { model.beginLanPairing() } label: { IconLabel(icon: .plus, text: L("lan.pair_new")) }
                    .buttonStyle(SecondaryButtonStyle())
                    .help(L("lan.pair_new_help"))
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
    }

    /// 每 4 位一组，方便两台设备上核对
    private func grouped(_ id: String) -> String {
        stride(from: 0, to: id.count, by: 4).map { i in
            let s = id.index(id.startIndex, offsetBy: i)
            return String(id[s..<id.index(s, offsetBy: min(4, id.count - i))])
        }.joined(separator: " ")
    }
}

/// 等待另一台设备输入的配对码。
private struct PairingCodeBox: View {
    @Environment(AppModel.self) private var model
    let code: String
    let secsLeft: UInt32

    var body: some View {
        HStack(spacing: Space.xl) {
            Text(spaced)
                .font(.system(size: ui(28), weight: .semibold, design: .monospaced))
                .tracking(ui(2))
                .foregroundStyle(Theme.accentText)
                .textSelection(.enabled)
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(L("lan.code_title")).font(.system(size: FontSize.body, weight: .medium))
                Text(L("lan.code_hint", Int(secsLeft)))
                    .font(.system(size: FontSize.footnote).monospacedDigit())
                    .foregroundStyle(Theme.text3)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: Space.m)
            Button(L("common.cancel")) { model.cancelLanPairing() }.buttonStyle(SecondaryButtonStyle())
        }
        .padding(Space.l)
        .background(Theme.accentSoft.opacity(0.5), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }

    private var spaced: String {
        code.count == 6 ? "\(code.prefix(3)) \(code.suffix(3))" : code
    }
}

private struct DeviceRow: View {
    @Environment(AppModel.self) private var model
    let device: LanDeviceInfo
    @Binding var entering: Bool
    @State private var code = ""
    @State private var confirmUnpair = false

    var body: some View {
        let d = device
        let busy = d.syncing || model.lanBusy.contains(d.id)
        VStack(alignment: .leading, spacing: Space.m) {
            HStack(spacing: Space.l) {
                Circle()
                    .fill(d.online ? Theme.mint : Theme.text3.opacity(0.5))
                    .frame(width: ui(8), height: ui(8))
                    .frame(width: ControlHeight.regular)
                VStack(alignment: .leading, spacing: Space.xxs) {
                    HStack(spacing: Space.m) {
                        Text(d.name).font(.system(size: FontSize.body, weight: .medium)).lineLimit(1)
                        if d.paired { Tag(text: L("lan.paired"), tint: Theme.accentText, background: Theme.accentSoft) }
                    }
                    Text(statusText)
                        .font(.system(size: FontSize.footnote))
                        .foregroundStyle(d.errorCode != nil && !busy ? Theme.red : Theme.text3)
                        .lineLimit(2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: Space.m)
                if busy {
                    ProgressView().controlSize(.small)
                } else if d.paired {
                    Button(L("lan.sync_now")) { model.syncLan(d.id) }
                        .buttonStyle(SecondaryButtonStyle())
                        .disabled(!d.online)
                    Button { confirmUnpair = true } label: { Icon(.trash, size: IconSize.m) }
                        .buttonStyle(IconButtonStyle(size: ControlHeight.regular))
                        .help(L("lan.unpair"))
                        .accessibilityLabel(L("lan.unpair"))
                } else if !entering {
                    Button(L("lan.pair")) { entering = true; code = "" }.buttonStyle(SecondaryButtonStyle())
                }
            }
            if entering && !d.paired && !busy {
                HStack(spacing: Space.m) {
                    Text(L("lan.enter_code")).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2)
                    FieldBox(height: ControlHeight.regular) {
                        TextField("000000", text: $code)
                            .font(.system(size: FontSize.body, design: .monospaced))
                            .onSubmit(submit)
                    }
                    .frame(width: ui(120))
                    Spacer()
                    Button(L("common.cancel")) { entering = false }.buttonStyle(SecondaryButtonStyle())
                    Button(L("lan.pair")) { submit() }
                        .buttonStyle(PrimaryButtonStyle())
                        .disabled(digits.count != 6)
                }
                .padding(.leading, ControlHeight.regular + Space.l)
            }
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
        .onChange(of: entering) { _, on in if on { code = "" } }
        .alert(L("lan.unpair_confirm", d.name), isPresented: $confirmUnpair) {
            Button(L("lan.unpair"), role: .destructive) { model.unpairLan(d.id) }
            Button(L("common.cancel"), role: .cancel) {}
        } message: {
            Text(L("lan.unpair_hint"))
        }
    }

    private var digits: String { code.filter(\.isNumber) }

    private func submit() {
        guard digits.count == 6 else { return }
        entering = false
        model.pairLan(device.id, code: digits)
    }

    private var statusText: String {
        let d = device
        if d.syncing || model.lanBusy.contains(d.id) { return d.paired ? L("lan.syncing") : L("lan.pairing") }
        if let code = d.errorCode {
            let key = "error.\(code)"
            return Localizer.shared.has(key) ? L(key, d.errorDetail) : d.errorDetail
        }
        if !d.paired { return L("lan.nearby_hint") }
        let last = d.lastSync.map { L("lan.last_sync", Fmt.relative($0)) } ?? L("lan.never_synced")
        return d.online ? last : "\(L("lan.offline")) · \(last)"
    }
}
