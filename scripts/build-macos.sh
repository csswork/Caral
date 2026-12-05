#!/bin/sh
# 构建 macOS App：Rust 核心 → Swift 绑定 → xcframework → SwiftUI → Caral.app
#   scripts/build-macos.sh            构建 build/Caral.app（本机架构，开发用）
#   scripts/build-macos.sh --run      构建后直接打开
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
. "$HOME/.cargo/env" 2>/dev/null || true

APP_DIR="$ROOT/apps/macos"
GEN="$ROOT/build/uniffi"
XCF="$APP_DIR/CaralFFI.xcframework"
APP="$ROOT/build/Caral.app"

# 与 App 的最低系统版本一致，避免链接警告和在旧系统上崩溃
export MACOSX_DEPLOYMENT_TARGET=14.0

echo "==> 1/5 编译 Rust 核心与虚拟网卡助手"
cargo build --release -p caral-ffi
cargo build --release -p caral-helper --features daemon

echo "==> 2/5 生成 Swift 绑定"
rm -rf "$GEN"
cargo run -q --release -p caral-ffi --bin uniffi-bindgen -- \
  generate --library target/release/libcaral_ffi.dylib --language swift --out-dir "$GEN"
mkdir -p "$GEN/include"
cp "$GEN/caral_ffiFFI.h" "$GEN/include/"
cp "$GEN/caral_ffiFFI.modulemap" "$GEN/include/module.modulemap"
cp "$GEN/caral_ffi.swift" "$APP_DIR/Sources/CaralCore/CaralFFI.swift"

echo "==> 3/5 打包 xcframework"
rm -rf "$XCF"
xcodebuild -create-xcframework -library target/release/libcaral_ffi.a -headers "$GEN/include" -output "$XCF" >/dev/null

echo "==> 4/5 编译 SwiftUI 界面"
(cd "$APP_DIR" && swift build -c release)
BIN="$(cd "$APP_DIR" && swift build -c release --show-bin-path)/Caral"

echo "==> 5/5 组装 Caral.app"
[ -x "$ROOT/vendor/mihomo/mihomo" ] || "$ROOT/scripts/fetch-mihomo.sh"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/Caral"
# 语言包（SwiftPM 资源包）、图标、虚拟网卡助手
cp -R "$(dirname "$BIN")/Caral_Caral.bundle" "$APP/Contents/Resources/"
# 图标：猫脸几何与 App 内标志共用 CaracalGeometry.swift，几何或生成脚本更新后重新生成
GEOM="$APP_DIR/Sources/Caral/CaracalGeometry.swift"
if [ ! -f "$APP_DIR/Assets/AppIcon.icns" ] || [ "$GEOM" -nt "$APP_DIR/Assets/AppIcon.icns" ] || [ "$ROOT/scripts/icon/main.swift" -nt "$APP_DIR/Assets/AppIcon.icns" ]; then
  mkdir -p "$ROOT/build"
  swiftc -O "$ROOT/scripts/icon/main.swift" "$GEOM" -o "$ROOT/build/make-icon"
  "$ROOT/build/make-icon" "$APP_DIR/Assets/AppIcon.icns"
fi
cp "$APP_DIR/Assets/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
cp target/release/caral-helper "$APP/Contents/Resources/caral-helper"
cp "$ROOT/vendor/mihomo/mihomo" "$APP/Contents/Resources/mihomo"
cp "$APP_DIR/Info.plist" "$APP/Contents/Info.plist"
# 本地开发用临时签名；发布版需换成 Developer ID 签名并公证
codesign --force --deep --sign - "$APP" >/dev/null 2>&1
du -sh "$APP" | awk '{print "完成：" $2 "（" $1 "）"}'

if [ "${1:-}" = "--run" ]; then open "$APP"; fi
