import SwiftUI

extension Color {
    /// 随亮/暗外观自动切换的颜色。
    static func adaptive(_ light: UInt32, _ dark: UInt32, lightAlpha: CGFloat = 1, darkAlpha: CGFloat = 1) -> Color {
        Color(uiColor: UIColor { $0.userInterfaceStyle == .dark ? UIColor(hex: dark, alpha: darkAlpha) : UIColor(hex: light, alpha: lightAlpha) })
    }
}

extension UIColor {
    convenience init(hex: UInt32, alpha: CGFloat = 1) {
        self.init(red: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255, blue: CGFloat(hex & 0xff) / 255, alpha: alpha)
    }
}

/// 夜紫 + 奶油，色值与 macOS 版 Theme.swift 相同。字体用系统文字样式，跟随系统的字号设置。
enum Theme {
    static let bg = Color.adaptive(0xF6F5FA, 0x121118)
    static let surface = Color.adaptive(0xFFFFFF, 0x1A1922)
    static let inset = Color.adaptive(0xEFEDF6, 0x262530)
    static let stroke = Color.adaptive(0x1A1630, 0xFFFFFF, lightAlpha: 0.08, darkAlpha: 0.07)
    static let strokeStrong = Color.adaptive(0x1A1630, 0xFFFFFF, lightAlpha: 0.16, darkAlpha: 0.14)

    static let text = Color.adaptive(0x17151F, 0xF3F1FA)
    static let text2 = Color.adaptive(0x524E62, 0xADA9BC)
    static let text3 = Color.adaptive(0x6B677A, 0x8C889C)

    static let accent = Color.adaptive(0x7B6CF0, 0xA99BFF)
    static let accentText = Color.adaptive(0x5848D4, 0xBDB2FF)
    static let accentSoft = Color.adaptive(0x7B6CF0, 0xA99BFF, lightAlpha: 0.12, darkAlpha: 0.14)
    static let accentLine = Color.adaptive(0x6D5CE8, 0xA99BFF, lightAlpha: 0.5, darkAlpha: 0.5)
    static let accentTop = Color.adaptive(0x9D90FF, 0xCFC7FF)
    static let onAccent = Color.adaptive(0xFFFFFF, 0x17132B)
    static let primary = Color.adaptive(0x6D5CE8, 0xB4A8FF)

    static let mint = Color.adaptive(0x12775A, 0x6EE7B7)
    static let mintSoft = Color.adaptive(0x2DBE8A, 0x6EE7B7, lightAlpha: 0.13, darkAlpha: 0.12)
    static let amber = Color.adaptive(0xA8531A, 0xFFB38A)
    static let amberFill = Color.adaptive(0xF08A4B, 0xFFB38A)
    static let red = Color.adaptive(0xC0344C, 0xFF8597)
    static let redSoft = Color.adaptive(0xE5486A, 0xFF8597, lightAlpha: 0.12, darkAlpha: 0.13)
    static let blue = Color.adaptive(0x2F6FD6, 0x7CB7FF)

    static func delay(_ ms: UInt32?) -> Color {
        guard let ms else { return text3 }
        if ms == 0 { return red }
        return ms < 150 ? mint : ms < 300 ? amber : red
    }
}

/// 间距（4pt 网格）
enum Space {
    static let xs: CGFloat = 4
    static let s: CGFloat = 6
    static let m: CGFloat = 8
    static let l: CGFloat = 12
    static let xl: CGFloat = 16
    static let xxl: CGFloat = 24
}

enum Radius {
    static let control: CGFloat = 10
    static let card: CGFloat = 18
}

enum AppearancePref: String, CaseIterable {
    case system, light, dark
    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }

    @MainActor var title: String { L(self == .system ? "settings.follow_system" : "settings.\(rawValue)") }
}

/// 数值格式，与 macOS 版一致。
@MainActor
enum Fmt {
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

    static func bytes(_ b: UInt64) -> String { let p = bytesParts(b); return "\(p.0) \(p.1)" }

    /// 12:05、3:04:08
    static func clock(_ s: UInt64) -> String {
        let h = s / 3600, m = (s % 3600) / 60, sec = s % 60
        return h > 0 ? String(format: "%llu:%02llu:%02llu", h, m, sec) : String(format: "%02llu:%02llu", m, sec)
    }

    static func relative(_ unix: Int64) -> String {
        let d = Date().timeIntervalSince1970 - Double(unix)
        if d < 60 { return L("time.just_now") }
        if d < 3600 { return L("time.minutes_ago", Int(d / 60)) }
        if d < 86400 { return L("time.hours_ago", Int(d / 3600)) }
        return L("time.days_ago", Int(d / 86400))
    }

    static func date(_ unix: Int64) -> String {
        Date(timeIntervalSince1970: Double(unix)).formatted(.dateTime.year().month().day().locale(Locale(identifier: Localizer.shared.code)))
    }

    static func daysLeft(_ unix: Int64) -> Int { Int((Double(unix) - Date().timeIntervalSince1970) / 86400) }

    static func delay(_ ms: UInt32?) -> String {
        guard let ms else { return "—" }
        return ms == 0 ? L("nodes.timeout") : "\(ms) ms"
    }

    static func nodeKind(_ k: String) -> String {
        switch k.lowercased() {
        case "selector", "urltest", "loadbalance", "select", "url-test", "fallback", "load-balance": L("kind.group")
        case "direct": L("kind.direct")
        case "reject", "rejectdrop": L("kind.reject")
        case "shadowsocks", "ss": "Shadowsocks"
        case "shadowsocksr", "ssr": "SSR"
        case "vless": "VLESS"
        case "vmess": "VMess"
        case "trojan": "Trojan"
        case "hysteria2": "Hysteria2"
        case "anytls": "AnyTLS"
        case "tuic": "TUIC"
        default: k
        }
    }
}
