# Caral 安卓移植方案

> 状态：草案（2026-12-06），**M0、M1 已完成**（结论见 §11、§12）。官方安卓版 mihomo 无法在非 root 设备上开虚拟网卡，改为用官方源码自行编译 cmfa 变体（路线 A'），已在模拟器上端到端验证通过。§3.1 的方案 A 以 §11 为准。
> 基于 `main` 分支 4105409 的代码与 mihomo v1.19.34 的源码核对。
> 标注「待验证」的条目需要在原型阶段实测确认。

## 1. 目标与范围

- **目标**：在安卓手机上提供与 macOS 版一致的核心体验：导入 Clash / Clash Meta 订阅、选节点、规则/全局/直连三种模式、测速、连接记录、自定义规则、AI 判断、局域网同步。
- **原则**：沿用「Rust 核心 + 原生界面」的架构，安卓界面用 Kotlin + Jetpack Compose，通过 UniFFI 生成的 Kotlin 绑定调用 `caral-ffi`；内核仍然用 **mihomo 官方稳定版**，并保留 SHA-256 校验。
- **最低系统**：Android 8.0（API 26）。`getifaddrs`、`VpnService` 的主要接口在这个版本都可用；需要 API 29+ / 33+ 的能力按版本降级。
- **首发架构**：`arm64-v8a`；`x86_64` 只给模拟器调试用；`armeabi-v7a` 视需求再加。

### 不在首版范围

| 功能 | 原因 | 处理 |
|---|---|---|
| 系统代理接管 `Take::SystemProxy`、代理排除、代理守卫 | 安卓不允许普通应用修改全局代理 | 隐藏入口；排除列表以后可映射为 VPN 排除路由（API 33 `excludeRoute`） |
| 特权助手 `caral-helper` | 安卓上没有 root、没有 launchd | 不参与安卓构建 |
| 写系统 hosts | `/etc/hosts` 是只读系统分区 | 改为写进 mihomo 的 `hosts:` 配置（见 §4.6） |
| 从 Clash Verge / SwitchHosts 导入 | 桌面软件，手机上不存在 | 隐藏入口 |
| 菜单栏、窗口标题栏、界面缩放 | 桌面专属 | 不移植 |

## 2. 现状盘点

| 模块 | 安卓可用性 | 说明 |
|---|---|---|
| `caral-profile` | ✅ 直接复用 | 纯 Rust，没有平台相关代码 |
| `caral-core` 订阅存储、AI、连接记录、规则、局域网同步协议 | ✅ 基本复用 | 平台相关代码已经用 `cfg(target_os = "macos")` 隔开 |
| `caral-core::controller` | ✅ 复用 | 通过 Unix socket 连控制接口，安卓的应用私有目录下可以正常使用 |
| `caral-core::mihomo` 启动/清理内核 | ⚠️ 要改 | 内核本身可以以子进程启动；清理残留进程时调用的 `ps -o ppid=,command=` 在安卓 toybox 上不可靠 |
| `caral-core::secrets` | ⚠️ 要补 | macOS 以外的平台目前只存在内存里，**重启 App 后订阅链接和 API Key 就会丢失** |
| `caral-core::paths` | ⚠️ 要改 | 默认数据目录依赖 `HOME` 环境变量；安卓上必须由 App 传入路径 |
| `caral-core::engine` 的 `Take::Tun` | ❌ 新写 | macOS 依赖特权助手，安卓改用 `VpnService` |
| `caral-ffi` | ✅ 复用 | UniFFI 0.33 支持生成 Kotlin 绑定；还需要新增几个安卓专用接口 |
| 网络栈 reqwest + rustls | ⚠️ 要配置 | 依赖里有 `rustls-platform-verifier`，它在安卓上**必须先通过 JNI 初始化**，否则所有 HTTPS 请求（订阅下载、AI）都会失败 |
| `apps/macos` | ❌ 新写 | 约 7,000 行 SwiftUI，安卓界面要重写；语言包 JSON 可以沿用 |

## 3. 总体架构

```text
┌──────────────────────── Caral.apk（同一个 UID） ────────────────────────┐
│                                                                           │
│  Compose 界面 ──► CaralViewModel ──► UniFFI Kotlin 绑定 ──► libcaral_ffi.so │
│                                                       （Rust：Engine）     │
│                                                              │            │
│  CaralVpnService（前台服务）                                  │ 启动子进程  │
│   ├ VpnService.Builder.establish() ──► tun 文件描述符 ──────►│            │
│   └ addDisallowedApplication(自身包名)                       ▼            │
│                                     libmihomo.so（官方 mihomo 二进制改名）  │
│                                       ├ tun.file-descriptor = 传入的 fd    │
│                                       ├ 控制接口：files/run/mihomo.sock    │
│                                       └ 出站连接（本 UID 不经过 VPN）       │
└───────────────────────────────────────────────────────────────────────────┘
```

### 3.1 内核运行方式：选子进程

