import MyClashCore
import SwiftUI

struct SubscriptionsView: View {
    @Environment(AppModel.self) private var model
    @State private var url = ""
    @State private var renaming: ProfileInfo?
    @State private var newName = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            PageHeader(title: "订阅", subtitle: "粘贴链接即可添加，兼容 Clash / Clash Meta 订阅；链接只保存在系统钥匙串")

            AddSubscriptionField(url: $url)

            if model.vergeCount > 0 {
                Button("检测到 Clash Verge 中有 \(model.vergeCount) 个订阅，一键导入 →") { model.importFromVerge() }
                    .buttonStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundStyle(Theme.accent)
            }

            VStack(spacing: 12) {
                ForEach(model.profiles, id: \.id) { p in
                    row(p)
                }
            }
        }
        .alert("重命名订阅", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("名称", text: $newName)
            Button("保存") {
                if let r = renaming { model.renameProfile(r.id, to: newName) }
                renaming = nil
            }
            Button("取消", role: .cancel) { renaming = nil }
        }
    }

    private func row(_ p: ProfileInfo) -> some View {
        let current = p.id == model.status?.profileId
        return Card(highlighted: false) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(alignment: .center) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(p.name).font(.system(size: 16, weight: .semibold))
                        Text("\(p.nodes) 个节点 · \(Fmt.relative(p.updatedAt))更新" + (p.remote ? " · 每 \(p.updateIntervalHours) 小时自动更新" : " · 本地"))
                            .font(.system(size: 12))
                            .foregroundStyle(Theme.text3)
                    }
                    Spacer()
                    if p.remote {
                        Button(model.updatingId == p.id ? "更新中…" : "立即更新") { model.updateSubscription(p.id) }
                            .buttonStyle(SecondaryButtonStyle())
                            .disabled(model.updatingId != nil)
                    }
                    if current {
                        Text("使用中")
                            .font(.system(size: 13, weight: .semibold))
                            .foregroundStyle(Theme.accent)
                            .padding(.horizontal, 14)
                            .frame(height: 34)
                            .background(Theme.accent.opacity(0.15), in: Capsule())
                    } else {
                        Button("使用") { model.useProfile(p.id) }.buttonStyle(PrimaryButtonStyle())
                    }
                    Menu {
                        Button("重命名") { newName = p.name; renaming = p }
                        Button("删除", role: .destructive) { model.removeProfile(p.id) }
                    } label: {
                        Image(systemName: "ellipsis").frame(width: 28, height: 28)
                    }
                    .menuStyle(.borderlessButton)
                    .menuIndicator(.hidden)
                    .fixedSize()
                    .accessibilityLabel("更多操作")
                }
                if p.totalBytes > 0 {
                    VStack(spacing: 8) {
                        UsageBar(fraction: Double(p.usedBytes) / Double(p.totalBytes))
                        HStack {
                            Text("已用 \(Fmt.bytes(p.usedBytes)) / \(Fmt.bytes(p.totalBytes))")
                            Spacer()
                            Text(p.expireAt.map { Fmt.date($0) + " 到期" } ?? "长期有效")
                        }
                        .font(.system(size: 12))
                        .foregroundStyle(Theme.text2)
                    }
                }
            }
        }
        .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(current ? Theme.accent.opacity(0.6) : .clear))
    }
}

struct AddSubscriptionField: View {
    @Environment(AppModel.self) private var model
    @Binding var url: String
    var large = false

    var body: some View {
        HStack(spacing: 12) {
            TextField("粘贴订阅链接，https://…", text: $url)
                .textFieldStyle(.plain)
                .font(.system(size: large ? 15 : 14))
                .padding(.horizontal, 16)
                .frame(height: large ? 52 : 44)
                .background(Color.white.opacity(0.05), in: RoundedRectangle(cornerRadius: large ? 14 : 12))
                .overlay(RoundedRectangle(cornerRadius: large ? 14 : 12).strokeBorder(Color.white.opacity(0.12)))
                .onSubmit(submit)
                .accessibilityLabel("订阅链接")
            Button(model.busy ? "添加中…" : (large ? "开始使用" : "添加"), action: submit)
                .buttonStyle(PrimaryButtonStyle())
                .disabled(model.busy || url.trimmingCharacters(in: .whitespaces).isEmpty)
        }
    }

    private func submit() {
        model.addSubscription(url)
        url = ""
    }
}
