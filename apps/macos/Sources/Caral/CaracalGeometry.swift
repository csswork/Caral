import CoreGraphics

/// Caral 的狞猫脸几何图形（只依赖 CoreGraphics，App 内标志、菜单栏图标与 scripts/icon 生成的 App 图标共用）。
///
/// 设计稿为 1000×1000、y 轴向下：
/// - 剪影：宽颊、收窄的下巴，两只高而尖的长耳，耳尖各一撮向外微弯的耳毛——狞猫最明显的特征
/// - 镂空：上挑的杏仁眼、倒三角鼻（透出背景，形成负形）；内耳为半透明加深
enum CaracalGeometry {
    /// 脸、耳朵与耳毛（非零环绕填充）。
    static func silhouette(in rect: CGRect) -> CGPath {
        let p = CGMutablePath()
        let t = transform(rect)

        // 脸 + 两只耳朵（一笔连成）
        p.move(to: pt(250, 120), transform: t) // 左耳尖
        p.addLine(to: pt(438, 382), transform: t) // 左耳内侧根部
        p.addQuadCurve(to: pt(562, 382), control: pt(500, 358), transform: t) // 额头
        p.addLine(to: pt(750, 120), transform: t) // 右耳尖
        p.addLine(to: pt(792, 468), transform: t) // 右耳外沿 → 颊顶
        p.addQuadCurve(to: pt(752, 724), control: pt(838, 602), transform: t) // 右颊
        p.addQuadCurve(to: pt(500, 892), control: pt(656, 872), transform: t) // 右下颌 → 下巴
        p.addQuadCurve(to: pt(248, 724), control: pt(344, 872), transform: t) // 左下颌
        p.addQuadCurve(to: pt(208, 468), control: pt(162, 602), transform: t) // 左颊
        p.closeSubpath() // 左耳外沿回到耳尖

        // 耳毛：从耳尖向外上方微弯的细长尖。两侧绕行方向与脸一致，重叠处才不会被抵消成空洞
        p.move(to: pt(243, 178), transform: t)
        p.addQuadCurve(to: pt(184, 20), control: pt(194, 98), transform: t)
        p.addQuadCurve(to: pt(278, 160), control: pt(252, 78), transform: t)
        p.closeSubpath()

        p.move(to: pt(722, 160), transform: t)
        p.addQuadCurve(to: pt(816, 20), control: pt(748, 78), transform: t)
        p.addQuadCurve(to: pt(757, 178), control: pt(806, 98), transform: t)
        p.closeSubpath()
        return p
    }

    /// 内耳（半透明加深，不完全挖空，耳朵仍是实心的）。
    static func innerEars(in rect: CGRect) -> CGPath {
        let p = CGMutablePath()
        let t = transform(rect)
        p.move(to: pt(282, 262), transform: t)
        p.addLine(to: pt(380, 384), transform: t)
        p.addQuadCurve(to: pt(256, 428), control: pt(316, 398), transform: t)
        p.closeSubpath()
        p.move(to: pt(718, 262), transform: t)
        p.addLine(to: pt(620, 384), transform: t)
        p.addQuadCurve(to: pt(744, 428), control: pt(684, 398), transform: t)
        p.closeSubpath()
        return p
    }

    /// 完全挖空的五官：眼睛、鼻子。
    static func cutouts(in rect: CGRect) -> CGPath {
        let p = CGMutablePath()
        let t = transform(rect)

        // 眼睛：外眼角上挑的杏仁形
        p.move(to: pt(448, 626), transform: t)
        p.addQuadCurve(to: pt(318, 566), control: pt(396, 548), transform: t)
        p.addQuadCurve(to: pt(448, 626), control: pt(366, 652), transform: t)
        p.closeSubpath()
        p.move(to: pt(552, 626), transform: t)
        p.addQuadCurve(to: pt(682, 566), control: pt(604, 548), transform: t)
        p.addQuadCurve(to: pt(552, 626), control: pt(634, 652), transform: t)
        p.closeSubpath()

        // 鼻子：圆角倒三角
        p.move(to: pt(456, 708), transform: t)
        p.addQuadCurve(to: pt(544, 708), control: pt(500, 694), transform: t)
        p.addQuadCurve(to: pt(500, 764), control: pt(536, 744), transform: t)
        p.addQuadCurve(to: pt(456, 708), control: pt(464, 744), transform: t)
        p.closeSubpath()
        return p
    }

    private static func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x, y: y) }

    private static func transform(_ rect: CGRect) -> CGAffineTransform {
        let s = min(rect.width, rect.height) / 1000
        return CGAffineTransform(translationX: rect.midX - 500 * s, y: rect.midY - 500 * s).scaledBy(x: s, y: s)
    }
}
