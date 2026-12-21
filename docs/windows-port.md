# Caral Windows 移植方案

> 状态：M0（平台层）、M1（逻辑层）已完成；M2（WinUI 3 界面）已在 Windows 11 ARM64 虚拟机（UTM）里编译通过并启动，单元测试 11/11 通过（2026-12-07）。已通过局域网同步从 Mac 版拿到订阅并连接成功。
> 2026-12-06，基于 mihomo v1.19.34、Windows App SDK 2.7.0、.NET 10。

## 1. 目标与范围

- **目标**：与 macOS 版一致的核心体验：导入 Clash / Clash Meta 订阅、选节点、规则/全局/直连、系统代理、测速、连接记录、自定义规则、规则测试、局域网同步。
- **原则**：沿用「Rust 核心 + 原生界面」。界面用 **WinUI 3（C#，Windows App SDK）**，通过 UniFFI 生成的 C# 绑定调用 `caral-ffi`；内核仍用 **mihomo 官方稳定版**并校验 SHA-256。
- **最低系统**：Windows 10 2004（19041）；首发 x64 与 ARM64（Windows on ARM 原生）。
- **运行方式**：非打包（unpackaged），解压即用；普通用户权限，不需要管理员。界面以 Native AOT 编译，使用系统共享的 Windows App Runtime（缺少时首次启动提示安装，见 §6.3）。

### 不在首版范围

| 功能 | 原因 | 处理 |
|---|---|---|
| 虚拟网卡 `Take::Tun` | wintun 需要管理员权限；要做成 Windows 服务形式的特权助手（对应 macOS 的 `caral-helper`） | 设置页里显示为「暂不支持」，留到 M3 |
| 写系统 hosts | `C:\Windows\System32\drivers\etc\hosts` 需要管理员，同样依赖特权助手 | `system_hosts = false`，hosts 页不出现 |
| AI 判断、hosts 方案界面、兜底域名批量判断 | 首版先做核心路径 | 核心已支持，界面后补 |
| 拨号 / VPN 连接（RAS）的代理设置 | WinINet 每个拨号连接有独立设置 | 首版只设置「局域网设置」，覆盖绝大多数用户 |

## 2. 架构

```text
┌──────────────────────────── Caral.exe（普通用户权限） ────────────────────────────┐
│ WinUI 3 界面（apps/windows/Caral）                                                 │
│   └► Caral.Core（AppModel，net10.0，不依赖 WinUI，可在 Mac 上测试）                 │
│        └► UniFFI C# 绑定 ──P/Invoke──► caral_ffi.dll（Rust：Engine）               │
│                                          ├ 凭据：Windows 凭据管理器（DPAPI）         │
│                                          ├ 系统代理：WinINet 局域网设置              │
│                                          └ 启动子进程 ──► mihomo.exe（Job 对象内）   │
│                                                ├ 控制接口：命名管道 \\.\pipe\caral-core-<hash> │
│                                                └ mixed-port 127.0.0.1:7890          │
└────────────────────────────────────────────────────────────────────────────────────┘
```

## 3. Rust 核心的 Windows 平台层（M0，已完成）

| 模块 | macOS | Windows |
|---|---|---|
| 控制接口 `controller` | Unix socket | 命名管道 `external-controller-pipe`。新增 `winpipe.rs`：重叠 I/O 实现带超时的读写（流式订阅靠读超时检查停止标志）；连接时 `SECURITY_IDENTIFICATION`，对端不能冒用我们的权限 |
| 管道名 `Paths::socket` | `run/core.sock` | `\\.\pipe\caral-core-<数据目录 SHA-256 前 8 字节>`：不同用户、不同数据目录互不冲突 |
| 凭据 `secrets` | 钥匙串 | 凭据管理器（`CredWriteW` 等），条目名「服务名/键」，单条上限 2560 字节（超出时报错而不是截断） |
| 系统代理 `sysproxy` | `networksetup` | WinINet `INTERNET_PER_CONN_*`，设置后广播 `SETTINGS_CHANGED`/`REFRESH`；保留用户原有的「自动检测」「PAC」标志；排除列表把 CIDR 展开成 WinINet 认识的通配符（`172.16.0.0/12` → `172.16.*…172.31.*`），末尾加 `<local>` |
| 内核进程 `mihomo` | 进程组 + 孤儿检测 | `CREATE_NO_WINDOW`（不闪黑窗口）；放进 App 持有的 **Job 对象**（`KILL_ON_JOB_CLOSE`），App 崩溃或被结束时内核随之结束；启动前按 pidfile 清理残留：必须是 `mihomo*.exe` 且父进程已不存在 |
| 随机数 `random_hex` | `/dev/urandom` | 统一改用 `getrandom`（Windows 走 `ProcessPrng`），去掉了原来不安全的时间种子占位实现 |
| hosts / SwitchHosts 路径 | `/etc/hosts`、`~/.SwitchHosts` | `%SystemRoot%\System32\drivers\etc\hosts`（只读）、`%USERPROFILE%\.SwitchHosts` |
| `PlatformFeatures` | — | `system_proxy = true`，`helper/tun_fd/system_hosts = false` |

