// swift-tools-version:6.0
import PackageDescription

let package = Package(
    name: "MyClash",
    platforms: [.macOS(.v14)],
    targets: [
        // Rust 核心（scripts/build-macos.sh 生成）
        .binaryTarget(name: "MyClashFFI", path: "MyClashFFI.xcframework"),
        // UniFFI 生成的 Swift 绑定 + 少量扩展
        .target(
            name: "MyClashCore",
            dependencies: ["MyClashFFI"],
            path: "Sources/MyClashCore",
            linkerSettings: [
                .linkedFramework("Security"),
                .linkedFramework("CoreFoundation"),
                .linkedFramework("SystemConfiguration"),
            ]
        ),
        .executableTarget(name: "MyClash", dependencies: ["MyClashCore"], path: "Sources/MyClash"),
    ],
    swiftLanguageModes: [.v5]
)
