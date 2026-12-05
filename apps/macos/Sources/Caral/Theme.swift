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

/// 设计规范：浅色与深色两套色板（文字对比度均 ≥ 4.5:1），一个强调色，统一圆角与字号。
enum Theme {
    // 背景与表面
    static let bg = Color.adaptive(0xF4F5F7, 0x0E1116)
    static let surface = Color.adaptive(0xFFFFFF, 0x161A21)
    static let surfaceHover = Color.adaptive(0xFBFCFD, 0x1B2029)
    static let inset = Color.adaptive(0xECEEF2, 0x1E232C)
    static let segmentOn = Color.adaptive(0xFFFFFF, 0x2B313C)
    static let stroke = Color.adaptive(0x000000, 0xFFFFFF, lightAlpha: 0.08, darkAlpha: 0.08)
    static let strokeStrong = Color.adaptive(0x000000, 0xFFFFFF, lightAlpha: 0.16, darkAlpha: 0.18)
    static let shadow = Color.adaptive(0x0B1020, 0x000000, lightAlpha: 0.08, darkAlpha: 0.45)

    // 文字
    static let text = Color.adaptive(0x11141B, 0xEEF0F3)
    static let text2 = Color.adaptive(0x4A5261, 0xA6ADB8)
    static let text3 = Color.adaptive(0x636A78, 0x8A929F)

    // 强调色：fill 用于填充（开关、进度、图标底），text 用于文字（满足对比度）
    static let accent = Color.adaptive(0x12B886, 0x4FD1A1)
    static let accentText = Color.adaptive(0x0A7E5C, 0x4FD1A1)
    static let accentSoft = Color.adaptive(0x12B886, 0x4FD1A1, lightAlpha: 0.12, darkAlpha: 0.13)
    static let amber = Color.adaptive(0xA65F00, 0xF0B45A)
    static let amberSoft = Color.adaptive(0xF59E0B, 0xF0B45A, lightAlpha: 0.14, darkAlpha: 0.14)
    static let red = Color.adaptive(0xC53030, 0xF07A6A)
    static let redSoft = Color.adaptive(0xE53E3E, 0xF07A6A, lightAlpha: 0.12, darkAlpha: 0.14)

    // 主按钮：浅色下为深色按钮，深色下为浅色按钮
    static let primary = Color.adaptive(0x11141B, 0xF4F5F7)
    static let onPrimary = Color.adaptive(0xFFFFFF, 0x11141B)

    static let radius: CGFloat = 14
    static let radiusLarge: CGFloat = 20

    static func title(_ size: CGFloat = 30) -> Font { .system(size: size, weight: .semibold, design: .serif) }
    static let mono = Font.system(size: 12, weight: .medium, design: .monospaced)

    static func delayColor(_ ms: UInt32?) -> Color {
        guard let ms else { return text3 }
        if ms == 0 { return red }
        if ms < 150 { return accentText }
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
