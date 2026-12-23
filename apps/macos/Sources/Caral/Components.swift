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

// MARK: - 悬停底色

extension View {
    /// 悬停 / 选中底色。两种颜色各占一层、只改透明度：直接在 `.clear` 和颜色之间插值时，
    /// 中途会混入透明黑，出现「先变暗再变亮」的两段感。
    func hoverFill(_ hovering: Bool, selected: Bool = false, hover: Color = Theme.inset, selection: Color = Theme.inverse, radius: CGFloat = Radius.control) -> some View {
        background {
            let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
            ZStack {
                shape.fill(hover).opacity(hovering && !selected ? 1 : 0)
                shape.fill(selection).opacity(selected ? 1 : 0)
            }
        }
    }
}

// MARK: - 品牌

/// 品牌图片（由 scripts/icon/make-icon.swift 从图标原稿生成，放在 Sources/Caral/Brand/）。
enum Brand {
    /// 打包后的 App：Contents/Resources/Caral_Caral.bundle；开发时由 SwiftPM 的 Bundle.module 提供
    private static let bundle: Bundle = {
        if let url = Bundle.main.url(forResource: "Caral_Caral", withExtension: "bundle"), let b = Bundle(url: url) { return b }
        return Bundle.module
    }()

    static func image(_ name: String) -> NSImage? {
        bundle.url(forResource: name, withExtension: "png", subdirectory: "Brand").flatMap(NSImage.init(contentsOf:))
    }

    static let logo = image("logo")
    static let menubar = image("menubar")
}

/// 品牌标识：与 App 图标相同的紫色圆角方块 + 狞猫侧脸。
struct LogoMark: View {
    var size: CGFloat = ui(28)

    var body: some View {
        Group {
            if let logo = Brand.logo {
                Image(nsImage: logo).resizable().interpolation(.high)
            } else {
                RoundedRectangle(cornerRadius: size * 0.225, style: .continuous).fill(Theme.accent)
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// 菜单栏图标（模板图，自动适配菜单栏深浅色）：已连接为实心剪影，未连接为半透明。
enum MenuBarIcon {
    static func image(connected: Bool) -> NSImage {
        let size = NSSize(width: ui(18), height: ui(18))
        let img = NSImage(size: size, flipped: false) { r in
            Brand.menubar?.draw(in: r, from: .zero, operation: .sourceOver, fraction: connected ? 1 : 0.55)
            return true
        }
        img.isTemplate = true
        img.accessibilityDescription = "Caral"
        return img
    }
}

// MARK: - 卡片

/// 静态卡片：比背景略亮的表面 + 细描边，不靠阴影分层。
struct Card<Content: View>: View {
    var padding: CGFloat = ui(20)
    @ViewBuilder var content: Content

    var body: some View {
        content
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.card, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.card, style: .continuous).strokeBorder(Theme.stroke))
    }
}

/// 可点击卡片：悬停时表面提亮、描边加深；选中时为紫色描边与浅底。
struct CardButtonStyle: ButtonStyle {
    var selected = false
    var radius: CGFloat = Radius.card
    var padding: CGFloat = ui(20)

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
                .overlay(shape.strokeBorder(selected ? Theme.accentLine : (hovering ? Theme.strokeStrong : Theme.stroke), lineWidth: selected ? 1.5 : 1))
                .scaleEffect(configuration.isPressed ? 0.99 : 1)
                .animation(.easeOut(duration: 0.14), value: hovering)
                .animation(.easeOut(duration: 0.1), value: configuration.isPressed)
                .onHover { hovering = $0 }
                .contentShape(shape)
                .pointer()
        }
    }
}

/// Mole 式卡片标题行：图标 + 加宽字距的小标题，右侧可放角标。
struct CardHeader<Trailing: View>: View {
    let icon: IconName
    let title: String
    var tint: Color = Theme.text2
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(spacing: Space.m) {
            Icon(icon, size: IconSize.m).foregroundStyle(tint)
            Text(title)
                .font(Theme.label)
                .tracking(ui(0.6))
                .foregroundStyle(Theme.text2)
                .lineLimit(1)
            Spacer(minLength: ui(8))
            trailing
        }
        .frame(height: ControlHeight.tag)
    }
}

extension CardHeader where Trailing == EmptyView {
    init(icon: IconName, title: String, tint: Color = Theme.text2) {
        self.init(icon: icon, title: title, tint: tint) { EmptyView() }
    }
}

