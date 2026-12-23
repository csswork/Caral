#!/bin/sh
# 生成 README 用的 macOS 截图：示例数据，不会读取或改动日常使用的 Caral。
#   scripts/screenshots.sh [输出目录]     先运行 scripts/build-macos.sh
# 用 build/Caral.app 的副本运行，换成单独的 bundle ID（偏好设置互不影响）和临时数据目录。
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/tmp/screenshots}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT"
ditto "$ROOT/build/Caral.app" "$WORK/CaralShots.app"
plutil -replace CFBundleIdentifier -string dev.caral.Screenshots "$WORK/CaralShots.app/Contents/Info.plist"
codesign --force --deep --sign - "$WORK/CaralShots.app" 2>/dev/null
defaults delete dev.caral.Screenshots >/dev/null 2>&1 || true
CARAL_DATA_DIR="$WORK/data" CARAL_SNAPSHOT_DIR="$OUT" CARAL_SNAPSHOT_ONLY=readme "$WORK/CaralShots.app/Contents/MacOS/Caral"
defaults delete dev.caral.Screenshots >/dev/null 2>&1 || true
ls "$OUT" | wc -l | awk '{print "已生成 " $1 " 张，在 '"$OUT"'"}'
