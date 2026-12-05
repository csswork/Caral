import AppKit
import SwiftUI

// MARK: - 指针与悬停

extension View {
    /// 可点击元素：悬停时显示手形指针。
    func pointer() -> some View {
        modifier(PointerModifier())
    }
}

private struct PointerModifier: ViewModifier {
    func body(content: Content) -> some View {
        if #available(macOS 15.0, *) {
            content.pointerStyle(.link)
        } else {
            content.onHover { inside in
                if inside { NSCursor.pointingHand.push() } else { NSCursor.pop() }
            }
        }
    }
}

// MARK: - 品牌

/// 狞猫脸图形（与 App 图标同一份几何）：剪影 + 半透明内耳 + 镂空五官。
struct CaracalShape: Shape {
    enum Part { case silhouette, innerEars, cutouts }
    var part: Part = .silhouette

    func path(in rect: CGRect) -> Path {
        switch part {
        case .silhouette: Path(CaracalGeometry.silhouette(in: rect))
        case .innerEars: Path(CaracalGeometry.innerEars(in: rect))
        case .cutouts: Path(CaracalGeometry.cutouts(in: rect))
        }
    }
}

/// 渐变猫脸，五官处透出下层背景。
struct CaracalMark: View {
    var body: some View {
        ZStack {
            CaracalShape().fill(LinearGradient(
                colors: [Color(nsColor: NSColor(hex: 0xB4F7D8)), Color(nsColor: NSColor(hex: 0x4FD1A1)), Color(nsColor: NSColor(hex: 0x1FA97A))],
                startPoint: .top, endPoint: .bottom
            ))
            CaracalShape(part: .innerEars).fill(.black.opacity(0.45)).blendMode(.destinationOut)
            CaracalShape(part: .cutouts).fill(.black).blendMode(.destinationOut)
        }
        .compositingGroup()
    }
}

/// 品牌标识：与 App 图标一致的深色圆角方块 + 狞猫脸。
struct LogoMark: View {
    var size: CGFloat = 28

    var body: some View {
        RoundedRectangle(cornerRadius: size * 0.26, style: .continuous)
            .fill(LinearGradient(
                colors: [Color(nsColor: NSColor(hex: 0x222A35)), Color(nsColor: NSColor(hex: 0x0C0F14))],
                startPoint: .top, endPoint: .bottom
            ))
            .frame(width: size, height: size)
            .overlay(CaracalMark().padding(size * 0.12))
            .overlay(RoundedRectangle(cornerRadius: size * 0.26, style: .continuous).strokeBorder(Color.white.opacity(0.08)))
            .shadow(color: Color(nsColor: NSColor(hex: 0x10B981)).opacity(0.25), radius: size * 0.18, y: size * 0.05)
            .accessibilityHidden(true)
    }
}

/// 菜单栏图标（模板图，自动适配菜单栏深浅色）：已连接为实心猫脸，未连接为半透明。
enum MenuBarIcon {
    static func image(connected: Bool) -> NSImage {
        let size = NSSize(width: 18, height: 18)
        let img = NSImage(size: size, flipped: true) { r in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            ctx.setFillColor(NSColor.black.withAlphaComponent(connected ? 1 : 0.55).cgColor)
            ctx.addPath(CaracalGeometry.silhouette(in: r.insetBy(dx: 0.5, dy: 0.5)))
            ctx.fillPath()
            ctx.setBlendMode(.clear)
            ctx.addPath(CaracalGeometry.cutouts(in: r.insetBy(dx: 0.5, dy: 0.5)))
            ctx.fillPath()
            return true
        }
        img.isTemplate = true
        img.accessibilityDescription = "Caral"
        return img
    }
}

// MARK: - 卡片

/// 静态卡片。
struct Card<Content: View>: View {
    var padding: CGFloat = 20
    @ViewBuilder var content: Content

    var body: some View {
        content
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Theme.radiusLarge, style: .continuous).strokeBorder(Theme.stroke))
            .shadow(color: Theme.shadow, radius: 10, y: 4)
    }
}

/// 可点击卡片：悬停时上浮、描边加深、阴影变大；选中时为强调色描边。
struct CardButtonStyle: ButtonStyle {
    var selected = false
    var radius: CGFloat = Theme.radiusLarge
    var padding: CGFloat = 20

    func makeBody(configuration: Configuration) -> some View {
        CardButtonBody(configuration: configuration, selected: selected, radius: radius, padding: padding)
    }

