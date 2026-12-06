#!/bin/sh
# 下载固定版本的 mihomo 官方稳定版（MetaCubeX/mihomo，Meta 分支发布），校验 SHA-256 后放到 vendor/mihomo/。
# 升级内核：改 VERSION 和下面的哈希（取自 GitHub Release 资产的 digest），重跑兼容性测试。
set -eu

# 安卓内核不从这里下载：官方安卓二进制无法在非 root 设备上开虚拟网卡，改用 scripts/build-mihomo-android.sh 从源码编译。
VERSION="v1.19.34"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/vendor/mihomo"

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)  ASSET="mihomo-darwin-arm64-$VERSION.gz"; SHA="1a7a20eca63fbbaec90137717465bfde488d0db2a3a79b8fadebf9b2545b6e4c" ;;
  *) echo "暂未为 $(uname -s)-$(uname -m) 固定哈希，请先补充" >&2; exit 1 ;;
esac

mkdir -p "$OUT"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

curl --proto '=https' --tlsv1.2 -fL --retry 3 -o "$TMP/$ASSET" \
  "https://github.com/MetaCubeX/mihomo/releases/download/$VERSION/$ASSET"

GOT="$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}')"
if [ "$GOT" != "$SHA" ]; then
  echo "SHA-256 校验失败！期望 $SHA，实际 $GOT" >&2
  exit 1
fi

gunzip -c "$TMP/$ASSET" > "$OUT/mihomo"
chmod 755 "$OUT/mihomo"
echo "$VERSION" > "$OUT/VERSION"
"$OUT/mihomo" -v | head -1