验证：`cargo xwin clippy` 在 `x86_64-pc-windows-msvc` 与 `aarch64-pc-windows-msvc` 上零警告；macOS 上 `cargo test` 全部通过（新增 WinINet 排除列表转换、代理设置解析的单元测试）。

## 4. C# 绑定与逻辑层（M1，已完成）

- **UniFFI 降到 0.32.2**：C# 生成器 [uniffi-bindgen-cs](https://github.com/NordSecurity/uniffi-bindgen-cs) 最新版 v0.12.1 只支持到 0.32.2。Swift / Kotlin 绑定不受影响（macOS 版已用 0.32.2 重新构建）。等生成器支持新版本再一起升级。
- 生成配置在 `crates/caral-ffi/uniffi.toml`：命名空间 `Caral.Ffi`、公开可见、全局函数在 `CaralFfi` 类。
- **`Caral.Core`**（`apps/windows/Caral.Core`，net10.0）：`AppModel`（对应 macOS / 安卓的 AppModel，CommunityToolkit.Mvvm）、`Localizer`（与另外两端同一套语言包和回退规则）、`Fmt`、`NodeFlag`。界面绑定的「行」（`NodeRow`、`ProfileRow`、`ConnRow`…）在这里把显示文字算好，XAML 只绑定字符串和布尔值。
- **`Caral.Core.Tests`**：xunit v3，直接加载本机构建的 Rust 核心——在 Mac 上就能验证 C# 绑定与核心接口对得上：引擎启动、设置读写、错误码 → 本地化文案、hosts 解析、AppModel 状态流转等 11 个测试。

## 5. WinUI 3 界面（M2，已在 Windows 上编译运行）

`apps/windows/Caral`：

| 页面 | 内容 |
|---|---|
| 首页 | 连接开关、状态与运行时间、三种模式、速率与流量、两分钟速率曲线、当前节点与订阅、网站测试、出口 IP |
| 节点 | 分组列表、节点卡片（国旗、协议、延迟着色）、搜索、按延迟排序、全部/单个测速 |
| 订阅 | 粘贴链接添加、使用、立即更新、重命名、删除、Clash Verge 一键导入 |
| 规则 | 规则测试（命中规则、线路、建连耗时，一键加规则）、自定义规则增删与启停、规则列表搜索 |
| 连接记录 | 活动/已结束/失败筛选、搜索、断开、复制域名、为此添加规则；原地刷新不跳回顶部 |
| 设置 | 语言、外观、开机自启（HKCU Run 键，带 `--hidden` 只进通知区域）、关闭到通知区域、自动连接、接管方式、端口、局域网、局域网同步（配对/同步/取消配对）、内核版本、数据目录 |
| 欢迎页 | 没有订阅时显示；提示可与 Mac 版局域网配对同步订阅 |

**设计语言与 macOS / 安卓版一致**（2026-12-07 重做）：窗口外框、标题栏按钮、对话框、右键菜单、开关、下拉框等保持 Windows 原生；内容区照 macOS 版的设计规范：

