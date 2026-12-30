import SwiftUI

// MARK: - 图标

/// 界面图标：24×24 网格、1.5 描边、圆头圆角（与 Central Icons 的 round-outlined 风格一致）。
/// 每个图标由若干段 SVG path 数据组成，可直接替换为从 Central Icons 导出的 path。
enum IconName: String, CaseIterable {
    case power, globe, layers, sliders
    case arrowDown, arrowUp, arrowRight, split
    case monitor, route, chip
    case chevronRight, check, checkCircle, circle
    case gauge, search, link, clipboard, refresh, more
    case server, clock, sync, drive, download, info, close
    case terminal, folder, hash, wifi, bolt
    case shield, shieldCheck, key, trash, lock
    case menubar, window, sun, moon, contrast, plus, activity, signal
    case listRows, grid, filter, sparkles, eye, eyeOff
    case send, file, image
}

private struct IconPart {
    let d: String
    var fill = false
}

private func circle(_ cx: Double, _ cy: Double, _ r: Double, fill: Bool = false) -> IconPart {
    IconPart(d: "M\(cx - r) \(cy)a\(r) \(r) 0 1 0 \(r * 2) 0a\(r) \(r) 0 1 0 \(-r * 2) 0z", fill: fill)
}

private func rrect(_ x: Double, _ y: Double, _ w: Double, _ h: Double, _ r: Double) -> IconPart {
    IconPart(d: "M\(x + r) \(y)h\(w - 2 * r)a\(r) \(r) 0 0 1 \(r) \(r)v\(h - 2 * r)a\(r) \(r) 0 0 1 \(-r) \(r)h\(-(w - 2 * r))a\(r) \(r) 0 0 1 \(-r) \(-r)v\(-(h - 2 * r))a\(r) \(r) 0 0 1 \(r) \(-r)z")
}

private extension IconPart {
    init(_ d: String) { self.d = d }
}

