#!/bin/sh
# 构建 iOS 原型（仅模拟器）：Rust 核心 → Swift 绑定 → xcframework → 语言包等资源 → Caral.app
#   scripts/build-ios.sh              只构建
#   scripts/build-ios.sh --prepare    只生成 Xcode 工程需要的文件，之后可以直接在 Xcode 里运行
#   scripts/build-ios.sh --run        构建后装进已启动的模拟器并打开
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
. "$HOME/.cargo/env" 2>/dev/null || true

APP_DIR="$ROOT/apps/ios"
GEN="$APP_DIR/Generated"
XCF="$APP_DIR/CaralFFI.xcframework"
TARGET=aarch64-apple-ios-sim
BUNDLE_ID=dev.caral.ios

echo "==> 1/4 编译 Rust 核心（iOS 模拟器）"
IPHONEOS_DEPLOYMENT_TARGET=17.0 cargo build --release -p caral-ffi --target "$TARGET"

echo "==> 2/4 生成 Swift 绑定与 xcframework"
# release 版已 strip，读不到 UniFFI 元数据时会失败，因此用本机库生成（接口相同，做法同安卓）
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release -p caral-ffi
BIND="$ROOT/build/uniffi-ios"
rm -rf "$BIND" "$GEN" "$XCF"
mkdir -p "$BIND/include" "$GEN"
MACOSX_DEPLOYMENT_TARGET=14.0 cargo run -q --release -p caral-ffi --bin uniffi-bindgen -- \
  generate --library target/release/libcaral_ffi.dylib --language swift --out-dir "$BIND"
cp "$BIND/caral_ffiFFI.h" "$BIND/include/"
cp "$BIND/caral_ffiFFI.modulemap" "$BIND/include/module.modulemap"
cp "$BIND/caral_ffi.swift" "$GEN/CaralFFI.swift"
xcodebuild -create-xcframework -library "target/$TARGET/release/libcaral_ffi.a" -headers "$BIND/include" -output "$XCF" >/dev/null

echo "==> 3/4 语言包、域名分类库与标志"
# 文案与 macOS 版共用一份，再用 i18n-ios 里的少量改写覆盖
python3 - "$ROOT/apps/macos/Sources/Caral/i18n" "$APP_DIR/i18n-ios" "$GEN" <<'PY'
import json, pathlib, sys
base, over, out = map(pathlib.Path, sys.argv[1:])
for f in base.glob("*.json"):
    d = json.loads(f.read_text("utf-8"))
    o = over / f.name
    if o.exists():
        d.update(json.loads(o.read_text("utf-8")))
    (out / f"lang-{f.name}").write_text(json.dumps(d, ensure_ascii=False), "utf-8")
PY
"$ROOT/scripts/fetch-geo.sh" >/dev/null
cp "$ROOT/vendor/geo/geosite.dat" "$GEN/"
cp "$ROOT/apps/macos/Sources/Caral/Brand/logo.png" "$GEN/logo.png"

if [ "${1:-}" = "--prepare" ]; then
  echo "完成：可以用 Xcode 打开 apps/ios/Caral.xcodeproj"
  exit 0
fi

echo "==> 4/4 编译 App"
xcodebuild -project "$APP_DIR/Caral.xcodeproj" -scheme Caral -configuration Debug \
  -destination 'generic/platform=iOS Simulator' -derivedDataPath "$ROOT/build/ios" -quiet build
APP="$ROOT/build/ios/Build/Products/Debug-iphonesimulator/Caral.app"
du -sh "$APP" | awk '{print "完成：" $2 "（" $1 "）"}'

if [ "${1:-}" = "--run" ]; then
  xcrun simctl install booted "$APP"
  xcrun simctl launch booted "$BUNDLE_ID"
fi