- `Theme/Colors.xaml`：夜紫 + 奶油两套色板（与 `Theme.swift` 同值），系统强调色换成品牌紫。页面只用 `Caral*` 画刷，代码里用 `Ui.Brush(...)` 按当前主题取色。
- `Theme/Styles.xaml`：文字层级、卡片、主/次/图标/链接按钮、导航项、开关与输入框，以及复用控件的模板。
- `Controls/`：`CaralIcon`（与 Mac/安卓同一套 24 网格描边图标，`scripts/icon/make-windows-icons.py` 从安卓 `Icons.kt` 生成 `IconData.g.cs`）、`IconTile`、`SettingRow`、`Badge`、`SelectCard`、`SelectionMark`、`Bar`、`Segmented`（反色选中块）、`RowDivider`、`SortHeaderCell`（可点击排序的表头，排序逻辑在 `Caral.Core/TableSort.cs`）。
- 主窗口为 Mac 式侧边栏：品牌标识、导航（选中为反色块）、底部状态小卡片。
- 国旗：Windows 自带的 Segoe UI Emoji 不显示国旗，打包了 Twemoji Mozilla 字体（`Assets/Fonts/`，Apache 2.0 + CC-BY 4.0）作为 emoji 回退字体（`CaralFontFamily`）。

其他：自绘标题栏；**单实例**（`AppInstance.FindOrRegisterForKey`，再次启动会唤起已运行的窗口）；**通知区域图标**（`TrayIcon.cs` 直接调用 Win32 `Shell_NotifyIconW` 与系统原生弹出菜单，左键打开、右键连接/模式/智能选路/退出；资源管理器重启后自动重新添加）；关闭窗口默认缩到通知区域，「退出」才断开并恢复系统代理。

图标由 macOS 版已有的品牌标志 `Brand/logo.png` 转换而来（`scripts/icon/make-windows-icon.py`，只换格式不改设计）。

## 6. 构建

### 6.1 在 Mac 上（Rust、绑定、内核、逻辑层测试）

一次性安装：

```bash
brew install llvm lld cmake ninja nasm
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
cargo install --locked cargo-xwin
cargo install uniffi-bindgen-cs --git https://github.com/NordSecurity/uniffi-bindgen-cs --tag v0.12.1+v0.32.2
curl -fsSL https://dot.net/v1/dotnet-install.sh | bash -s -- --channel 10.0   # 装到 ~/.dotnet
```

然后：

```bash
scripts/build-windows.sh          # x64 + ARM64；也可只传 x64 或 arm64
```

产物：`build/windows/win-<arch>/`（`caral_ffi.dll`、`mihomo.exe`、`geosite.dat`、`Country.mmdb`）、`build/windows/i18n/`、`apps/windows/Caral.Core/Ffi/CaralFfi.cs`。脚本最后在 Mac 上编译逻辑层并跑单元测试。

`cargo-xwin` 首次运行会下载微软 CRT 与 Windows SDK 头文件/库（需接受其许可协议，缓存在 `~/Library/Caches/cargo-xwin`）。

### 6.2 在 Windows 上（WinUI 界面）

XAML 编译器只能在 Windows 上运行，所以界面工程必须在 Windows 上编译。在 Mac 上依次尝试并越过了三层障碍，第四层无法绕过：

1. 默认的 `XamlCompiler.exe` 是 .NET Framework 程序 → 改用进程内的 .NET 任务（`UseXamlCompilerExecutable=false`）；
2. 任务依赖 Windows 桌面程序集 `System.Security.Permissions`，加载失败后 MSBuild 退回进程外执行并崩溃 → 补上该程序集后可在进程内运行；
3. 内嵌的元数据读取器用 Win32 `CreateFile`/`MapViewOfFile` 读程序集 → 用 POSIX `mmap` 写替身库可以通过；
4. **元数据读取器经 COM 调用 CLR 原生的 `IMetaDataDispenser`/`IMetaDataImport`**（`RuntimeEnvironment.GetRuntimeInterfaceAsObject`），macOS 上的 .NET 不支持，也没有内置 COM 互操作。这是编译器类型系统的基础，无法替换。

所以界面工程用下面两种方式之一编译。

**GitHub Actions（`.github/workflows/windows.yml`）**：推送到 `main`（改动涉及 Rust 核心、`apps/windows`、语言包或构建脚本时）、提交 PR 或在 Actions 页手动运行时触发。x64 跑在 `windows-latest`，ARM64 跑在 `windows-11-arm`（公开仓库免费），每个架构都会：

1. 在 Windows 上原生编译 Rust 核心并生成 C# 绑定（`-BuildRust`）；
2. 用仓库里的脚本下载并校验 mihomo 与 geo 数据；
3. 运行逻辑层单元测试（加载 Windows 版 `caral_ffi.dll`，连同凭据管理器一起真实调用）；
4. 编译并发布 WinUI 界面，产物上传为 `Caral-win-x64` / `Caral-win-arm64`（保留 14 天），解压后直接运行 `Caral.exe`。