private enum IconCatalog {
    static func parts(_ name: IconName) -> [IconPart] {
        switch name {
        case .power:
            [IconPart("M12 3.5V12"), IconPart("M6.41 8A7.5 7.5 0 1 0 17.59 8")]
        case .globe:
            [circle(12, 12, 8.75), IconPart("M3.5 12h17"),
             IconPart("M12 3.25c2.4 2.4 3.6 5.3 3.6 8.75s-1.2 6.35-3.6 8.75c-2.4-2.4-3.6-5.3-3.6-8.75S9.6 5.65 12 3.25z")]
        case .layers:
            [IconPart("M12 3.75 3.75 8 12 12.25 20.25 8z"), IconPart("M3.75 12 12 16.25 20.25 12"), IconPart("M3.75 16 12 20.25 20.25 16")]
        case .sliders:
            [IconPart("M4 7.5h8.5"), IconPart("M18.5 7.5H20"), circle(15.5, 7.5, 2.25),
             IconPart("M4 16.5h1.5"), IconPart("M11.5 16.5H20"), circle(8.5, 16.5, 2.25)]
        case .arrowDown:
            [IconPart("M12 4.5v15"), IconPart("M6.5 14 12 19.5 17.5 14")]
        case .arrowUp:
            [IconPart("M12 19.5v-15"), IconPart("M6.5 10 12 4.5 17.5 10")]
        case .arrowRight:
            [IconPart("M4.5 12h15"), IconPart("M14 6.5 19.5 12 14 17.5")]
        case .split:
            [IconPart("M12 20.5V13L6.5 7.5"), IconPart("M12 13l5.5-5.5"), IconPart("M6.5 11.5v-4h4"), IconPart("M17.5 11.5v-4h-4")]
        case .monitor:
            [rrect(3, 4.5, 18, 12, 2.5), IconPart("M9 20h6"), IconPart("M12 16.5V20")]
        case .route:
            [circle(6, 6, 2.25), circle(18, 6, 2.25), circle(12, 18, 2.25),
             IconPart("M8.25 6h7.5"), IconPart("M7 8l4 8"), IconPart("M17 8l-4 8")]
        case .chip:
            [rrect(6, 6, 12, 12, 2.5), rrect(9.5, 9.5, 5, 5, 1),
             IconPart("M10 3v3M14 3v3M10 18v3M14 18v3M3 10h3M3 14h3M18 10h3M18 14h3")]
        case .chevronRight:
            [IconPart("M9.5 6l6 6-6 6")]
        case .check:
            [IconPart("M5.5 12.5l4 4 9-9")]
        case .checkCircle:
            [circle(12, 12, 8.75), IconPart("M8.5 12.25l2.4 2.4 4.6-4.9")]
        case .circle:
            [circle(12, 12, 8.75)]
        case .gauge:
            [IconPart("M4.5 17.5A8.5 8.5 0 1 1 19.5 17.5"), IconPart("M12 13.5l3.75-3.75"), circle(12, 13.5, 1.4, fill: true)]
        case .search:
            [circle(10.75, 10.75, 6.5), IconPart("M15.5 15.5 20 20")]
        case .link:
            [IconPart("M10 13.5a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1"),
             IconPart("M14 10.5a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1")]
        case .clipboard:
            [IconPart("M9 4.75H7.5a2 2 0 0 0-2 2v12.5a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V6.75a2 2 0 0 0-2-2H15"), rrect(9, 3, 6, 3.5, 1.25)]
        case .refresh:
            [IconPart("M19.5 12A7.5 7.5 0 1 1 17.3 6.7"), IconPart("M18 3v4h-4")]
        case .more:
            [circle(6, 12, 1.5, fill: true), circle(12, 12, 1.5, fill: true), circle(18, 12, 1.5, fill: true)]
        case .server:
            [rrect(3.5, 4, 17, 6.5, 2), rrect(3.5, 13.5, 17, 6.5, 2), circle(7.5, 7.25, 1, fill: true), circle(7.5, 16.75, 1, fill: true)]
        case .clock:
            [circle(12, 12, 8.75), IconPart("M12 7.5V12l3 2")]
        case .sync:
            [IconPart("M4.6 10.8A7.5 7.5 0 0 1 17.9 7.4"), IconPart("M18.25 3.5v4h-4"),
             IconPart("M19.4 13.2A7.5 7.5 0 0 1 6.1 16.6"), IconPart("M5.75 20.5v-4h4")]
        case .drive:
            [IconPart("M3.75 13.5l2.4-6.6A2 2 0 0 1 8.03 5.5h7.94a2 2 0 0 1 1.88 1.4l2.4 6.6"), rrect(3.5, 13.5, 17, 6, 2), circle(16.5, 16.5, 1, fill: true)]
        case .download:
            [IconPart("M12 4v11"), IconPart("M7.5 10.5 12 15l4.5-4.5"), IconPart("M4.5 15.5V18a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-2.5")]
        case .info:
            [circle(12, 12, 8.75), IconPart("M12 11v5"), circle(12, 7.9, 1.1, fill: true)]
        case .close:
            [IconPart("M6.5 6.5l11 11"), IconPart("M17.5 6.5l-11 11")]
        case .terminal:
            [rrect(3, 4.5, 18, 15, 2.5), IconPart("M7.5 9.5 10 12l-2.5 2.5"), IconPart("M12.5 15h4")]
        case .folder:
            [IconPart("M3.5 7.5a2 2 0 0 1 2-2h3.55a2 2 0 0 1 1.45.62l1.25 1.38h6.75a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z")]
        case .hash:
            [IconPart("M10 4 8 20"), IconPart("M16 4l-2 16"), IconPart("M4.5 9h15.5"), IconPart("M4 15h15.5")]
        case .wifi:
            [IconPart("M3 9.5a12.7 12.7 0 0 1 18 0"), IconPart("M6 12.75a8.5 8.5 0 0 1 12 0"),
             IconPart("M9 15.9a4.25 4.25 0 0 1 6 0"), circle(12, 19, 1.2, fill: true)]
        case .bolt:
            [IconPart("M13 3 5 13.5h6.5L11 21l8-10.5h-6.5z")]
        case .shield:
            [IconPart("M12 3.5 5 6.25v5.25c0 4.3 2.9 7.6 7 9 4.1-1.4 7-4.7 7-9V6.25z")]
        case .shieldCheck:
            [IconPart("M12 3.5 5 6.25v5.25c0 4.3 2.9 7.6 7 9 4.1-1.4 7-4.7 7-9V6.25z"), IconPart("M9 12.1l2.1 2.1L15 10.3")]
        case .key:
            [circle(8, 15.5, 4), IconPart("M10.85 12.65 19 4.5"), IconPart("M16 7.5l2.5 2.5"), IconPart("M13.75 9.75l1.75 1.75")]
        case .trash:
            [IconPart("M4.5 7h15"), IconPart("M9.5 7V5.25c0-.97.78-1.75 1.75-1.75h1.5c.97 0 1.75.78 1.75 1.75V7"),
             IconPart("M6.5 7l.8 11.15A2 2 0 0 0 9.3 20h5.4a2 2 0 0 0 2-1.85L17.5 7"), IconPart("M10 11v5"), IconPart("M14 11v5")]
        case .eye:
            [IconPart("M2.75 12S6 5.75 12 5.75 21.25 12 21.25 12 18 18.25 12 18.25 2.75 12 2.75 12z"), circle(12, 12, 3)]
        case .eyeOff:
            [IconPart("M9.9 6.05A9.6 9.6 0 0 1 12 5.75c6 0 9.25 6.25 9.25 6.25a16 16 0 0 1-2.6 3.35"),
             IconPart("M14.1 14.2A3 3 0 0 1 9.8 9.9"),
             IconPart("M6.6 7.6C4.15 9.3 2.75 12 2.75 12S6 18.25 12 18.25c1.95 0 3.6-.65 4.95-1.55"),
             IconPart("M3.5 3.5l17 17")]
        case .lock:
            [IconPart("M7.5 10.5V8a4.5 4.5 0 0 1 9 0v2.5"), rrect(4.5, 10.5, 15, 10, 2.5), IconPart("M12 14.5v2")]
        case .menubar:
            [rrect(3, 4.5, 18, 15, 2.5), IconPart("M3 8.5h18"), rrect(13, 11, 5, 5, 1.25)]
        case .window:
            [rrect(3, 4.5, 18, 15, 2.5), IconPart("M3 8.75h18"), circle(6, 6.6, 0.8, fill: true), circle(8.5, 6.6, 0.8, fill: true)]
        case .sun:
            [circle(12, 12, 3.75), IconPart("M12 3v1.75M12 19.25V21M3 12h1.75M19.25 12H21M5.64 5.64l1.24 1.24M17.12 17.12l1.24 1.24M5.64 18.36l1.24-1.24M17.12 6.88l1.24-1.24")]
        case .moon:
            [IconPart("M19.5 14.6A8 8 0 0 1 9.4 4.5a8 8 0 1 0 10.1 10.1z")]
        case .contrast:
            [circle(12, 12, 8.75), IconPart(d: "M12 3.25a8.75 8.75 0 0 1 0 17.5z", fill: true)]
        case .send:
            [IconPart("M20.25 3.75 10.5 13.5"), IconPart("M20.25 3.75 14.25 20.25 10.5 13.5 3.75 9.75z")]
        case .file:
            [IconPart("M13.5 3.5H7.5a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V8.5z"), IconPart("M13.5 3.5v5h5")]
        case .image:
            [rrect(3.5, 4.5, 17, 15, 2.5), circle(8.75, 9.5, 1.5), IconPart("M4 17l4.5-4 3.5 3 3-2.5 5 4")]
        case .plus:
            [IconPart("M12 5v14"), IconPart("M5 12h14")]
        case .activity:
            [IconPart("M3.5 12h3.25l2.5-6 5.5 12 2.5-6h3.25")]
        case .listRows:
            [circle(5, 6.5, 1.25, fill: true), circle(5, 12, 1.25, fill: true), circle(5, 17.5, 1.25, fill: true),
             IconPart("M9 6.5h11M9 12h11M9 17.5h11")]
        case .grid:
            [rrect(4, 4, 7, 7, 2), rrect(13, 4, 7, 7, 2), rrect(4, 13, 7, 7, 2), rrect(13, 13, 7, 7, 2)]
        case .sparkles:
            [IconPart("M11 4.5l1.55 4.45 4.45 1.55-4.45 1.55L11 16.5l-1.55-4.45L5 10.5l4.45-1.55z"),
             IconPart("M17.5 14.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z")]
        case .filter:
            [IconPart("M4.5 5.5a1 1 0 0 1 .8-1.6h13.4a1 1 0 0 1 .8 1.6L14 12.5v5.2a1 1 0 0 1-.55.9l-2.5 1.25A.6.6 0 0 1 10 19.3v-6.8z")]
        case .signal:
            [IconPart("M5 19v-3"), IconPart("M10 19v-6.5"), IconPart("M15 19V9"), IconPart("M20 19V5")]
        }
    }

