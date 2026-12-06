#!/bin/sh
# 下载固定版本的 mihomo 官方稳定版（MetaCubeX/mihomo，Meta 分支发布），校验 SHA-256 后放到 vendor/mihomo/。
#   scripts/fetch-mihomo.sh             本机（macOS）内核
#   scripts/fetch-mihomo.sh --windows   Windows x64 / ARM64 内核
# 升级内核：改 VERSION 和下面的哈希（取自 GitHub Release 资产的 digest），重跑兼容性测试。
set -eu

# 安卓内核不从这里下载：官方安卓二进制无法在非 root 设备上开虚拟网卡，改用 scripts/build-mihomo-android.sh 从源码编译。
VERSION="v1.19.34"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/vendor/mihomo"

# SHA-256：macOS 用 shasum，Linux / Windows 的 Git Bash 用 sha256sum
sha256() {
  if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | awk '{print $1}'; else sha256sum "$1" | awk '{print $1}'; fi
}

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

download() {
  curl --proto '=https' --tlsv1.2 -fL --retry 3 -o "$TMP/$1" \
    "https://github.com/MetaCubeX/mihomo/releases/download/$VERSION/$1"
  got="$(sha256 "$TMP/$1")"
  if [ "$got" != "$2" ]; then
    echo "$1 SHA-256 校验失败！期望 $2，实际 $got" >&2
    exit 1
  fi
}

# Windows 版（可在 macOS 上下载，供 scripts/build-windows.sh 打包）：
#   x64 用 compatible（GOAMD64=v1）构建，老 CPU 与 ARM 版 Windows 的 x64 模拟都能运行
#   vendor/mihomo/windows-x64/mihomo.exe、vendor/mihomo/windows-arm64/mihomo.exe
if [ "${1:-}" = "--windows" ]; then
  for pair in \
    "x64 mihomo-windows-amd64-compatible-$VERSION.zip cd6738d4648cc1a5f48049a1343b697ab510889d648f045c5c780fc1ab443a79" \
    "arm64 mihomo-windows-arm64-$VERSION.zip 076cb04a21377675bcf009b8d1dd83006ce2464aa537e37bce1faf6d3504f554"; do
    set -- $pair
    dir="$OUT/windows-$1"
    if [ "$(cat "$dir/VERSION" 2>/dev/null)" = "$VERSION" ] && [ -f "$dir/mihomo.exe" ]; then
      continue
    fi
    download "$2" "$3"
    rm -rf "$TMP/unzip" && mkdir -p "$TMP/unzip" "$dir"
    # Windows 的 Git Bash 没有 unzip 时用 Python 解压
    if command -v unzip >/dev/null 2>&1; then
      unzip -q "$TMP/$2" -d "$TMP/unzip"
    else
      python -m zipfile -e "$TMP/$2" "$TMP/unzip" 2>/dev/null || python3 -m zipfile -e "$TMP/$2" "$TMP/unzip"
    fi
    exe="$(find "$TMP/unzip" -name '*.exe' | head -1)"
    [ -n "$exe" ] || { echo "$2 中没有找到 exe" >&2; exit 1; }
    cp "$exe" "$dir/mihomo.exe"
    echo "$VERSION" > "$dir/VERSION"
    echo "mihomo $VERSION windows-$1 就绪"
  done
  exit 0
fi

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)  ASSET="mihomo-darwin-arm64-$VERSION.gz"; SHA="1a7a20eca63fbbaec90137717465bfde488d0db2a3a79b8fadebf9b2545b6e4c" ;;
  *) echo "暂未为 $(uname -s)-$(uname -m) 固定哈希，请先补充" >&2; exit 1 ;;
esac

mkdir -p "$OUT"

download "$ASSET" "$SHA"

gunzip -c "$TMP/$ASSET" > "$OUT/mihomo"
chmod 755 "$OUT/mihomo"
echo "$VERSION" > "$OUT/VERSION"
"$OUT/mihomo" -v | head -1