**本机 Windows / 虚拟机**（例如这台 Mac 上 UTM / Parallels 里的 Windows 11 ARM，共享仓库目录）：

```powershell
winget install Microsoft.DotNet.SDK.10
powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Run
```

Native AOT 发布要用 MSVC 链接器：需要安装 Visual Studio 生成工具的「使用 C++ 的桌面开发」工作负载（`-BuildRust` 编译 Rust 本来就需要它；GitHub 的 Windows 运行器已预装）。
本机没装 Windows App Runtime 2.7 时，运行发布产物会先弹出安装提示（见 §6.3）；也可以加 `-SelfContainedRuntime` 打绿色版。

输出 `build\windows\publish\win-<arch>\Caral.exe`。调试时用独立数据目录：`$env:CARAL_DATA_DIR = "$env:TEMP\caral-dev"`。

原生文件可以先在 Mac 上用 `scripts/build-windows.sh` 准备；也可以加 `-BuildRust` 完全在 Windows 上构建（需 Rust、VS 生成工具的 C++ 工作负载、`uniffi-bindgen-cs`）。内核与 geo 数据缺失时脚本会用 Git Bash 运行下载脚本获取并校验。仓库的 `.gitattributes` 让 `.sh` 在 Windows 上检出时保持 LF。

### 6.3 发布体积

1.0.0 的 Windows 包解压后 333MB / 540 个文件（zip 约 130MB），其中只有约 82MB 是必需的（mihomo 61MB、geo 数据 12MB、Rust 核心 9MB），其余都是随包携带的运行时。现在的做法：

| 措施 | 去掉的内容 | 约省 |
|---|---|---|
| 只引用 `Microsoft.WindowsAppSDK.WinUI` + `.Runtime` 组件包，不用 `Microsoft.WindowsAppSDK` 总包 | AI（onnxruntime、DirectML、Windows.AI.*）、ML、Search、Widgets、DWriteCore | 60MB |
| Native AOT 发布（`PublishAot`，按速度优化：`OptimizationPreference=Speed`） | .NET 运行时 191 个文件、26MB 的 `Microsoft.Windows.SDK.NET.dll` 整体；只留用到的代码 | 90MB 以上 |
| 默认使用系统共享的 Windows App Runtime（`CaralSharedRuntime=true`） | 随包的 WinUI / Windows App SDK 运行时 | 70MB |
| `SatelliteResourceLanguages=en;zh-Hans`、发布目录不放 pdb | 多语言资源目录、调试符号 | 3MB 以上 |

预计解压后约 100MB、zip 约 40MB，其中 mihomo 等必需文件占了大部分。

**共享运行时**：`Program.Main` 第一件事是调用 `WindowsAppRuntime.Initialize()`，通过 Bootstrap API 连接系统里的 Windows App Runtime（版本常量来自 `Microsoft.WindowsAppSDK.Runtime` 包，升级 SDK 时自动跟随）。没有安装时按系统语言弹出说明，点「是」用浏览器下载与 SDK 版本、处理器架构对应的微软官方安装包（`https://aka.ms/windowsappsdk/<主.次>/latest/windowsappruntimeinstall-<x64|arm64>.exe`，约 120MB，只需装一次，其他应用共用），装好后重新打开 Caral。不使用 SDK 自带的启动初始化：它失败时只弹英文对话框并打开文档页。
需要绿色版时：`build-windows.ps1 -SelfContainedRuntime`（等同 `dotnet publish -p:CaralSharedRuntime=false`），把运行时一起打包，体积约多 70MB。

**Native AOT 的约束**（改代码时注意）：

- JSON 一律走源生成：类型登记在 `Caral.Core/CoreJson.cs`。反射式 `JsonSerializer` 在 AOT 下会失败，而读写语言包、`ui.json` 的地方都会吞掉异常，表现为「静默回到默认值」。`Caral.Core` 开了 `IsAotCompatible`，这类写法在编译时就会报错。
- XAML 只用 `x:Bind`；作为列表项交给 WinUI 的类，以及实现 WinRT 接口的类，都声明为 `partial`（CsWinRT 要为它们生成互操作代码）。
- 原生调用用 `LibraryImport`，回调用 `[UnmanagedCallersOnly]` 函数指针（参见 `TrayIcon.cs`）。
- 在 Mac 上可以验证逻辑层：用一个引用 `Caral.Core` 的小控制台程序 `dotnet publish -r osx-arm64 -p:PublishAot=true`，配本机的 `libcaral_ffi.dylib` 运行（2026-12-21 验证：0 个 AOT 警告，语言包、偏好读写、同步/异步 FFI 调用、错误码全部正常）。

