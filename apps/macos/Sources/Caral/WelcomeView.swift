import SwiftUI

/// 首次启动：粘贴订阅链接，或一键从 Clash Verge 导入。
struct WelcomeView: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 30) {
            LogoMark(size: 56)
            VStack(alignment: .leading, spacing: 10) {
                Text(L("welcome.title")).font(Theme.title(36))
                Text(L("welcome.subtitle")).font(.system(size: 15)).foregroundStyle(Theme.text2)
            }

            VStack(alignment: .leading, spacing: 14) {
                AddSubscriptionField(url: $url, large: true)
                if model.vergeCount > 0 {
                    Button(L("welcome.import_verge", model.vergeCount)) { model.importFromVerge() }
                        .buttonStyle(LinkButtonStyle())
                        .disabled(model.busy)
                }
            }

            HStack(alignment: .top, spacing: 12) {
                promise("lock.shield", L("welcome.p1_title"), L("welcome.p1_detail"))
                promise("hand.raised", L("welcome.p2_title"), L("welcome.p2_detail"))
                promise("menubar.arrow.up.rectangle", L("welcome.p3_title"), L("welcome.p3_detail"))
            }
        }
        .frame(maxWidth: 720, alignment: .leading)
        .padding(56)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func promise(_ icon: String, _ title: String, _ detail: String) -> some View {
        Card(padding: 18) {
            VStack(alignment: .leading, spacing: 10) {
                IconTile(icon: icon, tint: Theme.accentText, background: Theme.accentSoft)
                Text(title).font(.system(size: 14, weight: .semibold))
                Text(detail).font(.system(size: 12)).foregroundStyle(Theme.text2).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