| 方案 | 做法 | 优点 | 缺点 |
|---|---|---|---|
| **A. 子进程（推荐首版）** | 把官方 `mihomo-android-arm64-v8` 二进制改名为 `libmihomo.so`，放进 `jniLibs/arm64-v8a/`，打包时开启 `useLegacyPackaging`，安装后从 `nativeLibraryDir` 执行 | 沿用官方发布版和现有 SHA-256 校验；`CoreProcess` 和控制接口代码基本不变；内核崩溃不会带崩界面 | 每个 ABI 都要放一份二进制（约 30 MB）；APK 必须保持解压原生库；需要把文件描述符传给子进程 |
| B. 进程内调用 | 用 Go + NDK 把 mihomo 编译成 `c-shared` 库，由 Rust 或 Kotlin 直接调用 | 不需要管理子进程；可以对每个 socket 调用 `VpnService.protect()` | 要维护 Go 封装和交叉编译链，不再是「官方发布版」；Go 运行时出问题会带崩整个 App |

首版用 **A**。如果遇到厂商系统杀子进程、Play 商店政策等问题，再换成 B。`Engine` 里的 `CoreHandle` 已经抽象过不同的运行方式，加一个 `CoreHandle::InProcess` 分支不会影响其他代码。

### 3.2 防止流量回环

内核自己的出站连接如果又被 VPN 接管，就会形成回环。方案 A 的子进程拿不到 `VpnService` 对象，没法调用 `protect()`，所以改用**按应用排除**：`Builder.addDisallowedApplication(packageName)`。VPN 按 UID 分流，子进程和 App 同一个 UID，因此内核的出站连接会直接走物理网络。

副作用：Caral 自己发出的请求（下载订阅、调用 AI）也不经过 VPN。这和桌面端「订阅下载默认直连」的行为一致。如果以后需要「通过代理更新订阅」，让 reqwest 显式走 `127.0.0.1:mixed_port` 即可。

## 4. 详细改动

### 4.1 构建链

- 新增 Rust 目标：`aarch64-linux-android`、`x86_64-linux-android`，用 `cargo-ndk` 编译 `caral-ffi`，产出 `cdylib`（`libcaral_ffi.so`）。
- `crates/caral-ffi/Cargo.toml` 已经声明了 `cdylib`，不需要改；`staticlib` 只给 macOS 用。
- **aws-lc-sys**：M0 已验证可以用 NDK r30 正常交叉编译，不需要换成 ring。
- `caral-helper` 只在 macOS 上作为依赖（`[target.'cfg(target_os = "macos")']`），安卓构建会自动跳过；但要确保执行 `cargo build --workspace` 时不会去编译它的 `daemon` 特性（安卓脚本只编译 `-p caral-ffi`）。
- 新增 `scripts/build-android.sh`，流程和 `build-macos.sh` 对应：
  1. `cargo ndk -t arm64-v8a -t x86_64 -o apps/android/app/src/main/jniLibs build --release -p caral-ffi`
  2. `uniffi-bindgen generate --library … --language kotlin --out-dir apps/android/app/src/main/java`
  3. `scripts/build-mihomo-android.sh arm64-v8a`：从官方源码编译 cmfa 变体，输出为 `jniLibs/arm64-v8a/libmihomo.so`（原计划直接下载官方二进制，M0 证明不可行，见 §11）
  4. `./gradlew assembleDebug`（或 `assembleRelease`）
- `fetch-mihomo.sh`：增加参数指定目标平台；补上 `mihomo-android-arm64-v8-v1.19.34.gz`、`mihomo-android-amd64-v1.19.34.gz` 的 SHA-256（取自 GitHub Release 资产的 digest）。
- 安卓工程目录：`apps/android/`（Gradle、Kotlin、Compose，`minSdk 26`、`targetSdk` 用当时的最新版本）。
- **发布版开启 R8**（2026-12-21）：`isMinifyEnabled`、`isShrinkResources`，并且只打包英文和中文的依赖库文案（`localeFilters`）。dex 从 23.4MB 降到 2.7MB，APK 从 39.3MB 降到约 32MB（R8 同时做内联等优化，不会变慢）。Rust 核心保持按速度优化（opt 3），不为体积牺牲速度，见根目录 `Cargo.toml` 的实测数据。剩下的大头是 `libmihomo.so`（63MB，压缩后 21MB）和 geo 数据（12MB，压缩后 5MB）。
  UniFFI 的 Kotlin 绑定通过 JNA 反射调用 Rust（接口方法名就是导出符号名，`Structure` 按字段名读写），所以 `app/proguard-rules.pro` 整包保留了 `uniffi.**` 和 `com.sun.jna.**`。新增依赖反射的库时要在那里补规则，这类问题只会在运行发布版时暴露。

### 4.2 `caral-core` 平台适配

| 文件 | 改动 |
|---|---|
| `paths.rs` | `default_root()` 在安卓上没有可靠的默认值。安卓端规定**必须**由 FFI 传入 `data_dir`（`Context.filesDir`）；默认分支加 `cfg(target_os = "android")`，找不到路径时直接报错，不要回退到临时目录 |
| `mihomo.rs` | `is_our_core` / `alive` 在 `target_os = "android"` 下改为读取 `/proc/<pid>/stat`（状态与父进程号）和 `/proc/<pid>/cmdline`，不再调用 `ps`；Linux 也可以共用这套实现。`find()` 支持传入可执行文件的完整路径（`nativeLibraryDir/libmihomo.so`） |
| `mihomo.rs::start` | 新增参数 `inherit_fd: Option<RawFd>`：启动前用 `fcntl(fd, F_SETFD, 0)` 清掉 CLOEXEC 标志，让子进程继承这个文件描述符；父进程在子进程启动后关闭自己那份 |
| `secrets.rs` | 新增 `AndroidKeystore` 实现：由 Kotlin 侧通过 UniFFI 回调接口提供 `set/get/delete`（底层用 Android Keystore 生成 AES 密钥，加密后存进 `SharedPreferences` 或 DataStore）。Rust 不直接调用 JNI |
| `engine.rs` | `Take::Tun` 在安卓上的流程见 §4.3；`SYSPROXY_MARK`、代理守卫等系统代理相关逻辑用 `cfg(not(target_os = "android"))` 关掉 |
| `engine.rs::connect` | 安卓上不调用 `port_busy` 里依赖特权端口的检查；`mihomo::check`（`-t` 预检）照常执行 |
| `sysproxy.rs` | 安卓上编译为空实现（`enable/disable` 返回 `Unsupported`，`points_to` 返回 `false`） |
| `engine_hosts.rs` | 见 §4.6 |
| `verge.rs`、`legacy.rs` | 安卓上 `verge_importable()` 返回 0；不执行旧数据迁移 |

