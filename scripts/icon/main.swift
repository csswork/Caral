// 生成 Caral 的 App 图标：深色圆角方块 + 渐变狞猫脸（几何图形与 App 内标志共用 CaracalGeometry.swift）。
// 由 scripts/build-macos.sh 调用：
//   swiftc scripts/icon/main.swift apps/macos/Sources/Caral/CaracalGeometry.swift -o build/make-icon
//   build/make-icon <输出 .icns 路径>
import AppKit

let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "AppIcon.icns"

func color(_ hex: UInt32, _ a: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255, blue: CGFloat(hex & 0xff) / 255, alpha: a)
}

/// 猫脸图层：渐变填充剪影，再挖空眼、鼻、内耳。y 轴向下。
func catLayer(size: CGFloat) -> NSImage {
    NSImage(size: NSSize(width: size, height: size), flipped: true) { r in
        let ctx = NSGraphicsContext.current!.cgContext
        ctx.saveGState()
        ctx.addPath(CaracalGeometry.silhouette(in: r))
        ctx.clip()
        NSGradient(colors: [color(0xE6FF8A), color(0xC6F432), color(0x8FC21A)])!.draw(in: r, angle: 90)
        ctx.restoreGState()
        // 内耳：半透明挖空，透出一点背景色
        ctx.setBlendMode(.destinationOut)
        ctx.setFillColor(NSColor(white: 0, alpha: 0.45).cgColor)
        ctx.addPath(CaracalGeometry.innerEars(in: r))
        ctx.fillPath()
        // 眼睛、鼻子：完全挖空
        ctx.setBlendMode(.clear)
        ctx.addPath(CaracalGeometry.cutouts(in: r))
        ctx.fillPath()
        return true
    }
}

func render(_ px: CGFloat) -> Data {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(px), pixelsHigh: Int(px), bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let s = px / 1024

    // macOS 图标网格：824×824 圆角方块居中
    let tile = NSRect(x: 100 * s, y: 100 * s, width: 824 * s, height: 824 * s)
    let path = NSBezierPath(roundedRect: tile, xRadius: 185 * s, yRadius: 185 * s)
    let shadow = NSShadow()
    shadow.shadowColor = NSColor.black.withAlphaComponent(0.35)
    shadow.shadowBlurRadius = 28 * s
    shadow.shadowOffset = NSSize(width: 0, height: -10 * s)
    NSGraphicsContext.saveGraphicsState()
    shadow.set()
    color(0x141517).setFill()
    path.fill()
    NSGraphicsContext.restoreGraphicsState()

    NSGraphicsContext.saveGraphicsState()
    path.addClip()
    NSGradient(colors: [color(0x26282C), color(0x0E0F11)])!.draw(in: tile, angle: -90)
    NSGradient(colors: [color(0xC6F432, 0.10), .clear])!.draw(in: tile, angle: -90)
    NSGraphicsContext.restoreGraphicsState()

    // 猫脸：占方块约 70%，带柔和辉光
    let side = 600 * s
    let catRect = NSRect(x: (px - side) / 2, y: (px - side) / 2 - 8 * s, width: side, height: side)
    let glow = NSShadow()
    glow.shadowColor = color(0xC6F432, 0.40)
    glow.shadowBlurRadius = 50 * s
    NSGraphicsContext.saveGraphicsState()
    glow.set()
    catLayer(size: side).draw(in: catRect)
    NSGraphicsContext.restoreGraphicsState()

    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

let iconset = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("Caral-\(getpid()).iconset")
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