    private struct CardButtonBody: View {
        let configuration: ButtonStyleConfiguration
        let selected: Bool
        let radius: CGFloat
        let padding: CGFloat
        @State private var hovering = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
            configuration.label
                .padding(padding)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                .background(selected ? Theme.accentSoft : (hovering ? Theme.surfaceHover : Theme.surface), in: shape)
                .overlay(shape.strokeBorder(selected ? Theme.accent.opacity(0.75) : (hovering ? Theme.strokeStrong : Theme.stroke), lineWidth: selected ? 1.5 : 1))
                .shadow(color: Theme.shadow, radius: hovering ? 16 : 8, y: hovering ? 6 : 3)
                .offset(y: hovering && !configuration.isPressed ? -1.5 : 0)
                .scaleEffect(configuration.isPressed ? 0.985 : 1)
                .animation(.easeOut(duration: 0.16), value: hovering)
                .animation(.easeOut(duration: 0.1), value: configuration.isPressed)
                .onHover { hovering = $0 }
                .contentShape(shape)
                .pointer()
        }
    }
}

// MARK: - 按钮

struct PrimaryButtonStyle: ButtonStyle {
    var large = false

    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration, large: large)
    }

    private struct StyledBody: View {
        let configuration: ButtonStyleConfiguration
        let large: Bool
        @State private var hovering = false
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            configuration.label
                .font(.system(size: large ? 14 : 13, weight: .semibold))
                .foregroundStyle(Theme.onPrimary)
                .padding(.horizontal, large ? 24 : 16)
                .frame(height: large ? 44 : 34)
                .background(Theme.primary.opacity(enabled ? (hovering ? 0.86 : 1) : 0.4), in: Capsule())
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(.easeOut(duration: 0.12), value: hovering)
                .onHover { hovering = $0 }
                .pointer()
        }
    }
}

struct SecondaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration)
    }

    private struct StyledBody: View {
        let configuration: ButtonStyleConfiguration
        @State private var hovering = false
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            configuration.label
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(enabled ? Theme.text : Theme.text3)
                .padding(.horizontal, 14)
                .frame(height: 32)
                .background(hovering ? Theme.strokeStrong : Theme.inset, in: Capsule())
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(.easeOut(duration: 0.12), value: hovering)
                .onHover { hovering = $0 }
                .pointer()
        }
    }
}

/// 圆形图标按钮（更多操作、刷新等）。
struct IconButtonStyle: ButtonStyle {
    var size: CGFloat = 32

    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration, size: size)
    }

    private struct StyledBody: View {
        let configuration: ButtonStyleConfiguration
        let size: CGFloat
        @State private var hovering = false

        var body: some View {
            configuration.label
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(hovering ? Theme.text : Theme.text2)
                .frame(width: size, height: size)
                .background(hovering ? Theme.inset : .clear, in: Circle())
                .scaleEffect(configuration.isPressed ? 0.92 : 1)
                .animation(.easeOut(duration: 0.12), value: hovering)
                .onHover { hovering = $0 }
                .pointer()
        }
    }
}

/// 文字链接按钮：悬停时出现下划线。
struct LinkButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration)
    }

    private struct StyledBody: View {
        let configuration: ButtonStyleConfiguration
        @State private var hovering = false

        var body: some View {
            configuration.label
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Theme.accentText)
                .underline(hovering)
                .opacity(configuration.isPressed ? 0.7 : 1)
                .onHover { hovering = $0 }
                .pointer()
        }
    }
}

// MARK: - 分段选择

/// 带滑动指示器的分段控件。
struct Segmented<T: Hashable>: View {
    struct Item {
        let value: T
        let title: String
        var icon: String?
    }

    let items: [Item]
    let selection: T?
    var compact = false
    let onSelect: (T) -> Void
    @Namespace private var ns

    var body: some View {
        HStack(spacing: 2) {
            ForEach(items, id: \.value) { item in
                SegmentButton(
                    item: item,
                    selected: item.value == selection,
                    compact: compact,
                    ns: ns
                ) { onSelect(item.value) }
            }
        }
        .padding(3)
        .background(Theme.inset, in: Capsule())
        .animation(.spring(response: 0.3, dampingFraction: 0.85), value: selection)
    }

    private struct SegmentButton: View {
        let item: Item
        let selected: Bool
        let compact: Bool
        let ns: Namespace.ID
        let action: () -> Void
        @State private var hovering = false

        var body: some View {
            Button(action: action) {
                HStack(spacing: 6) {
                    if let icon = item.icon {
                        Image(systemName: icon).font(.system(size: compact ? 11 : 12, weight: .semibold))
                    }
                    Text(item.title).lineLimit(1)
                }
                .font(.system(size: compact ? 12 : 13, weight: selected ? .semibold : .medium))
                .foregroundStyle(selected ? Theme.text : (hovering ? Theme.text : Theme.text2))
                .padding(.horizontal, compact ? 10 : 16)
                .frame(maxWidth: compact ? .infinity : nil)
                .frame(height: compact ? 26 : 32)
                .background {
                    if selected {
                        Capsule()
                            .fill(Theme.segmentOn)
                            .shadow(color: Theme.shadow, radius: 3, y: 1)
                            .matchedGeometryEffect(id: "segment", in: ns)
                    }
                }
                .contentShape(Capsule())
            }
            .buttonStyle(.plain)
            .onHover { hovering = $0 }
            .pointer()
            .accessibilityAddTraits(selected ? .isSelected : [])
        }
    }
}

