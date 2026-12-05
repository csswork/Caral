import AppKit
import SwiftUI

extension NSColor {
    convenience init(hex: UInt32, alpha: CGFloat = 1) {
        self.init(
            srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
            green: CGFloat((hex >> 8) & 0xff) / 255,
            blue: CGFloat(hex & 0xff) / 255,
            alpha: alpha
        )
    }
}

extension Color {
    /// 随亮/暗外观自动切换的颜色。
    static func adaptive(_ light: UInt32, _ dark: UInt32, lightAlpha: CGFloat = 1, darkAlpha: CGFloat = 1) -> Color {
        Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
                ? NSColor(hex: dark, alpha: darkAlpha)
                : NSColor(hex: light, alpha: lightAlpha)
        })
    }
}

/// 设计规范：石墨 + 青柠。浅色与深色两套色板（正文对比度 ≥ 4.5:1）。
/// 青柠只用于「连接 / 选中 / 主操作」，其余层级靠石墨灰阶区分；卡片低对比、细描边、几乎无阴影。
enum Theme {
    // 背景与表面
    static let bg = Color.adaptive(0xF3F4F0, 0x101113)
    static let sidebar = Color.adaptive(0xEAEBE6, 0x0B0C0D)
    static let surface = Color.adaptive(0xFFFFFF, 0x17181B)
    static let surfaceHover = Color.adaptive(0xFAFAF7, 0x1C1D21)
    static let inset = Color.adaptive(0xEDEEE9, 0x222327)
    static let insetStrong = Color.adaptive(0xE2E3DD, 0x2C2E33)
    static let stroke = Color.adaptive(0x15160F, 0xFFFFFF, lightAlpha: 0.08, darkAlpha: 0.07)
    static let strokeStrong = Color.adaptive(0x15160F, 0xFFFFFF, lightAlpha: 0.16, darkAlpha: 0.14)
    static let shadow = Color.adaptive(0x15160F, 0x000000, lightAlpha: 0.06, darkAlpha: 0.4)

    // 文字
    static let text = Color.adaptive(0x141512, 0xF1F2EE)
    static let text2 = Color.adaptive(0x4F524B, 0xA9ACA4)
    static let text3 = Color.adaptive(0x686B64, 0x878A83)

    // 青柠：accent 用于填充（开关、进度、图标），accentText 用于文字（满足对比度），onAccent 为青柠上的文字
    static let accent = Color.adaptive(0xA6DB1F, 0xC6F432)
    static let accentText = Color.adaptive(0x4A7400, 0xC6F432)
    static let accentSoft = Color.adaptive(0xA6DB1F, 0xC6F432, lightAlpha: 0.18, darkAlpha: 0.11)
    static let accentLine = Color.adaptive(0x7FB000, 0xC6F432, lightAlpha: 0.55, darkAlpha: 0.45)
    static let lime = Color(nsColor: NSColor(hex: 0xC6F432))
    static let onAccent = Color(nsColor: NSColor(hex: 0x12130F))

    static let amber = Color.adaptive(0xA65A00, 0xFFB547)
    static let amberSoft = Color.adaptive(0xF59E0B, 0xFFB547, lightAlpha: 0.14, darkAlpha: 0.12)
    static let red = Color.adaptive(0xC23A26, 0xFF7A66)
    static let redSoft = Color.adaptive(0xE5484D, 0xFF7A66, lightAlpha: 0.12, darkAlpha: 0.13)
    static let blue = Color.adaptive(0x2F6FD6, 0x7CB7FF)

    // 主按钮：青柠底 + 深色字（两种外观一致）
    static let primary = lime
    static let onPrimary = onAccent
    // 反色块：选中的导航项、分段指示器（深色下为近白，浅色下为石墨）
    static let inverse = Color.adaptive(0x1A1B18, 0xF1F2EE)
    static let onInverse = Color.adaptive(0xF7F8F4, 0x121310)

    static let radius: CGFloat = 12
    static let radiusLarge: CGFloat = 16

    static func title(_ size: CGFloat = 26) -> Font { .system(size: size, weight: .semibold) }
    static let mono = Font.system(size: 12, weight: .medium, design: .monospaced)
    /// 大号数值（Mole 式：大数字 + 小单位）
    static func number(_ size: CGFloat = 30) -> Font { .system(size: size, weight: .semibold, design: .rounded).monospacedDigit() }
    /// 卡片标题：小号、加宽字距
    static let label = Font.system(size: 12, weight: .semibold)

    static func delayColor(_ ms: UInt32?) -> Color {
        guard let ms else { return text3 }
        if ms == 0 { return red }
        if ms < 150 { return accentText }
        if ms < 300 { return amber }
        return red
    }