## 7. 里程碑

| 里程碑 | 内容 | 状态 |
|---|---|---|
| M0 | Rust 平台层：命名管道、WinINet、凭据管理器、Job 对象；交叉编译 | ✅ 2026-12-06 |
| M1 | C# 绑定、`Caral.Core` 逻辑层与单元测试 | ✅ 2026-12-06 |
| M2 | WinUI 3 界面、通知区域、单实例、开机自启；GitHub Actions 构建 | 🟡 2026-12-07 在 Windows 11 ARM64 上编译运行；待 CI 首次编译与真实订阅联调 |
| M3 | 虚拟网卡：Windows 服务形式的特权助手（复用 `caral-helper` 协议，命名管道 + 只接受本机当前用户），wintun | ⬜ |
| M4 | 打包与更新：MSIX 或安装程序、代码签名、自动更新 | ⬜ |
| M5 | 补齐界面：AI 判断、hosts 方案（依赖 M3）、兜底域名、代理排除列表 | ⬜ |

## 8. 待 Windows 上验证的点

已验证（2026-12-07，Windows 11 ARM64 虚拟机，.NET SDK 10.0.404）：逻辑层测试加载 ARM64 版 `caral_ffi.dll` 全部通过；WinUI 工程编译、发布、启动正常，中文界面、欢迎页、导航、设置页显示正常，窗口在 1024×768 小屏上不超出工作区。与 Mac 版的局域网同步：mDNS 互相发现、配对、同步两个订阅（远程订阅与本地配置）、模式和节点选择；随后连接成功（系统代理、命名管道控制接口、流量统计、连接数正常），单实例激活正常。首次编译修掉的问题：

- 单参数 lambda 里的 `_` 是参数名而不是丢弃符（`Program.cs`）。
- XAML 编译器会为 record 的 init 属性生成赋值代码：`ConnRow` 改为只读属性的普通类。
- 测试不传资源目录时，交叉编译的 DLL 只会去 Mac 上的开发目录找内核：`build-windows.ps1` 用 `CARAL_MIHOMO` 指定。

仍待验证：

- Native AOT 发布的界面（2026-12-21 起）：各页面、列表、导航、主题切换在 AOT 下是否正常；发布目录的文件数与体积。
- 自己实现的通知区域图标：高 DPI 下图标是否清晰、右键菜单位置（任务栏在底部 / 侧边）、点菜单外部能否关闭、资源管理器重启后图标是否恢复。
- 共享运行时：在没装 Windows App Runtime 2.7 的干净系统上，中英文安装提示与下载链接是否正确；装好后能否正常启动。
- 命名管道在长时间、高并发下的表现（并发请求时 `ERROR_PIPE_BUSY` 的重试、流式接口的读超时）。
- WinINet 设置后 Edge / Chrome 是否立即生效；断开后是否正确恢复原有的「自动检测」设置。
- Job 对象：在任务管理器里结束 Caral 后 mihomo.exe 是否随之退出。
- 凭据管理器条目在「控制面板 › 凭据管理器 › Windows 凭据」中显示为 `Caral 订阅链接/<id>` 等。
- 未打包的应用首次监听端口时 Windows 防火墙的提示，以及拒绝后局域网同步的表现（安装程序应添加防火墙规则）。

## 9. 风险

| 风险 | 应对 |
|---|---|
| uniffi-bindgen-cs 跟进 UniFFI 新版本较慢 | 锁定 0.32.2；升级时三端绑定一起重新生成 |
| 命名管道被同机其他用户抢先创建（管道名可推算） | 只会导致连接失败；请求带随机 secret，内核不认就不响应。M3 可改为随机管道名并校验 `GetNamedPipeServerProcessId` |
| 杀毒软件误报 mihomo.exe | 使用官方发布版并校验哈希；M4 做代码签名 |
| 用户电脑上没有 Windows App Runtime | 首次启动给出中英文说明并直接下载官方安装包；必要时用 `-SelfContainedRuntime` 发布绿色版 |
