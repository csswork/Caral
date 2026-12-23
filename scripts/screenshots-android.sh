#!/bin/sh
# 生成 README 用的安卓截图：示例数据，在模拟器里运行，不需要也不会连接用户的手机。
#   scripts/screenshots-android.sh <设备序列号，如 emulator-5580> [输出目录]     先运行 scripts/build-android.sh
# 屏幕按每个页面的内容临时调高，让长页面完整显示；结束后恢复。
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEV="${1:?需要模拟器序列号，如 emulator-5580}"
case "$DEV" in emulator-*) ;; *) echo "只在模拟器上运行，避免覆盖真机上的 App" >&2; exit 1 ;; esac
OUT="${2:-$ROOT/tmp/screenshots}"
ADB="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
mkdir -p "$OUT"
"$ADB" -s "$DEV" install -r "$ROOT/apps/android/app/build/outputs/apk/debug/app-debug.apk" >/dev/null
"$ADB" -s "$DEV" shell pm grant app.caral android.permission.POST_NOTIFICATIONS 2>/dev/null || true
trap '"$ADB" -s "$DEV" shell wm size reset; "$ADB" -s "$DEV" shell am broadcast -a com.android.systemui.demo -e command exit >/dev/null' EXIT
# 状态栏固定为整洁的演示状态
"$ADB" -s "$DEV" shell settings put global sysui_demo_allowed 1
"$ADB" -s "$DEV" shell am broadcast -a com.android.systemui.demo -e command clock -e hhmm 0941 >/dev/null
"$ADB" -s "$DEV" shell am broadcast -a com.android.systemui.demo -e command notifications -e visible false >/dev/null
"$ADB" -s "$DEV" shell am broadcast -a com.android.systemui.demo -e command battery -e level 100 -e plugged false >/dev/null
"$ADB" -s "$DEV" shell am broadcast -a com.android.systemui.demo -e command network -e satellite hide -e mobile hide -e wifi show -e level 4 -e fully true >/dev/null
for lang in zh-Hans en; do
  for item in home:4700 nodes:3700 smart:4600 routing:3550 connections:2400 subscriptions:2400 settings:4850; do
    page="${item%%:*}"
    "$ADB" -s "$DEV" shell wm size "1080x${item##*:}"
    "$ADB" -s "$DEV" shell am start -S -W -n app.caral/.MainActivity --es demo "$page" --es lang "$lang" >/dev/null
    sleep 3
    "$ADB" -s "$DEV" exec-out screencap -p > "$OUT/$lang-android-$page.png"
  done
done
echo "已生成，在 $OUT"
