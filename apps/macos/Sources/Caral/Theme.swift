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

/// 设计规范：夜紫 + 奶油。浅色与深色两套色板（正文对比度 ≥ 4.5:1）。
/// 薰衣草紫只用于「连接 / 选中 / 主操作」；延迟等状态用薄荷 / 蜜桃 / 玫瑰三色；卡片低对比、细描边、几乎无阴影。
enum Theme {
    // 背景与表面（带一点紫调的墨色 / 奶油白）
    static let bg = Color.adaptive(0xF6F5FA, 0x121118)
    static let sidebar = Color.adaptive(0xECEAF4, 0x0D0C12)
    static let surface = Color.adaptive(0xFFFFFF, 0x1A1922)
    static let surfaceHover = Color.adaptive(0xFBFAFE, 0x201F29)
    static let inset = Color.adaptive(0xEFEDF6, 0x262530)
    static let insetStrong = Color.adaptive(0xE4E1EF, 0x302F3B)
    static let stroke = Color.adaptive(0x1A1630, 0xFFFFFF, lightAlpha: 0.08, darkAlpha: 0.07)
    static let strokeStrong = Color.adaptive(0x1A1630, 0xFFFFFF, lightAlpha: 0.16, darkAlpha: 0.14)
    static let shadow = Color.adaptive(0x1A1630, 0x000000, lightAlpha: 0.06, darkAlpha: 0.4)

    // 文字
    static let text = Color.adaptive(0x17151F, 0xF3F1FA)
    static let text2 = Color.adaptive(0x524E62, 0xADA9BC)
    static let text3 = Color.adaptive(0x6B677A, 0x8C889C)

    // 薰衣草紫：accent 用于填充，accentText 用于文字，onAccent 为紫色填充上的文字 / 图标
    static let accent = Color.adaptive(0x7B6CF0, 0xA99BFF)
    static let accentText = Color.adaptive(0x5848D4, 0xBDB2FF)
    static let accentSoft = Color.adaptive(0x7B6CF0, 0xA99BFF, lightAlpha: 0.12, darkAlpha: 0.14)
    static let accentLine = Color.adaptive(0x6D5CE8, 0xA99BFF, lightAlpha: 0.5, darkAlpha: 0.5)
    static let accentTop = Color.adaptive(0x9D90FF, 0xCFC7FF)
    static let brand = Color(nsColor: NSColor(hex: 0xA99BFF))
    static let onAccent = Color.adaptive(0xFFFFFF, 0x17132B)

    // 状态色：薄荷（快 / 正常）、蜜桃（一般 / 上传）、玫瑰（慢 / 错误）
    static let mint = Color.adaptive(0x12775A, 0x6EE7B7)
    static let mintFill = Color.adaptive(0x2DBE8A, 0x6EE7B7)
    static let mintSoft = Color.adaptive(0x2DBE8A, 0x6EE7B7, lightAlpha: 0.13, darkAlpha: 0.12)
    static let amber = Color.adaptive(0xA8531A, 0xFFB38A)
    static let amberSoft = Color.adaptive(0xF08A4B, 0xFFB38A, lightAlpha: 0.14, darkAlpha: 0.12)
    /// 曲线、图例等需要更鲜明的琥珀色
    static let amberFill = Color.adaptive(0xF08A4B, 0xFFB38A)
    static let red = Color.adaptive(0xC0344C, 0xFF8597)
    static let redSoft = Color.adaptive(0xE5486A, 0xFF8597, lightAlpha: 0.12, darkAlpha: 0.13)
    static let blue = Color.adaptive(0x2F6FD6, 0x7CB7FF)

    // 主按钮：浅色下深紫底白字，深色下浅紫底深字
    static let primary = Color.adaptive(0x6D5CE8, 0xB4A8FF)
    static let onPrimary = onAccent
    // 反色块：选中的导航项、分段指示器
    static let inverse = Color.adaptive(0x1C1A26, 0xF3F1FA)
    static let onInverse = Color.adaptive(0xF8F7FC, 0x15131C)

