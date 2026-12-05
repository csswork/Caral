import SwiftUI

/// 首次启动：粘贴订阅链接，或一键从 Clash Verge 导入。
struct WelcomeView: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 28) {
            VStack(alignment: .leading, spacing: 10) {
                Text("粘贴订阅链接，就能开始").font(.system(size: 36, weight: .semibold, design: .serif))
                Text("不用懂规则、端口和内核，剩下的交给 MyClash").font(.system(size: 15)).foregroundStyle(Theme.text2)
            }

            VStack(alignment: .leading, spacing: 14) {
                AddSubscriptionField(url: $url, large: true)
                if model.vergeCount > 0 {
                    Button("或者：从 Clash Verge 导入已有的 \(model.vergeCount) 个订阅 →") { model.importFromVerge() }
                        .buttonStyle(.plain)
                        .font(.system(size: 13))
                        .foregroundStyle(Theme.accent)
                        .disabled(model.busy)
                }
            }

            HStack(alignment: .top, spacing: 12) {
                promise("链接只存在本机", "保存在系统钥匙串，日志里不出现")
                promise("默认无需管理员权限", "先用系统代理，需要时再开增强模式")
                promise("菜单栏一键开关", "日常操作不用打开主窗口")
            }
        }
        .frame(maxWidth: 680)
        .padding(56)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func promise(_ title: String, _ detail: String) -> some View {
        Card {
            VStack(alignment: .leading, spacing: 6) {
                Text(title).font(.system(size: 14, weight: .semibold))
                Text(detail).font(.system(size: 12)).foregroundStyle(Theme.text2)
            }
        }
    }
}
