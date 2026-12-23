#!/bin/sh
# 从 mihomo 官方源码编译安卓内核（cmfa 变体），放到 apps/android/app/src/main/jniLibs/<abi>/libmihomo.so。
#
# 为什么不用官方发布的安卓二进制：它按 `android && !cmfa` 编译，开虚拟网卡时一定会读
# /data/system/packages.xml（只有 root 能读），普通应用里无法启动 TUN。加上 cmfa 构建标签后这一步被跳过。
# 详见 docs/android-port.md §11。
#
# 另外加入一个自己的文件 scripts/mihomo-android/owner_android.go（识别连接属于哪个应用，用 -overlay 编译进去，
# 不改动源码目录）。
#
# 来源校验：源码按固定 tag 拉取，并核对 tag 指向的 commit；Go 依赖由仓库里的 go.sum 校验。
# 编译参数与官方 CI（.github/workflows/build.yml）一致，只多了 cmfa 标签、上面那个文件与版本号后缀。
# 升级内核：改 VERSION 和 COMMIT（`gh api repos/MetaCubeX/mihomo/git/ref/tags/<tag>`），重跑安卓端到端验证。
#
#   scripts/build-mihomo-android.sh [arm64-v8a|x86_64]
set -eu

VERSION="v1.19.34"
COMMIT="0455d0d28c4526937380505153e65a843d8612e8"
ABI="${1:-arm64-v8a}"
API=26 # 与 App 的 minSdk 一致

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/apps/android/app/src/main/jniLibs/$ABI"
SDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)}"
[ -d "$NDK" ] || { echo "找不到 NDK" >&2; exit 1; }
command -v go >/dev/null || PATH="/opt/homebrew/bin:$PATH"
command -v go >/dev/null || { echo "找不到 Go，请先安装（brew install go）" >&2; exit 1; }

case "$ABI" in
  arm64-v8a) GOARCH=arm64; TRIPLE=aarch64-linux-android ;;
  x86_64)    GOARCH=amd64; TRIPLE=x86_64-linux-android ;;
  *) echo "不支持的 ABI：$ABI" >&2; exit 1 ;;
esac

SRC="$ROOT/build/mihomo-src/$VERSION"
if [ ! -d "$SRC/.git" ]; then
  rm -rf "$SRC"
  git clone --quiet --depth 1 --branch "$VERSION" https://github.com/MetaCubeX/mihomo.git "$SRC"
fi
GOT="$(git -C "$SRC" rev-parse HEAD)"
if [ "$GOT" != "$COMMIT" ]; then
  echo "源码校验失败！$VERSION 应指向 $COMMIT，实际 $GOT" >&2
  exit 1
fi

OVERLAY="$(mktemp)"
trap 'rm -f "$OVERLAY"' EXIT
printf '{"Replace":{"%s":"%s"}}' "$SRC/component/process/caral_owner_android.go" "$ROOT/scripts/mihomo-android/owner_android.go" > "$OVERLAY"

mkdir -p "$OUT"
echo "==> 编译 mihomo $VERSION（cmfa，$ABI，API $API，$(go version | awk '{print $3}')）"
(
  cd "$SRC"
  GOOS=android GOARCH="$GOARCH" CGO_ENABLED=1 GOTOOLCHAIN=local GOFLAGS=-mod=readonly \
  CC="$NDK/toolchains/llvm/prebuilt/darwin-x86_64/bin/$TRIPLE$API-clang" \
  go build -overlay "$OVERLAY" -tags "with_gvisor,cmfa" -trimpath -buildvcs=false \
    -ldflags "-X 'github.com/metacubex/mihomo/constant.Version=$VERSION-caral-cmfa' -w -s -buildid=" \
    -o "$OUT/libmihomo.so" .
)
chmod 755 "$OUT/libmihomo.so"
echo "完成：$OUT/libmihomo.so（$(du -h "$OUT/libmihomo.so" | awk '{print $1}')）"