    /// 解析一次后缓存。
    @MainActor static var cache: [IconName: [(path: Path, fill: Bool)]] = [:]

    @MainActor static func paths(_ name: IconName) -> [(path: Path, fill: Bool)] {
        if let c = cache[name] { return c }
        let r = parts(name).map { (Path(SVGPath.parse($0.d)), $0.fill) }
        cache[name] = r
        return r
    }
}

/// 矢量图标，颜色取自 foregroundStyle。
struct Icon: View {
    /// 全局视觉比例：调用处写的是设计尺寸，实际统一放大、加粗，避免图标显得细小
    static let sizeScale: CGFloat = 1.15
    static let weightScale: CGFloat = 1.3

    let name: IconName
    var size: CGFloat = 16
    var weight: CGFloat = IconWeight.regular

    init(_ name: IconName, size: CGFloat = IconSize.l, weight: CGFloat = IconWeight.regular) {
        self.name = name
        self.size = size
        self.weight = weight
    }

    var body: some View {
        let parts = IconCatalog.paths(name)
        Canvas { ctx, sz in
            let s = sz.width / 24
            let t = CGAffineTransform(scaleX: s, y: s)
            for p in parts {
                let path = p.path.applying(t)
                if p.fill {
                    ctx.fill(path, with: .foreground)
                } else {
                    ctx.stroke(path, with: .foreground, style: StrokeStyle(lineWidth: weight * Self.weightScale * s, lineCap: .round, lineJoin: .round))
                }
            }
        }
        .frame(width: size * Self.sizeScale, height: size * Self.sizeScale)
        .accessibilityHidden(true)
    }
}

