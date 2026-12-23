#!/bin/sh
# 把 tmp/screenshots/ 里确认过的截图缩小、转成 WebP，放进 docs/screenshots/（README 和使用说明用）。
#   scripts/screenshots-publish.sh [输入目录]     需要 cwebp（brew install webp）
# 输入：<zh-Hans|en>-<light|dark>-<页面>.png    输出：docs/screenshots/<zh|en>/<页面>-<light|dark>.webp
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IN="${1:-$ROOT/tmp/screenshots}"
OUT="$ROOT/docs/screenshots"
mkdir -p "$OUT/zh" "$OUT/en"
for f in "$IN"/*.png; do
  n="$(basename "$f" .png)"
  case "$n" in zh-Hans-*) lang=zh; n="${n#zh-Hans-}" ;; en-*) lang=en; n="${n#en-}" ;; *) continue ;; esac
  look="${n%%-*}"; page="${n#*-}"
  case "$page" in android-*) w=720 ;; menubar) w=0 ;; *) w=1800 ;; esac
  cwebp -quiet -m 6 -q 86 -alpha_q 90 -resize "$w" 0 "$f" -o "$OUT/$lang/$page-$look.webp" 2>/dev/null ||
    cwebp -quiet -m 6 -q 86 -alpha_q 90 "$f" -o "$OUT/$lang/$page-$look.webp" # 菜单栏面板保持原尺寸
done
du -sh "$OUT" | awk '{print "完成：" $2 "（" $1 "）"}'
