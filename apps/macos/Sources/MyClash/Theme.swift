import SwiftUI

extension Color {
    init(hex: UInt32, opacity: Double = 1) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xff) / 255,
            green: Double((hex >> 8) & 0xff) / 255,
            blue: Double(hex & 0xff) / 255,
            opacity: opacity
        )
    }
}

/// 与 UI 原型一致的配色与字体：深色底、玻璃感卡片、衬线标题、单一强调色。
enum Theme {
    static let bg = Color(hex: 0x0F1218)
    static let sidebar = Color.white.opacity(0.02)
    static let panel = Color.white.opacity(0.04)
    static let stroke = Color.white.opacity(0.08)
    static let text = Color(hex: 0xEEF0F3)
    static let text2 = Color(hex: 0xA3AAB5)
    static let text3 = Color(hex: 0x8B93A0)
    static let accent = Color(hex: 0x4FD1A1)
    static let amber = Color(hex: 0xF0B45A)
    static let red = Color(hex: 0xF07A6A)
    static let button = Color(hex: 0xF4F5F7)
    static let buttonText = Color(hex: 0x12151C)

    static let title = Font.system(size: 30, weight: .semibold, design: .serif)
    static let mono = Font.system(size: 12, design: .monospaced)

    static func delayColor(_ ms: UInt32?) -> Color {
        guard let ms else { return text3 }
        if ms == 0 { return red }
        if ms < 150 { return accent }
        if ms < 300 { return amber }
        return red
    }

    static func delayText(_ ms: UInt32?) -> String {
        guard let ms else { return "—" }
        return ms == 0 ? "超时" : "\(ms) ms"
    }
}

struct Card<Content: View>: View {
    var highlighted = false
    @ViewBuilder var content: Content

    var body: some View {
        content
            .padding(18)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(highlighted ? Theme.accent.opacity(0.08) : Theme.panel, in: RoundedRectangle(cornerRadius: 16))
            .overlay(
                RoundedRectangle(cornerRadius: 16)
                    .strokeBorder(highlighted ? Theme.accent.opacity(0.7) : Theme.stroke)
            )
    }
}

/// 白色胶囊主按钮。
struct PrimaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(Theme.buttonText)
            .padding(.horizontal, 18)
            .frame(height: 36)
            .background(Theme.button.opacity(configuration.isPressed ? 0.8 : 1), in: Capsule())
    }
}

/// 半透明胶囊次按钮。
struct SecondaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13))
            .foregroundStyle(Theme.text)
            .padding(.horizontal, 14)
            .frame(height: 34)
            .background(Color.white.opacity(configuration.isPressed ? 0.1 : 0.06), in: Capsule())
            .overlay(Capsule().strokeBorder(Color.white.opacity(0.1)))
    }
}

struct PageHeader: View {
    let title: String
    let subtitle: String

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(Theme.title).foregroundStyle(Theme.text)
            Text(subtitle).foregroundStyle(Theme.text2)
        }
    }
}

enum Fmt {
    static func speed(_ b: UInt64) -> String {
        let v = Double(b)
        if v >= 1_048_576 { return String(format: "%.2f MB/s", v / 1_048_576) }
        if v >= 1024 { return String(format: "%.0f KB/s", v / 1024) }
        return "\(b) B/s"
    }

    static func bytes(_ b: UInt64) -> String {
        let v = Double(b)
        if v >= 1_073_741_824 { return String(format: "%.1f GB", v / 1_073_741_824) }
        if v >= 1_048_576 { return String(format: "%.1f MB", v / 1_048_576) }
        return String(format: "%.0f KB", v / 1024)
    }

    static func uptime(_ s: UInt64) -> String {
        let h = s / 3600, m = (s % 3600) / 60
        if h > 0 { return "\(h) 小时 \(m) 分" }
        if m > 0 { return "\(m) 分钟" }
        return "不到 1 分钟"
    }

    static func relative(_ unix: Int64) -> String {
        let d = Date().timeIntervalSince1970 - Double(unix)
        if d < 60 { return "刚刚" }
        if d < 3600 { return "\(Int(d / 60)) 分钟前" }
        if d < 86400 { return "\(Int(d / 3600)) 小时前" }
        return "\(Int(d / 86400)) 天前"
    }

    static func date(_ unix: Int64) -> String {
        let f = DateFormatter()
        f.dateFormat = "yyyy-MM-dd"
        return f.string(from: Date(timeIntervalSince1970: Double(unix)))
    }

    static func nodeKind(_ k: String) -> String {
        switch k {
        case "Selector", "URLTest", "Fallback", "LoadBalance", "select", "url-test", "fallback", "load-balance": return "分组"
        case "Direct", "DIRECT": return "直连"
        case "Reject", "RejectDrop", "REJECT": return "拒绝"
        case "Shadowsocks", "ss": return "Shadowsocks"
        case "ShadowsocksR", "ssr": return "SSR"
        default: return k
        }
    }
}