/// 大号数值 + 小单位。
struct BigValue: View {
    let value: String
    var unit: String?
    var size: CGFloat = FontSize.display
    var color: Color = Theme.text

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
            Text(value)
                .font(Theme.number(size))
                .foregroundStyle(color)
                .contentTransition(.numericText())
                .lineLimit(1)
            if let unit {
                Text(unit)
                    .font(.system(size: max(12, size * 0.44), weight: .medium, design: .rounded))
                    .foregroundStyle(Theme.text3)
            }
        }
    }
}

/// 用「·」连接的说明行。
struct MetaLine: View {
    let items: [String]

    var body: some View {
        Text(items.filter { !$0.isEmpty }.joined(separator: "  ·  "))
            .font(.system(size: FontSize.footnote))
            .foregroundStyle(Theme.text2)
            .lineLimit(1)
    }
}

// MARK: - 按钮

/// 主按钮：紫色胶囊。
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
                .font(.system(size: large ? FontSize.callout : FontSize.body, weight: .semibold))
                .foregroundStyle(Theme.onPrimary.opacity(enabled ? 1 : 0.55))
                .padding(.horizontal, large ? Space.xxl : Space.l)
                .frame(height: large ? ControlHeight.large : ControlHeight.regular)
                .background(Theme.primary.opacity(enabled ? 1 : 0.45), in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                .overlay(RoundedRectangle(cornerRadius: Radius.control, style: .continuous).fill(Color.white.opacity(hovering && enabled ? 0.16 : 0)))
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(.easeOut(duration: 0.12), value: hovering)
                .onHover { hovering = $0 }
                .pointer()
        }
    }
}

struct SecondaryButtonStyle: ButtonStyle {
    /// 紧凑尺寸：表格行内的操作按钮
    var compact = false

    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration, compact: compact)
    }

    private struct StyledBody: View {
        let configuration: ButtonStyleConfiguration
        let compact: Bool
        @State private var hovering = false
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            configuration.label
                .font(.system(size: compact ? FontSize.footnote : FontSize.body, weight: .medium))
                .foregroundStyle(enabled ? Theme.text : Theme.text3)
                .padding(.horizontal, compact ? Space.m : Space.l)
                .frame(height: compact ? ControlHeight.small : ControlHeight.regular)
                .background(hovering ? Theme.insetStrong : Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                .scaleEffect(configuration.isPressed ? 0.97 : 1)
                .animation(.easeOut(duration: 0.12), value: hovering)
                .onHover { hovering = $0 }
                .pointer()
        }
    }
}

/// 图标按钮（更多操作、刷新等）：方形，悬停时显示圆角矩形底色。
struct IconButtonStyle: ButtonStyle {
    var size: CGFloat = ControlHeight.small

    func makeBody(configuration: Configuration) -> some View {
        StyledBody(configuration: configuration, size: size)
    }

    private struct StyledBody: View {
        let configuration: ButtonStyleConfiguration
        let size: CGFloat
        @State private var hovering = false

        var body: some View {
            configuration.label
                .foregroundStyle(hovering ? Theme.text : Theme.text2)
                .frame(width: size, height: size)
                .hoverFill(hovering)
                .scaleEffect(configuration.isPressed ? 0.92 : 1)
                .animation(.easeOut(duration: 0.12), value: hovering)
                .onHover { hovering = $0 }
                .contentShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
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
                .font(.system(size: FontSize.body, weight: .medium))
                .foregroundStyle(Theme.accentText)
                .underline(hovering)
                .opacity(configuration.isPressed ? 0.7 : 1)
                .onHover { hovering = $0 }
                .pointer()
        }
    }
}

/// 图标 + 文字（替代 Label，使用自绘图标）。
struct IconLabel: View {
    let icon: IconName
    let text: String
    var size: CGFloat = IconSize.m
    var spacing: CGFloat = ui(6)

    var body: some View {
        HStack(spacing: spacing) {
            Icon(icon, size: size)
            Text(text).lineLimit(1)
        }
    }
}

// MARK: - 分段选择

/// 带滑动指示器的分段控件：选中项为反色实心胶囊。
struct Segmented<T: Hashable>: View {
    struct Item {
        let value: T
        let title: String
        var icon: IconName?
    }

