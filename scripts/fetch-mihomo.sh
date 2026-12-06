#!/bin/sh
# 下载固定版本的 mihomo 官方稳定版（MetaCubeX/mihomo，Meta 分支发布），校验 SHA-256 后放到 vendor/mihomo/。
# 升级内核：改 VERSION 和下面的哈希（取自 GitHub Release 资产的 digest），重跑兼容性测试。
set -eu

#
#   scripts/fetch-mihomo.sh                  本机（macOS）内核 → vendor/mihomo/mihomo
#   scripts/fetch-mihomo.sh --android arm64-v8a
#                                            安卓内核 → apps/android/app/src/main/jniLibs/<abi>/libmihomo.so
#                                            （安卓只允许执行 APK 原生库目录里的文件，所以以 .so 名义打包）
VERSION="v1.19.34"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/vendor/mihomo"
NAME="mihomo"

if [ "${1:-}" = "--android" ]; then
  ABI="${2:-arm64-v8a}"
  OUT="$ROOT/apps/android/app/src/main/jniLibs/$ABI"
  NAME="libmihomo.so"
  case "$ABI" in
    arm64-v8a) ASSET="mihomo-android-arm64-v8-$VERSION.gz"; SHA="48a71fc6a68e2909587176e0ab7185d8f2fac298fa96ccdacf30ea86ab2359b5" ;;
    x86_64)    ASSET="mihomo-android-amd64-$VERSION.gz";    SHA="99ce9a0226e12c718e749436d7ae0f35300b6e19f757edd09994efd1eab5d2ff" ;;
    *) echo "暂未为安卓 $ABI 固定哈希，请先补充" >&2; exit 1 ;;
  esac
else
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)  ASSET="mihomo-darwin-arm64-$VERSION.gz"; SHA="1a7a20eca63fbbaec90137717465bfde488d0db2a3a79b8fadebf9b2545b6e4c" ;;
    *) echo "暂未为 $(uname -s)-$(uname -m) 固定哈希，请先补充" >&2; exit 1 ;;
  esac
fi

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

gunzip -c "$TMP/$ASSET" > "$OUT/$NAME"
chmod 755 "$OUT/$NAME"
if [ "$NAME" = "mihomo" ]; then
  echo "$VERSION" > "$OUT/VERSION"
  "$OUT/mihomo" -v | head -1
else
  echo "已下载安卓内核 $VERSION → $OUT/$NAME"
fi
