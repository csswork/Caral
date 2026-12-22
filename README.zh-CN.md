<p align="center">
  <img src="apps/macos/Assets/AppIcon.png" width="128" alt="Caral 图标">
</p>

<h1 align="center">Caral</h1>

<p align="center">
  轻量、安全、原生的代理客户端，兼容 Clash / Clash Meta 订阅。<br>
  macOS · Windows · Android —— Rust 核心，原生界面，内置官方 mihomo 内核。
</p>

<p align="center">
  <a href="README.md">English</a> · <b>简体中文</b>
</p>

<p align="center">
  <a href="https://github.com/csswork/Caral/releases/latest">下载</a> ·
  <a href="#功能">功能</a> ·
  <a href="#从源码构建">构建</a> ·
  <a href="docs/windows-port.md">Windows 说明</a> ·
  <a href="docs/android-port.md">安卓说明</a>
</p>

---

> 名字取自狞猫（Caracal）。

粘贴订阅链接就能用。端口、内核、规则语法都藏在合理的默认值后面；需要深入时，又有规则测试、自定义规则、连接记录、hosts 方案等完整工具——而且在每个平台上都是真正的原生应用。

## 特色

- **各平台原生界面**：macOS 用 SwiftUI，Windows 用 WinUI 3，安卓用 Jetpack Compose。不套 Electron、不用网页视图，占用小。
- **一套 Rust 核心**：订阅解析、配置生成、内核管理、规则、局域网同步、AI 判断都在共享的 Rust 库里，通过 UniFFI 提供给各平台，行为一致。
- **官方 mihomo 内核**：使用上游稳定版，固定版本并在构建时校验 SHA-256。不魔改、不来路不明。
- **凭据不外泄**：订阅链接和 API Key 在 macOS 上存在仅你可读的本机文件里（更新后不再反复弹钥匙串授权框，旧版钥匙串里的会自动搬过来一次），Windows 存在凭据管理器（DPAPI）、安卓存在 Keystore 里，绝不写进日志；拒绝明文 `http://` 订阅链接。
- **默认不需要管理员权限**：先用系统代理；虚拟网卡（TUN）按需开启，由一个小巧的特权助手负责，只转发白名单内的请求，且只为当前用户服务。
- **每个请求都看得明白**：每条连接命中了哪条规则、走了哪个节点一目了然；可以用运行中的内核测试任意域名，一键添加规则。
- **AI 辅助分流（可选）**：让任意 OpenAI 兼容模型判断某个域名该直连、走代理还是拒绝。只发送域名、端口和当前线路，每次请求都需你确认，结果在本地缓存。
- **无服务器的局域网同步**：用一次性 6 位配对码配对设备，在局域网内端到端加密同步订阅、规则与设置，不经过任何服务器。
- **双语且可扩展**：内置英文与简体中文；把 JSON 语言包放进数据目录即可新增语言，无需重新编译。

## 功能

### 连接

- 一键连接 / 断开，记住上次的节点和模式。
- 三种代理模式：**智能**（按规则分流，国内网站直连）、**全局**、**直连**（暂停代理但应用保持运行）。
- 三种接管方式：
  - **系统代理**：浏览器和大多数应用直接可用，无需管理员权限。
  - **TUN 虚拟网卡**：接管全部流量，包括终端和游戏（macOS 需一次性安装助手；安卓使用 `VpnService`）。
  - **仅本地端口**：不改动系统设置，自行把应用指向 `127.0.0.1:<端口>`。
- 实时面板：上下行速率、流量曲线、本次会话用量、运行时间、活动连接、内核版本与内存。
- **出口 IP** 卡片：位置、运营商、ASN、组织、时区。
- **网站测试**：按当前规则测量访问常用网站的真实耗时。
- 启动时自动连接、开机自启、在菜单栏 / 通知区域安静运行。

### 订阅

- 支持 Clash / Clash Meta YAML 订阅与节点分享链接。
- 显示节点数、已用 / 剩余流量和到期时间；定时自动更新，也可手动更新。
- **一键从 Clash Verge 导入**：节点和链接一并导入，不改动 Clash Verge。
- 校验订阅中的引用并安全生成运行配置；过大或格式错误的订阅会给出明确提示。

### 智能选路

- **自动优选**：节点用着变慢、或持续有明显更快的节点时自动换过去；可限定在某个国家 / 地区内。
- **故障切换**：节点连不上时几秒内换到备用节点，进行中的下载不断开；本机断网时不乱切。
- **找最快节点**：实测下载速度，对比后一键采用。
- **多节点并行**：指定的下载网站同时使用 2–3 个节点，多线程下载更快。
- **记住每个网络**：家里、公司、手机流量分别记住最快的节点。不读取 Wi-Fi 名称。
- 24 小时时间线与切换记录；每项都有独立开关，总开关默认关闭。