// MARK: - 小部件

struct PageHeader<Trailing: View>: View {
    let title: String
    let subtitle: String
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(alignment: .bottom, spacing: 16) {
            VStack(alignment: .leading, spacing: 6) {
                Text(title).font(Theme.title()).foregroundStyle(Theme.text)
                Text(subtitle).font(.system(size: 13)).foregroundStyle(Theme.text2)
            }
            Spacer(minLength: 12)
            trailing
        }
    }
}

extension PageHeader where Trailing == EmptyView {
    init(title: String, subtitle: String) {
        self.init(title: title, subtitle: subtitle) { EmptyView() }
    }
}

struct SectionLabel: View {
    let text: String
    var body: some View {
        Text(text)
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(Theme.text3)
            .textCase(.uppercase)
    }
}

/// 状态胶囊：圆点 + 文字。
struct StatusPill: View {
    let text: String
    let on: Bool

    var body: some View {
        HStack(spacing: 6) {
            Circle().fill(on ? Theme.accent : Theme.text3).frame(width: 7, height: 7)
            Text(text).font(.system(size: 12, weight: .medium))
        }
        .foregroundStyle(on ? Theme.accentText : Theme.text2)
        .padding(.horizontal, 10)
        .frame(height: 24)
        .background(on ? Theme.accentSoft : Theme.inset, in: Capsule())
    }
}

/// 小标签（协议名等）。
struct Tag: View {
    let text: String
    var body: some View {
        Text(text)
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(Theme.text2)
            .padding(.horizontal, 7)
            .frame(height: 20)
            .background(Theme.inset, in: RoundedRectangle(cornerRadius: 6, style: .continuous))
    }
}

/// 延迟徽标：按快慢着色。
struct DelayBadge: View {
    let ms: UInt32?
    var body: some View {
        Text(Fmt.delay(ms))
            .font(.system(size: 11, weight: .semibold, design: .monospaced))
            .foregroundStyle(Theme.delayColor(ms))
            .padding(.horizontal, 7)
            .frame(height: 20)
            .background(Theme.delaySoft(ms), in: RoundedRectangle(cornerRadius: 6, style: .continuous))
    }
}

struct UsageBar: View {
    let fraction: Double

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.inset)
                Capsule()
                    .fill(fraction > 0.9 ? Theme.red : (fraction > 0.75 ? Theme.amber : Theme.accent))
                    .frame(width: max(6, geo.size.width * min(max(fraction, 0), 1)))
            }
        }
        .frame(height: 6)
    }
}

/// 开关行（设置页、菜单栏共用）。
struct ToggleRow: View {
    let icon: String
    let title: String
    let hint: String
    @Binding var isOn: Bool

    var body: some View {
        HStack(spacing: 14) {
            IconTile(icon: icon)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.system(size: 14, weight: .medium)).foregroundStyle(Theme.text)
                Text(hint).font(.system(size: 12)).foregroundStyle(Theme.text3)
            }
            Spacer()
            Toggle(title, isOn: $isOn).labelsHidden().toggleStyle(.switch).tint(Theme.accent).pointer()
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 14)
    }
}

/// 设置项左侧的图标底块。
struct IconTile: View {
    let icon: String
    var tint: Color = Theme.text2
    var background: Color = Theme.inset

    var body: some View {
        Image(systemName: icon)
            .font(.system(size: 14, weight: .semibold))
            .foregroundStyle(tint)
            .frame(width: 32, height: 32)
            .background(background, in: RoundedRectangle(cornerRadius: 9, style: .continuous))
    }
}

/// macOS 原生毛玻璃（侧边栏）。
struct VisualEffect: NSViewRepresentable {
    var material: NSVisualEffectView.Material = .sidebar

    func makeNSView(context: Context) -> NSVisualEffectView {
        let v = NSVisualEffectView()
        v.material = material
        v.blendingMode = .behindWindow
        v.state = .followsWindowActiveState
        return v
    }

    func updateNSView(_ v: NSVisualEffectView, context: Context) {
        v.material = material
    }
}

/// 输入框外观（带图标）。
struct FieldBox<Content: View>: View {
    var icon: String?
    var height: CGFloat = 40
    @ViewBuilder var content: Content
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: 10) {
            if let icon {
                Image(systemName: icon).font(.system(size: 13, weight: .medium)).foregroundStyle(Theme.text3)
            }
            content.textFieldStyle(.plain).font(.system(size: 13)).focused($focused)
        }
        .padding(.horizontal, 14)
        .frame(height: height)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 12, style: .continuous)
                .strokeBorder(focused ? Theme.accent.opacity(0.7) : Theme.stroke, lineWidth: focused ? 1.5 : 1)
        )
        .animation(.easeOut(duration: 0.15), value: focused)
    }
}
