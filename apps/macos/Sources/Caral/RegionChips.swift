import CaralCore
import SwiftUI

/// 分组里的一个国家 / 地区及其节点数
struct RegionCount: Hashable {
    let code: String
    let count: Int
}

extension ProxyGroup {
    /// 有哪些地区：节点多的在前，「其他」在最后。
    var regions: [RegionCount] {
        Dictionary(grouping: nodes.filter { !$0.region.isEmpty }, by: \.region)
            .map { RegionCount(code: $0.key, count: $0.value.count) }
            .sorted { a, b in
                if (a.code == "other") != (b.code == "other") { return b.code == "other" }
                return a.count != b.count ? a.count > b.count : a.code < b.code
            }
    }
}

/// 地区代码的显示名（other = 其他，* = 全部）。语言包里没有的国家直接显示代码。
@MainActor func regionName(_ code: String) -> String {
    if code == "*" { return L("region.all") }
    return Localizer.shared.has("region.\(code)") ? L("region.\(code)") : code
}

/// 一排国家 / 地区按钮，可横向滚动。`leading` 是排在最前的固定项（代码 → 文字）。
struct RegionChips: View {
    let leading: [(code: String, text: String)]
    let regions: [RegionCount]
    let selected: String
    let onSelect: (String) -> Void

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: Space.s) {
                ForEach(leading, id: \.code) { item in
                    FilterChip(text: item.text, selected: item.code == selected) { onSelect(item.code) }
                }
                ForEach(regions, id: \.code) { r in
                    let flag = NodeFlag.flag(countryCode: r.code).map { $0 + " " } ?? ""
                    FilterChip(text: flag + regionName(r.code), count: r.count, selected: r.code == selected) { onSelect(r.code) }
                }
            }
            .padding(.vertical, Space.xxs)
        }
    }
}