### 线路

- 按国家 / 地区归类，点一下只看某个国家的节点。
- 按分组展示，带国旗、协议和按延迟着色。
- 列表 / 网格两种布局、可调卡片大小、搜索、按延迟排序。
- 单个或整组测速；菜单栏可快速切换节点。

### 规则

- 浏览订阅的全部规则，按直连 / 代理 / 拒绝筛选，按内容、类型或策略搜索。
- 查看并更新规则集（rule providers）。
- **规则测试**：输入域名或网址，查看内核实际命中的规则（包括 GEOSITE 和规则集）、走的线路和建连耗时。
- **自定义规则**：完整域名、域名后缀、关键字、IP / CIDR 或进程，指向代理、直连、拒绝或指定分组。优先级高于订阅规则，订阅更新后依然保留，可排序、可单独启停。
- **兜底域名**：本地记录没有命中具体规则的域名，可让 AI 批量判断，再把选中的建议添加为自定义规则。

### 连接记录

- 记录每个请求：目标、进程、命中规则、节点、流量与时间。
- 按活动 / 已结束 / 失败筛选，按域名、进程、规则或节点搜索。
- 断开单个或全部连接、复制域名，或直接为它添加规则。

### AI 判断（可选）

- 识别域名背后的服务，并给出带置信度的分流建议。
- 支持任意 OpenAI 兼容接口；API Key 存在仅你可读的本机文件里。
- 隐私优先：只发送域名、端口、当前线路和命中的规则类型——绝不发送 IP、节点、分组或订阅信息。每次请求都需你确认，结果在本地缓存 30 天。

### Hosts（macOS）

- 管理多套 hosts 方案，随时开关，全系统生效。
- 表格或纯文本编辑，逐行启停，检测冲突并逐行校验。
- 不改动系统 hosts 原有内容，Caral 只管理自己的区段。
- **从 SwitchHosts 导入**，并保留各方案的开关状态。
- 已启用方案中的域名可自动绕过代理，保证 hosts 生效。

### 局域网同步

- 发现同一网络中的其他 Caral 设备，用一次性 6 位配对码配对。
- 在 Mac、Windows、安卓之间同步订阅、自定义规则和设置。
- 端到端加密，配对后固定对方身份，不经过服务器。同步 AI API Key 需要双方单独开启。

### 系统集成（macOS）

- 菜单栏：连接开关、模式、快速选节点、「复制终端代理命令」。
- 系统代理排除：本机 / 局域网地址、自定义域名、IP 与 CIDR 网段。
- **系统代理守护**：其他应用改动系统代理后自动恢复。
- 允许局域网设备：让手机、电视把这台 Mac 当作代理。
- 浅色、深色或跟随系统；界面缩放（⌘= / ⌘− / ⌘0）。

## 平台支持

| 平台 | 界面 | 状态 | 说明 |
|---|---|---|---|
| macOS 14+（Apple 芯片） | SwiftUI | ✅ 功能完整 | 主窗口 + 菜单栏，特权助手实现 TUN，hosts 方案 |
| Windows 10 2004+（x64 / ARM64） | WinUI 3 | 🟡 预览 | 无需管理员、免安装；TUN、hosts、AI 界面后续补齐 |
| Android 8.0+（arm64） | Jetpack Compose | 🟡 预览 | 通过 `VpnService` 实现 TUN；AI 判断界面与 hosts 后续补齐 |

详细进度见 [docs/windows-port.md](docs/windows-port.md) 与 [docs/android-port.md](docs/android-port.md)。

## 安装

