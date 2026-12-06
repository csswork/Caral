# Caral

> 名字取自狞猫（Caracal）。

轻量、安全、跨平台的代理客户端，兼容 Clash / Clash Meta 订阅。界面原生（macOS SwiftUI，Windows WinUI 3，安卓 Jetpack Compose），核心用 Rust，内核为 mihomo 官方稳定版。

## 目录

| 路径 | 内容 |
|---|---|
| `crates/caral-profile` | 订阅下载、解析（Clash YAML / 节点链接）、引用校验、安全生成运行配置 |
| `crates/caral-core` | 订阅存储（链接在钥匙串）、mihomo 进程与控制接口、系统代理、`Engine` 门面 |
| `crates/caral-ffi` | UniFFI 导出给原生界面（错误以"错误码 + 参数"返回，便于多语言） |
| `crates/caral-helper` | 虚拟网卡特权助手：以 root 运行内核，只转发白名单内的控制请求 |
| `apps/macos` | SwiftUI 主窗口 + 菜单栏；亮/暗/跟随系统；语言包在 `Sources/Caral/i18n/*.json` |
| `apps/windows` | WinUI 3 界面（`Caral`）+ 不依赖 WinUI 的逻辑层（`Caral.Core`，可在 Mac 上测试）；方案与进度见 `docs/windows-port.md` |
| `scripts/` | `fetch-mihomo.sh`（固定版本 + SHA-256 校验）、`build-macos.sh`、`icon/make-icon.swift`（由 `apps/macos/Assets/AppIcon-source.png` 生成 App 图标、App 内标志与菜单栏图标） |

## 开发

```bash
scripts/fetch-mihomo.sh          # 下载内核到 vendor/（首次）
cargo test                       # 单元测试 + 本机 Clash Verge 订阅兼容性测试
cargo test -p caral-core --test e2e -- --ignored --nocapture   # 启动真实内核的端到端测试
scripts/build-macos.sh --run     # 构建并打开 build/Caral.app
```

`build-macos.sh` 会优先用钥匙串里名为「Caral Local Signing」的自签名证书签名（也可用 `CARAL_SIGN_IDENTITY` 指定）。
签名固定后，钥匙串里订阅链接等条目只需「始终允许」一次；用临时签名时每次重新构建都会再次弹出授权框。

调试时可用独立数据目录，避免影响日常使用：

```bash
open -n --env CARAL_DATA_DIR=/tmp/caral-dev build/Caral.app
```

## Windows 版

Rust 核心、C# 绑定和逻辑层在 Mac 上交叉编译并测试，WinUI 界面在 Windows（可以是虚拟机）里编译：

```bash
scripts/build-windows.sh                                              # Mac：caral_ffi.dll（x64/ARM64）、C# 绑定、内核、单元测试
powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Run # Windows：编译并启动
```

推送到 GitHub 后，`.github/workflows/windows.yml` 会在 Windows 运行器上完整构建 x64 / ARM64 并上传可运行的 `Caral.exe`。工具链安装与细节见 `docs/windows-port.md` §6。

## 多语言

每种语言一个扁平 JSON（`键 → 文案`，`{0}` 为参数，`<键>#one` 为数量为 1 时的写法）。
新增语言：复制 `apps/macos/Sources/Caral/i18n/en.json` 为 `<语言代码>.json` 并翻译，
放进源码目录随应用发布，或直接放到 `~/Library/Application Support/Caral/i18n/` 立即生效。