### 4.3 VPN 接管流程（`Take::Tun` 的安卓实现）

```text
用户点「连接」
 ├─ Kotlin：VpnService.prepare(context) → 系统弹窗授权（首次）
 ├─ Kotlin：startForegroundService(CaralVpnService)
 └─ CaralVpnService.onStartCommand
     ├─ Builder
     │   .setSession("Caral")
     │   .addAddress("198.18.0.1", 30)          // mihomo 取 fake-ip 网段的首地址 /30 作为 tun 地址
     │   .addRoute("0.0.0.0", 0)
     │   .addDnsServer("198.18.0.2")            // 交给 mihomo dns-hijack
     │   .setMtu(9000)
     │   .addDisallowedApplication(packageName) // 防回环（§3.2）
     │   .setBlocking(false)
     │   .setMetered(false)                     // API 29+
     ├─ （地址、DNS、MTU 先由 engine.prepareVpn() 给出，见下文）
     ├─ val pfd = builder.establish()
     └─ engine.connectVpn(pfd.detachFd())       // 新的 FFI 方法，fd 交给 Rust 管理
          ├─ write_config：tun.enable=true，tun.file-descriptor=<fd>，
          │                 关闭 auto-route / auto-detect-interface（路由由 VpnService 负责）
          ├─ mihomo::start(…, inherit_fd = Some(fd))
          └─ 关闭父进程那份 fd
```

- `caral-profile::sanitize::RuntimeOptions` 增加 `tun_fd: Option<i32>`。有 fd 时生成 `file-descriptor`，并把 `auto-route`、`auto-detect-interface` **显式设为 false**（M0 实测：省略时 mihomo 默认为 true，会去用 netlink 监听网络变化，安卓禁止普通应用使用 netlink，虚拟网卡因此启动失败）。协议栈用 `gvisor`（M0 实测：`mixed` 的 TCP 走系统协议栈，要把数据包改写后送回本机监听端口，而监听者属于被 VPN 排除的 UID，回流的包会被丢掉，TCP 完全不通）。保留 `dns-hijack: [any:53]` 以及 `ensure_tun_dns`。
- VPN 网卡的地址必须和 mihomo 的 tun 地址一致：mihomo 用 `dns.fake-ip-range`（默认 `198.18.0.1/16`）的首地址加 `/30` 作为 tun 地址（`config/config.go` 的 `parseTun`）。如果订阅改了 fake-ip 网段，Kotlin 侧要从 Rust 拿到实际地址后再 `addAddress`，所以 `connect_vpn` 要拆成两步：先 `prepare_vpn()` 返回地址，建立网卡后再传入 fd。
- mihomo v1.19.34 的 `listener/config/tun.go` 已经确认有 `file-descriptor`、`include-package`、`exclude-package` 字段。
- **断开**：`engine.disconnect()` 结束内核 → Kotlin 侧 `stopForeground` + `stopSelf()`。VPN 网卡会在所有引用它的 fd 都关闭后消失。
- **被系统撤销**（用户在系统设置里断开、其他 VPN 抢占）：在 `CaralVpnService.onRevoke()` 里调用 `engine.disconnect()`。
- **内核意外退出**：`Engine::status()` 已经能检测到内核退出；Kotlin 侧每秒拉一次状态，发现断开后停掉服务，并在通知里提示。
- **分应用代理**（可选，首版之后）：设置里选择应用，映射到 `Builder.addAllowedApplication` / `addDisallowedApplication`。

### 4.4 前台服务与保活

- `CaralVpnService` 继承 `VpnService`，在 Manifest 中声明 `android.permission.BIND_VPN_SERVICE`，`intent-filter` 为 `android.net.VpnService`。
- 连接后显示常驻通知（模式、当前节点、实时速率、「断开」按钮）。Android 14+ 的前台服务类型按官方对 VPN 应用的要求声明（**待验证**：`systemExempted` 还是 `specialUse`）。
- 引导用户把 Caral 加进电池优化白名单（`ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`），并说明部分厂商系统的自启动/后台管理设置。
- 支持系统的「始终开启的 VPN」：在 `onStartCommand` 里处理 `intent == null`（由系统直接拉起）的情况，读取上次的订阅和设置后自动连接。
- 快捷设置磁贴（`TileService`）：一键连接/断开。

### 4.5 FFI 新增接口（`caral-ffi`）

以下是已实现的接口（M0/M1）：