    let items: [Item]
    let selection: T?
    var compact = false
    let onSelect: (T) -> Void
    @Namespace private var ns

    var body: some View {
        HStack(spacing: Space.xxs) {
            ForEach(items, id: \.value) { item in
                SegmentButton(
                    item: item,
                    selected: item.value == selection,
                    compact: compact,
                    ns: ns
                ) { onSelect(item.value) }
            }
        }
        .padding(Space.xs)
        .background(Theme.inset, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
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
                HStack(spacing: Space.s) {
                    if let icon = item.icon { Icon(icon, size: compact ? IconSize.s : IconSize.m) }
                    if !item.title.isEmpty { Text(item.title).lineLimit(1).fixedSize() } // 等分宽度时，较长的文字不被截断（如英文的 System proxy）
                }
                .font(.system(size: compact ? FontSize.footnote : FontSize.body, weight: selected ? .semibold : .medium))
                .foregroundStyle(selected ? Theme.onInverse : (hovering ? Theme.text : Theme.text2))
                .padding(.horizontal, compact ? Space.m : Space.l)
                .frame(maxWidth: compact ? .infinity : nil)
                // 外框高度 = 选中块高度 + 上下各 2（常规 32，紧凑 28）
                .frame(height: (compact ? ControlHeight.small : ControlHeight.regular) - Space.xxs * 2)
                .background {
                    if selected {
                        RoundedRectangle(cornerRadius: Radius.tag, style: .continuous)
                            .fill(Theme.inverse)
                            .matchedGeometryEffect(id: "segment", in: ns)
                    }
                }
                .contentShape(RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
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
        HStack(alignment: .center, spacing: Space.xl) {
            VStack(alignment: .leading, spacing: Space.xs) {
                Text(title).font(Theme.title()).tracking(ui(-0.3)).foregroundStyle(Theme.text)
                Text(subtitle).font(.system(size: FontSize.body)).foregroundStyle(Theme.text2).lineLimit(1)
            }
            Spacer(minLength: ui(12))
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
            .font(.system(size: FontSize.body, weight: .semibold))
            .foregroundStyle(Theme.text2)
    }
}

/// 状态圆点：连接时为带光晕的紫色点。
struct StatusDot: View {
    let on: Bool
    var size: CGFloat = ui(7)

    var body: some View {
        Circle()
            .fill(on ? Theme.accent : Theme.text3)
            .frame(width: size, height: size)
            .shadow(color: on ? Theme.accent.opacity(0.7) : .clear, radius: ui(4))
    }
}

/// 状态胶囊：圆点 + 文字。
struct StatusPill: View {
    let text: String
    let on: Bool

    var body: some View {
        HStack(spacing: Space.m) {
            StatusDot(on: on, size: ui(6))
            Text(text).font(.system(size: FontSize.footnote, weight: .medium))
        }
        .foregroundStyle(on ? Theme.accentText : Theme.text2)
        .padding(.horizontal, Space.l)
        .frame(height: ControlHeight.tag)
        .background(on ? Theme.accentSoft : Theme.inset, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
    }
}

/// 小角标（卡片右上角、协议名等）。
struct Tag: View {
    let text: String
    var tint: Color = Theme.text2
    var background: Color = Theme.inset

    var body: some View {
        Text(text)
            .font(.system(size: FontSize.caption, weight: .medium).monospacedDigit())
            .foregroundStyle(tint)
            .lineLimit(1)
            .padding(.horizontal, Space.m)
            .frame(height: ControlHeight.tag)
            .background(background, in: RoundedRectangle(cornerRadius: Radius.tag, style: .continuous))
    }
}

/// 延迟徽标：按快慢着色。
struct DelayBadge: View {
    let ms: UInt32?
    var body: some View {
        Tag(text: Fmt.delay(ms), tint: Theme.delayColor(ms), background: Theme.delaySoft(ms))
            .font(.system(size: FontSize.caption, weight: .semibold, design: .monospaced))
    }
}

/// 行内延迟条：越慢越长、颜色越暖（Mole 进程列表的占用条样式）。
struct DelayBar: View {
    let ms: UInt32?
    var width: CGFloat = ui(56)

    var body: some View {
        let frac: Double = {
            guard let ms else { return 0 }
            if ms == 0 { return 1 }
            return min(1, max(0.08, Double(ms) / 600))
        }()
        ZStack(alignment: .leading) {
            Capsule().fill(Theme.inset)
            Capsule().fill(Theme.delayFill(ms)).frame(width: width * frac)
        }
        .frame(width: width, height: ui(5))
    }
}

struct UsageBar: View {
    let fraction: Double
    var height: CGFloat = ui(6)

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.inset)
                Capsule()
                    .fill(fraction > 0.9 ? Theme.red : (fraction > 0.75 ? Theme.amber : Theme.accent))
                    .frame(width: max(height, geo.size.width * min(max(fraction, 0), 1)))
            }
        }
        .frame(height: height)
    }
}