    static func title(_ size: CGFloat = FontSize.title) -> Font { .system(size: size, weight: .semibold) }
    static var mono: Font { .system(size: FontSize.footnote, weight: .medium, design: .monospaced) }
    /// 大号数值（Mole 式：大数字 + 小单位）
    static func number(_ size: CGFloat = FontSize.display) -> Font { .system(size: size, weight: .semibold, design: .rounded).monospacedDigit() }
    /// 卡片标题：小号、加宽字距
    static var label: Font { .system(size: FontSize.footnote, weight: .semibold) }

    static func delayColor(_ ms: UInt32?) -> Color {
        guard let ms else { return text3 }
        if ms == 0 { return red }
        if ms < 150 { return mint }
        if ms < 300 { return amber }
        return red
    }

    /// 延迟指示条 / 延迟条的填充色
    static func delayFill(_ ms: UInt32?) -> Color {
        guard let ms else { return strokeStrong }
        if ms == 0 { return red }
        if ms < 150 { return mintFill }
        if ms < 300 { return amber }
        return red
    }

    static func delaySoft(_ ms: UInt32?) -> Color {
        guard let ms else { return inset }
        if ms == 0 { return redSoft }
        if ms < 150 { return mintSoft }
        if ms < 300 { return amberSoft }
        return redSoft
    }
}

// MARK: - 界面缩放

/// 全局界面大小：所有尺寸（间距、字号、图标、控件、圆角……）都经 `ui()` 乘以这个比例，整体等比放大缩小。
/// 设置页与 ⌘+ / ⌘− / ⌘0 修改；主窗口与菜单栏面板读取 `factor` 并以它为 id 整体重建，保证全部尺寸刷新。
@Observable
final class UIScale {
    static let shared = UIScale()
    /// 可调范围：滑块无级调节（精确到 1%），快捷键以 10% 为一格
    static let range: ClosedRange<CGFloat> = 0.85 ... 1.4
    private static let key = "ui.scale"

    var factor: CGFloat {
        didSet { UserDefaults.standard.set(Double(factor), forKey: Self.key) }
    }

    private init() {
        let saved = CGFloat(UserDefaults.standard.double(forKey: Self.key))
        factor = saved > 0 ? Self.clamp(saved) : 1
    }

    var canGrow: Bool { factor < Self.range.upperBound }
    var canShrink: Bool { factor > Self.range.lowerBound }

    /// 限制在范围内，并对齐到 1%，避免浮点误差
    static func clamp(_ v: CGFloat) -> CGFloat {
        (min(max(v, range.lowerBound), range.upperBound) * 100).rounded() / 100
    }

    /// 快捷键：跳到上 / 下一个 10% 整数档（如 85% → 90% → 100%）
    func step(_ delta: Int) {
        let tenth = factor * 10
        let next = delta > 0 ? ((tenth + 0.001).rounded(.down) + 1) / 10 : ((tenth - 0.001).rounded(.up) - 1) / 10
        factor = Self.clamp(next)
    }

    func reset() { factor = 1 }
}

/// 设计尺寸 → 实际尺寸（乘以全局界面比例）。界面代码里的所有尺寸都应经过它。
func ui(_ v: CGFloat) -> CGFloat { v * UIScale.shared.factor }

// MARK: - 设计规范（尺寸）

/// 所有尺寸只从这里取值，界面代码里不写数字（插图、图表等示意内容除外）。基于 4pt 网格。
/// 这里的值是 100% 时的设计尺寸，实际取值会乘以全局界面比例（见 UIScale）。

/// 间距：外边距、内边距、元素间隔
enum Space {
    static var xxs: CGFloat { ui(2) }
    static var xs: CGFloat { ui(4) }
    static var s: CGFloat { ui(6) }
    static var m: CGFloat { ui(8) }
    static var l: CGFloat { ui(12) }
    static var xl: CGFloat { ui(16) }
    static var xxl: CGFloat { ui(24) }
    static var xxxl: CGFloat { ui(32) }
    static var huge: CGFloat { ui(48) }
}

