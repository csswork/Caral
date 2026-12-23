#!/bin/sh
# 构建安卓 App：Rust 核心（arm64）→ Kotlin 绑定 → 安卓内核 → APK
#   scripts/build-android.sh            构建 debug APK
#   scripts/build-android.sh --install  构建后安装到已连接的设备 / 模拟器并启动
#   scripts/build-android.sh --release  构建发布用的 APK（不可调试）
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
. "$HOME/.cargo/env" 2>/dev/null || true

APP_DIR="$ROOT/apps/android"
JNI="$APP_DIR/app/src/main/jniLibs"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
# 未指定时用 SDK 里最新的 NDK
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)}"
[ -d "$ANDROID_NDK_HOME" ] || { echo "找不到 NDK，请先安装：sdkmanager 'ndk;<版本>'" >&2; exit 1; }

echo "==> 1/4 编译 Rust 核心（arm64-v8a，API 26）"
cargo ndk -t arm64-v8a -P 26 -o "$JNI" build --release -p caral-ffi
# 再显式拷一次：Cargo 复用缓存时产物的修改时间可能比 jniLibs 里的旧，cargo-ndk 会因此跳过拷贝，
# 留下上一次（比如改编译参数之前）的库
cp target/aarch64-linux-android/release/libcaral_ffi.so "$JNI/arm64-v8a/libcaral_ffi.so"

echo "==> 2/4 生成 Kotlin 绑定"
# release 版安卓库已 strip，读不到 UniFFI 元数据；用本机库生成（两端接口相同）
cargo build --release -p caral-ffi
rm -rf "$APP_DIR/app/src/main/java/uniffi"
cargo run -q --release -p caral-ffi --bin uniffi-bindgen -- \
  generate --no-format --library target/release/libcaral_ffi.dylib --language kotlin \
  --out-dir "$APP_DIR/app/src/main/java"

echo "==> 3/4 安卓内核（从官方源码编译 cmfa 变体，首次约 1 分钟）与 geo 数据"
# 编译脚本或加入内核的文件有改动时也要重编
CORE="$JNI/arm64-v8a/libmihomo.so"
if [ ! -f "$CORE" ] || [ -n "$(find "$ROOT/scripts/build-mihomo-android.sh" "$ROOT/scripts/mihomo-android" -newer "$CORE" -type f)" ]; then
  "$ROOT/scripts/build-mihomo-android.sh" arm64-v8a
fi
"$ROOT/scripts/fetch-geo.sh" >/dev/null
GEO="$APP_DIR/app/src/main/assets/geo"
rm -rf "$GEO" && mkdir -p "$GEO"
cp "$ROOT/vendor/geo/geosite.dat" "$ROOT/vendor/geo/country.mmdb" "$ROOT/vendor/geo/VERSION" "$GEO/"
# 语言包与 macOS 版共用同一份（安卓专属的少量改写在 assets/i18n-android/）
I18N="$APP_DIR/app/src/main/assets/i18n"
rm -rf "$I18N" && mkdir -p "$I18N"
cp "$ROOT/apps/macos/Sources/Caral/i18n/"*.json "$I18N/"
# 许可证与第三方声明（随包的 mihomo 内核与 geo 数据是 GPL-3.0，分发时必须附上许可证文本）
LICENSES="$APP_DIR/app/src/main/assets/licenses"
rm -rf "$LICENSES" && mkdir -p "$LICENSES"
cp "$ROOT/licenses/"*.txt "$LICENSES/"
cp "$ROOT/LICENSE" "$LICENSES/LICENSE.txt"
# App 内的品牌标志与 macOS 版相同
mkdir -p "$APP_DIR/app/src/main/res/drawable-nodpi"
cp "$ROOT/apps/macos/Sources/Caral/Brand/logo.png" "$APP_DIR/app/src/main/res/drawable-nodpi/brand_logo.png"

echo "==> 4/4 打包 APK"
[ -f "$APP_DIR/local.properties" ] || echo "sdk.dir=$SDK" > "$APP_DIR/local.properties"
if [ "${1:-}" = "--release" ]; then
  (cd "$APP_DIR" && ./gradlew -q assembleRelease)
  APK="$APP_DIR/app/build/outputs/apk/release/app-release.apk"
else
  (cd "$APP_DIR" && ./gradlew -q assembleDebug)
  APK="$APP_DIR/app/build/outputs/apk/debug/app-debug.apk"
fi
du -h "$APK" | awk '{print "完成：" $2 "（" $1 "）"}'

if [ "${1:-}" = "--install" ]; then
  "$SDK/platform-tools/adb" install -r "$APK"
  "$SDK/platform-tools/adb" shell am start -n app.caral/.MainActivity
fi