// MARK: - SVG path 解析

/// 支持 M L H V C S Q T A Z（含相对坐标）的最小 SVG path 解析器。
enum SVGPath {
    static func parse(_ d: String) -> CGPath {
        var s = Tokens(Array(d.utf8))
        let p = CGMutablePath()
        var cmd: UInt8 = 0
        var cur = CGPoint.zero, start = CGPoint.zero
        var lastCubic: CGPoint?, lastQuad: CGPoint?

        while true {
            s.skip()
            guard !s.done else { break }
            if s.isCommand {
                cmd = s.take()
            } else if cmd == 0 || cmd == UInt8(ascii: "z") || cmd == UInt8(ascii: "Z") {
                break
            }
            let rel = cmd >= 97
            let base = rel ? cur : .zero
            var nextCubic: CGPoint?, nextQuad: CGPoint?

            switch cmd | 0x20 {
            case UInt8(ascii: "m"):
                guard let x = s.num(), let y = s.num() else { return p }
                cur = CGPoint(x: base.x + x, y: base.y + y)
                p.move(to: cur)
                start = cur
                cmd = rel ? UInt8(ascii: "l") : UInt8(ascii: "L") // 后续坐标对视为 lineto
            case UInt8(ascii: "l"):
                guard let x = s.num(), let y = s.num() else { return p }
                cur = CGPoint(x: base.x + x, y: base.y + y)
                p.addLine(to: cur)
            case UInt8(ascii: "h"):
                guard let x = s.num() else { return p }
                cur = CGPoint(x: (rel ? cur.x : 0) + x, y: cur.y)
                p.addLine(to: cur)
            case UInt8(ascii: "v"):
                guard let y = s.num() else { return p }
                cur = CGPoint(x: cur.x, y: (rel ? cur.y : 0) + y)
                p.addLine(to: cur)
            case UInt8(ascii: "c"):
                guard let x1 = s.num(), let y1 = s.num(), let x2 = s.num(), let y2 = s.num(), let x = s.num(), let y = s.num() else { return p }
                let c1 = CGPoint(x: base.x + x1, y: base.y + y1), c2 = CGPoint(x: base.x + x2, y: base.y + y2)
                cur = CGPoint(x: base.x + x, y: base.y + y)
                p.addCurve(to: cur, control1: c1, control2: c2)
                nextCubic = c2
            case UInt8(ascii: "s"):
                guard let x2 = s.num(), let y2 = s.num(), let x = s.num(), let y = s.num() else { return p }
                let c1 = lastCubic.map { CGPoint(x: 2 * cur.x - $0.x, y: 2 * cur.y - $0.y) } ?? cur
                let c2 = CGPoint(x: base.x + x2, y: base.y + y2)
                cur = CGPoint(x: base.x + x, y: base.y + y)
                p.addCurve(to: cur, control1: c1, control2: c2)
                nextCubic = c2
            case UInt8(ascii: "q"):
                guard let x1 = s.num(), let y1 = s.num(), let x = s.num(), let y = s.num() else { return p }
                let c = CGPoint(x: base.x + x1, y: base.y + y1)
                cur = CGPoint(x: base.x + x, y: base.y + y)
                p.addQuadCurve(to: cur, control: c)
                nextQuad = c
            case UInt8(ascii: "t"):
                guard let x = s.num(), let y = s.num() else { return p }
                let c = lastQuad.map { CGPoint(x: 2 * cur.x - $0.x, y: 2 * cur.y - $0.y) } ?? cur
                cur = CGPoint(x: base.x + x, y: base.y + y)
                p.addQuadCurve(to: cur, control: c)
                nextQuad = c
            case UInt8(ascii: "a"):
                guard let rx = s.num(), let ry = s.num(), let rot = s.num(),
                      let large = s.flag(), let sweep = s.flag(),
                      let x = s.num(), let y = s.num() else { return p }
                let end = CGPoint(x: base.x + x, y: base.y + y)
                arc(p, from: cur, to: end, rx: rx, ry: ry, rotation: rot, large: large, sweep: sweep)
                cur = end
            case UInt8(ascii: "z"):
                p.closeSubpath()
                cur = start
            default:
                return p
            }
            lastCubic = nextCubic
            lastQuad = nextQuad
        }
        return p
    }