```rust
#[uniffi::export(with_foreign)]
pub trait SecretBackend: Send + Sync {          // Kotlin 实现：KeystoreSecrets
    fn set(&self, service: String, key: String, value: String) -> R<()>;
    fn get(&self, service: String, key: String) -> R<Option<String>>;
    fn delete(&self, service: String, key: String) -> R<()>;
}

#[uniffi::export]
pub fn platform_features() -> PlatformFeatures;   // 界面按这个决定显示哪些入口

impl CaralEngine {
    #[uniffi::constructor]
    pub fn with_secret_backend(data_dir: String, resources_dir: Option<String>, secrets: Arc<dyn SecretBackend>) -> R<Arc<Self>>;
    pub fn tun_params(&self) -> R<TunParams>;          // 建网卡前：tun 地址、DNS、MTU
    pub fn connect_tun_fd(&self, fd: i32) -> R<()>;    // 用建好的网卡启动内核，fd 归引擎所有
}
```

- `PlatformFeatures { system_proxy, helper, tun_fd, system_hosts, verge_import, switchhosts_import, lan_sync }`：安卓界面按它显示入口。macOS 界面暂未改用（目前所有入口都可用，结果与写死一致），等 Windows 版或界面重构时再统一。
- 证书校验：M0 改为在安卓上直接读取系统证书目录（`/apex/com.android.conscrypt/cacerts`，旧版本为 `/system/etc/security/cacerts`），再用 reqwest 的 `tls_certs_only` 只信任这些证书，入口是 `caral_profile::fetch::client_builder()`。**不需要** JNI，也不需要 rustls-platform-verifier 的 Gradle 组件。模拟器上已验证 HTTPS 正常。

### 4.6 hosts 方案在安卓上的实现

桌面端是把 hosts 写进系统文件；安卓端改为写进 mihomo 运行配置的 `hosts:` 段，并保持 `use-hosts: true`。这在 VPN 模式下有效，因为所有 DNS 请求都会被 `dns-hijack` 交给 mihomo。

- `HostsDoc::active_entries()` → `Mapping`，在 `write_config` 中注入（需要在 `sanitize` 里新增 `RuntimeOptions.hosts`，以免订阅自带的 `hosts` 和 Caral 的方案混在一起：Caral 的优先）。
- `hosts_apply()` 在安卓上改为触发热重载，不再调用 `helper::write_hosts`。
- 「系统 hosts」展示区在安卓上隐藏（`/system/etc/hosts` 只有 localhost 一条，没有参考价值）。

### 4.7 互传（配对、收发、剪贴板、同步配置）

- 申请 `WifiManager.MulticastLock`（权限 `CHANGE_WIFI_MULTICAST_STATE`），只在同步功能开启且 App 处于前台时持有。
- 权限：`INTERNET`、`ACCESS_NETWORK_STATE`、`ACCESS_WIFI_STATE`、`CHANGE_WIFI_MULTICAST_STATE`。mDNS 发现**不需要**定位权限（待验证：Android 13+ 是否需要 `NEARBY_WIFI_DEVICES`）。
- 因为 App 自身被排除在 VPN 之外（§3.2），同步流量直接走 Wi-Fi，不会被代理。
- 配对不用验证码（2026-12-30 起）：双方都在「互传」页开启配对（限时 5 分钟）就自动连上，协议见 `engine_lan.rs` 的 `lan_begin_pairing`。

互传（文字、图片、文件、剪贴板，2026-12-30）建立在同一套配对之上，协议在 `engine_share.rs`，安卓部分在 `ShareBridge.kt`：

- 系统只允许有焦点的应用读剪贴板，所以本机复制的内容在回到 Caral 时才发出；写入不受限制，其他设备复制的内容在进程还在时会自动到手机。
- 其他应用可以用系统分享菜单把内容交给 Caral；收到的文件另存到「下载/Caral」（MediaStore，安卓 10 起不需要存储权限）。

### 4.8 规则差异

- 安卓上 mihomo 的 `PROCESS-NAME` 按**应用包名**匹配（通过 UID 查到包名）。自定义规则界面在安卓上把这一项标为「应用」，并提供已安装应用的选择列表（需要 `QUERY_ALL_PACKAGES` 或 `<queries>` 声明。前者在 Play 商店审核较严，优先用后者加手动输入）。
- 同步自 macOS 的 `PROCESS-NAME,Safari` 这类规则在安卓上不会命中任何流量，这是预期行为，界面上标注「此规则来自其他设备，可能不适用」。

## 5. 安卓界面

| 页面 | 对应 macOS 文件 | 说明 |
|---|---|---|
| 首页（连接开关、模式、当前节点、速率、IP 信息） | `HomeView.swift`、`Snapshot.swift` | 大开关放在拇指好按的位置 |
| 节点（分组、测速、选择） | `NodesView.swift` | 分组折叠列表；测速结果用颜色区分 |
| 订阅 | `SubscriptionsView.swift` | 新增：从剪贴板导入、扫码导入、`clash://install-config?url=` 深链接 |
| 连接记录 | `ConnectionsView.swift` | 下拉刷新；左滑关闭连接 |
| 规则 / 自定义规则 / 规则测试 / 兜底域名 / AI | `RulesView.swift` 等 | 结构与桌面端一致 |
| hosts | `HostsView.swift` | 编辑器换成等宽字体的多行输入框 |
| 设置 | `SettingsView.swift` | 去掉系统代理、助手、界面缩放；加上分应用代理、电池优化引导、始终开启 VPN 的说明 |
| 互传 | `ShareView.swift` | 底部独立标签；收到内容时应用内弹卡片，在后台时发横幅通知，文字可复制，文件和图片可另存为或打开目录 |

