#!/usr/bin/env python3
"""由 macOS 版的品牌标志生成 Windows 图标（不重新设计，只换格式）：
    python3 scripts/icon/make-windows-icon.py <logo.png> <apps/windows/Caral/Assets>

源图用 apps/macos/Sources/Caral/Brand/logo.png（无投影的圆角方块，256×256）：Windows 图标不需要 macOS 网格里的留白和投影。
输出 Caral.ico（16–256 多尺寸，内嵌 PNG）与 logo.png（界面里的标志）。缩放用 macOS 自带的 sips，零第三方依赖。
"""
import os
import shutil
import struct
import subprocess
import sys
import tempfile

SIZES = [16, 20, 24, 32, 40, 48, 64, 256]


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    src, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    ico = os.path.join(out, "Caral.ico")
    if os.path.exists(ico) and os.path.getmtime(ico) >= max(os.path.getmtime(src), os.path.getmtime(__file__)):
        return  # 源图与脚本都没变
    images = []
    with tempfile.TemporaryDirectory() as tmp:
        for s in SIZES:
            p = os.path.join(tmp, f"{s}.png")
            subprocess.run(["sips", "-z", str(s), str(s), src, "--out", p], check=True, capture_output=True)
            with open(p, "rb") as f:
                images.append((s, f.read()))
    # ICO：文件头 + 目录项（每项 16 字节）+ 图像数据；尺寸 256 在目录里记为 0
    head = struct.pack("<HHH", 0, 1, len(images))
    offset = len(head) + 16 * len(images)
    entries, data = b"", b""
    for s, png in images:
        d = 0 if s >= 256 else s
        entries += struct.pack("<BBBBHHII", d, d, 0, 0, 1, 32, len(png), offset + len(data))
        data += png
    with open(ico, "wb") as f:
        f.write(head + entries + data)
    shutil.copyfile(src, os.path.join(out, "logo.png"))


if __name__ == "__main__":
    main()
