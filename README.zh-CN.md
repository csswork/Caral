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
  <a href="#智能选路">智能选路</a> ·
  <a href="#功能">功能</a> ·
  <a href="#从源码构建">构建</a> ·
  <a href="docs/windows-port.md">Windows 说明</a> ·
  <a href="docs/android-port.md">安卓说明</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/home-dark.webp">
    <img src="docs/screenshots/zh/home-light.webp" width="860" alt="Caral 连接页：当前节点、代理模式、流量曲线、网站测试和出口 IP">
  </picture>
</p>

粘贴订阅链接就能用。端口、内核和规则语法都有合理的默认值；想细调时，可以按应用分流、限定国家、测试规则、查看每条连接。

> 名字取自狞猫（Caracal）。截图中的节点、IP、设备和用量均为示例数据。

## 特色

- **[智能选路](#智能选路)**：节点变慢或失效时自动换到更好的，可限定在一个国家内，每次切换都有记录。
- **按应用分流**：直接选“Netflix 走新加坡”“AI 服务走日本”，不用写规则。
- **选国家就够了**：自动使用该国家最快的节点；节点不可用时换到同一国家的下一个，不会跑到别的国家。
- **多个订阅一起用**：节点合并到一处，规则和分组以主订阅为准。
- **每个平台都是原生界面**：macOS 用 SwiftUI，Windows 用 WinUI 3，安卓用 Jetpack Compose，不套网页。
- **官方 mihomo 内核**：固定版本，构建时校验 SHA-256。
- **没有账号、遥测和服务器**：订阅链接和 API Key 只保存在本机，不写进日志；设备之间在局域网内直接加密同步。

## 智能选路

**节点变慢或坏了，Caral 自动换到更好的，你不用管。**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/smart-dark.webp">
    <img src="docs/screenshots/zh/smart-light.webp" width="860" alt="Caral 智能选路页：自动优选、记住每个网络、故障切换和多节点并行">
  </picture>
</p>

| 你遇到的情况 | Caral 会做什么 |
|---|---|
| 节点突然连不上 | 实测确认后换到最快的备用节点，不会主动断开还在传输的下载 |
| 下载越来越慢 | 实际下载对比，确实有更快的节点才换 |
| 一直有更快的节点 | 连续几轮都明显更快才换，不会来回跳 |
| 自己断网了 | 识别出是本机网络的问题，不乱切 |
| 从家里到公司 | 直接用上次在这个网络里最快的节点，不读取 Wi-Fi 名称 |
| 从指定的网站下载大文件 | 同时使用 2–3 个节点，适合多线程下载 |

- **可以限定国家**：只在你选的国家或地区里换，减少出口 IP 变化带来的麻烦。
- **看实际速度，不只看延迟**：“找最快节点”会真正下载一段来对比，每次最多用 40 MB 流量。
- **每次切换都有记录**：24 小时时间线标出用过的节点，切换记录写明原因。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/smart-history-dark.webp">
    <img src="docs/screenshots/zh/smart-history-light.webp" width="860" alt="智能选路页下半部分：24 小时时间线、实测下载速度对比和切换记录">
  </picture>
</p>

默认关闭，在 **线路 → 智能选路** 里打开，每一项都能单独开关。macOS、Windows 和安卓都支持。

📖 **[查看智能选路使用说明](docs/guide/smart-routing.zh-CN.md)**：什么时候会切换、消耗多少流量、怎样固定节点。

## 功能

### 连接

- 一键连接，记住上次的节点和模式。
- 三种代理模式：**智能分流**（按规则走，国内网站直连）、**全局代理**、**直连**。
- 三种接管方式：
  - **系统代理**：浏览器和大多数应用直接可用，不需要管理员权限。
  - **虚拟网卡（TUN）**：接管全部流量，包括终端和游戏。macOS 需安装一次助手，安卓使用系统 VPN。
  - **仅本地端口**：不改系统设置，自行把应用指向 `127.0.0.1:<端口>`。
- **FakeIP**：虚拟网卡开启时出现在首页，默认关闭。它用临时地址回应 DNS 查询，让代理网站打开更快；不兼容的域名可以排除。
- 首页显示实时速度、流量曲线、活动连接、出口 IP，以及打开常用网站的实际耗时。

### 分流

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/routing-dark.webp">
    <img src="docs/screenshots/zh/routing-light.webp" width="860" alt="Caral 分流页：每个应用使用的线路、新发现的应用和高级选项">
  </picture>
</p>

- **按应用设置线路**：可选跟随主线路、某个国家最快的节点、指定节点、直连或拒绝。内置 120 多个常用应用和类别，也可以用域名或 IP 段自己建一个。
- **自动换节点**：选了国家后，Caral 会测试该国家的全部节点并使用最快的；节点失效时几秒内换到下一个。不开“智能选路”也有效。
- **新发现**：列出最近用到但还没设置的应用，可以逐个设置，或一次保持现状。
- **批量修改与撤销**：可多选应用一起改，改错了能撤销。
- **例外域名**：点开应用可以看到最近访问的域名，并单独修改其中一个。在电脑上还可以让整个程序都走同一条线路。
- **高级**：测试一个网址会命中哪条规则、走哪条线路；批量粘贴手写规则；查看完整规则表和规则集。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/routing-app-dark.webp">
    <img src="docs/screenshots/zh/routing-app-light.webp" width="860" alt="Telegram 的分流设置：线路、整个程序和最近访问的域名">
  </picture>
</p>

### 线路

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/nodes-dark.webp">
    <img src="docs/screenshots/zh/nodes-light.webp" width="860" alt="Caral 节点列表：按国家筛选，显示协议和延迟">
  </picture>
</p>

- 按国家或地区筛选，支持搜索、按延迟排序、列表和网格两种布局。
- 可测试单个节点或全部节点；在 macOS 菜单栏也能快速切换。

### 订阅

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/subscriptions-dark.webp">
    <img src="docs/screenshots/zh/subscriptions-light.webp" width="860" alt="Caral 订阅页：两个订阅合并使用，显示用量和到期时间">
  </picture>
</p>

- 支持 Clash / Clash Meta YAML 订阅和节点分享链接，只接受 `https://` 订阅地址。
- 可以同时启用多个订阅；也可以随时改为只用其中一个。
- 显示节点数、已用流量和到期时间，支持定时或手动更新。
- macOS 和 Windows 可从 Clash Verge 导入，不改动原来的配置。

### 连接记录

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/connections-dark.webp">
    <img src="docs/screenshots/zh/connections-light.webp" width="860" alt="Caral 连接记录：目标、程序、命中的规则、线路、流量和时间">
  </picture>
</p>

- 查看每个请求来自哪个程序、命中哪条规则、走了哪个节点、用了多少流量。
- 按活动、已结束或失败筛选，也可以搜索、断开连接，或直接为某个域名添加规则。

### Hosts（macOS）

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/hosts-dark.webp">
    <img src="docs/screenshots/zh/hosts-light.webp" width="860" alt="Caral Hosts 页：多套方案和表格编辑器">
  </picture>
</p>

- 保存多套 hosts 方案并随时开关，可用表格或纯文本编辑。
- 只管理 Caral 自己的区段，不改动系统原有内容；支持从 SwitchHosts 导入。

### AI 判断（可选，macOS）

- 识别域名属于什么服务，并建议直连、代理或拒绝；没认出的域名可以批量判断。
- 支持任意 OpenAI 兼容接口。
- 只发送域名、端口、当前线路和命中的规则类型，不发送 IP、节点、分组或订阅信息。每次发送前都需你确认，结果在本机缓存 30 天。

### 互传

自己的 Mac、Windows 和安卓设备在同一网络里直接连起来，传送全程加密，不经过服务器。

- **自动配对**：在两台设备的“互传”页都点“配对设备”，几秒内自动连上，不需要验证码。配对限时 5 分钟，只有同样开启了配对的设备才会连上，请在信任的网络里进行。
- **收发文字和文件**：发送文字、图片、文件，电脑上还能发送文件夹，不限大小。收到时弹出提醒：文字可以直接复制，文件和图片可以另存为或打开目录；文件会自动存到“下载”，全部内容都能在“记录”里找到。
- **同步剪贴板**：在一台设备上复制，在另一台直接粘贴，支持文字、图片和 100 MB 以内的文件。默认关闭，每台设备都要打开；密码管理器标记为保密的内容不会同步。
- **同步配置**：订阅、手写规则、节点选择、代理模式和 AI 设置保持一致；AI 的 API Key 需要两边都开启才会同步。“分流”页里按应用做的设置目前不同步。

三个子功能各有开关。安卓不允许后台读取剪贴板，在手机上复制后要打开一下 Caral 才会发出；也可以在任意应用里用“分享 → Caral”。

### macOS 集成

<table>
  <tr>
    <td width="42%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/menubar-dark.webp"><img src="docs/screenshots/zh/menubar-light.webp" alt="Caral 菜单栏面板：连接开关、代理模式和快速选节点"></picture></td>
    <td valign="top">
      <ul>
        <li>菜单栏里可以开关连接、切换模式和节点、复制终端代理命令。</li>
        <li>系统代理被其他软件改掉时自动恢复，也可以排除指定域名和 IP 段。</li>
        <li>允许手机、电视通过这台 Mac 上网。</li>
        <li>开机启动、启动后自动连接，记住窗口的位置和大小。</li>
        <li>浅色、深色或跟随系统；界面大小可调。</li>
      </ul>
    </td>
  </tr>
</table>

<details>
<summary><b>查看设置页</b></summary>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/settings-dark.webp">
    <img src="docs/screenshots/zh/settings-light.webp" width="860" alt="Caral 设置页：外观、语言、界面大小和接管方式">
  </picture>
</p>

</details>

## 安卓版

<table>
  <tr>
    <td align="center" valign="top" width="25%"><b>连接</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-home-dark.webp"><img src="docs/screenshots/zh/android-home-light.webp" alt="安卓版连接页"></picture></td>
    <td align="center" valign="top" width="25%"><b>智能选路</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-smart-dark.webp"><img src="docs/screenshots/zh/android-smart-light.webp" alt="安卓版智能选路页"></picture></td>
    <td align="center" valign="top" width="25%"><b>时间线与切换记录</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-smart-history-dark.webp"><img src="docs/screenshots/zh/android-smart-history-light.webp" alt="安卓版智能选路的时间线和切换记录"></picture></td>
    <td align="center" valign="top" width="25%"><b>分流</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-routing-dark.webp"><img src="docs/screenshots/zh/android-routing-light.webp" alt="安卓版分流页"></picture></td>
  </tr>
  <tr>
    <td align="center" valign="top" width="25%"><b>线路</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-nodes-dark.webp"><img src="docs/screenshots/zh/android-nodes-light.webp" alt="安卓版节点列表"></picture></td>
    <td align="center" valign="top" width="25%"><b>连接记录</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-connections-dark.webp"><img src="docs/screenshots/zh/android-connections-light.webp" alt="安卓版连接记录"></picture></td>
    <td align="center" valign="top" width="25%"><b>订阅</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-subscriptions-dark.webp"><img src="docs/screenshots/zh/android-subscriptions-light.webp" alt="安卓版订阅页"></picture></td>
    <td align="center" valign="top" width="25%"><b>设置</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/zh/android-settings-dark.webp"><img src="docs/screenshots/zh/android-settings-light.webp" alt="安卓版设置页"></picture></td>
  </tr>
</table>

## 平台支持

| 平台 | 界面 | 状态 | 说明 |
|---|---|---|---|
| macOS 14+（Apple 芯片） | SwiftUI | ✅ 功能完整 | 主窗口与菜单栏，包含全部功能 |
| Windows 10 2004+（x64 / ARM64） | WinUI 3 | 🟡 预览 | 免安装；暂无虚拟网卡、FakeIP、Hosts 和 AI 判断 |
| Android 8.0+（arm64） | Jetpack Compose | 🟡 预览 | 通过系统 VPN 接管流量；暂无 Hosts 和 AI 判断，不能按程序分流 |

智能选路和分流在三个平台上都可以用。详细进度见 [Windows 移植方案](docs/windows-port.md) 与 [安卓移植方案](docs/android-port.md)。

## 安装

从 [Releases](https://github.com/csswork/Caral/releases/latest) 下载对应的文件，`SHA256SUMS` 可用来核对下载是否完整。

| 平台 | 文件 | 安装方法 |
|---|---|---|
| macOS | `Caral-mac-arm64.zip` | 解压后把 `Caral.app` 拖进“应用程序” |
| Windows | `Caral-win-x64.zip` 或 `Caral-win-arm64.zip` | 解压到任意位置，运行 `Caral.exe` |
| 安卓 | `Caral-android-arm64.apk` | 安装 APK，首次连接时允许 VPN 权限 |

**macOS 首次打开**：Caral 尚未公证，系统可能会拦截。可在“系统设置 → 隐私与安全性”里选择仍要打开，或运行：

```bash
xattr -dr com.apple.quarantine /Applications/Caral.app
```

**Windows**：安装包自带全部运行时，解压后直接运行 `Caral.exe`，不需要另外安装任何东西。

## 安全与隐私

- 订阅链接和 API Key 的保存位置：macOS 是仅你可读的本机文件，Windows 是凭据管理器，安卓由 Keystore 加密。它们都不会写进日志。
- 订阅只接受 `https://`，下载大小有上限，生成运行配置前会校验内容。
- macOS 的虚拟网卡助手以 root 运行内核，只转发当前用户发出的白名单内请求，可随时在设置中卸载。
- 访问记录、未识别的域名和 AI 缓存只保存在本机。
- 出口 IP、网站测试和测速会访问对应的第三方网站，例如 ipinfo.io 和 Cloudflare。

## 文档

| 文档 | 内容 |
|---|---|
| [智能选路使用说明](docs/guide/smart-routing.zh-CN.md) | 开启方法、切换条件、流量消耗、固定节点 |
| [智能选路方案](docs/smart-routing.md) | 实现细节、判断阈值和测试结果 |
| [Windows 移植方案](docs/windows-port.md) | 架构、工具链和进度 |
| [安卓移植方案](docs/android-port.md) | 架构、内核编译和进度 |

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

### 更新截图

截图由脚本用示例数据生成，不会读取你的订阅：

```bash
scripts/build-macos.sh && scripts/screenshots.sh                         # macOS
scripts/build-android.sh && scripts/screenshots-android.sh emulator-5554 # 安卓，需先启动模拟器
```

图片先输出到 `tmp/screenshots/`，中文、英文和浅色、深色各一套。确认没问题后，转成 WebP 放进 `docs/screenshots/`：

```bash
scripts/screenshots-publish.sh   # 需要 cwebp：brew install webp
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