- **多语言**：直接读取 `apps/macos/Sources/Caral/i18n/*.json`（构建时复制到 `assets/i18n/`），用一个 Kotlin 版的 `L10n` 实现同样的 `{0}` 参数和 `#one` 复数规则。不转成 Android 的 `strings.xml`，两端共用一份文案。
- **主题**：Material 3，跟随系统深浅色；品牌色取自 `Theme.swift`。
- **线程**：`Engine` 的所有方法都是同步阻塞的（见 `engine.rs` 开头的注释），Kotlin 侧统一在 `Dispatchers.IO` 上调用，ViewModel 用 `StateFlow` 向界面推送状态。

## 6. 安全与合规

- 订阅链接和 API Key 只存在 Keystore 加密的存储里；`android:allowBackup="false"`，或者在备份规则中排除这些数据，避免通过云备份泄露。
- 控制接口仍然只走 Unix socket（`files/run/mihomo.sock`），不开 TCP 端口；socket 文件位于应用私有目录，其他应用无法访问。
- 「允许局域网连接」默认关闭；开启时沿用 `sanitize` 里只接受私有网段来源的限制。
- Play 商店：VPN 应用需要填写 VpnService 用途声明，并且 VPN 必须是核心功能（Caral 符合）。可执行文件随 APK 分发、不在运行时下载，符合政策。国内应用商店上架有额外资质要求，首版以 GitHub Release 发布 APK 为主。
- 发布签名：生成 release keystore，**不提交到仓库**（加入 `.gitignore`），CI 通过密钥管理注入。

## 7. 测试

| 层级 | 内容 |
|---|---|
| Rust 单元测试 | 现有 `cargo test` 不变；新增 `sanitize` 在 `tun_fd` 有值时的配置生成测试（不出现 `auto-route`，出现 `file-descriptor`）、`/proc` 解析测试 |
| Rust 交叉测试 | `cargo ndk test` 或在模拟器里用 `adb shell` 运行测试二进制，验证 `caral-profile`、`caral-core` 在 bionic libc 上的行为 |
| 端到端 | 模拟器（x86_64）+ 本地测试订阅：连接 → `curl` 走 VPN → 切换节点 → 断开，确认网卡已移除 |
| 真机矩阵 | Pixel（原生系统）、小米/HyperOS、华为/鸿蒙（兼容安卓应用的版本）、OPPO/ColorOS、三星/One UI，重点测试后台保活和子进程是否被杀 |
| 兼容性 | 复用现有「本机 Clash Verge 订阅兼容性测试」的样本，在安卓上跑一遍配置预检（`mihomo -t`） |

## 8. 里程碑

| 阶段 | 内容 | 完成标准 | 预估 |
|---|---|---|---|
| **M0 原型** | 构建链跑通；最小 Compose 页面：添加订阅 → 连接 VPN → 浏览器能上网 | 在模拟器和一台真机上验证 §3.1 方案 A 与 §3.2 防回环可行；确定 aws-lc 还是 ring；TLS 验证正常 | 1 周 |
| **M1 核心适配** | §4.2 全部改动；`SecretBackend`；`PlatformFeatures`；`fetch-mihomo.sh` 支持安卓 | `cargo test` 全部通过；重启 App 后订阅仍在；macOS 版行为不变（回归测试） | 1–1.5 周 |
| **M2 VPN 与服务** | §4.3、§4.4：前台服务、通知、撤销处理、始终开启 VPN、快捷磁贴 | 连续运行 24 小时不断流；锁屏 30 分钟后仍可用；被其他 VPN 抢占后状态正确 | 1.5 周 |
| **M3 界面** | §5 全部页面、多语言、深浅色 | 功能与 macOS 版对齐（不在范围内的功能除外） | 3–4 周 |
| **M4 扩展功能** | hosts（§4.6）、局域网同步（§4.7）、分应用代理、扫码导入 | 能与 macOS 版互相配对同步 | 1.5–2 周 |
| **M5 发布** | 真机矩阵测试、release 签名、CI 构建 APK、隐私说明 | GitHub Release 发布 1.0 APK | 1 周 |

合计约 **9–11 周**（单人全职）。M0 的结论可能改变后续方案（比如需要换成进程内调用），所以 M0 结束后要重新评估一次。

## 9. 风险

| 风险 | 影响 | 应对 |
|---|---|---|
| 厂商系统杀掉子进程（mihomo） | 断流 | 前台服务 + 电池白名单引导；实在不行就换方案 B（进程内调用） |
| 文件描述符无法被子进程继承（SELinux 或厂商限制） | VPN 模式不可用 | M0 首先验证；备选方案：通过 Unix socket 用 `SCM_RIGHTS` 传递 fd，或换方案 B |
| 部分系统禁止执行 `nativeLibraryDir` 下的文件 | 内核无法启动 | M0 在多台真机上验证；备选方案 B |
| aws-lc-sys 交叉编译失败 | 构建受阻 | 换成 ring 后端 |
| `rustls-platform-verifier` 初始化遗漏 | 所有 HTTPS 请求失败 | 写进 `Application.onCreate`，并加启动自检 |
| APK 体积（mihomo 每个 ABI 约 30 MB） | 下载量大 | 按 ABI 拆分 APK / 使用 App Bundle；首版只发 arm64 |
| 维护两套界面 | 长期工作量翻倍 | 把业务逻辑尽量放在 Rust 层；界面只负责展示；`PlatformFeatures` 统一能力判断 |

