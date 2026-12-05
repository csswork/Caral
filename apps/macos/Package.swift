// swift-tools-version:6.0
import PackageDescription

let package = Package(
    name: "Caral",
    platforms: [.macOS(.v14)],
    targets: [
        // Rust 核心（scripts/build-macos.sh 生成）
        .binaryTarget(name: "CaralFFI", path: "CaralFFI.xcframework"),
        // UniFFI 生成的 Swift 绑定 + 少量扩展
        .target(
            name: "CaralCore",
            dependencies: ["CaralFFI"],
            path: "Sources/CaralCore",
            linkerSettings: [
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("SystemConfiguration"),
            ]
        ),
        .executableTarget(
            name: "Caral",
            dependencies: ["CaralCore"],
            path: "Sources/Caral",
            // 语言包：每种语言一个 JSON，新增语言只需加文件；Brand：标志与菜单栏图标（scripts/icon/make-icon.swift 生成）
            resources: [.copy("i18n"), .copy("Brand")]
        ),
    ],
    swiftLanguageModes: [.v5]
)