/// 迷你曲线：折线 + 渐隐面积。
struct Sparkline: View {
    let values: [Double]
    var color: Color = Theme.accent
    var maxValue: Double?
    var area = true
    var dashed = false

    var body: some View {
        GeometryReader { geo in
            let top = max(maxValue ?? (values.max() ?? 0) * 1.15, 1)
            let line = path(in: geo.size, top: top)
            ZStack {
                if area {
                    closed(line, size: geo.size)
                        .fill(LinearGradient(colors: [color.opacity(0.28), color.opacity(0)], startPoint: .top, endPoint: .bottom))
                }
                line.stroke(color, style: StrokeStyle(lineWidth: ui(1.6), lineCap: .round, lineJoin: .round, dash: dashed ? [ui(3), ui(3)] : []))
            }
        }
    }

    private func closed(_ line: Path, size: CGSize) -> Path {
        var p = line
        guard !p.isEmpty else { return p }
        p.addLine(to: CGPoint(x: size.width, y: size.height))
        p.addLine(to: CGPoint(x: 0, y: size.height))
        p.closeSubpath()
        return p
    }

    private func path(in size: CGSize, top: Double) -> Path {
        var p = Path()
        guard values.count > 1 else { return p }
        let step = size.width / CGFloat(values.count - 1)
        let pts = values.enumerated().map { i, v in
            CGPoint(x: CGFloat(i) * step, y: size.height - 1 - CGFloat(min(v / top, 1)) * (size.height - 2))
        }
        p.move(to: pts[0])
        // 单调平滑：用相邻中点做二次曲线
        for i in 1 ..< pts.count {
            let mid = CGPoint(x: (pts[i - 1].x + pts[i].x) / 2, y: (pts[i - 1].y + pts[i].y) / 2)
            p.addQuadCurve(to: mid, control: pts[i - 1])
        }
        p.addLine(to: pts[pts.count - 1])
        return p
    }
}

/// 选中标记：选中为紫色实心圆 + 对勾，未选中为空心圆。
struct SelectionMark: View {
    let selected: Bool
    var size: CGFloat = IconSize.l

    var body: some View {
        ZStack {
            if selected {
                Circle().fill(Theme.accent)
                Icon(.check, size: size * 0.72, weight: IconWeight.heavy).foregroundStyle(Theme.onAccent)
            } else {
                Circle().strokeBorder(Theme.strokeStrong, lineWidth: ui(1.5))
            }
        }
        .frame(width: size, height: size)
        .animation(.easeOut(duration: 0.15), value: selected)
    }
}

/// 复选框：选中为紫色实心方块 + 对勾。
struct CheckBox: View {
    let checked: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                RoundedRectangle(cornerRadius: Radius.check, style: .continuous)
                    .fill(checked ? Theme.accent : .clear)
                RoundedRectangle(cornerRadius: Radius.check, style: .continuous)
                    .strokeBorder(checked ? .clear : Theme.strokeStrong, lineWidth: ui(1.5))
                if checked {
                    Icon(.check, size: IconSize.s, weight: IconWeight.heavy).foregroundStyle(Theme.onAccent)
                }
            }
            .frame(width: IconSize.l, height: IconSize.l)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .pointer()
        .accessibilityAddTraits(checked ? .isSelected : [])
    }
}

/// 开关行（设置页、菜单栏共用）。
struct ToggleRow: View {
    let icon: IconName
    let title: String
    let hint: String
    @Binding var isOn: Bool

    var body: some View {
        HStack(spacing: Space.l) {
            IconTile(icon: icon)
            VStack(alignment: .leading, spacing: Space.xxs) {
                Text(title).font(.system(size: FontSize.body, weight: .medium)).foregroundStyle(Theme.text)
                Text(hint).font(.system(size: FontSize.footnote)).foregroundStyle(Theme.text3)
            }
            Spacer()
            Toggle(title, isOn: $isOn).labelsHidden().toggleStyle(.switch).tint(Theme.accent).pointer()
        }
        .padding(.horizontal, Space.xl)
        .padding(.vertical, Space.l)
    }
}