## 10. 待决定事项

1. 首版是否只发布到 GitHub Release，还是同时上架 Play 商店（影响 `QUERY_ALL_PACKAGES`、前台服务类型声明等合规工作）。
2. 是否需要「仅代理端口」模式（不开 VPN，只开 `mixed-port`，供其他应用手动设置代理）。代码里已经有 `Take::PortOnly`，移植成本很低。
3. 平板 / 横屏是否需要专门的双栏布局。
4. 安卓工程放在本仓库的 `apps/android/`（推荐，Rust 核心共用一个 workspace），还是单独建仓库。

## 11. M0 结论（2026-12-06）

在 Apple 芯片的 arm64 模拟器（Android 16 / API 36，Google APIs 镜像）上完成。测试订阅指向宿主机上的本地 mihomo 上游代理（`10.0.2.2:18899`），通过 `adb run-as` 写进应用数据目录。

### 已验证可行

| 项目 | 结果 |
|---|---|
| 构建链 | `scripts/build-android.sh`：cargo-ndk（NDK r30）→ UniFFI Kotlin 绑定 → Gradle（AGP 9.3.1）→ APK 约 42 MB，一条命令完成 |
| aws-lc-sys 交叉编译 | 正常，不需要换成 ring |
| UniFFI Kotlin 绑定 | 可用。错误类型原有的 `message` 字段和 Kotlin 的 `Throwable.message` 冲突，已改名为 `fallback`；Swift 端按位置解构，不受影响 |
| 原生库目录执行内核 | 正常：`useLegacyPackaging` 打包后，`libmihomo.so` 被解压到 `nativeLibraryDir`，并能作为子进程启动 |
| HTTPS（系统证书） | 正常：未连接时「出口 IP」能取到结果 |
| VpnService 建网卡 + 传递 fd | 正常：`tun0` 按 `198.18.0.1/30`、MTU 9000 建立，子进程继承了同一个 fd 编号 |
| 防回环、前台服务 | 子进程与 App 同 UID，被 `addDisallowedApplication` 排除；`systemExempted` 类型的前台服务在 Android 16 上可以启动 |
| 失败可见 | 内核的虚拟网卡启动失败时进程不会退出，原本会误报「已连接」。现在会等待 `Tun adapter listening` 日志，失败就结束内核并把原因显示给用户 |

### 阻断问题：官方安卓版 mihomo 只适合 root 环境

官方发布的 `mihomo-android-*` 二进制按构建标签 `android && !cmfa` 编译。启动虚拟网卡时，它**一定**会读 `/data/system/packages.xml` 来构建分应用规则（`listener/sing_tun/server_android.go` 的 `buildAndroidRules`），普通应用没有读取权限：

```text
Start TUN listening error: build android rules: read packages list:
open /data/system/packages.xml: permission denied
```

这一步没有配置项可以跳过。只有加上 `cmfa` 构建标签（Clash Meta for Android 使用的变体），`buildAndroidRules` 才会变成空操作（见 `server_notandroid.go`：`//go:build !android || cmfa`）。所以 §3.1 的方案 A（直接使用官方发布的二进制）**不可行**。

### 可选路线

| 路线 | 做法 | 代价 |
|---|---|---|
| **A'. 自行编译 cmfa 版内核（推荐先试）** | 用 mihomo 官方源码的同一个 tag，加 `-tags cmfa` 交叉编译成安卓可执行文件，其余架构不变（子进程 + fd） | 需要 Go 工具链，不再是「官方发布的二进制」（但仍是官方源码，可以做到可复现构建）。cmfa 变体还有三处不同：① 禁用通过接口热重载配置（嵌入模式），要改成重启内核，并且引擎要一直保留网卡 fd；② 配置里的 `system` DNS 为空，需要在生成配置时替换掉；③ 不查进程，`PROCESS-NAME` 规则失效 |
| B. 进程内调用（原方案 B） | 用 cmfa 标签把 mihomo 编译成库，加上 JNI 回调（`protect()`、查询连接所属应用、系统 DNS） | 功能最完整，分应用规则也能用；工作量最大，要维护 Go + JNI 层 |
| C. Rust tun2socks + 官方二进制 | 虚拟网卡由 Rust 侧的 tun2socks 处理，转到 mihomo 的 SOCKS 端口；mihomo 不开 TUN | 保留官方二进制；但失去 mihomo 自己的 TUN 能力（fake-ip DNS 劫持要另外实现，UDP 走 SOCKS5），分应用规则同样失效 |

### 路线 A' 验证结果：可行（已采用）

`scripts/build-mihomo-android.sh` 从官方仓库拉取 v1.19.34（核对 tag 指向的 commit `0455d0d2…`），按官方 CI 的参数加上 `cmfa` 标签编译，约 1 分钟。加 `-buildvcs=false` 后**可复现**：两次编译与端到端验证时用的二进制完全一致（SHA-256 `5a60691c…`，Go 1.27.4，NDK r30）。