从 [Releases](https://github.com/csswork/Caral/releases/latest) 下载最新版本。

- **macOS**：解压后把 `Caral.app` 拖进「应用程序」。目前尚未公证，首次打开请右键选择「打开」，或运行：

  ```bash
  xattr -dr com.apple.quarantine /Applications/Caral.app
  ```

- **Windows**：把 `Caral-win-x64.zip` 或 `Caral-win-arm64.zip` 解压到任意位置，运行 `Caral.exe`。无需安装，无需管理员权限。Caral 使用系统共享的微软 Windows App Runtime；电脑上没有时，首次启动会提示下载官方安装包（每台电脑只需装一次）。
- **安卓**：安装 APK，首次连接时允许 VPN 权限。

## 安全与隐私

- 订阅链接和 API Key 只存在系统凭据库里，绝不写进日志。
- 只接受 `https://` 订阅链接，下载大小有上限。
- 内置的 mihomo 内核固定版本并校验 SHA-256。
- macOS 的 TUN 助手以 root 运行内核，但只转发当前用户发出的白名单内控制请求；可随时在设置中移除。
- 兜底域名历史与 AI 缓存只保存在本地数据目录（仅你本人可读）。
- 无遥测、无账号、没有我们自己的服务器。

## 从源码构建

环境：Rust（stable）；macOS 需 Xcode；Windows 需 .NET 10；安卓需 Android SDK / NDK。

```bash
scripts/fetch-mihomo.sh          # 下载固定版本的内核到 vendor/（首次）
cargo test                       # 单元测试 + 订阅兼容性测试
cargo test -p caral-core --test e2e -- --ignored --nocapture   # 启动真实内核的端到端测试
scripts/build-macos.sh --run     # 构建并打开 build/Caral.app
```

`build-macos.sh` 会优先用钥匙串里名为「Caral Local Signing」的自签名证书签名（也可用 `CARAL_SIGN_IDENTITY` 指定）。凭据存在数据目录的私有文件里而不是钥匙串，因为没有 Team ID 的 App 每次重新构建后钥匙串都会重新询问授权。

调试时可用独立数据目录，避免影响日常使用：

```bash
open -n --env CARAL_DATA_DIR=/tmp/caral-dev build/Caral.app
```

### Windows

Rust 核心、C# 绑定和逻辑层在 Mac 上交叉编译并测试，WinUI 界面在 Windows（可以是虚拟机）里编译：

```bash
scripts/build-windows.sh                                               # Mac：caral_ffi.dll（x64/ARM64）、C# 绑定、内核、单元测试
powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Run # Windows：编译并启动
```

推送到 GitHub 后，`.github/workflows/windows.yml` 会在 Windows 运行器上完整构建 x64 / ARM64 并上传可运行的 `Caral.exe`。工具链安装与细节见 [docs/windows-port.md](docs/windows-port.md) §6。

### 安卓

```bash
scripts/build-android.sh         # 编译 cmfa 变体 mihomo、Rust 核心、Kotlin 绑定并打包 APK
```

## 目录

| 路径 | 内容 |
|---|---|
| `crates/caral-profile` | 订阅下载、解析（Clash YAML / 节点链接）、引用校验、安全生成运行配置 |
| `crates/caral-core` | 订阅存储（链接在系统凭据库）、mihomo 进程与控制接口、系统代理、规则、局域网同步、AI；`Engine` 门面 |
| `crates/caral-ffi` | UniFFI 导出给原生界面（错误以「错误码 + 参数」返回，便于多语言） |
| `crates/caral-helper` | 虚拟网卡特权助手：以 root 运行内核，只转发白名单内的控制请求 |
| `apps/macos` | SwiftUI 主窗口 + 菜单栏；语言包在 `Sources/Caral/i18n/*.json` |
| `apps/windows` | WinUI 3 界面（`Caral`）+ 不依赖 WinUI 的逻辑层（`Caral.Core`，可在 Mac 上测试） |
| `apps/android` | Jetpack Compose 界面、`VpnService`、基于 Keystore 的凭据存储 |
| `scripts/` | `fetch-mihomo.sh` / `fetch-geo.sh`（固定版本 + SHA-256 校验）、各平台构建脚本、图标生成 |

## 多语言

每种语言一个扁平 JSON（`键 → 文案`，`{0}` 为参数，`<键>#one` 为数量为 1 时的写法）。
新增语言：复制 `apps/macos/Sources/Caral/i18n/en.json` 为 `<语言代码>.json` 并翻译，放进源码目录随应用发布，或直接放到 `~/Library/Application Support/Caral/i18n/` 立即生效。

欢迎提交新语言的翻译。

## 致谢

- [mihomo](https://github.com/MetaCubeX/mihomo) —— 代理内核
- [meta-rules-dat](https://github.com/MetaCubeX/meta-rules-dat) —— GeoSite / GeoIP 数据
- [UniFFI](https://github.com/mozilla/uniffi-rs) —— Rust ↔ Swift / Kotlin / C# 绑定
- [Twemoji Mozilla](https://github.com/mozilla/twemoji-colr) —— Windows 上的国旗 emoji

## 许可证

Caral 自己的代码以 [MIT 许可证](LICENSE) 发布。

第三方组件沿用各自的许可证。发布包里附带的 [mihomo](https://github.com/MetaCubeX/mihomo/tree/v1.19.34) 内核（作为独立程序运行）和 [meta-rules-dat](https://github.com/MetaCubeX/meta-rules-dat) 数据均为 GPL-3.0，源码见对应链接。
