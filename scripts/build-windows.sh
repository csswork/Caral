#!/bin/sh
# 在 macOS 上准备 Windows 版：Rust 核心交叉编译成 caral_ffi.dll → C# 绑定 → 内核与 geo 数据 → 逻辑层编译与单元测试。
# WinUI 3 界面工程（apps/windows/Caral）的 XAML 编译器只能在 Windows 上运行：本脚本把它需要的原生文件
# 放到 build/windows/<rid>/，在 Windows（或虚拟机里共享的这个目录）上执行 scripts/build-windows.ps1 即可。
#
#   scripts/build-windows.sh            x64 + ARM64
#   scripts/build-windows.sh x64        只构建一种架构（x64 | arm64）
#   CARAL_SKIP_TESTS=1 ...              跳过逻辑层单元测试
#
# 依赖（一次性）：brew install llvm lld cmake ninja nasm；rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc；
#   cargo install cargo-xwin；cargo install uniffi-bindgen-cs --git https://github.com/NordSecurity/uniffi-bindgen-cs --tag v0.12.1+v0.32.2；
#   .NET 10 SDK（~/.dotnet 或 PATH 中的 dotnet）。cargo-xwin 首次运行会下载微软 CRT 与 Windows SDK（需接受其许可协议）。
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
. "$HOME/.cargo/env" 2>/dev/null || true
export PATH="/opt/homebrew/opt/llvm/bin:/opt/homebrew/opt/lld/bin:$HOME/.dotnet:$PATH"
export XWIN_ACCEPT_LICENSE=1

WIN="$ROOT/apps/windows"
OUT="$ROOT/build/windows"
ARCHS="${1:-x64 arm64}"

echo "==> 1/5 生成 C# 绑定"
cargo build --release -p caral-ffi
mkdir -p "$WIN/Caral.Core/Ffi" "$ROOT/build/uniffi-cs"
uniffi-bindgen-cs --library target/release/libcaral_ffi.dylib \
  -c crates/caral-ffi/uniffi.toml --no-format -o "$ROOT/build/uniffi-cs" >/dev/null
# 生成的代码不归我们维护：关闭它的编译警告（工程开启了警告即错误）
{ echo "#pragma warning disable"; cat "$ROOT/build/uniffi-cs/caral_ffi.cs"; } > "$WIN/Caral.Core/Ffi/CaralFfi.cs"

echo "==> 2/5 交叉编译 Rust 核心（$ARCHS）"
for a in $ARCHS; do
  case "$a" in
    x64) T=x86_64-pc-windows-msvc ;;
    arm64) T=aarch64-pc-windows-msvc ;;
    *) echo "未知架构 $a（可用 x64 | arm64）" >&2; exit 1 ;;
  esac
  cargo xwin build --release -p caral-ffi --lib --target "$T"
  mkdir -p "$OUT/win-$a"
  cp "target/$T/release/caral_ffi.dll" "$OUT/win-$a/"
done

echo "==> 3/5 内核与 geo 数据"
"$ROOT/scripts/fetch-mihomo.sh" --windows >/dev/null
"$ROOT/scripts/fetch-geo.sh" >/dev/null
for a in $ARCHS; do
  d="$OUT/win-$a"
  cp "$ROOT/vendor/mihomo/windows-$a/mihomo.exe" "$d/"
  cp "$ROOT/vendor/geo/geosite.dat" "$d/geosite.dat"
  cp "$ROOT/vendor/geo/country.mmdb" "$d/Country.mmdb"
done

echo "==> 4/5 语言包与图标"
# 语言包与 macOS 版共用同一份；Windows 专属的少量改写在 apps/windows/i18n-windows/
rm -rf "$OUT/i18n" "$OUT/i18n-windows"
mkdir -p "$OUT/i18n" "$OUT/i18n-windows"
cp "$ROOT/apps/macos/Sources/Caral/i18n/"*.json "$OUT/i18n/"
cp "$WIN/i18n-windows/"*.json "$OUT/i18n-windows/"
python3 "$ROOT/scripts/icon/make-windows-icon.py" "$ROOT/apps/macos/Sources/Caral/Brand/logo.png" "$WIN/Caral/Assets"

echo "==> 5/5 编译逻辑层并运行单元测试（在本机加载 libcaral_ffi.dylib）"
# 在 apps/windows 下运行：那里的 global.json 指定了 SDK 版本与测试运行器
(
  cd "$WIN"
  dotnet build Caral.Core.Tests -c Release -v quiet -nologo
  if [ "${CARAL_SKIP_TESTS:-}" != "1" ]; then
    dotnet test --project Caral.Core.Tests -c Release --no-build
  fi
)

echo
echo "完成。原生文件在 $OUT/win-<架构>/。"
echo "在 Windows 上（可直接用共享的这个目录）运行："
printf '%s\n' '  powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1'