模拟器上验证（流量从 `adb shell` 发出，它属于另一个 UID，不在 VPN 排除名单里）：

| 场景 | 结果 |
|---|---|
| 连接 | `tun0` 建立；控制接口里的 `tun.enable` 为 true |
| DNS | `www.gstatic.com` 解析为 fake-ip `198.18.0.7`，上游代理看到的是域名 |
| HTTP | `www.gstatic.com` 返回 204，`www.baidu.com` 返回 200，都经过「网卡 → 内核 → 上游代理」 |
| 全局接管 | 系统里 Google Play 服务等其他应用的流量也进了 Caral |
| 切换节点 | 切到 DIRECT 后上游代理收不到请求，切回后又能收到（`PUT /proxies` 在嵌入模式下可用） |
| 切换模式 | 规则 ↔ 直连都会重启内核（pid 变化），网卡沿用同一个 fd，流量正常 |
| 断开 | 内核退出、`tun0` 消失、前台服务结束，网络恢复直连 |

为适配 cmfa 变体做的改动：
- **协议栈**：安卓上固定用 `gvisor`（见 §4.3）。
- **嵌入模式**：PUT/PATCH `/configs` 被禁用，所以换订阅、改模式都改为重启内核（`Engine::restart_tun_core`）。为此引擎在连接期间一直持有网卡 fd，断开时才关闭。重启前会先预检新配置，有问题就保留旧内核。
- **就绪判断**：内核日志级别是 warning，成功日志会被过滤掉，所以改为查询控制接口里的 `tun.enable`；失败时读取错误日志，给出原因。
- **system DNS**：TUN 模式下把配置里的 `system` / `dhcp://` 换成公共 DNS（`replace_system_dns`），桌面端不受影响。

`PROCESS-NAME` / 分应用规则原本不生效，加入「拦截广告」时已解决，见 §11.1。仍然存在的限制：热重载变成重启，切换时会断开已有连接，大约 0.1 秒。

### 11.1 识别连接属于哪个应用（拦截广告按应用统计用）

不需要路线 B 的 JNI。cmfa 版内核留有 `process.DefaultPackageNameResolver` 接口，默认没有实现；编译时用 `go build -overlay` 加入 `scripts/mihomo-android/owner_android.go` 补上：

- 内核处理每条新连接时，通过工作目录下的 `owner.sock` 问 App；App（`OwnerServer.kt`）用 `ConnectivityManager.getConnectionOwnerUid` 查到 uid，再换成包名。这个接口只对正在运行的 VPN 应用开放，需要安卓 10 以上。
- App 300ms 内没有回答就按「未知应用」处理，不影响联网。
- 平时只有规则用到 `PROCESS-NAME` 时才查；开着「拦截广告」时写入 `find-process-mode: always`，每条连接都查。
- 查不到的情况：连上立刻断开的连接（查询时已关闭）、只发一个包的 UDP。没有桌面图标的系统组件只有 uid，统一显示为「系统组件」。
- 模拟器（安卓 16）实测没有认错应用，每条连接大约多花 1–3ms；真机未测。

### M0 产生的代码改动

- `caral-profile`：`RuntimeOptions.tun_fd`（gvisor 协议栈、关闭 auto-route）、`tun_inet4()`、`TUN_MTU`、`replace_system_dns()`；`fetch::client_builder()`（安卓读系统证书）
- `caral-core`：`Engine::tun_params` / `connect_tun_fd` / `restart_tun_core`（连接期间持有 fd）；`Controller::tun_enabled`；`mihomo::start` 支持继承 fd；`mihomo::wait_tun`；用 `/proc` 读取进程信息（Linux / 安卓）；三处 HTTP 客户端改用 `client_builder()`
- `caral-ffi`：`tun_params()`、`connect_tun_fd()`；特权助手接口在非 macOS 平台返回不支持；错误字段 `message` 改名为 `fallback`
- `scripts/build-mihomo-android.sh [abi]`（从源码编译 cmfa 内核）、`scripts/build-android.sh [--install]`；`fetch-mihomo.sh` 只负责 macOS
- `apps/android/`：最小原型（`CaralApp`、`MainActivity`、`CaralVpnService`）

## 12. M1 结论（2026-12-06）

完成标准全部达到：`cargo test` 95 个全部通过；重启 App 后凭据仍在；macOS 版重新构建安装后行为不变；安卓与 macOS 编译都**零警告**。

### 凭据持久化
- 核心新增 `SecretBackend`（按「服务名 + 键」存取）与 `Engine::with_backend`，三个存储（订阅链接、AI 密钥、局域网同步）落在同一个平台凭据库里，按服务名隔开。
- FFI 新增可由 Kotlin 实现的 `SecretBackend` 回调接口与构造函数 `with_secret_backend`。
- Kotlin 侧 `KeystoreSecrets`：Android Keystore 里不可导出的 AES-256 密钥，AES-GCM 加密，条目名作为附加认证数据（密文不能挪到别的条目下用），密文存在应用私有的 SharedPreferences 里；`allowBackup=false`。出错时只报操作和异常类型，不带明文。
- **安卓上 `Engine::new` 直接返回「不支持」**：否则会静默退回内存存储，重启丢数据。
- 模拟器验证：写入后强制结束进程再打开，局域网同步的设备 ID 不变（说明设备密钥被正确解密回来），AI Key 仍在；存储文件里只有密文。

