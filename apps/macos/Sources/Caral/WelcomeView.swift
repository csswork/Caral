import SwiftUI

/// 首次启动：粘贴订阅链接，或一键从 Clash Verge 导入。
struct WelcomeView: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""

    var body: some View {
        VStack(alignment: .leading, spacing: Space.xxxl) {
            LogoMark(size: Space.huge)
            VStack(alignment: .leading, spacing: Space.l) {
                Text(L("welcome.title")).font(Theme.title(FontSize.hero)).tracking(ui(-0.6))
                Text(L("welcome.subtitle")).font(.system(size: FontSize.callout)).foregroundStyle(Theme.text2)
            }

            VStack(alignment: .leading, spacing: Space.l) {
                AddSubscriptionField(url: $url, large: true)
                if model.vergeCount > 0 {
                    Button(L("welcome.import_verge", model.vergeCount)) { model.importFromVerge() }
                        .buttonStyle(LinkButtonStyle())
                        .disabled(model.busy)
                }
            }

            HStack(alignment: .top, spacing: Space.l) {
                promise(.lock, L("welcome.p1_title"), L("welcome.p1_detail"))
                promise(.shield, L("welcome.p2_title"), L("welcome.p2_detail"))
                promise(.menubar, L("welcome.p3_title"), L("welcome.p3_detail"))
            }
            .fixedSize(horizontal: false, vertical: true) // 三张卡片等高
        }
        .frame(maxWidth: ui(720), alignment: .leading)
        .padding(Space.huge)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func promise(_ icon: IconName, _ title: String, _ detail: String) -> some View {
        Card(padding: ui(18)) {
            VStack(alignment: .leading, spacing: Space.l) {
                IconTile(icon: icon, tint: Theme.accentText, background: Theme.accentSoft)
                Text(title).font(.system(size: FontSize.body, weight: .semibold))
                Text(detail).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text2).fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxHeight: .infinity, alignment: .topLeading)
        }
    }
}