/// 圆角：控件统一用圆角矩形；全圆角只用于进度条、状态色条、圆点等条状元素
enum Radius {
    /// 标签、角标、分段控件的选中块（嵌在 8pt 圆角里，内缩 2pt）
    static var tag: CGFloat { ui(6) }
    /// 按钮、输入框、菜单、分段控件、图标按钮、列表行的悬停底色
    static var control: CGFloat { ui(8) }
    /// 卡片、面板、表格
    static var card: CGFloat { ui(14) }
    /// 复选框（16pt 方块）
    static var check: CGFloat { ui(4) }
}

/// 字号
enum FontSize {
    /// 角标、表头、极小说明
    static var caption: CGFloat { ui(11) }
    /// 辅助说明、次要信息
    static var footnote: CGFloat { ui(12) }
    /// 正文、控件、列表行
    static var body: CGFloat { ui(13) }
    /// 卡片标题、强调行
    static var callout: CGFloat { ui(15) }
    /// 卡片里的大名称（如当前节点）
    static var title3: CGFloat { ui(20) }
    /// 页面标题
    static var title: CGFloat { ui(26) }
    /// 欢迎页大标题
    static var hero: CGFloat { ui(32) }
    /// 大号数值
    static var display: CGFloat { ui(30) }
    static var displaySmall: CGFloat { ui(24) }
}

/// 图标设计尺寸（Icon 内部会再统一放大 15%）
enum IconSize {
    /// 文字内的箭头、分隔符
    static var xs: CGFloat { ui(10) }
    /// 与正文、角标并排
    static var s: CGFloat { ui(12) }
    /// 按钮、控件、列表行
    static var m: CGFloat { ui(14) }
    /// 导航、卡片标题、图标底块
    static var l: CGFloat { ui(16) }
    /// 空状态
    static var xl: CGFloat { ui(24) }
    /// 连接按钮
    static var hero: CGFloat { ui(38) }
}

/// 图标线宽（设计稿 24 网格下的数值，Icon 内部会统一加粗）
enum IconWeight {
    static let regular: CGFloat = 1.5
    /// 小尺寸图标、选中的导航项、按钮里的图标
    static let bold: CGFloat = 1.8
    /// 实心圆里的对勾
    static let heavy: CGFloat = 2.4
}

/// 控件高度
enum ControlHeight {
    /// 标签、角标
    static var tag: CGFloat { ui(20) }
    /// 小按钮、图标按钮、紧凑分段控件
    static var small: CGFloat { ui(28) }
    /// 常规按钮、输入框、分段控件
    static var regular: CGFloat { ui(32) }
    /// 大按钮、大输入框
    static var large: CGFloat { ui(40) }
}

/// 列表行高
enum RowHeight {
    /// 表头、导航项、紧凑行
    static var compact: CGFloat { ui(36) }
    /// 单行内容
    static var single: CGFloat { ui(40) }
    /// 两行内容
    static var double: CGFloat { ui(52) }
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

    /// 时钟格式时长：12:05、3:04:08（小时可以超过 24）
    static func clock(_ s: UInt64) -> String {
        let h = s / 3600, m = (s % 3600) / 60, sec = s % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, sec) : String(format: "%d:%02d", m, sec)
    }

    static func uptime(_ s: UInt64) -> String {
        let h = s / 3600, m = (s % 3600) / 60
        if h > 0 { return L("time.hours_minutes", h, m) }
        if m > 0 { return L("time.minutes", m) }
        return L("time.under_minute")
    }

    /// 紧凑时长：8s、3m 12s、1h 5m（连接记录里活动连接的持续时间）
    static func shortDuration(_ secs: Int64) -> String {
        if secs < 60 { return "\(secs)s" }
        if secs < 3600 { return "\(secs / 60)m \(secs % 60)s" }
        return "\(secs / 3600)h \((secs % 3600) / 60)m"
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