/// 设置项左侧的图标底块。
struct IconTile: View {
    let icon: IconName
    var tint: Color = Theme.text2
    var background: Color = Theme.inset
    var size: CGFloat = ControlHeight.regular

    var body: some View {
        Icon(icon, size: IconSize.l)
            .foregroundStyle(tint)
            .frame(width: size, height: size)
            .background(background, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
    }
}

/// 分组列表的分隔线。
struct RowDivider: View {
    /// 默认与设置行的文字对齐：行内边距 + 图标底块 + 间距
    var inset: CGFloat = Space.xl + ControlHeight.regular + Space.l
    var body: some View {
        Rectangle().fill(Theme.stroke).frame(height: 1).padding(.leading, inset)
    }
}

/// 输入框外观（带图标）。
struct FieldBox<Content: View>: View {
    var icon: IconName?
    var height: CGFloat = ControlHeight.regular
    @ViewBuilder var content: Content
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: Space.l) {
            if let icon {
                Icon(icon, size: IconSize.m).foregroundStyle(focused ? Theme.text2 : Theme.text3)
            }
            content.textFieldStyle(.plain).font(.system(size: FontSize.body)).focused($focused)
        }
        .padding(.horizontal, Space.l)
        .frame(height: height)
        .background(Theme.surface, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: Radius.control, style: .continuous)
                .strokeBorder(focused ? Theme.accentLine : Theme.stroke, lineWidth: focused ? 1.5 : 1)
        )
        .animation(.easeOut(duration: 0.15), value: focused)
    }
}

struct EmptyState: View {
    let icon: IconName
    let text: String

    var body: some View {
        VStack(spacing: Space.l) {
            Icon(icon, size: IconSize.xl).foregroundStyle(Theme.text3)
            Text(text).font(.system(size: FontSize.body)).foregroundStyle(Theme.text2)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, Space.huge)
    }
}

// MARK: - 可排序表头

/// 表格的排序状态：按哪一列、升序还是降序。
struct TableSort<Key: Hashable>: Equatable {
    var key: Key
    var ascending: Bool

    /// 按当前方向比较两个值；相等时返回 nil，交给下一个条件或原始顺序决定。
    func order<V: Comparable>(_ a: V, _ b: V) -> Bool? {
        if a == b { return nil }
        return ascending ? a < b : a > b
    }

    /// 字符串按「自然顺序」比较（忽略大小写，数字按数值）。
    func order(_ a: String, _ b: String) -> Bool? {
        let r = a.localizedStandardCompare(b)
        if r == .orderedSame { return nil }
        return ascending ? r == .orderedAscending : r == .orderedDescending
    }
}

extension Array {
    /// 稳定排序：比较结果为 nil（相等）时保持原有顺序。
    func stableSorted(by compare: (Element, Element) -> Bool?) -> [Element] {
        enumerated()
            .sorted { a, b in compare(a.element, b.element) ?? (a.offset < b.offset) }
            .map(\.element)
    }
}

/// 可点击排序的表头单元：点一列按该列排序，再点一次反转方向；当前排序列显示箭头。
struct SortHeaderCell<Key: Hashable>: View {
    let title: String
    let key: Key
    @Binding var sort: TableSort<Key>
    /// 首次点到这一列时的方向：文字默认升序，数量、时间默认降序
    var defaultAscending = true
    var alignment: Alignment = .leading
    @State private var hovering = false

    var body: some View {
        let active = sort.key == key
        Button {
            if active { sort.ascending.toggle() } else { sort = TableSort(key: key, ascending: defaultAscending) }
        } label: {
            HStack(spacing: Space.xs) {
                Text(title).lineLimit(1)
                if active {
                    Icon(sort.ascending ? .arrowUp : .arrowDown, size: IconSize.xs, weight: IconWeight.bold)
                }
            }
            .foregroundStyle(active || hovering ? Theme.text : Theme.text3)
            .frame(maxWidth: .infinity, alignment: alignment)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .pointer()
        .accessibilityAddTraits(active ? .isSelected : [])
    }
}
