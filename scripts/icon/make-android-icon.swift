// 由 macOS 版 App 图标生成安卓自适应图标（adaptive icon）：
//   swiftc -O scripts/icon/make-android-icon.swift -o build/make-android-icon
//   build/make-android-icon apps/macos/Assets/AppIcon.png tmp/icon-candidates/android
//
// 安卓的自适应图标由「背景层 + 前景层」组成，系统按机型裁成圆形、圆角方形等形状，只保证中心 72/108 的区域可见。
// 直接把整张 macOS 图标放进去会被裁掉边角，或出现「图标里套图标」。脚本会：
// 1. 在方块里取左上、右下两处背景色，作为背景层的线性渐变（输出 background 颜色值）
// 2. 按「观察色 = 背景色·(1−α) + 白·α」逐像素反推猫头的不透明度，得到只含猫头的白色前景（保留下半部的淡紫阴影）
// 3. 把猫头按外接框缩放到安全区内、居中，输出各密度的前景 PNG；同一张图也用作安卓 13 的单色主题图标
// 4. 输出圆形与圆角方形遮罩下的预览图，供审核
import AppKit
import CoreGraphics
import Foundation
import UniformTypeIdentifiers

let args = CommandLine.arguments
guard args.count >= 3 else { fatalError("用法：make-android-icon <AppIcon.png> <输出目录>") }
let srcPath = args[1], outDir = args[2]

func load(_ path: String) -> CGImage {
    guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
          let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else { fatalError("无法读取 \(path)") }
    return img
}

func savePNG(_ img: CGImage, _ path: String) {
    try? FileManager.default.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
    let dest = CGImageDestinationCreateWithURL(URL(fileURLWithPath: path) as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, img, nil)
    CGImageDestinationFinalize(dest)
}

