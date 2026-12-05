// 由图标原稿生成 App 图标与 App 内品牌资源：
//   swiftc -O scripts/icon/make-icon.swift -o build/make-icon
//   build/make-icon apps/macos/Assets/AppIcon-source.png apps/macos
//
// 原稿是一张带浅色背景的效果图（圆角方块居中）。脚本会：
// 1. 从四边向内扫描，找出方块的边界，向内收一点裁掉抗锯齿边
// 2. 按 macOS 图标网格（1024 画布内 824×824、圆角 185）重新加遮罩和投影 → Assets/AppIcon.png、AppIcon.icns
// 3. 无投影的方块 → Sources/Caral/Brand/logo.png（侧栏、菜单栏面板、欢迎页的标志）
// 4. 提取方块上的白色猫头为黑色模板图 → Sources/Caral/Brand/menubar.png（菜单栏图标）
import AppKit
import ImageIO
import UniformTypeIdentifiers

let args = CommandLine.arguments
guard args.count == 3 else {
    print("用法: make-icon <原稿.png> <apps/macos 目录>")
    exit(1)
}
let srcPath = args[1], appDir = args[2]

// MARK: - 像素读写

struct Pixels {
    let w: Int, h: Int
    var data: [UInt8]

    init(_ img: CGImage) {
        w = img.width; h = img.height
        data = [UInt8](repeating: 0, count: w * h * 4)
        let ctx = CGContext(data: &data, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4,
                            space: CGColorSpace(name: CGColorSpace.sRGB)!,
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
    }

    /// (r, g, b)，y 从上往下数。
    func rgb(_ x: Int, _ y: Int) -> (Double, Double, Double) {
        let i = (y * w + x) * 4
        return (Double(data[i]) / 255, Double(data[i + 1]) / 255, Double(data[i + 2]) / 255)
    }
}

func load(_ path: String) -> CGImage {
    guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
          let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else { fatalError("无法读取 \(path)") }
    return img
}

func savePNG(_ img: CGImage, _ path: String) {
    let url = URL(fileURLWithPath: path)
    try? FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
    let dest = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, img, nil)
    guard CGImageDestinationFinalize(dest) else { fatalError("无法写入 \(path)") }
}

func canvas(_ w: Int, _ h: Int, _ draw: (CGContext) -> Void) -> CGImage {
    let ctx = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpace(name: CGColorSpace.sRGB)!,
                        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    ctx.interpolationQuality = .high
    draw(ctx)
    return ctx.makeImage()!
}

// MARK: - 1. 找出方块

let source = load(srcPath)
let px = Pixels(source)

// 背景色：左上角一小块的平均值
var bg = (0.0, 0.0, 0.0)
for y in 0 ..< 24 { for x in 0 ..< 24 { let c = px.rgb(x, y); bg.0 += c.0; bg.1 += c.1; bg.2 += c.2 } }
bg = (bg.0 / 576, bg.1 / 576, bg.2 / 576)

/// 与背景差异足够大才算方块。方块顶部的浅紫与背景只差约 0.24，浅投影约 0.05，阈值取中间。
func isTile(_ x: Int, _ y: Int) -> Bool {
    let c = px.rgb(x, y)
    return abs(c.0 - bg.0) + abs(c.1 - bg.1) + abs(c.2 - bg.2) > 0.18
}

let midX = px.w / 2, midY = px.h / 2
let left = (0 ..< px.w).first { isTile($0, midY) }!
let right = (0 ..< px.w).reversed().first { isTile($0, midY) }!
let top = (0 ..< px.h).first { isTile(midX, $0) }!
let bottom = (0 ..< px.h).reversed().first { isTile(midX, $0) }!
// 方块的圆角：沿对角线从外接框角向内走到方块的距离 d ≈ 0.293·r
let diag = (0 ..< min(right - left, bottom - top) / 2).first { isTile(left + $0, top + $0) }!
let side = Double(min(right - left, bottom - top))
guard abs((right - left) - (bottom - top)) <= Int(side * 0.01) else {
    fatalError("方块不是正方形（\(right - left)×\(bottom - top)），请检查原稿或阈值")
}
print(String(format: "方块: x %d…%d  y %d…%d  圆角约 %.1f%%", left, right, top, bottom, Double(diag) / 0.293 / side * 100))

// 向内收 1.5%，去掉边缘的抗锯齿与外发光
let inset = Int(side * 0.015)
let crop = source.cropping(to: CGRect(x: left + inset, y: top + inset,
                                      width: right - left - 2 * inset, height: bottom - top - 2 * inset))!

// MARK: - 2. App 图标（macOS 图标网格）

