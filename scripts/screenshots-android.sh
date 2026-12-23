#!/bin/sh
# 生成 README 用的安卓截图：示例数据，在模拟器里运行，不需要也不会连接用户的手机。
#   scripts/screenshots-android.sh <设备序列号，如 emulator-5580> [输出目录]     先运行 scripts/build-android.sh
# 屏幕固定为普通手机的 1080×2400，浅色和深色各拍一套；结束后恢复。
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEV="${1:?需要模拟器序列号，如 emulator-5580}"
case "$DEV" in emulator-*) ;; *) echo "只在模拟器上运行，避免覆盖真机上的 App" >&2; exit 1 ;; esac
OUT="${2:-$ROOT/tmp/screenshots}"
ADB="${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb"
sh_() { "$ADB" -s "$DEV" shell "$@"; }
demo() { sh_ am broadcast -a com.android.systemui.demo -e command "$@" >/dev/null; }
mkdir -p "$OUT"
"$ADB" -s "$DEV" install -r "$ROOT/apps/android/app/build/outputs/apk/debug/app-debug.apk" >/dev/null
sh_ pm grant app.caral android.permission.POST_NOTIFICATIONS 2>/dev/null || true
trap 'sh_ wm size reset; demo exit' EXIT
sh_ wm size 1080x2400
# 状态栏固定为整洁的演示状态
sh_ settings put global sysui_demo_allowed 1
for look in dark light; do
  LOOK="$(echo "$look" | tr a-z A-Z)"
  demo clock -e hhmm 0941
  demo notifications -e visible false
  demo battery -e level 100 -e plugged false
  demo network -e wifi show -e level 4 -e fully true # 不要带 mobile / satellite hide，会多出一个 Wi-Fi 图标
  for lang in zh-Hans en; do
    for page in home nodes smart routing connections subscriptions settings; do
      sh_ am start -S -W -n app.caral/.MainActivity --es demo "$page" --es lang "$lang" --es look "$LOOK" >/dev/null
      sleep 2
      "$ADB" -s "$DEV" exec-out screencap -p > "$OUT/$lang-$look-android-$page.png"
      if [ "$page" = smart ]; then # 一屏放不下，再拍一张滚到底的：时间线、测速和切换记录
        for _ in 1 2 3; do sh_ input swipe 540 1900 540 500 250; done
        sleep 1
        "$ADB" -s "$DEV" exec-out screencap -p > "$OUT/$lang-$look-android-smart-history.png"
      fi
    done
  done
done
echo "已生成，在 $OUT"
