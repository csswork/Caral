import SwiftUI

/// 首次使用虚拟网卡时的说明与安装。
struct HelperSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            HStack(spacing: 14) {
                IconTile(icon: "point.3.connected.trianglepath.dotted", tint: Theme.accentText, background: Theme.accentSoft)
                VStack(alignment: .leading, spacing: 4) {
                    Text(L("helper.sheet_title")).font(Theme.title(22))
                    Text(L("helper.sheet_subtitle")).font(.system(size: 13)).foregroundStyle(Theme.text2)
                }
            }

            VStack(alignment: .leading, spacing: 12) {
                point("checkmark.seal", L("helper.point_once"))
                point("lock.shield", L("helper.point_scope"))
                point("key", L("helper.point_password"))
                point("trash", L("helper.point_uninstall"))
            }
            .padding(16)
            .background(Theme.inset.opacity(0.6), in: RoundedRectangle(cornerRadius: 14, style: .continuous))

            HStack {
                Spacer()
                Button(L("common.cancel")) { dismiss() }
                    .buttonStyle(SecondaryButtonStyle())
                    .keyboardShortcut(.cancelAction)
                Button {
                    model.installHelper()
                } label: {
                    HStack(spacing: 6) {
                        if model.installingHelper { ProgressView().controlSize(.small).tint(Theme.onPrimary) }
                        Text(model.installingHelper ? L("helper.installing") : L("helper.install"))
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.installingHelper)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(28)
        .frame(width: 480)
        .background(Theme.bg)
    }

    private func point(_ icon: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Image(systemName: icon).font(.system(size: 13, weight: .semibold)).foregroundStyle(Theme.accentText).frame(width: 18)
            Text(text).font(.system(size: 13)).foregroundStyle(Theme.text).fixedSize(horizontal: false, vertical: true)
        }
    }
}