    /// SVG 椭圆弧 → 三次贝塞尔（W3C SVG 附录 F.6.5 的端点到中心参数换算）。
    private static func arc(_ p: CGMutablePath, from p0: CGPoint, to p1: CGPoint, rx rx0: CGFloat, ry ry0: CGFloat, rotation: CGFloat, large: Bool, sweep: Bool) {
        var rx = abs(rx0), ry = abs(ry0)
        guard rx > 0, ry > 0, p0 != p1 else { p.addLine(to: p1); return }
        let phi = rotation * .pi / 180
        let cosP = cos(phi), sinP = sin(phi)
        let dx = (p0.x - p1.x) / 2, dy = (p0.y - p1.y) / 2
        let x1 = cosP * dx + sinP * dy
        let y1 = -sinP * dx + cosP * dy
        let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry)
        if lambda > 1 { rx *= sqrt(lambda); ry *= sqrt(lambda) }
        let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1
        let den = rx * rx * y1 * y1 + ry * ry * x1 * x1
        var coef = sqrt(max(0, num / den))
        if large == sweep { coef = -coef }
        let cx1 = coef * rx * y1 / ry
        let cy1 = -coef * ry * x1 / rx
        let cx = cosP * cx1 - sinP * cy1 + (p0.x + p1.x) / 2
        let cy = sinP * cx1 + cosP * cy1 + (p0.y + p1.y) / 2