### 其他
- 安卓上默认接管方式为 `Tun`（不能改系统代理）。
- 桌面专用功能在安卓上本来就是安全的空实现：系统代理返回「不支持」，`points_to` 恒为 false，找不到 Verge 目录时导入数为 0，hosts 写入返回「不支持」（M4 改为写进内核配置）。
- `PlatformFeatures`：核心 `caral_core::PlatformFeatures::current()`，FFI `platform_features()`。
- 清理了只在安卓上出现的编译警告（`#[cfg]` 收紧，不是全局屏蔽）。

### 留到后续里程碑
- 订阅下载本身在安卓上已经验证可用（HTTPS 正常），但「通过真实订阅链接添加、重启后能在线更新」还要在真机上用真实订阅走一遍（M2 真机测试时一起做）。
- 本地 `mixed-port`（默认 7890，只监听 127.0.0.1）在安卓上对同一台手机上的其他应用也可见，任何应用都能不经授权使用这个代理。M2 要决定：VPN 模式下默认关闭端口，或者加上认证。

## 13. 真机验证（2026-12-06）

设备：小米 14 Pro（HyperOS，Android 16，arm64），通过无线调试安装。

| 项目 | 结果 |
|---|---|
| 安装与启动 | 正常；`libmihomo.so` 被解压到原生库目录，可以执行 |
| 局域网同步 | 手机和 macOS 版互相发现、配对，首次同步把订阅（名称与链接）传到手机，手机自己用 HTTPS 下载了订阅内容（161 个节点） |
| 凭据 | 重开 App 后同步用的设备 ID 不变 |
| 连接 | 点击后约 1 秒建立 `tun0`；手机其他应用的流量经 VPN 进入内核 |
| 分流 | `www.google.com` 命中订阅里的 `DOMAIN-SUFFIX,google.com` 规则，经代理节点返回 200；`www.baidu.com` 返回 200 |

### 真机暴露并已修复的问题
1. **geo 数据缺失，导致连接超时、整机断网**：订阅里用了 GEOSITE 规则，内核在预检时要直连 GitHub 下载 `GeoSite.dat`，实测只有约 7 KB/s，80 秒后超时失败。而当时 VPN 网卡已经建好，内核却还没起来，这段时间整台手机都上不了网。修复：
   - `scripts/fetch-geo.sh`：固定 meta-rules-dat `release` 分支上的提交，下载 `geosite.dat` 和 `country.mmdb`（共 12 MB）并校验 SHA-256；`build-android.sh` 把它们打进 APK 的 `assets/geo`。
   - `GeoData.ensure`：每次安装或更新后，把 geo 数据放进内核工作目录，并删掉大小写不同的旧文件（比如下载到一半的 `GeoSite.dat`），因为内核找文件时不区分大小写。
   - **预检提前**：`Engine::tun_params` 在建立网卡之前完成写配置、准备 geo 数据和 `mihomo -t` 预检，失败时手机网络不受影响。
2. **小米系统的 VPN 授权框**：授权框正常弹出，不需要额外的系统设置。

### 待跟进
- macOS 版目前的 geo 数据来自本机 Clash Verge 的目录，也应该改用 `fetch-geo.sh` 随包附带，两端保持一致。
- 同步过来的节点选择与 Mac 上不一致的问题还没核实（手机上的「手动选择」组默认选了第一个节点）。


## 14. M3 界面（进行中，2026-12-06）

安卓界面按 macOS 版重写，设计语言与数据流一一对应：

| 方面 | 做法 |
|---|---|
| 配色与尺寸 | `ui/Theme.kt` 逐项照搬 `Theme.swift` 的色值（夜紫 + 奶油两套色板、薄荷 / 蜜桃 / 玫瑰状态色），间距同为 4pt 网格；字号整体放大约 15% 适配手机 |
| 图标 | `ui/Icons.kt` 由 `Icons.swift` 的 SVG 路径原样转换（52 个），线宽与放大比例相同；改图标时两边一起改 |
| 文案 | 直接使用 macOS 版语言包（构建时复制），`assets/i18n-android` 只改写少数平台相关的句子（钥匙串、菜单栏、右键等） |
| 品牌 | App 内标志用 macOS 的 `logo.png`；启动器图标由 `scripts/icon/make-android-icon.swift` 从 macOS 图标生成自适应图标（待审核，见 `tmp/icon-candidates/android/`） |
| 数据流 | `AppModel.kt` 对应 `AppModel.swift`：每秒刷新状态与流量、所有引擎调用在后台线程、错误码映射为当前语言文案 |

页面：首页（开关、当前节点、代理模式、流量曲线与统计、网站测试、出口 IP）、节点（分组、搜索、按延迟排序、单个 / 全部测速）、规则（规则测试、自定义规则增删改、兜底域名、订阅规则列表）、连接记录（筛选、断开、为此添加规则）、订阅（添加 / 粘贴、更新、使用、重命名、删除、用量与到期）、设置（外观、语言、局域网同步、AI 判断配置、后台保活、关于）、欢迎页。

导航：手机底部五项（连接、节点、规则、订阅、设置），连接记录从首页「活动连接」和规则页进入。

尚未移植：AI 单个 / 批量判断的交互（配置已可保存）、规则集列表与更新、节点网格视图、hosts 方案（M4）。macOS 专有的系统代理、特权助手、界面缩放、菜单栏不移植。
