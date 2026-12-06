#!/bin/sh
# 下载固定版本的 geo 数据（MetaCubeX/meta-rules-dat），校验 SHA-256 后放到 vendor/geo/。
#
# 为什么随包提供：订阅里的 GEOSITE / GEOIP 规则需要这些文件，缺失时内核会在启动时联网下载，
# 国内直连 GitHub 常常很慢甚至超时（安卓真机实测约 7 KB/s，预检超时失败）。
#
# 只取规则匹配必需的两份：geosite.dat（GEOSITE）与 country.mmdb（GEOIP）。
# geoip.dat 只在 geodata-mode 下使用，ASN 数据只用于 IP-ASN 规则，体积大且少用，不随包。
#
# meta-rules-dat 只有滚动更新的 latest 发布，所以固定的是 release 分支上的提交。
# 升级：COMMIT 取 `gh api repos/MetaCubeX/meta-rules-dat/commits/release --jq .sha`，
#       哈希取同一次发布的资产 digest（`gh api repos/MetaCubeX/meta-rules-dat/releases/latest`）。
set -eu

COMMIT="f378ba89c314450fab523fbe913850b54902d8ab" # 2026-12-06
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/vendor/geo"
mkdir -p "$OUT"

# SHA-256：macOS 用 shasum，Linux / Windows 的 Git Bash 用 sha256sum
sha256() {
  if command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | awk '{print $1}'; else sha256sum "$1" | awk '{print $1}'; fi
}

fetch() {
  name="$1"; sha="$2"
  if [ -f "$OUT/$name" ] && [ "$(sha256 "$OUT/$name")" = "$sha" ]; then
    return
  fi
  tmp="$OUT/.$name.part"
  curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$tmp" \
    "https://raw.githubusercontent.com/MetaCubeX/meta-rules-dat/$COMMIT/$name"
  got="$(sha256 "$tmp")"
  if [ "$got" != "$sha" ]; then
    rm -f "$tmp"
    echo "$name SHA-256 校验失败！期望 $sha，实际 $got" >&2
    exit 1
  fi
  mv "$tmp" "$OUT/$name"
}

fetch geosite.dat  96d7213b0ac12facf99e85375b02b2c719b20b931260957147fbc9f96d535e8e
fetch country.mmdb 4d6e48b9e08fc4e7c5caa7dcda5f12d56648e515dcfc9303954b27c28963dfd9
echo "$COMMIT" > "$OUT/VERSION"
echo "geo 数据就绪：$OUT（$(du -sh "$OUT" | awk '{print $1}')）"
