// 生成 App 图标：深色圆角方块 + 渐变闪电。
// 用法：swift scripts/make-icon.swift <输出 .icns 路径>
import AppKit

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "AppIcon.icns"

func render(_ px: CGFloat) -> Data {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(px), pixelsHigh: Int(px), bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let s = px / 1024

    // macOS 图标网格：824×824 的圆角方块居中，留出阴影空间
    let tile = NSRect(x: 100 * s, y: 100 * s, width: 824 * s, height: 824 * s)
    let path = NSBezierPath(roundedRect: tile, xRadius: 185 * s, yRadius: 185 * s)
    let shadow = NSShadow()
    shadow.shadowColor = NSColor.black.withAlphaComponent(0.35)
    shadow.shadowBlurRadius = 28 * s
    shadow.shadowOffset = NSSize(width: 0, height: -10 * s)
    NSGraphicsContext.saveGraphicsState()
    shadow.set()
    NSColor(calibratedRed: 0.09, green: 0.11, blue: 0.14, alpha: 1).setFill()
    path.fill()
    NSGraphicsContext.restoreGraphicsState()

    NSGraphicsContext.saveGraphicsState()
    path.addClip()
    NSGradient(colors: [
        NSColor(calibratedRed: 0.13, green: 0.16, blue: 0.21, alpha: 1),
        NSColor(calibratedRed: 0.05, green: 0.06, blue: 0.08, alpha: 1),
    ])!.draw(in: tile, angle: -90)
    // 顶部柔光
    NSGradient(colors: [NSColor(calibratedRed: 0.31, green: 0.82, blue: 0.63, alpha: 0.22), .clear])!
        .draw(in: NSBezierPath(ovalIn: tile.insetBy(dx: -120 * s, dy: -120 * s).offsetBy(dx: 0, dy: 360 * s)),
              relativeCenterPosition: .zero)
    NSGraphicsContext.restoreGraphicsState()

    // 闪电：SF Symbol 作为蒙版，填充绿色渐变
    let cfg = NSImage.SymbolConfiguration(pointSize: 470 * s, weight: .heavy)
    let bolt = NSImage(systemSymbolName: "bolt.fill", accessibilityDescription: nil)!.withSymbolConfiguration(cfg)!
    let bs = bolt.size
    let rect = NSRect(x: (px - bs.width) / 2, y: (px - bs.height) / 2 - 6 * s, width: bs.width, height: bs.height)
    let glow = NSShadow()
    glow.shadowColor = NSColor(calibratedRed: 0.31, green: 0.82, blue: 0.63, alpha: 0.55)
    glow.shadowBlurRadius = 60 * s
    let tinted = NSImage(size: bs, flipped: false) { r in
        NSGradient(colors: [
            NSColor(calibratedRed: 0.62, green: 0.96, blue: 0.80, alpha: 1),
            NSColor(calibratedRed: 0.20, green: 0.78, blue: 0.56, alpha: 1),
        ])!.draw(in: r, angle: -70)
        bolt.draw(in: r, from: .zero, operation: .destinationIn, fraction: 1)
        return true
    }
    NSGraphicsContext.saveGraphicsState()
    glow.set()
    tinted.draw(in: rect)
    NSGraphicsContext.restoreGraphicsState()

    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

let iconset = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("MyClash-\(getpid()).iconset")
try? FileManager.default.removeItem(at: iconset)
try! FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)
for base in [16, 32, 128, 256, 512] {
    try! render(CGFloat(base)).write(to: iconset.appendingPathComponent("icon_\(base)x\(base).png"))
    try! render(CGFloat(base * 2)).write(to: iconset.appendingPathComponent("icon_\(base)x\(base)@2x.png"))
}
let p = Process()
p.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
p.arguments = ["-c", "icns", iconset.path, "-o", out]
try! p.run()
p.waitUntilExit()
try? render(1024).write(to: URL(fileURLWithPath: out).deletingPathExtension().appendingPathExtension("png"))
try? FileManager.default.removeItem(at: iconset)
print("图标已生成：\(out)")