struct Bitmap {
    let w: Int, h: Int
    var data: [UInt8]
    init(_ img: CGImage) {
        w = img.width; h = img.height
        data = [UInt8](repeating: 0, count: w * h * 4)
        let ctx = CGContext(data: &data, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
    }
    init(w: Int, h: Int) { self.w = w; self.h = h; data = [UInt8](repeating: 0, count: w * h * 4) }
    func px(_ x: Int, _ y: Int) -> (Double, Double, Double, Double) {
        let i = (y * w + x) * 4
        return (Double(data[i]), Double(data[i + 1]), Double(data[i + 2]), Double(data[i + 3]))
    }
    func image() -> CGImage {
        var d = data
        let ctx = CGContext(data: &d, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        return ctx.makeImage()!
    }
}

let src = Bitmap(load(srcPath))
// 1. 方块边界：从中心向四边扫描，直到遇到透明 / 投影（不透明度低于 250）
let cx = src.w / 2, cy = src.h / 2
func opaque(_ x: Int, _ y: Int) -> Bool { src.px(x, y).3 > 250 }
var left = cx, right = cx, top = cy, bottom = cy
while left > 0, opaque(left - 1, cy) { left -= 1 }
while right < src.w - 1, opaque(right + 1, cy) { right += 1 }
while top > 0, opaque(cx, top - 1) { top -= 1 }
while bottom < src.h - 1, opaque(cx, bottom + 1) { bottom += 1 }
let side = right - left
// 背景色：取方块内左上、右下靠近角落（避开圆角）的位置
func avg(_ x0: Int, _ y0: Int) -> (Double, Double, Double) {
    var r = 0.0, g = 0.0, b = 0.0
    for y in y0 ..< y0 + 12 { for x in x0 ..< x0 + 12 { let p = src.px(x, y); r += p.0; g += p.1; b += p.2 } }
    return (r / 144, g / 144, b / 144)
}
let inset = side * 22 / 100
let c1 = avg(left + inset, top + inset)            // 左上（浅）
let c2 = avg(right - inset - 12, bottom - inset - 12) // 右下（深）
func hex(_ c: (Double, Double, Double)) -> String { String(format: "#FF%02X%02X%02X", Int(c.0.rounded()), Int(c.1.rounded()), Int(c.2.rounded())) }
print("背景渐变：\(hex(c1)) → \(hex(c2))")

// 2. 逐像素反推猫头不透明度（用 G 通道：紫色背景的 G 最低，与白色差距最大）
var fg = Bitmap(w: side, h: side)
var minX = side, minY = side, maxX = 0, maxY = 0
for y in 0 ..< side {
    for x in 0 ..< side {
        let p = src.px(left + x, top + y)
        let t = Double(x + y) / Double(2 * side) // 对角线方向的渐变位置
        let bg = (c1.0 + (c2.0 - c1.0) * t, c1.1 + (c2.1 - c1.1) * t, c1.2 + (c2.2 - c1.2) * t)
        var a = (p.1 - bg.1) / max(1, 255 - bg.1)
        a = min(1, max(0, (a - 0.06) / 0.94)) // 去掉背景里的轻微噪点
        let i = (y * side + x) * 4
        let v = UInt8((255 * a).rounded())
        fg.data[i] = v; fg.data[i + 1] = v; fg.data[i + 2] = v; fg.data[i + 3] = v // 预乘白色
        if a > 0.5 { minX = min(minX, x); maxX = max(maxX, x); minY = min(minY, y); maxY = max(maxY, y) }
    }
}
print("猫头外接框：\(minX),\(minY) – \(maxX),\(maxY)（方块边长 \(side)）")
let fgImg = fg.image()

// 3. 按密度输出前景：画布 108dp，猫头外接框的长边占 54dp（可见区 72dp 的 75%，与 macOS 图标里的比例相同）
let densities: [(String, Int)] = [("mdpi", 108), ("hdpi", 162), ("xhdpi", 216), ("xxhdpi", 324), ("xxxhdpi", 432)]
let boxW = Double(maxX - minX), boxH = Double(maxY - minY)
func renderForeground(_ size: Int) -> CGImage {
    let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.interpolationQuality = .high
    let scale = Double(size) * 54 / 108 / max(boxW, boxH)
    let drawSide = Double(side) * scale
    let boxCx = (Double(minX) + boxW / 2) * scale, boxCy = (Double(minY) + boxH / 2) * scale
    let ox = Double(size) / 2 - boxCx
    let oyTop = Double(size) / 2 - boxCy
    // CoreGraphics 原点在左下
    ctx.draw(fgImg, in: CGRect(x: ox, y: Double(size) - oyTop - drawSide, width: drawSide, height: drawSide))
    return ctx.makeImage()!
}
for (name, size) in densities {
    savePNG(renderForeground(size), "\(outDir)/res/mipmap-\(name)/ic_launcher_foreground.png")
}

// 背景层与自适应图标描述（res 目录可整体复制进安卓工程）
let bgXml = """
<?xml version="1.0" encoding="utf-8"?>
<!-- 由 scripts/icon/make-android-icon.swift 生成：取自 macOS 图标的背景渐变 -->
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <gradient android:angle="315" android:startColor="\(hex(c1))" android:endColor="\(hex(c2))" android:type="linear" />
</shape>

"""
let adaptive = """
<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@drawable/ic_launcher_background" />
    <foreground android:drawable="@mipmap/ic_launcher_foreground" />
    <monochrome android:drawable="@mipmap/ic_launcher_foreground" />
</adaptive-icon>

"""
try? FileManager.default.createDirectory(atPath: "\(outDir)/res/drawable", withIntermediateDirectories: true)
try? FileManager.default.createDirectory(atPath: "\(outDir)/res/mipmap-anydpi-v26", withIntermediateDirectories: true)
try! bgXml.write(toFile: "\(outDir)/res/drawable/ic_launcher_background.xml", atomically: true, encoding: .utf8)
try! adaptive.write(toFile: "\(outDir)/res/mipmap-anydpi-v26/ic_launcher.xml", atomically: true, encoding: .utf8)

// 4. 预览：背景渐变 + 前景，分别套圆形与圆角方形遮罩（取中心 72/108 可见区域）
func preview(_ mask: (CGContext, CGRect) -> Void, _ name: String) {
    let size = 512
    let full = Double(size) * 108 / 72 // 108dp 画布映射到 512 预览时的边长
    let off = (Double(size) - full) / 2
    let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    mask(ctx, CGRect(x: 0, y: 0, width: size, height: size))
    ctx.clip()
    let grad = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB)!, colors: [
        CGColor(srgbRed: c1.0 / 255, green: c1.1 / 255, blue: c1.2 / 255, alpha: 1),
        CGColor(srgbRed: c2.0 / 255, green: c2.1 / 255, blue: c2.2 / 255, alpha: 1),
    ] as CFArray, locations: [0, 1])!
    ctx.drawLinearGradient(grad, start: CGPoint(x: 0, y: size), end: CGPoint(x: size, y: 0), options: [])
    ctx.draw(renderForeground(432), in: CGRect(x: off, y: off, width: full, height: full))
    savePNG(ctx.makeImage()!, "\(outDir)/preview-\(name).png")
}
preview({ ctx, r in ctx.addEllipse(in: r) }, "circle")
preview({ ctx, r in ctx.addPath(CGPath(roundedRect: r, cornerWidth: r.width * 0.22, cornerHeight: r.width * 0.22, transform: nil)) }, "squircle")
print("完成：\(outDir)")