/// 圆角方块：裁切后的原稿 + 统一的遮罩。shadow 为真时带 macOS 图标的投影。
func tile(_ size: Int, shadow: Bool) -> CGImage {
    canvas(size, size) { ctx in
        let s = Double(size) / 1024
        let rect = shadow ? CGRect(x: 100 * s, y: 100 * s, width: 824 * s, height: 824 * s)
                          : CGRect(x: 0, y: 0, width: Double(size), height: Double(size))
        let radius = rect.width * 185 / 824
        let path = CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)
        if shadow {
            ctx.saveGState()
            ctx.setShadow(offset: CGSize(width: 0, height: -10 * s), blur: 28 * s, color: CGColor(gray: 0, alpha: 0.3))
            ctx.addPath(path); ctx.setFillColor(CGColor(srgbRed: 0.36, green: 0.29, blue: 0.84, alpha: 1)); ctx.fillPath()
            ctx.restoreGState()
        }
        ctx.addPath(path); ctx.clip()
        ctx.draw(crop, in: rect)
    }
}

let assets = "\(appDir)/Assets"
savePNG(tile(1024, shadow: true), "\(assets)/AppIcon.png")

let iconset = NSTemporaryDirectory() + "Caral-\(getpid()).iconset"
try? FileManager.default.removeItem(atPath: iconset)
try! FileManager.default.createDirectory(atPath: iconset, withIntermediateDirectories: true)
for base in [16, 32, 128, 256, 512] {
    savePNG(tile(base, shadow: true), "\(iconset)/icon_\(base)x\(base).png")
    savePNG(tile(base * 2, shadow: true), "\(iconset)/icon_\(base)x\(base)@2x.png")
}
let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = ["-c", "icns", iconset, "-o", "\(assets)/AppIcon.icns"]
try! iconutil.run(); iconutil.waitUntilExit()
try? FileManager.default.removeItem(atPath: iconset)
guard iconutil.terminationStatus == 0 else { fatalError("iconutil 失败") }

// MARK: - 3. App 内标志

let brand = "\(appDir)/Sources/Caral/Brand"
savePNG(tile(256, shadow: false), "\(brand)/logo.png")

// MARK: - 4. 菜单栏模板图

// 猫头下层的浅紫面 (226,220,248) 与方块左上角的浅紫 (230,220,246) 颜色几乎一样，单靠颜色分不开；
// 但两者之间隔着饱和度更高的紫色，所以从猫头最白处出发做连通填充，只收相连的低饱和、高亮度像素。
let cp = Pixels(crop)
func isGlyphColor(_ x: Int, _ y: Int) -> Bool {
    let (r, g, b) = cp.rgb(x, y)
    let mx = max(r, g, b), mn = min(r, g, b)
    return mx > 0.85 && (mx - mn) / mx < 0.16
}
var seed = (0, 0), whitest = 0.0
for y in stride(from: 0, to: cp.h, by: 2) {
    for x in stride(from: 0, to: cp.w, by: 2) {
        let (r, g, b) = cp.rgb(x, y)
        if min(r, g, b) > whitest { whitest = min(r, g, b); seed = (x, y) }
    }
}
var alpha = [Double](repeating: 0, count: cp.w * cp.h)
var stack = [seed]
alpha[seed.1 * cp.w + seed.0] = 1
var minX = cp.w, minY = cp.h, maxX = 0, maxY = 0
while let (x, y) = stack.popLast() {
    minX = min(minX, x); maxX = max(maxX, x); minY = min(minY, y); maxY = max(maxY, y)
    for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
    where nx >= 0 && ny >= 0 && nx < cp.w && ny < cp.h && alpha[ny * cp.w + nx] == 0 && isGlyphColor(nx, ny) {
        alpha[ny * cp.w + nx] = 1
        stack.append((nx, ny))
    }
}
let glyph = canvas(cp.w, cp.h) { ctx in
    for y in 0 ..< cp.h {
        for x in 0 ..< cp.w where alpha[y * cp.w + x] > 0 {
            ctx.setFillColor(CGColor(gray: 0, alpha: alpha[y * cp.w + x]))
            ctx.fill(CGRect(x: x, y: cp.h - 1 - y, width: 1, height: 1))
        }
    }
}
// 以猫头外接框为准居中放进正方形，四周留 4%
let gw = maxX - minX + 1, gh = maxY - minY + 1
let glyphCrop = glyph.cropping(to: CGRect(x: minX, y: minY, width: gw, height: gh))!
let mSize = 54 // 18pt @3x
savePNG(canvas(mSize, mSize) { ctx in
    let box = Double(mSize) * 0.92
    let k = box / Double(max(gw, gh))
    let w = Double(gw) * k, h = Double(gh) * k
    ctx.draw(glyphCrop, in: CGRect(x: (Double(mSize) - w) / 2, y: (Double(mSize) - h) / 2, width: w, height: h))
}, "\(brand)/menubar.png")

print("已生成: \(assets)/AppIcon.png、AppIcon.icns、\(brand)/logo.png、menubar.png")