        func angle(_ ux: CGFloat, _ uy: CGFloat, _ vx: CGFloat, _ vy: CGFloat) -> CGFloat {
            let a = atan2(ux * vy - uy * vx, ux * vx + uy * vy)
            return a
        }
        let theta1 = angle(1, 0, (x1 - cx1) / rx, (y1 - cy1) / ry)
        var delta = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry)
        if !sweep && delta > 0 { delta -= 2 * .pi }
        if sweep && delta < 0 { delta += 2 * .pi }

        let segments = max(1, Int(ceil(abs(delta) / (.pi / 2))))
        let step = delta / CGFloat(segments)
        let k = 4.0 / 3.0 * tan(step / 4)
        func point(_ t: CGFloat) -> CGPoint {
            CGPoint(x: cx + rx * cos(t) * cosP - ry * sin(t) * sinP, y: cy + rx * cos(t) * sinP + ry * sin(t) * cosP)
        }
        func deriv(_ t: CGFloat) -> CGPoint {
            CGPoint(x: -rx * sin(t) * cosP - ry * cos(t) * sinP, y: -rx * sin(t) * sinP + ry * cos(t) * cosP)
        }
        var t = theta1
        for i in 0 ..< segments {
            let t2 = t + step
            let a = point(t), b = point(t2), da = deriv(t), db = deriv(t2)
            let c1 = CGPoint(x: a.x + k * da.x, y: a.y + k * da.y)
            let c2 = CGPoint(x: b.x - k * db.x, y: b.y - k * db.y)
            p.addCurve(to: i == segments - 1 ? p1 : b, control1: c1, control2: c2)
            t = t2
        }
    }

    private struct Tokens {
        let b: [UInt8]
        var i = 0
        init(_ b: [UInt8]) { self.b = b }

        var done: Bool { i >= b.count }
        var isCommand: Bool {
            guard !done else { return false }
            let c = b[i] | 0x20
            return c >= 97 && c <= 122 && c != UInt8(ascii: "e")
        }

        mutating func take() -> UInt8 { defer { i += 1 }; return b[i] }

        mutating func skip() {
            while i < b.count, b[i] == 32 || b[i] == 44 || b[i] == 9 || b[i] == 10 || b[i] == 13 { i += 1 }
        }

        /// 弧线标志位可以紧挨着后面的数字（如 "a2 2 0 012 2"）。
        mutating func flag() -> Bool? {
            skip()
            guard i < b.count, b[i] == 48 || b[i] == 49 else { return nil }
            defer { i += 1 }
            return b[i] == 49
        }

        mutating func num() -> CGFloat? {
            skip()
            let st = i
            if i < b.count, b[i] == 43 || b[i] == 45 { i += 1 }
            var dot = false, digits = false
            while i < b.count {
                let c = b[i]
                if c >= 48 && c <= 57 { digits = true; i += 1 }
                else if c == 46 && !dot { dot = true; i += 1 }
                else if (c == 101 || c == 69) && digits {
                    i += 1
                    if i < b.count, b[i] == 43 || b[i] == 45 { i += 1 }
                } else { break }
            }
            guard digits, let s = String(bytes: b[st ..< i], encoding: .ascii), let v = Double(s) else { i = st; return nil }
            return CGFloat(v)
        }
    }
}
