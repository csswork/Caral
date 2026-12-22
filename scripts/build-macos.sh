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

# 图标：原稿或生成脚本更新后，重新生成 App 图标与 App 内的标志、菜单栏图标（后两者打进资源包，须在编译前生成）
ICON_SRC="$APP_DIR/Assets/AppIcon-source.png"
if [ ! -f "$APP_DIR/Assets/AppIcon.icns" ] || [ "$ICON_SRC" -nt "$APP_DIR/Assets/AppIcon.icns" ] || [ "$ROOT/scripts/icon/make-icon.swift" -nt "$APP_DIR/Assets/AppIcon.icns" ]; then
  mkdir -p "$ROOT/build"
  swiftc -O "$ROOT/scripts/icon/make-icon.swift" -o "$ROOT/build/make-icon"
  "$ROOT/build/make-icon" "$ICON_SRC" "$APP_DIR"
fi

echo "==> 4/5 编译 SwiftUI 界面"
(cd "$APP_DIR" && swift build -c release)
BIN="$(cd "$APP_DIR" && swift build -c release --show-bin-path)/Caral"

echo "==> 5/5 组装 Caral.app"
[ -x "$ROOT/vendor/mihomo/mihomo" ] || "$ROOT/scripts/fetch-mihomo.sh"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/Caral"
# 去掉符号表（约 7MB，主要是静态链接进来的 Rust 核心的导出符号）：运行时用不到，Xcode 发布版默认也这样做。
# 必须在下面签名之前
strip "$APP/Contents/MacOS/Caral"
# 语言包（SwiftPM 资源包）、图标、虚拟网卡助手
cp -R "$(dirname "$BIN")/Caral_Caral.bundle" "$APP/Contents/Resources/"
cp "$APP_DIR/Assets/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
cp target/release/caral-helper "$APP/Contents/Resources/caral-helper"
cp "$ROOT/vendor/mihomo/mihomo" "$APP/Contents/Resources/mihomo"
cp "$APP_DIR/Info.plist" "$APP/Contents/Info.plist"
# 许可证与第三方声明（随包的 mihomo 内核是 GPL-3.0，分发时必须附上许可证文本）
mkdir -p "$APP/Contents/Resources/licenses"
cp "$ROOT/licenses/"*.txt "$APP/Contents/Resources/licenses/"
cp "$ROOT/LICENSE" "$APP/Contents/Resources/licenses/LICENSE.txt"
# 签名身份：环境变量 CARAL_SIGN_IDENTITY > 钥匙串里的「Caral Local Signing」（本机自签名证书，不受系统信任也能用）> 临时签名。
# 临时签名每次构建都不同，钥匙串会把新构建当成另一个 App，读取订阅链接时反复弹授权框；
# 用固定的证书签名能让钥匙串的「可信应用」认出新构建，但没有 Team ID 的签名，钥匙串的分区列表仍按每次构建的 cdhash 记，
# 所以每次重新构建 / 更新后钥匙串都会重新询问；因此 macOS 上的凭据改存在数据目录的私有文件里，不再用钥匙串。
IDENTITY="${CARAL_SIGN_IDENTITY:-}"
if [ -z "$IDENTITY" ] && security find-identity -p codesigning 2>/dev/null | grep -q '"Caral Local Signing"'; then
  IDENTITY="Caral Local Signing"
fi
if [ -n "$IDENTITY" ]; then
  codesign --force --deep --sign "$IDENTITY" "$APP" >/dev/null 2>&1
  echo "签名：$IDENTITY"
else
  codesign --force --deep --sign - "$APP" >/dev/null 2>&1
  echo "签名：临时签名（每次构建都会变化，钥匙串会重新询问授权）"
fi
du -sh "$APP" | awk '{print "完成：" $2 "（" $1 "）"}'

if [ "${1:-}" = "--run" ]; then open "$APP"; fi