    /// 延迟指示条 / 延迟条的填充色
    static func delayFill(_ ms: UInt32?) -> Color {
        guard let ms else { return strokeStrong }
        if ms == 0 { return red }
        if ms < 150 { return accent }
        if ms < 300 { return amber }
        return red
    }

    static func delaySoft(_ ms: UInt32?) -> Color {
        guard let ms else { return inset }
        if ms == 0 { return redSoft }
        if ms < 150 { return accentSoft }
        if ms < 300 { return amberSoft }
        return redSoft
    }
}

/// 外观偏好：跟随系统 / 浅色 / 深色。通过 NSApp.appearance 作用于所有窗口（含菜单栏面板）。
enum AppearancePref: String, CaseIterable, Identifiable {
    case system, light, dark
    var id: String { rawValue }

    var nsAppearance: NSAppearance? {
        switch self {
        case .system: nil
        case .light: NSAppearance(named: .aqua)
        case .dark: NSAppearance(named: .darkAqua)
        }
    }
}

@MainActor
enum Fmt {
    static func speed(_ b: UInt64) -> String {
        let v = Double(b)
        if v >= 1_048_576 { return String(format: "%.1f MB/s", v / 1_048_576) }
        if v >= 1024 { return String(format: "%.0f KB/s", v / 1024) }
        return "\(b) B/s"
    }

    /// 拆成「数值 + 单位」，用于大号数字展示。
    static func speedParts(_ b: UInt64) -> (String, String) {
        let v = Double(b)
        if v >= 1_048_576 { return (String(format: "%.1f", v / 1_048_576), "MB/s") }
        if v >= 1024 { return (String(format: "%.0f", v / 1024), "KB/s") }
        return ("\(b)", "B/s")
    }

    static func bytesParts(_ b: UInt64) -> (String, String) {
        let v = Double(b)
        if v >= 1_099_511_627_776 { return (String(format: "%.2f", v / 1_099_511_627_776), "TB") }
        if v >= 1_073_741_824 { return (String(format: "%.1f", v / 1_073_741_824), "GB") }
        if v >= 1_048_576 { return (String(format: "%.1f", v / 1_048_576), "MB") }
        return (String(format: "%.0f", v / 1024), "KB")
    }

    static func bytes(_ b: UInt64) -> String {
        let v = Double(b)
        if v >= 1_099_511_627_776 { return String(format: "%.2f TB", v / 1_099_511_627_776) }
        if v >= 1_073_741_824 { return String(format: "%.1f GB", v / 1_073_741_824) }
        if v >= 1_048_576 { return String(format: "%.1f MB", v / 1_048_576) }
        return String(format: "%.0f KB", v / 1024)
    }

    static func uptime(_ s: UInt64) -> String {
        let h = s / 3600, m = (s % 3600) / 60
        if h > 0 { return L("time.hours_minutes", h, m) }
        if m > 0 { return L("time.minutes", m) }
        return L("time.under_minute")
    }

    static func relative(_ unix: Int64) -> String {
        let d = Date().timeIntervalSince1970 - Double(unix)
        if d < 60 { return L("time.just_now") }
        if d < 3600 { return L("time.minutes_ago", Int(d / 60)) }
        if d < 86400 { return L("time.hours_ago", Int(d / 3600)) }
        return L("time.days_ago", Int(d / 86400))
    }

    static func date(_ unix: Int64) -> String {
        let f = DateFormatter()
        f.dateStyle = .medium
        f.locale = Locale(identifier: Localizer.shared.code)
        return f.string(from: Date(timeIntervalSince1970: Double(unix)))
    }

    static func daysLeft(_ unix: Int64) -> Int {
        Int((Double(unix) - Date().timeIntervalSince1970) / 86400)
    }

    static func delay(_ ms: UInt32?) -> String {
        guard let ms else { return "—" }
        return ms == 0 ? L("nodes.timeout") : "\(ms) ms"
    }

    static func nodeKind(_ k: String) -> String {
        switch k {
        case "Selector", "URLTest", "Fallback", "LoadBalance", "select", "url-test", "fallback", "load-balance": L("kind.group")
        case "Direct", "DIRECT": L("kind.direct")
        case "Reject", "RejectDrop", "REJECT": L("kind.reject")
        case "Shadowsocks", "ss": "Shadowsocks"
        case "ShadowsocksR", "ssr": "SSR"
        case "Vless": "VLESS"
        case "Vmess": "VMess"
        case "AnyTLS": "AnyTLS"
        default: k
        }
    }
}
