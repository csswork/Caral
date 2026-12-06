import SwiftUI

/// 首次使用虚拟网卡时的说明与安装。
struct HelperSheet: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xxl) {
            HStack(spacing: Space.l) {
                IconTile(icon: .route, tint: Theme.accentText, background: Theme.accentSoft, size: ControlHeight.large)
                VStack(alignment: .leading, spacing: Space.xs) {
                    Text(L("helper.sheet_title")).font(Theme.title(FontSize.title3))
                    Text(L("helper.sheet_subtitle")).font(.system(size: FontSize.body)).foregroundStyle(Theme.text2)
                }
            }

            VStack(alignment: .leading, spacing: Space.l) {
                point(.checkCircle, L("helper.point_once"))
                point(.shieldCheck, L("helper.point_scope"))
                point(.key, L("helper.point_password"))
                point(.trash, L("helper.point_uninstall"))
            }
            .padding(Space.xl)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))

            HStack {
                Spacer()
                Button(L("common.cancel")) { dismiss() }
                    .buttonStyle(SecondaryButtonStyle())
                    .keyboardShortcut(.cancelAction)
                Button {
                    model.installHelper()
                } label: {
                    HStack(spacing: Space.s) {
                        if model.installingHelper { ProgressView().controlSize(.small).tint(Theme.onPrimary) }
                        Text(model.installingHelper ? L("helper.installing") : L("helper.install"))
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.installingHelper)
                .keyboardShortcut(.defaultAction)
            }
        }
        .padding(Space.xxl)
        .frame(width: ui(480))
        .background(Theme.bg)
    }

    private func point(_ icon: IconName, _ text: String) -> some View {
        HStack(alignment: .top, spacing: Space.l) {
            Icon(icon, size: IconSize.l).foregroundStyle(Theme.accentText).frame(width: ui(18))
            Text(text).font(.system(size: FontSize.body)).foregroundStyle(Theme.text).fixedSize(horizontal: false, vertical: true)
        }
    }
}
