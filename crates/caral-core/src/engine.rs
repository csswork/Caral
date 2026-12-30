//! Engine：界面层唯一需要调用的入口。所有方法都是同步的，界面应在后台线程调用。

use std::collections::{HashMap, VecDeque};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use caral_profile::Profile;
use caral_profile::custom::{self, CustomRule};

use crate::ai;
use crate::connections::{Conn, ConnStore, parse_target};
use caral_profile::fetch::{FetchOptions, check_url, fetch};
use caral_profile::sanitize::{Controller as Ctl, Mode, MultiRoute, RuntimeOptions, SpeedRoute, build_runtime_config, is_internal_group, speed_group_name};
use caral_profile::validate::validate;

use crate::controller::Controller;
use crate::error::{CoreError, Result};
#[cfg(target_os = "macos")]
use crate::helper;
use crate::mihomo::{self, CoreProcess};
use crate::paths::{Paths, random_hex, write_private};
use crate::store::{Incoming, ProfileMeta, Store};
use crate::region::Regions;
use crate::{secrets, sysproxy, verge};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProxyMode {
    Rule,
    Global,
    Direct,
}

impl ProxyMode {
    fn as_str(self) -> &'static str {
        match self {
            ProxyMode::Rule => "rule",
            ProxyMode::Global => "global",
            ProxyMode::Direct => "direct",
        }
    }
}

/// 接管方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Take {
    /// 设置系统代理（默认，无需管理员权限）
    SystemProxy,
    /// 增强模式：虚拟网卡接管全部流量（需要特权助手，M2 实现）
    Tun,
    /// 只开本地端口，不修改任何系统设置
    PortOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mixed_port: u16,
    pub allow_lan: bool,
    pub mode: ProxyMode,
    pub take: Take,
    pub auto_connect: bool,
    pub test_url: String,
    /// 当前订阅的 分组 → 选中的节点（未连接时也能选，连接后自动应用）
    pub selections: HashMap<String, String>,
    /// 其他订阅各自的节点选择（订阅 ID → 分组 → 节点），切回该订阅时恢复
    pub saved_selections: HashMap<String, HashMap<String, String>>,
    /// 用户自定义规则，对所有订阅生效，插在订阅规则之前
    pub custom_rules: Vec<CustomRule>,
    /// AI 判断（默认关闭；API Key 存钥匙串，不在这里）
    pub ai: ai::AiSettings,
    /// 系统代理排除：用户添加的条目
    pub proxy_bypass: Vec<String>,
    /// 是否包含内置的默认排除（本机与局域网地址）
    pub bypass_defaults: bool,
    /// hosts 方案里的域名：加入系统代理排除，并在内核里直连（否则走代理时在远端解析，hosts 不起作用）
    pub hosts_direct: bool,
    /// 虚拟网卡模式下使用 FakeIP（默认关闭，返回真实 IP）；其他接管方式下不起作用
    pub fake_ip: bool,
    /// 使用 FakeIP 时仍返回真实 IP 的域名（含子域名）
    pub fake_ip_exclude: Vec<String>,
    /// 按应用分流的设置
    pub routing: Routing,
    /// 拦截广告（默认关闭；各设备各自管理，不参与局域网同步）
    pub ads: AdSettings,
    /// 系统代理守卫：被其他软件改掉时自动恢复
    pub proxy_guard: bool,
    pub proxy_guard_secs: u32,
    /// 智能选路（默认关闭；各设备各自管理，不参与局域网同步）
    pub smart: SmartSettings,
    /// 各订阅中各分组的自动选路方式（订阅 ID → 分组 → 方式）
    pub smart_groups: HashMap<String, HashMap<String, GroupPolicy>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mixed_port: 7890,
            allow_lan: false,
            mode: ProxyMode::Rule,
            // 安卓、iOS 不能改系统代理，只能用系统 VPN 接管
            take: if cfg!(any(target_os = "android", target_os = "ios")) { Take::Tun } else { Take::SystemProxy },
            auto_connect: false,
            test_url: DEFAULT_TEST_URL.into(),
            selections: HashMap::new(),
            saved_selections: HashMap::new(),
            custom_rules: Vec::new(),
            ai: ai::AiSettings::default(),
            proxy_bypass: Vec::new(),
            bypass_defaults: true,
            hosts_direct: true,
            fake_ip: false,
            fake_ip_exclude: Vec::new(),
            routing: Routing::default(),
            ads: AdSettings::default(),
            proxy_guard: false,
            proxy_guard_secs: 30,
            smart: SmartSettings::default(),
            smart_groups: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub connected: bool,
    pub mode: ProxyMode,
    pub take: Take,
    pub uptime_secs: u64,
    pub mixed_port: u16,
    /// 主订阅
    pub profile_id: Option<String>,
    /// 正在使用的全部订阅，主订阅在最前
    pub active_profiles: Vec<String>,
    pub core_version: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Traffic {
    pub up: u64,
    pub down: u64,
    pub total_up: u64,
    pub total_down: u64,
    /// 内核内存占用（字节），未连接时为 0
    pub memory: u64,
    /// 活动连接数
    pub active_connections: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    /// 协议或分组类型，如 Vless、AnyTLS、Selector
    pub kind: String,
    /// None = 未测速；Some(0) = 超时
    pub delay_ms: Option<u32>,
    /// 所属地区：国家代码，识别不出为 `other`；不是代理节点（分组、直连、信息条目）时为空
    pub region: String,
}

/// 一条规则。kind 统一为配置文件里的写法（如 DOMAIN-SUFFIX、GEOIP、MATCH）。
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub kind: String,
    /// 匹配内容；MATCH 为空
    pub payload: String,
    /// 命中后使用的策略（分组名、DIRECT、REJECT 等）
    pub proxy: String,
    /// 来自用户自定义规则（位于列表最前）
    pub custom: bool,
}

/// 规则测试的结果：内核对这个目标的真实决定（命中的规则、线路），以及试连是否成功。
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub host: String,
    pub port: u16,
    /// 命中的规则类型（配置文件写法）；全局 / 直连模式下为空
    pub rule: String,
    pub rule_payload: String,
    /// 命中的是用户自定义规则
    pub custom: bool,
    /// 从策略分组到最终节点
    pub chain: Vec<String>,
    /// 是否可达：内核拨号成功，且之后 1.5 秒内远端没有主动断开
    pub ok: bool,
    /// 内核完成拨号所用时间（直连为连到目标，走代理为连到节点），成功时才有
    pub latency_ms: Option<u32>,
    pub error: Option<String>,
    /// 是否从内核日志拿到了命中信息（没拿到时 rule / chain 为空）
    pub matched: bool,
}

/// AI 判断的配置（API Key 只告诉界面「有没有」，不返回内容）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiConfig {
    pub settings: ai::AiSettings,
    pub has_key: bool,
}

/// 自定义规则及其在当前订阅下的解析情况。
#[derive(Debug, Clone, PartialEq)]
pub struct CustomRules {
    pub rules: Vec<CustomRule>,
    /// 「代理」目标对应的分组（当前订阅的主分组）
    pub main_group: Option<String>,
    /// 当前订阅里找不到、已改用主分组的分组名
    pub fallback: Vec<String>,
}

/// 规则集（rule-providers）。条数与更新时间只有连接后才能从内核读到。
#[derive(Debug, Clone, PartialEq)]
pub struct RuleProvider {
    pub name: String,
    /// domain / ipcidr / classical
    pub behavior: String,
    /// http / file / inline
    pub vehicle: String,
    pub count: Option<u32>,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub kind: String,
    /// 只有 select 类型能手动选择；url-test/fallback 由内核自动挑选
    pub selectable: bool,
    pub now: String,
    pub nodes: Vec<Node>,
    /// 订阅里按用途分的组（「🎥 Netflix」）：在「分流」页设置，不在「线路」页展示
    pub purpose: bool,
}

#[derive(Default)]
struct TrafficState {
    up: AtomicU64,
    down: AtomicU64,
    total_up: AtomicU64,
    total_down: AtomicU64,
    memory: AtomicU64,
    /// 最近几分钟每秒的速度，界面切回前台时用它补上曲线
    history: Mutex<VecDeque<TrafficPoint>>,
}

/// 某一秒的速度（字节/秒）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrafficPoint {
    /// Unix 秒
    pub at: i64,
    pub up: u64,
    pub down: u64,
}

/// 速度历史保留的秒数，与界面曲线的长度一致
const TRAFFIC_HISTORY: usize = 300;

impl TrafficState {
    fn record(&self, at: i64, up: u64, down: u64) {
        let mut h = self.history.lock().unwrap_or_else(|e| e.into_inner());
        h.push_back(TrafficPoint { at, up, down });
        while h.len() > TRAFFIC_HISTORY {
            h.pop_front();
        }
    }
}

/// 内核运行方式：普通用户进程（系统代理/仅端口），或由特权助手以 root 运行（虚拟网卡）。
enum CoreHandle {
    Local(CoreProcess),
    #[cfg(target_os = "macos")]
    Helper(helper::HelperCore),
}

impl CoreHandle {
    fn controller(&self) -> &Controller {
        match self {
            CoreHandle::Local(c) => &c.controller,
            #[cfg(target_os = "macos")]
            CoreHandle::Helper(h) => &h.controller,
        }
    }
    fn started(&self) -> std::time::Instant {
        match self {
            CoreHandle::Local(c) => c.started,
            #[cfg(target_os = "macos")]
            CoreHandle::Helper(h) => h.started,
        }
    }
    fn is_alive(&mut self) -> bool {
        match self {
            CoreHandle::Local(c) => c.is_alive(),
            #[cfg(target_os = "macos")]
            CoreHandle::Helper(h) => h.is_alive(),
        }
    }
    fn is_helper(&self) -> bool {
        !matches!(self, CoreHandle::Local(_))
    }
}

struct Running {
    core: CoreHandle,
    secret: String,
    stop: Arc<AtomicBool>,
    sysproxy: bool,
    version: String,
    /// 安卓：内核正在使用的虚拟网卡描述符编号（热重载时要写回配置，否则内核会关掉网卡）
    tun_fd: Option<i32>,
}

struct Inner {
    paths: Paths,
    store: Store,
    settings: Settings,
    resources: Option<PathBuf>,
    running: Option<Running>,
    /// AI 服务的 API Key（钥匙串里与订阅链接分开的条目）
    ai_secrets: Box<dyn secrets::SecretStore>,
    /// 局域网同步的设备密钥与状态加密密钥
    lan_secrets: Box<dyn secrets::SecretStore>,
    /// hosts 方案
    hosts: crate::hosts::HostsDoc,
    /// 测试引擎：不改动系统 hosts
    no_system_writes: bool,
    /// 自动选路与后台线程共用的状态
    auto: Arc<auto::Shared>,
    /// 域名分类库的索引，首次用到时载入
    geo: Mutex<Option<Arc<crate::geosite::GeoIndex>>>,
    /// 拦截广告与后台线程共用的状态
    ads: Arc<ads::Shared>,
    /// 走直连却很慢的网站
    slow: Arc<slow::Shared>,
}

pub struct Engine {
    inner: Mutex<Inner>,
    traffic: Arc<TrafficState>,
    conns: Arc<Mutex<ConnStore>>,
    /// AI 判断结果的本地缓存
    ai_cache: Mutex<ai::Cache>,
    /// 兜底域名的保存位置（数据目录下）
    fallback_path: PathBuf,
    /// 系统代理守卫的设置（守卫线程读取）
    guard: Arc<GuardState>,
    /// 局域网同步的运行状态
    lan: Mutex<lan::Runtime>,
    /// 局域网互传的记录与设置
    share: Mutex<share::Runtime>,
    /// 收到新内容时唤醒等待的界面线程
    share_cv: std::sync::Condvar,
    /// 智能选路：测速的运行状态与历史
    smart: Arc<smart::Runtime>,
    /// 同步会话互斥（对账、合并、应用一次只做一份）
    lan_op: Mutex<()>,
    rt: tokio::runtime::Runtime,
}

#[path = "engine_hosts.rs"]
mod hosts_ui;
pub use hosts_ui::{BypassInfo, HostsState, check_bypass};
use hosts_ui::{GUARD_LOCK, GuardState};

#[path = "engine_fakeip.rs"]
mod fakeip;
pub use fakeip::{FakeIp, check_fake_ip_domain};

#[path = "engine_home.rs"]
mod home;
pub use home::{IpInfo, lan_addresses};

#[path = "engine_smart.rs"]
mod smart;
pub use smart::{SmartSettings, SpeedNode, SpeedProgress, SpeedReport, SpeedStage};

#[path = "engine_auto.rs"]
mod auto;

#[path = "engine_geo.rs"]
mod geo;
pub use auto::{GroupPolicy, SmartGroup, SmartStatus, SwitchEvent, SwitchReason, TimelineSegment};

#[path = "engine_routing.rs"]
mod routing;
pub use routing::{CatalogItem, RegionChoice, Route, Routing, RoutingApp, RoutingView, SeenDomain, UnknownSource, parse_rule_lines};

#[path = "engine_ads.rs"]
mod ads;
pub use ads::{AdAllow, AdApp, AdDomain, AdSettings, AdSource, AdsView};
pub(crate) use ads::is_blocked;

#[path = "engine_slow.rs"]
mod slow;
pub use slow::SlowSiteStatus;

#[path = "engine_merge.rs"]
mod merge;

#[path = "engine_lan.rs"]
mod lan;
pub use lan::{LanDevice, LanInfo};

#[path = "engine_share.rs"]
mod share;
pub use share::{ShareInfo, ShareItem, ShareKind, ShareState, ShareTransfer};

/// AI 判断结果的缓存文件（数据目录下）
const AI_CACHE: &str = "ai-cache.json";
/// 兜底域名（走了默认策略的域名）的保存文件（数据目录下）
const FALLBACK_FILE: &str = "fallback.json";
/// 今天各分组的连接次数（数据目录下）
const USAGE_FILE: &str = "usage.json";
/// 今天的广告拦截统计（数据目录下）
const AD_STATS_FILE: &str = "ads-today.json";
/// 连接期间每隔多少秒检查一次兜底域名是否需要写盘
const FALLBACK_SAVE_SECS: u32 = 30;
/// 钥匙串里 AI API Key 的账户名
const AI_KEY: &str = "api-key";

/// 测延迟的地址。用 http：经 REALITY / Vision 等节点时，https 还要在隧道里再做一次 TLS 握手，
/// 加上 unified-delay 的二次请求，很容易超过测速上限，整组节点都显示超时。
const DEFAULT_TEST_URL: &str = "http://www.gstatic.com/generate_204";
/// 旧版本的默认测速地址：读到它时换成新的默认值（界面没有修改入口，只可能是默认值）
const OLD_DEFAULT_TEST_URL: &str = "https://www.gstatic.com/generate_204";
/// 单个节点测延迟的上限（毫秒）
const DELAY_TIMEOUT_MS: u32 = 5000;
/// 测整组延迟时同时测几个节点。一次全部交给内核会让大量节点共用同一个超时、互相抢带宽，
/// 卡住的节点还会拖住整个请求，结果几乎全是超时
const DELAY_WORKERS: usize = 12;

/// 记录"系统代理是我们设的"，崩溃后下次启动据此恢复，不误改其他软件设置的代理。
const SYSPROXY_MARK: &str = "sysproxy.on";
/// 记录"助手正在为我们运行虚拟网卡模式的内核"，异常退出后下次启动据此让助手停下。
const HELPER_MARK: &str = "helper.on";

impl Engine {
    /// `root`：数据目录（None 用系统默认位置）；`resources`：随 App 分发的 mihomo 与 geo 数据所在目录。
    ///
    /// 安卓、iOS 上没有可用的系统凭据库接口，也没有可靠的默认数据目录，必须改用 [`Engine::with_backend`]，
    /// 否则订阅链接与 API Key 只存在内存里，重启后丢失。
    pub fn new(root: Option<PathBuf>, resources: Option<PathBuf>) -> Result<Self> {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return Err(CoreError::Unsupported);
        }
        Self::with_secrets(root, resources, secrets::system)
    }

    /// 由宿主平台提供凭据库（安卓：Android Keystore）。数据目录必须明确给出（安卓：`Context.filesDir`）。
    pub fn with_backend(
        root: PathBuf,
        resources: Option<PathBuf>,
        backend: std::sync::Arc<dyn secrets::SecretBackend>,
    ) -> Result<Self> {
        let (subs, ai, lan) = secrets::from_backend(backend);
        Self::with_secrets(Some(root), resources, move |_: &std::path::Path| (subs, ai, lan))
    }

    /// 测试用：订阅链接只存在内存里，不写入系统钥匙串。
    #[doc(hidden)]
    pub fn new_ephemeral(root: PathBuf, resources: Option<PathBuf>) -> Result<Self> {
        let e = Self::with_secrets(
            Some(root),
            resources,
            |_: &std::path::Path| {
                let m = || Box::new(secrets::Memory::default()) as Box<dyn secrets::SecretStore>;
                (m(), m(), m())
            },
        )?;
        e.lock().no_system_writes = true;
        Ok(e)
    }

    fn with_secrets(
        root: Option<PathBuf>,
        resources: Option<PathBuf>,
        // 订阅链接、AI 密钥、局域网同步密钥的存储；要用到数据目录（macOS 上存成数据目录里的私有文件）
        make_secrets: impl FnOnce(
            &std::path::Path,
        ) -> (Box<dyn secrets::SecretStore>, Box<dyn secrets::SecretStore>, Box<dyn secrets::SecretStore>),
    ) -> Result<Self> {
        // 使用默认数据目录时，先把旧名称 MyClash 的数据搬过来
        let default_root = root.is_none();
        let paths = Paths::new(root.unwrap_or_else(Paths::default_root));
        if default_root {
            crate::legacy::migrate_data_dir(&paths.root);
        }
        paths.ensure()?;
        let (secrets, ai_secrets, lan_secrets) = make_secrets(&paths.root);
        let (secrets, ai_secrets, lan_secrets) =
            (secrets::cached(secrets), secrets::cached(ai_secrets), secrets::cached(lan_secrets));
        crate::applog::init(paths.root.join("caral.log"));
        crate::applog::log(format!("App 启动（核心 {}）", env!("CARGO_PKG_VERSION")));
        let mut settings: Settings = std::fs::read(paths.settings())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if settings.test_url == OLD_DEFAULT_TEST_URL {
            settings.test_url = DEFAULT_TEST_URL.into();
        }
        let store = Store::open(paths.clone(), secrets)?;
        #[cfg(target_os = "macos")]
        if default_root {
            store.migrate_legacy_secrets();
        }

        // 上次崩溃留下的系统代理：只在确认是我们设置的情况下清除
        let mark = paths.root.join(SYSPROXY_MARK);
        if mark.exists() {
            if sysproxy::points_to(settings.mixed_port) {
                let _ = sysproxy::disable();
            }
            let _ = std::fs::remove_file(mark);
        }

        // 上次被强制结束或崩溃时留下的内核：不清理的话会一直占着端口，导致连接失败
        mihomo::kill_stale(&paths);
        let mark = paths.root.join(HELPER_MARK);
        if mark.exists() {
            #[cfg(target_os = "macos")]
            helper::stop_core();
            let _ = std::fs::remove_file(mark);
        }

        let ai_cache: ai::Cache = std::fs::read(paths.root.join(AI_CACHE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();

        let lan = lan::Runtime::load(&paths.root);
        let share = share::Runtime::load(&paths.root);
        let hosts: crate::hosts::HostsDoc = std::fs::read(paths.root.join(hosts_ui::HOSTS_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let smart = Arc::new(smart::Runtime::load(&paths.root));
        let auto = Arc::new(auto::Shared::load(&paths.root));
        let fallback_path = paths.root.join(FALLBACK_FILE);
        let mut conns = ConnStore::default();
        if let Some(list) = std::fs::read(&fallback_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        {
            conns.load_fallback(list);
        }
        if let Some(u) = std::fs::read(fallback_path.with_file_name(USAGE_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            conns.load_usage(u);
        }
        if let Some(s) = std::fs::read(paths.root.join(AD_STATS_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            conns.load_ads(s);
        }
        let ads = Arc::new(ads::Shared::load(&paths.root, &paths.run(), &settings.ads));
        let slow = Arc::new(slow::Shared::load(&paths.root, &paths.run()));

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .map_err(CoreError::Io)?;
        Ok(Self {
            inner: Mutex::new(Inner {
                paths,
                store,
                settings,
                resources,
                running: None,
                ai_secrets,
                lan_secrets,
                hosts,
                no_system_writes: false,
                auto,
                geo: Mutex::default(),
                ads,
                slow,
            }),
            traffic: Arc::default(),
            conns: Arc::new(Mutex::new(conns)),
            ai_cache: Mutex::new(ai_cache),
            fallback_path,
            guard: Arc::default(),
            lan: Mutex::new(lan),
            share: Mutex::new(share),
            share_cv: std::sync::Condvar::new(),
            smart,
            lan_op: Mutex::new(()),
            rt,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------- 连接 ----------

    pub fn status(&self) -> Status {
        let mut g = self.lock();
        // 内核意外退出时同步状态
        if g.running.as_mut().is_some_and(|r| !r.core.is_alive()) {
            Self::teardown(&mut g, "内核已不在运行");
        }
        let s = &g.settings;
        Status {
            connected: g.running.is_some(),
            mode: s.mode,
            take: s.take,
            uptime_secs: g
                .running
                .as_ref()
                .map_or(0, |r| r.core.started().elapsed().as_secs()),
            mixed_port: s.mixed_port,
            profile_id: g.store.current_id().map(str::to_owned),
            active_profiles: g.store.active_ids(),
            core_version: g
                .running
                .as_ref()
                .map(|r| r.version.clone())
                .unwrap_or_default(),
        }
    }

    pub fn connect(&self) -> Result<()> {
        self.connect_inner(None)
            .inspect_err(|e| crate::applog::log(format!("连接失败：{e}")))
    }

    /// 安卓：VpnService 建好的虚拟网卡需要配置的 (网卡地址, DNS 地址, MTU)。
    /// 地址取决于当前订阅的 fake-ip 网段，所以要在建立网卡前先问一次。
    ///
    /// 同时完成配置预检：放在建立虚拟网卡之前，预检失败或耗时（比如内核要下载 geo 数据）时
    /// 不会出现网卡已接管全部流量、内核却还没起来，整台手机断网的情况。
    pub fn tun_params(&self) -> Result<(std::net::Ipv4Addr, std::net::Ipv4Addr, u32)> {
        let g = self.lock();
        let cfg = Self::runtime_config(&g, "", Some(0))?;
        if g.running.is_none() {
            write_private(&g.paths.config(), serde_yaml_ng::to_string(&cfg)?.as_bytes())?;
            mihomo::ensure_geo(&g.paths.run(), g.resources.as_deref());
            let bin = mihomo::find(g.resources.as_deref()).ok_or(CoreError::NoCore)?;
            mihomo::check(&bin, &g.paths)?;
        }
        let (addr, dns) = caral_profile::sanitize::tun_inet4(&cfg);
        Ok((addr, dns, caral_profile::sanitize::TUN_MTU))
    }

    /// 安卓：用 VpnService 建好的虚拟网卡连接。`fd` 的所有权交给引擎：连接期间引擎一直持有它
    /// （换订阅、改模式时要用同一块网卡重启内核），断开时关闭；连接失败时立即关闭。
    #[cfg(unix)]
    pub fn connect_tun_fd(&self, fd: i32) -> Result<()> {
        let r = self.connect_inner(Some(fd)).inspect_err(|e| crate::applog::log(format!("连接失败：{e}")));
        let kept = self.lock().running.as_ref().is_some_and(|run| run.tun_fd == Some(fd));
        if !kept {
            // SAFETY：fd 由调用方转交，引擎没有保存它，此后不再使用这个编号
            unsafe { libc::close(fd) };
        }
        r
    }

    fn connect_inner(&self, tun_fd: Option<i32>) -> Result<()> {
        let mut g = self.lock();
        if g.running.is_some() {
            return Ok(());
        }
        let take = if tun_fd.is_some() { Take::Tun } else { g.settings.take };
        let port = g.settings.mixed_port;
        if port_busy(port, take == Take::Tun) {
            return Err(CoreError::PortInUse(port));
        }

        let bin = mihomo::find(g.resources.as_deref()).ok_or(CoreError::NoCore)?;
        let secret = random_hex(16);
        Self::write_config(&g, &secret, tun_fd)?;
        mihomo::ensure_geo(&g.paths.run(), g.resources.as_deref());
        // 虚拟网卡模式由助手对约束后的配置以 root 预检，这里不再重复
        if take != Take::Tun || tun_fd.is_some() {
            mihomo::check(&bin, &g.paths)?;
        }

        let core = match take {
            Take::Tun if tun_fd.is_some() => {
                let core = mihomo::start(&bin, &g.paths, secret.clone(), tun_fd)?;
                mihomo::wait_tun(&g.paths, &core.controller, Duration::from_secs(3))?; // 失败时 core 被 drop，进程随之结束
                CoreHandle::Local(core)
            }
            #[cfg(target_os = "macos")]
            Take::Tun => {
                if helper::state() != helper::HelperState::Ready {
                    return Err(CoreError::HelperRequired);
                }
                let yaml = std::fs::read_to_string(g.paths.config())?;
                let core = helper::HelperCore::start(yaml, secret.clone())?;
                let _ = std::fs::write(g.paths.root.join(HELPER_MARK), b"");
                CoreHandle::Helper(core)
            }
            #[cfg(not(target_os = "macos"))]
            Take::Tun => return Err(CoreError::Unsupported),
            _ => CoreHandle::Local(mihomo::start(&bin, &g.paths, secret.clone(), None)?),
        };
        let version = core.controller().version().unwrap_or_default();
        for (group, node) in &g.settings.selections {
            let _ = core.controller().select(group, node);
        }
        Self::after_core_ready(&g, core.controller());

        let mut sysproxy_on = false;
        if take == Take::SystemProxy {
            let _ = std::fs::write(g.paths.root.join(SYSPROXY_MARK), b"");
            let bypass = Self::effective_bypass(&g);
            let refs: Vec<&str> = bypass.iter().map(String::as_str).collect();
            sysproxy::enable("127.0.0.1", port, &refs)?; // 失败时 core 被 drop，进程随之结束
            sysproxy_on = true;
        }

        let stop = Arc::new(AtomicBool::new(false));
        if sysproxy_on {
            self.guard.update(&g.settings, Self::effective_bypass(&g));
            self.spawn_guard(port, stop.clone());
        }
        self.spawn_traffic(core.controller().clone(), stop.clone());
        self.spawn_connections(core.controller().clone(), stop.clone(), g.slow.clone(), g.auto.clone());
        self.spawn_auto(g.auto.clone(), core.controller().clone(), stop.clone());
        Self::spawn_ads(g.ads.clone(), core.controller().clone(), port, stop.clone());
        crate::applog::log(format!("已连接：接管方式 {take:?}，内核 {version}"));
        g.running = Some(Running {
            core,
            secret,
            stop,
            sysproxy: sysproxy_on,
            version,
            tun_fd,
        });
        Ok(())
    }

    pub fn disconnect(&self) -> Result<()> {
        let mut g = self.lock();
        Self::teardown(&mut g, "请求断开（手动断开或修改设置后重连）");
        drop(g);
        save_fallback(&self.conns, &self.fallback_path);
        Ok(())
    }

    /// 断开并结束内核；`reason` 写入运行日志，便于事后查清为什么断开。
    fn teardown(g: &mut Inner, reason: &str) {
        if let Some(r) = g.running.take() {
            crate::applog::log(format!(
                "断开：{reason}（已运行 {} 秒）",
                r.core.started().elapsed().as_secs()
            ));
            r.stop.store(true, Ordering::Relaxed);
            g.auto.stopped();
            // 等守卫完成正在进行的恢复，避免关掉系统代理后又被它打开
            let _guard = GUARD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            if r.sysproxy && sysproxy::points_to(g.settings.mixed_port) {
                let _ = sysproxy::disable();
            }
            let _ = std::fs::remove_file(g.paths.root.join(SYSPROXY_MARK));
            let helper = r.core.is_helper();
            let tun_fd = r.tun_fd;
            drop(r); // 结束内核进程
            if helper {
                let _ = std::fs::remove_file(g.paths.root.join(HELPER_MARK));
            }
            #[cfg(unix)]
            if let Some(fd) = tun_fd {
                // SAFETY：引擎持有的虚拟网卡描述符，内核已结束，之后不再使用；关闭后网卡随之消失
                unsafe { libc::close(fd) };
            }
            #[cfg(not(unix))]
            let _ = tun_fd;
        }
    }

    /// 安卓：cmfa 版内核运行在嵌入模式，不允许通过控制接口修改配置。换订阅、改模式时，
    /// 用同一块网卡、同一个密钥重启内核（统计线程会自动重连）。失败时断开连接。
    fn restart_tun_core(g: &mut Inner) -> Result<()> {
        // 先预检新配置：有问题就保持旧内核继续运行
        let bin = mihomo::find(g.resources.as_deref()).ok_or(CoreError::NoCore)?;
        mihomo::check(&bin, &g.paths)?;
        let Some(Running { core, secret, stop, sysproxy, version, tun_fd }) = g.running.take() else {
            return Ok(());
        };
        drop(core); // 旧内核占着端口和控制 socket，先结束它
        let started = mihomo::start(&bin, &g.paths, secret.clone(), tun_fd).and_then(|c| {
            mihomo::wait_tun(&g.paths, &c.controller, Duration::from_secs(3))?;
            Ok(c)
        });
        match started {
            Ok(c) => {
                g.running = Some(Running { core: CoreHandle::Local(c), secret, stop, sysproxy, version, tun_fd });
                Ok(())
            }
            Err(e) => {
                stop.store(true, Ordering::Relaxed);
                #[cfg(unix)]
                if let Some(fd) = tun_fd {
                    // SAFETY：同 teardown
                    unsafe { libc::close(fd) };
                }
                Err(e)
            }
        }
    }

    fn write_config(g: &Inner, secret: &str, tun_fd: Option<i32>) -> Result<()> {
        let cfg = Self::runtime_config(g, secret, tun_fd)?;
        write_private(
            &g.paths.config(),
            serde_yaml_ng::to_string(&cfg)?.as_bytes(),
        )?;
        Ok(())
    }

    fn runtime_config(g: &Inner, secret: &str, tun_fd: Option<i32>) -> Result<serde_yaml_ng::Mapping> {
        let profile = Self::active_profile(g)?;
        let issues = validate(&profile);
        if !issues.is_empty() {
            let text: Vec<String> = issues.iter().take(3).map(ToString::to_string).collect();
            return Err(CoreError::InvalidProfile(text.join("；")));
        }
        let s = &g.settings;
        let tun = s.take == Take::Tun || tun_fd.is_some();
        let routing = Self::routing_plan(g, &profile);
        let opts = RuntimeOptions {
            mixed_port: s.mixed_port,
            allow_lan: s.allow_lan,
            mode: match s.mode {
                ProxyMode::Rule => Mode::Rule,
                ProxyMode::Global => Mode::Global,
                ProxyMode::Direct => Mode::Direct,
            },
            log_level: "warning",
            controller: if cfg!(windows) {
                Ctl::NamedPipe(g.paths.socket().to_string_lossy().into_owned())
            } else {
                Ctl::UnixSocket(g.paths.socket())
            },
            secret: secret.to_owned(),
            tun,
            tun_fd,
            ipv6: false,
            fake_ip: s.fake_ip,
            fake_ip_exclude: s.fake_ip_exclude.clone(),
            prepend_rules: Self::hosts_rules(g).into_iter().chain(custom::render(&s.custom_rules, &profile).lines).collect(),
            speed_route: Self::speed_route(s, &profile),
            multi_route: Self::multi_route(s, &profile),
            ads: Self::ads_plan(g, tun && tun_fd.is_none(), routing.is_some()),
            routing,
            geo_route: Self::geo_route(&profile),
            anytls_idle: smart::idle_secs(s, tun_fd.is_some()),
        };
        let (cfg, _report) = build_runtime_config(&profile, &opts);
        Ok(cfg)
    }

    /// 当前订阅或设置变化后，在不断开的情况下热重载。
    /// 虚拟网卡模式下内核由助手以 root 运行，App 不能直接重载配置，改为请助手约束、预检后热重载。
    /// 返回 true 表示需要调用方在释放锁之后重新连接（助手版本不支持热重载时）。
    #[must_use = "返回 true 时需要重新连接"]
    fn reload_if_running(g: &mut Inner) -> Result<bool> {
        #[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
        let Some((secret, is_helper, tun_fd)) = g
            .running
            .as_ref()
            .map(|r| (r.secret.clone(), r.core.is_helper(), r.tun_fd))
        else {
            return Ok(false);
        };
        // 只有助手明确应答且版本已变（App 更新后重装了助手）才断开重连；
        // 助手暂时无应答时照常尝试热重载，失败只报错，内核按原配置继续运行
        #[cfg(target_os = "macos")]
        if is_helper && helper::version_mismatch() {
            Self::teardown(g, "助手版本已变化，需要重新连接");
            return Ok(true);
        }
        g.auto.invalidate();
        Self::write_config(g, &secret, tun_fd)?;
        if tun_fd.is_some() {
            Self::restart_tun_core(g)?;
        }
        let r = g.running.as_ref().ok_or(CoreError::NotRunning)?;
        match &r.core {
            _ if tun_fd.is_some() => {}
            #[cfg(target_os = "macos")]
            CoreHandle::Helper(h) => h.reload(std::fs::read_to_string(g.paths.config())?).inspect_err(|e| {
                crate::applog::log(format!("虚拟网卡内核热重载失败（内核继续按原配置运行）：{e}"));
            })?,
            CoreHandle::Local(_) => {
                let bin = mihomo::find(g.resources.as_deref()).ok_or(CoreError::NoCore)?;
                mihomo::check(&bin, &g.paths)?;
                r.core.controller().reload(&g.paths.config())?;
            }
        }
        for (group, node) in &g.settings.selections {
            let _ = r.core.controller().select(group, node);
        }
        Self::after_core_ready(g, r.core.controller());
        Ok(false)
    }

    /// 连接记录：每秒轮询活动连接，同时订阅日志补上短连接、捕获拨号失败。内核停止时把活动连接转为已结束。
    fn spawn_connections(&self, ctl: Controller, stop: Arc<AtomicBool>, slow: Arc<slow::Shared>, auto: Arc<auto::Shared>) {
        let store = self.conns.clone();
        let fallback_path = self.fallback_path.clone();
        let (poll_ctl, poll_stop) = (ctl.clone(), stop.clone());
        std::thread::Builder::new()
            .name("caral-connections".into())
            .spawn(move || {
                let mut tick = 0u32;
                while !poll_stop.load(Ordering::Relaxed) {
                    if let Ok(v) = poll_ctl.connections() {
                        store.lock().unwrap_or_else(|e| e.into_inner()).apply_snapshot(&v);
                        if slow.observe(&store) {
                            auto.touch();
                        }
                    }
                    tick += 1;
                    if tick.is_multiple_of(FALLBACK_SAVE_SECS) {
                        save_fallback(&store, &fallback_path);
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
                store.lock().unwrap_or_else(|e| e.into_inner()).close_all_live();
                save_fallback(&store, &fallback_path);
            })
            .expect("创建连接记录线程失败");

        let store = self.conns.clone();
        std::thread::Builder::new()
            .name("caral-logs".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = ctl.stream_logs(&stop, |line| {
                        store.lock().unwrap_or_else(|e| e.into_inner()).apply_log(line);
                    });
                    std::thread::sleep(Duration::from_millis(500));
                }
            })
            .expect("创建日志线程失败");
    }

    /// 规则测试：经本地代理端口对目标发起一次试连（只建立隧道、不发送数据，约 1.5 秒后断开），
    /// 从内核日志取回它对这个目标的真实决定。需要已连接。
    /// 失败原因除内核给出的拨号错误外，还有：proxy_port（代理端口异常）、timeout（10 秒内没有结果）、
    /// rejected（命中拒绝规则）、remote_closed（经节点连接后被远端断开，常见于域名无法解析）。
    pub fn probe(&self, target: &str) -> Result<Probe> {
        use std::io::{Read, Write};
        use std::net::{SocketAddr, TcpStream};

        let (host, port) = parse_target(target).ok_or(CoreError::InvalidRule(custom::RuleIssue::BadDomain))?;
        let (mixed_port, custom_lines) = {
            let g = self.lock();
            if g.running.is_none() {
                return Err(CoreError::NotRunning);
            }
            let lines = Self::active_profile(&g)
                .ok()
                .map(|p| custom::render(&g.settings.custom_rules, &p).lines)
                .unwrap_or_default();
            (g.settings.mixed_port, lines)
        };

        let mut s = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], mixed_port)), Duration::from_secs(3))?;
        let source = s.local_addr()?.to_string();
        self.conns.lock().unwrap_or_else(|e| e.into_inner()).begin_probe(&source);
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        s.set_write_timeout(Some(Duration::from_secs(3)))?;
        let authority = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
        let started = Instant::now();
        s.write_all(format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes())?;
        // 内核收到 CONNECT 会先回 200，再去拨号；这个响应只说明代理端口正常，不代表目标可达
        let mut buf = [0u8; 256];
        let head_ok = match s.read(&mut buf) {
            Ok(n) => {
                let head = String::from_utf8_lossy(&buf[..n]);
                head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
            }
            Err(_) => false,
        };

        // 真正的结果看内核日志：info 表示内核这一侧已连上（含命中规则与线路），warning 为拨号失败及原因。
        // 首次用到 GEOSITE 等数据时内核要先加载，日志可能晚到，最多等 10 秒
        let mut logged = None;
        let mut log_at = started.elapsed();
        if head_ok {
            while started.elapsed() < Duration::from_secs(10) {
                if let Some(c) = self.conns.lock().unwrap_or_else(|e| e.into_inner()).take_probe(&source) {
                    log_at = started.elapsed();
                    logged = Some(c);
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        // 内核这一侧连上后，再观察 1.5 秒：走代理时目标不可达（如域名无法解析）通常表现为节点主动断开
        let error = match &logged {
            _ if !head_ok => Some("proxy_port".to_owned()),
            None => Some("timeout".to_owned()),
            Some(c) if c.error.is_some() => c.error.clone(),
            Some(c) if c.chain.last().is_some_and(|n| n.eq_ignore_ascii_case("REJECT") || n.eq_ignore_ascii_case("REJECT-DROP")) => {
                Some("rejected".to_owned())
            }
            Some(_) => {
                s.set_read_timeout(Some(Duration::from_millis(1500)))?;
                match s.read(&mut buf) {
                    Ok(0) => Some("remote_closed".to_owned()),
                    Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                        Some("remote_closed".to_owned())
                    }
                    _ => None, // 超时：连接保持着，视为可达
                }
            }
        };
        drop(s);

        let ok = error.is_none();
        let matched = logged.is_some();
        let mut c = logged.unwrap_or_default();
        ads::relabel(&mut c);
        hide_internal(&mut c.chain);
        let custom = !c.rule.is_empty()
            && custom_lines
                .iter()
                .filter_map(|l| parse_rule_line(l))
                .any(|r| r.kind == c.rule && r.payload == c.rule_payload);
        Ok(Probe {
            host,
            port,
            custom,
            ok,
            latency_ms: ok.then(|| log_at.as_millis().min(u128::from(u32::MAX)) as u32),
            error,
            rule: c.rule,
            rule_payload: c.rule_payload,
            chain: c.chain,
            matched,
        })
    }

    // ---------- AI 判断 ----------

    pub fn ai_config(&self) -> AiConfig {
        let g = self.lock();
        AiConfig {
            settings: g.settings.ai.clone(),
            has_key: g.ai_secrets.get(AI_KEY).ok().flatten().is_some_and(|k| !k.trim().is_empty()),
        }
    }

    /// 保存 AI 配置。`api_key`：None 表示不改，空字符串表示删除。
    pub fn set_ai_config(&self, settings: ai::AiSettings, api_key: Option<String>) -> Result<AiConfig> {
        let url = settings.base_url.trim();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(CoreError::AiBadUrl);
        }
        let mut g = self.lock();
        match api_key.as_deref().map(str::trim) {
            Some("") => g.ai_secrets.delete(AI_KEY)?,
            Some(k) => g.ai_secrets.set(AI_KEY, k)?,
            None => {}
        }
        g.settings.ai = ai::AiSettings {
            base_url: url.to_owned(),
            model: settings.model.trim().to_owned(),
            ..settings
        };
        Self::save_settings(&g)?;
        drop(g);
        Ok(self.ai_config())
    }

    /// 本地缓存里的判断结果（不发送任何请求）。
    pub fn ai_cached(&self, q: &ai::Query, lang: &str) -> Option<ai::Verdict> {
        self.ai_cache.lock().unwrap_or_else(|e| e.into_inner()).get(&q.domain, lang)
    }

    /// 发送给 AI 服务判断。只发送 `q` 里的内容（界面已在发送前展示给用户）；结果写入本地缓存。
    pub fn ai_judge(&self, q: &ai::Query, lang: &str) -> Result<ai::Verdict> {
        let resp = self.ai_send(|settings, json_mode| ai::request_body(settings, q, lang, json_mode))?;
        let verdict = ai::parse_response(&resp, q).ok_or_else(|| CoreError::Ai("unreadable".into()))?;
        self.ai_store(&[(q.domain.clone(), verdict.clone())], lang);
        Ok(verdict)
    }

    /// 落到兜底规则的域名（来自连接记录），按出现次数排序。
    pub fn fallback_domains(&self, limit: usize) -> Vec<crate::connections::FallbackDomain> {
        self.conns.lock().unwrap_or_else(|e| e.into_inner()).fallback_domains(limit)
    }

    /// 清空兜底域名记录，并删除保存的文件。
    pub fn clear_fallback_domains(&self) -> Result<()> {
        // 删除文件时继续持有记录锁，避免与定时写盘交错
        let mut store = self.conns.lock().unwrap_or_else(|e| e.into_inner());
        store.clear_fallback();
        let removed = std::fs::remove_file(&self.fallback_path);
        drop(store);
        match removed {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// 这些域名里本地还没有缓存结果的（保持顺序，最多 [`ai::MAX_BATCH`] 个）——也就是批量判断实际会发送的内容。
    pub fn ai_uncached(&self, qs: &[ai::Query], lang: &str) -> Vec<ai::Query> {
        let cache = self.ai_cache.lock().unwrap_or_else(|e| e.into_inner());
        qs.iter().filter(|q| cache.get(&q.domain, lang).is_none()).take(ai::MAX_BATCH).cloned().collect()
    }

    /// 这些域名里已有缓存的结果（不发送请求）。
    pub fn ai_cached_many(&self, qs: &[ai::Query], lang: &str) -> Vec<(String, ai::Verdict)> {
        let cache = self.ai_cache.lock().unwrap_or_else(|e| e.into_inner());
        qs.iter().filter_map(|q| cache.get(&q.domain, lang).map(|v| (q.domain.clone(), v))).collect()
    }

    /// 批量判断：只发送没有缓存的域名（最多 [`ai::MAX_BATCH`] 个，即 [`ai_uncached`](Self::ai_uncached) 的结果），
    /// 一次请求完成；返回新得到的结果并写入缓存。
    pub fn ai_judge_batch(&self, qs: &[ai::Query], lang: &str) -> Result<Vec<(String, ai::Verdict)>> {
        let todo = self.ai_uncached(qs, lang);
        if todo.is_empty() {
            return Ok(Vec::new());
        }
        let resp = self.ai_send(|settings, json_mode| ai::batch_request_body(settings, &todo, lang, json_mode))?;
        let results = ai::parse_batch_response(&resp, &todo);
        if results.is_empty() {
            return Err(CoreError::Ai("unreadable".into()));
        }
        self.ai_store(&results, lang);
        Ok(results)
    }

    /// 发送请求：先直连，连不上且已连接时经自身代理重试；接口不支持 JSON 输出模式时去掉后重试一次。
    fn ai_send(&self, body: impl Fn(&ai::AiSettings, bool) -> Value) -> Result<Value> {
        let (settings, key, proxy) = {
            let g = self.lock();
            if !g.settings.ai.enabled {
                return Err(CoreError::AiDisabled);
            }
            let key = g.ai_secrets.get(AI_KEY)?.filter(|k| !k.trim().is_empty()).ok_or(CoreError::AiNoKey)?;
            let proxy = g.running.as_ref().map(|_| format!("http://127.0.0.1:{}", g.settings.mixed_port));
            (g.settings.ai.clone(), key, proxy)
        };
        let endpoint = settings.endpoint();
        let resp = self.rt.block_on(async {
            let mut r = ai_call(&endpoint, &key, &body(&settings, true), None).await;
            if matches!(r, Err(AiCallError::Network(_))) && proxy.is_some() {
                r = ai_call(&endpoint, &key, &body(&settings, true), proxy.as_deref()).await;
            }
            if let Err(AiCallError::Http(400, msg)) = &r
                && msg.contains("response_format")
            {
                r = ai_call(&endpoint, &key, &body(&settings, false), None).await;
            }
            r
        });
        resp.map_err(|e| CoreError::Ai(e.to_string()))
    }

    /// 写入缓存并落盘。
    fn ai_store(&self, results: &[(String, ai::Verdict)], lang: &str) {
        let path = self.lock().paths.root.join(AI_CACHE);
        let mut cache = self.ai_cache.lock().unwrap_or_else(|e| e.into_inner());
        for (domain, v) in results {
            cache.put(domain, lang, v.clone());
        }
        if let Ok(bytes) = serde_json::to_vec(&*cache) {
            let _ = write_private(&path, &bytes);
        }
    }

    /// 清空 AI 判断的本地缓存。
    pub fn clear_ai_cache(&self) -> Result<()> {
        let path = self.lock().paths.root.join(AI_CACHE);
        self.ai_cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// 连接记录：活动、已结束与失败，最新的在前。
    pub fn connections(&self) -> Vec<Conn> {
        let mut list = self.conns.lock().unwrap_or_else(|e| e.into_inner()).list();
        list.iter_mut().for_each(|c| {
            ads::relabel(c);
            hide_internal(&mut c.chain);
        });
        list
    }

    /// 断开一条活动连接。
    pub fn close_connection(&self, id: &str) -> Result<()> {
        let ctl = {
            let g = self.lock();
            g.running.as_ref().ok_or(CoreError::NotRunning)?.core.controller().clone()
        };
        ctl.close_connection(id)
    }

    /// 断开全部活动连接。
    pub fn close_all_connections(&self) -> Result<()> {
        let ctl = {
            let g = self.lock();
            g.running.as_ref().ok_or(CoreError::NotRunning)?.core.controller().clone()
        };
        ctl.close_connections()
    }

    /// 清空已结束与失败的记录。
    pub fn clear_connection_history(&self) {
        self.conns.lock().unwrap_or_else(|e| e.into_inner()).clear_history();
    }

    fn spawn_traffic(&self, ctl: Controller, stop: Arc<AtomicBool>) {
        let t = self.traffic.clone();
        let (tctl, tstop) = (ctl.clone(), stop.clone());
        std::thread::Builder::new()
            .name("caral-traffic".into())
            .spawn(move || {
                let (ctl, stop) = (tctl, tstop);
                while !stop.load(Ordering::Relaxed) {
                    let _ = ctl.stream_traffic(&stop, |up, down| {
                        t.up.store(up, Ordering::Relaxed);
                        t.down.store(down, Ordering::Relaxed);
                        t.total_up.fetch_add(up, Ordering::Relaxed);
                        t.total_down.fetch_add(down, Ordering::Relaxed);
                        t.record(crate::store::now(), up, down);
                    });
                    std::thread::sleep(Duration::from_millis(500));
                }
                t.up.store(0, Ordering::Relaxed);
                t.down.store(0, Ordering::Relaxed);
            })
            .expect("创建流量线程失败");

        let t = self.traffic.clone();
        std::thread::Builder::new()
            .name("caral-memory".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = ctl.stream_memory(&stop, |m| t.memory.store(m, Ordering::Relaxed));
                    std::thread::sleep(Duration::from_millis(500));
                }
                t.memory.store(0, Ordering::Relaxed);
            })
            .expect("创建内存统计线程失败");
    }

    /// 最近几分钟每秒的速度，旧的在前；没有连接的时段没有记录。
    pub fn traffic_history(&self) -> Vec<TrafficPoint> {
        self.traffic.history.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().collect()
    }

    pub fn traffic(&self) -> Traffic {
        let t = &self.traffic;
        Traffic {
            up: t.up.load(Ordering::Relaxed),
            down: t.down.load(Ordering::Relaxed),
            total_up: t.total_up.load(Ordering::Relaxed),
            total_down: t.total_down.load(Ordering::Relaxed),
            memory: t.memory.load(Ordering::Relaxed),
            active_connections: self.conns.lock().unwrap_or_else(|e| e.into_inner()).live_count() as u32,
        }
    }

    // ---------- 设置 ----------

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    fn save_settings(g: &Inner) -> Result<()> {
        write_private(
            &g.paths.settings(),
            &serde_json::to_vec_pretty(&g.settings)?,
        )?;
        Ok(())
    }

    pub fn set_mode(&self, mode: ProxyMode) -> Result<()> {
        let mut g = self.lock();
        g.settings.mode = mode;
        Self::save_settings(&g)?;
        if g.running.as_ref().is_some_and(|r| r.tun_fd.is_some()) {
            let _ = Self::reload_if_running(&mut g)?; // 安卓 cmfa 内核：重启生效
        } else if let Some(r) = &g.running {
            r.core.controller().set_mode(mode.as_str())?;
            let _ = r.core.controller().close_connections(); // 让新模式立即对已有连接生效
        }
        Self::sync_auto(&g, g.running.is_some());
        Ok(())
    }

    /// 修改端口、局域网、接管方式等。已连接时需要重新连接才生效（返回 true 表示需要）。
    pub fn update_settings(
        &self,
        mixed_port: u16,
        allow_lan: bool,
        take: Take,
        auto_connect: bool,
    ) -> Result<bool> {
        let mut g = self.lock();
        let s = &mut g.settings;
        let needs_restart =
            s.mixed_port != mixed_port || s.allow_lan != allow_lan || s.take != take;
        s.mixed_port = mixed_port;
        s.allow_lan = allow_lan;
        s.take = take;
        s.auto_connect = auto_connect;
        Self::save_settings(&g)?;
        if needs_restart && g.running.is_some() {
            crate::applog::log(format!(
                "设置变化（端口 {mixed_port}、局域网 {allow_lan}、接管方式 {take:?}），需要重新连接"
            ));
        }
        Ok(needs_restart && g.running.is_some())
    }

    // ---------- 节点 ----------

    pub fn groups(&self) -> Result<Vec<Group>> {
        let g = self.lock();
        let id = g.store.current_id().ok_or(CoreError::NoProfile)?.to_owned();
        let profile = Self::active_profile(&g)?;
        let regions = g.auto.regions(&id);
        let order: Vec<String> = profile
            .seq("proxy-groups")
            .iter()
            .filter_map(|v| v["name"].as_str().map(str::to_owned))
            .collect();
        let purposes = Self::purpose_groups(&profile);
        let mut groups: Vec<Group> = match &g.running {
            Some(r) => {
                let all = r.core.controller().proxies()?;
                let mut names = order.clone();
                if g.settings.mode == ProxyMode::Global {
                    names.insert(0, "GLOBAL".into());
                }
                names
                    .iter()
                    .filter_map(|n| group_from_api(&all["proxies"], n, &regions))
                    .collect()
            }
            None => groups_from_profile(&profile, &g.settings.selections, &regions),
        };
        groups.iter_mut().for_each(|g| g.purpose = purposes.contains(&g.name));
        Ok(groups)
    }

    /// 用户在列表里点选节点。自动优选开着时，表示要固定用这个节点：该分组不再自动择优。
    pub fn select(&self, group: &str, node: &str) -> Result<()> {
        let id = {
            let g = self.lock();
            (g.settings.smart.enabled && g.settings.smart.auto_best).then(|| g.store.current_id().map(str::to_owned)).flatten()
        };
        if let Some(id) = id {
            let mut g = self.lock();
            g.settings.smart_groups.entry(id).or_default().entry(group.to_owned()).or_default().pinned = true;
        }
        self.select_keep_auto(group, node)
    }

    /// 选择节点，但不改变该分组的自动选路方式（采用测速结果、其他设备同步来的选择）。
    pub fn select_keep_auto(&self, group: &str, node: &str) -> Result<()> {
        let mut g = self.lock();
        g.auto.invalidate();
        let mut from = None;
        if let Some(r) = &g.running {
            from = r.core.controller().proxies().ok().and_then(|v| v["proxies"][group]["now"].as_str().map(str::to_owned));
            r.core.controller().select(group, node)?;
            let _ = r.core.controller().close_connections();
        }
        g.settings
            .selections
            .insert(group.to_owned(), node.to_owned());
        Self::note_manual_select(&g, group, from, node);
        Self::remember_choice(&g, group, node);
        Self::sync_auto(&g, g.running.is_some());
        Self::save_settings(&g)
    }

    /// 测试一个分组内全部节点的延迟（需要已连接），返回刷新后的分组。
    /// 之后在后台查询能连上的节点出口 IP 实际所在的地区，查到后节点按实际地区重新分组。
    pub fn test_group(&self, group: &str) -> Result<Vec<Group>> {
        let (ctl, url) = {
            let g = self.lock();
            let r = g.running.as_ref().ok_or(CoreError::NotRunning)?;
            (r.core.controller().clone(), g.settings.test_url.clone())
        };
        // 测速耗时数秒，期间不持有锁，界面仍可刷新状态
        let all = ctl.proxies()?;
        let all = &all["proxies"];
        if all[group]["all"].is_null() {
            return Err(CoreError::Controller(format!("找不到分组 {group}")));
        }
        let mut seen = std::collections::HashSet::new();
        let nodes: Vec<String> = all[group]["all"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|n| !is_internal_group(n) && is_testable(all, n))
            .filter(|n| seen.insert(*n))
            .map(str::to_owned)
            .collect();
        delay_all(&ctl, &nodes, &url);
        Self::spawn_geo_lookup(&self.lock(), group);
        self.groups()
    }

    /// 测试单个节点的延迟（需要已连接），返回刷新后的分组。
    pub fn test_node(&self, node: &str) -> Result<Vec<Group>> {
        let (ctl, url) = {
            let g = self.lock();
            let r = g.running.as_ref().ok_or(CoreError::NotRunning)?;
            (r.core.controller().clone(), g.settings.test_url.clone())
        };
        ctl.proxy_delay(node, &url, DELAY_TIMEOUT_MS)?;
        self.groups()
    }

    // ---------- 规则 ----------

    /// 规则列表：连接时读内核（含规则集展开前的引用），未连接时解析当前订阅。
    pub fn rules(&self) -> Result<Vec<Rule>> {
        let g = self.lock();
        let profile = Self::active_profile(&g)?;
        // hosts 直连规则与自定义规则都由 Caral 生成，排在订阅规则之前，统一标为自定义
        let custom: Vec<String> = Self::hosts_rules(&g)
            .into_iter()
            .chain(custom::render(&g.settings.custom_rules, &profile).lines)
            .collect();
        if let Some(r) = &g.running {
            // 运行配置里这些规则就在最前面，条数与渲染结果一致
            let v = r.core.controller().rules()?;
            return Ok(v["rules"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|x| !x["proxy"].as_str().is_some_and(is_internal_group)) // 测速通道等不展示
                        .enumerate()
                        .map(|(i, x)| Rule {
                            kind: rule_kind(x["type"].as_str().unwrap_or_default()),
                            payload: x["payload"].as_str().unwrap_or_default().to_owned(),
                            proxy: x["proxy"].as_str().unwrap_or_default().to_owned(),
                            custom: i < custom.len(),
                        })
                        .collect()
                })
                .unwrap_or_default());
        }
        let mine = custom.iter().filter_map(|l| parse_rule_line(l)).map(|r| Rule { custom: true, ..r });
        let theirs = profile.seq("rules").iter().filter_map(|v| v.as_str()).filter_map(parse_rule_line);
        Ok(mine.chain(theirs).collect())
    }

    /// 自定义规则，以及「代理」在当前订阅下对应的分组、找不到的分组。
    pub fn custom_rules(&self) -> CustomRules {
        let g = self.lock();
        let profile = Self::active_profile(&g).ok();
        let rendered = profile.as_ref().map(|p| custom::render(&g.settings.custom_rules, p));
        CustomRules {
            rules: g.settings.custom_rules.clone(),
            main_group: profile.as_ref().and_then(custom::main_group),
            fallback: rendered.map(|r| r.fallback).unwrap_or_default(),
        }
    }

    /// 校验一条自定义规则，返回规范化后的结果（界面在保存前调用，给出即时提示）。
    pub fn check_custom_rule(&self, rule: &CustomRule) -> Result<CustomRule> {
        custom::check(rule).map_err(CoreError::InvalidRule)
    }

    /// 整体替换自定义规则（增删改、排序、启用都通过它），保存后立即生效。
    pub fn set_custom_rules(&self, rules: Vec<CustomRule>) -> Result<CustomRules> {
        let checked = rules
            .iter()
            .map(custom::check)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(CoreError::InvalidRule)?;
        let mut g = self.lock();
        g.settings.custom_rules = checked;
        Self::save_settings(&g)?;
        let reconnect = Self::reload_if_running(&mut g)?;
        drop(g);
        if reconnect {
            self.connect()?;
        }
        Ok(self.custom_rules())
    }

    /// 规则集：连接时读内核状态，未连接时只列出订阅里声明的规则集。
    pub fn rule_providers(&self) -> Result<Vec<RuleProvider>> {
        let g = self.lock();
        if let Some(r) = &g.running {
            let v = r.core.controller().rule_providers()?;
            let mut list: Vec<RuleProvider> = v["providers"]
                .as_object()
                .map(|o| {
                    o.iter()
                        .filter(|(name, _)| !is_internal_group(name)) // 拦截广告的名单不展示
                        .map(|(name, p)| RuleProvider {
                            name: name.clone(),
                            behavior: p["behavior"].as_str().unwrap_or_default().to_lowercase(),
                            vehicle: p["vehicleType"].as_str().unwrap_or_default().to_lowercase(),
                            count: p["ruleCount"].as_u64().map(|n| n as u32),
                            updated_at: p["updatedAt"].as_str().and_then(parse_rfc3339),
                        })
                        .collect()
                })
                .unwrap_or_default();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            return Ok(list);
        }
        let profile = Self::active_profile(&g)?;
        Ok(profile
            .doc
            .get("rule-providers")
            .and_then(|v| v.as_mapping())
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| {
                        Some(RuleProvider {
                            name: k.as_str()?.to_owned(),
                            behavior: v["behavior"].as_str().unwrap_or_default().to_lowercase(),
                            vehicle: v["type"].as_str().unwrap_or_default().to_lowercase(),
                            count: None,
                            updated_at: None,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }

    /// 立即更新一个规则集（需要已连接），返回刷新后的规则集列表。
    pub fn update_rule_provider(&self, name: &str) -> Result<Vec<RuleProvider>> {
        let ctl = {
            let g = self.lock();
            let r = g.running.as_ref().ok_or(CoreError::NotRunning)?;
            r.core.controller().clone()
        };
        // 下载规则集可能较慢，期间不持有锁
        ctl.update_rule_provider(name)?;
        self.rule_providers()
    }

    // ---------- 订阅 ----------

    pub fn profiles(&self) -> Vec<ProfileMeta> {
        self.lock().store.list().to_vec()
    }

    fn fetch_opts(&self) -> FetchOptions {
        let g = self.lock();
        let via_proxy = g
            .running
            .as_ref()
            .map(|_| format!("http://127.0.0.1:{}", g.settings.mixed_port));
        FetchOptions {
            via_proxy,
            ..FetchOptions::default()
        }
    }

    /// 下载订阅：先直连；已连接且直连失败时再经由自身代理重试（订阅地址被墙的情况）。
    fn download(&self, url: &str) -> Result<caral_profile::fetch::Fetched> {
        let with_proxy = self.fetch_opts();
        let direct = FetchOptions {
            via_proxy: None,
            ..with_proxy.clone()
        };
        match self.rt.block_on(fetch(url, &direct)) {
            Ok(f) => Ok(f),
            Err(e)
                if with_proxy.via_proxy.is_some() && matches!(e, caral_profile::Error::Http(_)) =>
            {
                Ok(self.rt.block_on(fetch(url, &with_proxy))?)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn add_subscription(&self, url: &str, name: Option<String>) -> Result<ProfileMeta> {
        let parsed = check_url(url, false)?;
        let f = self.download(url)?; // 下载期间不持锁
        let name = name
            .filter(|n| !n.trim().is_empty())
            .or(f.suggested_name)
            .unwrap_or_else(|| parsed.host_str().unwrap_or("订阅").to_owned());
        let body = serde_yaml_ng::to_string(&f.profile.doc)?;
        let mut g = self.lock();
        let meta = g.store.add(
            body.as_bytes(),
            Incoming {
                name,
                url: Some(url.trim().to_owned()),
                userinfo: f.userinfo,
                update_interval_hours: f.update_interval_hours,
                updated_at: None,
            },
        )?;
        Ok(meta)
    }

    pub fn update_subscription(&self, id: &str) -> Result<ProfileMeta> {
        let url = self
            .lock()
            .store
            .url(id)?
            .ok_or(CoreError::UnknownProfile)?;
        let f = self.download(&url)?;
        let body = serde_yaml_ng::to_string(&f.profile.doc)?;
        let mut g = self.lock();
        let meta = g.store.replace(
            id,
            body.as_bytes(),
            Incoming {
                userinfo: f.userinfo,
                update_interval_hours: f.update_interval_hours,
                ..Default::default()
            },
        )?;
        let reconnect = g.store.active_ids().iter().any(|x| x == id) && Self::reload_if_running(&mut g)?;
        drop(g);
        if reconnect {
            self.connect()?;
        }
        Ok(meta)
    }

    pub fn rename_subscription(&self, id: &str, name: &str) -> Result<()> {
        self.lock().store.rename(id, name)
    }

    pub fn remove_subscription(&self, id: &str) -> Result<()> {
        // 还有其他订阅在一起使用时，先把它移出，连接不用断开
        let active = self.lock().store.active_ids();
        let rest: Vec<String> = active.iter().filter(|x| *x != id).cloned().collect();
        if rest.len() < active.len() && !rest.is_empty() {
            self.set_active_profiles(&rest)?;
        }
        let mut g = self.lock();
        let was_current = g.store.current_id() == Some(id);
        if was_current && g.running.is_some() {
            Self::teardown(&mut g, "删除了正在使用的订阅");
        }
        g.store.remove(id)?;
        g.settings.saved_selections.remove(id);
        g.settings.smart_groups.remove(id);
        g.auto.forget_profile(id);
        if was_current {
            // 删掉的是当前订阅：它的选择不再需要，换上新的当前订阅自己的选择
            g.settings.selections.clear();
            let next = g.store.current_id().map(str::to_owned);
            Self::switch_selections(&mut g.settings, None, next.as_deref());
        }
        Self::save_settings(&g)
    }

    /// 切换当前订阅时：把 `from` 的节点选择存起来，换上 `to` 之前记住的选择（没有则为空）。
    fn switch_selections(s: &mut Settings, from: Option<&str>, to: Option<&str>) {
        let current = std::mem::take(&mut s.selections);
        if let Some(from) = from
            && !current.is_empty()
        {
            s.saved_selections.insert(from.to_owned(), current);
        }
        if let Some(to) = to {
            s.selections = s.saved_selections.remove(to).unwrap_or_default();
        }
    }

    /// 本机 Clash Verge 中可导入的订阅数量（用于界面提示）。
    pub fn verge_importable(&self) -> u32 {
        let Some(dir) = verge::default_dir() else {
            return 0;
        };
        let g = self.lock();
        let existing: Vec<&str> = g.store.list().iter().map(|p| p.name.as_str()).collect();
        verge::list(&dir)
            .iter()
            .filter(|v| !existing.contains(&v.name.as_str()))
            .count() as u32
    }

    /// 导入 Clash Verge 的订阅（复制已下载的内容和链接，不修改 Clash Verge）。返回导入数量。
    pub fn import_from_verge(&self) -> Result<u32> {
        let Some(dir) = verge::default_dir() else {
            return Ok(0);
        };
        let mut g = self.lock();
        let existing: Vec<String> = g.store.list().iter().map(|p| p.name.clone()).collect();
        let mut n = 0;
        for vp in verge::list(&dir) {
            if existing.contains(&vp.name) {
                continue; // 已导入过同名订阅
            }
            let Ok(body) = std::fs::read(&vp.file) else {
                continue;
            };
            let incoming = Incoming {
                name: vp.name,
                url: vp.url,
                userinfo: vp.userinfo,
                update_interval_hours: vp.update_interval_hours,
                updated_at: vp.updated_at,
            };
            if g.store.add(&body, incoming).is_ok() {
                n += 1;
            }
        }
        Ok(n)
    }

    // ---------- 虚拟网卡助手 ----------

    #[cfg(target_os = "macos")]
    pub fn helper_state(&self) -> helper::HelperState {
        helper::state()
    }

    /// 安装/更新特权助手（会弹出系统管理员授权框，`prompt` 为框内说明文字）。
    #[cfg(target_os = "macos")]
    pub fn install_helper(&self, prompt: &str) -> Result<()> {
        let (resources, run) = {
            let g = self.lock();
            mihomo::ensure_geo(&g.paths.run(), g.resources.as_deref());
            (g.resources.clone(), g.paths.run())
        };
        let bin = mihomo::find(resources.as_deref()).ok_or(CoreError::NoCore)?;
        helper::install(resources.as_deref(), &bin, &run, prompt)
    }

    #[cfg(target_os = "macos")]
    pub fn uninstall_helper(&self, prompt: &str) -> Result<()> {
        let mut g = self.lock();
        if g.running.as_ref().is_some_and(|r| r.core.is_helper()) {
            Self::teardown(&mut g, "卸载虚拟网卡助手");
        }
        drop(g);
        helper::uninstall(prompt)
    }

    /// 退出 App 前调用：断开并恢复系统代理。
    pub fn shutdown(&self) {
        self.share_close();
        self.lan_stop();
        let mut g = self.lock();
        Self::teardown(&mut g, "App 退出");
        drop(g);
        save_fallback(&self.conns, &self.fallback_path);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 分组成员是否需要测延迟：排除 DIRECT / REJECT 等内置策略，保留代理节点与子分组。
fn is_testable(all: &Value, n: &str) -> bool {
    !matches!(
        all[n]["type"].as_str(),
        None | Some("Direct" | "Reject" | "RejectDrop" | "Compatible" | "Pass" | "Dns")
    )
}

/// 逐个测节点延迟（限制并发），每个节点有自己的超时，卡住的节点不会拖住其他节点。
/// 结果由内核记进各节点的历史，之后从 /proxies 读取。
fn delay_all(ctl: &Controller, nodes: &[String], url: &str) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..DELAY_WORKERS.min(nodes.len()) {
            scope.spawn(|| {
                while let Some(n) = nodes.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let _ = ctl.proxy_delay(n, url, DELAY_TIMEOUT_MS);
                }
            });
        }
    });
}

/// 本地端口是否已被占用。
/// 虚拟网卡模式下内核由助手以 root 运行。上次 root 内核留下的连接（TIME_WAIT、FIN_WAIT_2 等）还没消失时，
/// macOS 为防止端口劫持，不允许普通用户绑定这个端口（root 内核可以），这会误判为占用、要等一两分钟才恢复。
/// 所以这种情况下以「是否有人在监听」为准。
fn port_busy(port: u16, root_core: bool) -> bool {
    if TcpListener::bind(("127.0.0.1", port)).is_ok() {
        return false;
    }
    !root_core
        || std::net::TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(500),
        )
        .is_ok()
}

/// 兜底域名有变化时写盘。在持有记录锁的情况下写，避免多个线程同时写同一个文件。
fn save_fallback(store: &Mutex<ConnStore>, path: &std::path::Path) {
    let mut s = store.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(list) = s.take_fallback_if_dirty()
        && let Ok(bytes) = serde_json::to_vec(&list)
    {
        let _ = write_private(path, &bytes);
        if let Ok(b) = serde_json::to_vec(s.usage()) {
            let _ = write_private(&path.with_file_name(USAGE_FILE), &b);
        }
    }
    if let Some(a) = s.take_ads_if_dirty()
        && let Ok(b) = serde_json::to_vec(&a)
    {
        let _ = write_private(&path.with_file_name(AD_STATS_FILE), &b);
    }
}

enum AiCallError {
    /// 网络不通、超时等，可以换线路重试
    Network(String),
    /// 服务返回了错误状态码
    Http(u16, String),
}

impl std::fmt::Display for AiCallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AiCallError::Network(e) => write!(f, "{e}"),
            AiCallError::Http(s, m) => write!(f, "HTTP {s} {m}"),
        }
    }
}

/// 调用 OpenAI 兼容的 chat/completions。错误信息取服务返回的 error.message，不包含 API Key。
async fn ai_call(endpoint: &str, key: &str, body: &Value, proxy: Option<&str>) -> std::result::Result<Value, AiCallError> {
    let net = |e: reqwest::Error| AiCallError::Network(e.without_url().to_string());
    let mut b = caral_profile::fetch::client_builder().timeout(Duration::from_secs(45));
    b = match proxy {
        Some(p) => b.proxy(reqwest::Proxy::all(p).map_err(net)?),
        None => b.no_proxy(),
    };
    let resp = b
        .build()
        .map_err(net)?
        .post(endpoint)
        .bearer_auth(key)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(net)?;
    let status = resp.status();
    let text = resp.text().await.map_err(net)?;
    if !status.is_success() {
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["error"]["message"].as_str().map(str::to_owned))
            .unwrap_or_else(|| text.chars().take(160).collect());
        return Err(AiCallError::Http(status.as_u16(), msg));
    }
    serde_json::from_str(&text).map_err(|e| AiCallError::Network(e.to_string()))
}

/// 内核返回的规则类型（DomainSuffix、GeoIP、IPCIDR…）→ 配置文件写法（DOMAIN-SUFFIX、GEOIP、IP-CIDR…）。
pub(crate) fn rule_kind(api: &str) -> String {
    match api {
        "IPCIDR" => "IP-CIDR".into(),
        "IPCIDR6" => "IP-CIDR6".into(),
        "SrcIPCIDR" => "SRC-IP-CIDR".into(),
        "IPSuffix" => "IP-SUFFIX".into(),
        "SrcIPSuffix" => "SRC-IP-SUFFIX".into(),
        "IPASN" => "IP-ASN".into(),
        "SrcIPASN" => "SRC-IP-ASN".into(),
        "GeoIP" => "GEOIP".into(),
        "SrcGeoIP" => "SRC-GEOIP".into(),
        "GeoSite" => "GEOSITE".into(),
        _ => {
            // 驼峰 → 大写连字符：DomainSuffix → DOMAIN-SUFFIX
            let mut out = String::new();
            let chars: Vec<char> = api.chars().collect();
            for (i, c) in chars.iter().enumerate() {
                if i > 0 && c.is_uppercase() && chars[i - 1].is_lowercase() {
                    out.push('-');
                }
                out.extend(c.to_uppercase());
            }
            out
        }
    }
}

/// 解析配置文件里的一行规则："类型,内容,策略[,选项]"；MATCH 只有策略；AND/OR/NOT 的内容带括号和逗号。
fn parse_rule_line(line: &str) -> Option<Rule> {
    let line = line.trim();
    let (kind, rest) = line.split_once(',')?;
    let kind = kind.trim().to_uppercase();
    if kind == "MATCH" || kind == "FINAL" {
        return Some(Rule {
            kind: "MATCH".into(),
            payload: String::new(),
            proxy: rest.split(',').next()?.trim().to_owned(),
            custom: false,
        });
    }
    if matches!(kind.as_str(), "AND" | "OR" | "NOT" | "SUB-RULE") {
        let end = rest.rfind(')')?;
        let proxy = rest[end + 1..].trim_start_matches(',').split(',').next()?.trim();
        return Some(Rule {
            kind,
            payload: rest[..=end].trim().to_owned(),
            proxy: proxy.to_owned(),
            custom: false,
        });
    }
    let mut parts = rest.split(',').map(str::trim);
    Some(Rule {
        kind,
        payload: parts.next()?.to_owned(),
        proxy: parts.next().unwrap_or_default().to_owned(),
        custom: false,
    })
}

/// RFC 3339 时间（如 2026-12-05T10:00:00.123456789+08:00）→ Unix 秒。只做规则集更新时间这一用途。
pub(crate) fn parse_rfc3339(s: &str) -> Option<i64> {
    let (date, rest) = s.split_once('T')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, mo, da) = (d.next()??, d.next()??, d.next()??);
    let hms = &rest[..8.min(rest.len())];
    let mut t = hms.split(':').map(|x| x.parse::<i64>().ok());
    let (h, mi, se) = (t.next()??, t.next()??, t.next()??);
    // 时区：末尾的 Z 或 ±HH:MM
    let tz = rest.get(8..).unwrap_or_default();
    let offset = match tz.rfind(['+', '-']) {
        Some(i) if !tz.ends_with('Z') => {
            let sign = if tz.as_bytes()[i] == b'-' { -1 } else { 1 };
            let mut o = tz[i + 1..].split(':').map(|x| x.parse::<i64>().ok());
            sign * (o.next()?? * 3600 + o.next().flatten().unwrap_or(0) * 60)
        }
        _ => 0,
    };
    // 公历日期 → 自 1970-01-01 起的天数（Howard Hinnant 的 days_from_civil）
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + da - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + se - offset)
}

/// 线路里去掉 Caral 注入的隐藏分组，只留用户认识的分组与节点。
fn hide_internal(chain: &mut Vec<String>) {
    if chain.last().is_some_and(|n| !is_internal_group(n)) {
        chain.retain(|n| !is_internal_group(n));
    }
}

fn delay_of(v: &Value) -> Option<u32> {
    v["history"]
        .as_array()?
        .last()
        .map(|h| h["delay"].as_u64().unwrap_or(0) as u32)
}

fn group_from_api(all: &Value, name: &str, regions: &Regions) -> Option<Group> {
    let g = all.get(name)?;
    let members = g["all"].as_array()?;
    let kind = g["type"].as_str().unwrap_or_default().to_owned();
    Some(Group {
        name: name.to_owned(),
        selectable: kind == "Selector",
        now: g["now"].as_str().unwrap_or_default().to_owned(),
        kind,
        nodes: members
            .iter()
            .filter_map(Value::as_str)
            .filter(|m| !is_internal_group(m)) // GLOBAL 会列出全部分组，含 Caral 注入的隐藏分组
            .map(|m| Node {
                name: m.to_owned(),
                kind: all[m]["type"].as_str().unwrap_or_default().to_owned(),
                delay_ms: all.get(m).and_then(delay_of),
                region: smart::member_region(all, m, regions),
            })
            .collect(),
        purpose: false,
    })
}

fn groups_from_profile(p: &Profile, selections: &HashMap<String, String>, regions: &Regions) -> Vec<Group> {
    let kind_of: HashMap<&str, &str> = p
        .seq("proxies")
        .iter()
        .filter_map(|x| Some((x["name"].as_str()?, x["type"].as_str()?)))
        .collect();
    let group_kind: HashMap<&str, &str> = p
        .seq("proxy-groups")
        .iter()
        .filter_map(|x| Some((x["name"].as_str()?, x["type"].as_str()?)))
        .collect();
    p.seq("proxy-groups")
        .iter()
        .filter_map(|x| {
            let name = x["name"].as_str()?.to_owned();
            let kind = x["type"].as_str().unwrap_or_default().to_owned();
            let nodes: Vec<Node> = x["proxies"]
                .as_sequence()
                .map(|s| {
                    s.iter()
                        .filter_map(|m| m.as_str())
                        .map(|m| Node {
                            name: m.to_owned(),
                            kind: kind_of
                                .get(m)
                                .or(group_kind.get(m))
                                .map_or("Direct", |k| k)
                                .to_owned(),
                            delay_ms: None,
                            region: smart::profile_region(m, kind_of.get(m).copied(), regions),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let now = selections
                .get(&name)
                .cloned()
                .or_else(|| nodes.first().map(|n| n.name.clone()))
                .unwrap_or_default();
            Some(Group {
                selectable: kind == "select",
                now,
                kind,
                name,
                nodes,
                purpose: false,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 本机模拟的 OpenAI 兼容接口：按顺序返回给定的 (状态码, 响应体)，并记录收到的请求。
    fn mock_ai(responses: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut s, _)) = listener.accept() else { return };
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (mut head, mut len) = (String::new(), 0usize);
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    head.push_str(&line);
                }
                let mut req = vec![0u8; len];
                r.read_exact(&mut req).unwrap();
                log.lock().unwrap().push(format!("{head}\n{}", String::from_utf8_lossy(&req)));
                let _ = write!(s, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (url, seen)
    }

    fn completion(content: &str) -> String {
        serde_json::json!({ "choices": [{ "message": { "role": "assistant", "content": content } }] }).to_string()
    }

    #[test]
    fn ai_batch_sends_only_uncached_domains() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        let q = |d: &str| ai::Query { domain: d.into(), port: 443, current_route: ai::Route::Proxy, matched_rule_type: "MATCH".into() };
        let single = r#"{"service":"A","suggestion":"keep"}"#;
        let batch = r#"{"results":[{"domain":"b.com","service":"B","suggestion":"direct"},{"domain":"c.com","service":"C","suggestion":"reject"}]}"#;
        let (url, seen) = mock_ai(vec![(200, completion(single)), (200, completion(batch))]);
        engine
            .set_ai_config(ai::AiSettings { enabled: true, provider: "custom".into(), base_url: url, model: "mock".into() }, Some("k".into()))
            .unwrap();

        engine.ai_judge(&q("a.com"), "zh-Hans").unwrap(); // a.com 先单独判断过，已有缓存
        let qs = vec![q("a.com"), q("b.com"), q("c.com")];
        assert_eq!(engine.ai_uncached(&qs, "zh-Hans").iter().map(|q| q.domain.as_str()).collect::<Vec<_>>(), ["b.com", "c.com"]);
        let out = engine.ai_judge_batch(&qs, "zh-Hans").unwrap();
        assert_eq!(out.iter().map(|(d, v)| (d.as_str(), v.suggestion)).collect::<Vec<_>>(), [("b.com", ai::Suggestion::Direct), ("c.com", ai::Suggestion::Reject)]);

        // 批量请求里只有未缓存的两个域名
        let reqs = seen.lock().unwrap().clone();
        let body: Value = serde_json::from_str(reqs[1].split_once("\n\n").unwrap().1).unwrap();
        let user: Value = serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(user["domains"].as_array().unwrap().iter().map(|d| d["domain"].as_str().unwrap()).collect::<Vec<_>>(), ["b.com", "c.com"]);

        // 全部已缓存：不再发送
        assert_eq!(engine.ai_cached_many(&qs, "zh-Hans").len(), 3);
        assert!(engine.ai_judge_batch(&qs, "zh-Hans").unwrap().is_empty());
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    /// 选过的节点在退出、重开后保留（未连接时显示、重新连接后恢复到内核），退出后可以立即重新连接。
    #[test]
    fn selection_survives_restart() {
        if mihomo::find(None).is_none() {
            eprintln!("缺少 vendor/mihomo，跳过");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let sub = "proxies:\n  - {name: 香港 01, type: socks5, server: 127.0.0.1, port: 1}\n  - {name: 日本 01, type: socks5, server: 127.0.0.1, port: 2}\nproxy-groups:\n  - {name: 🚀 节点选择, type: select, proxies: [香港 01, 日本 01]}\n  - {name: 🐟 漏网之鱼, type: select, proxies: [🚀 节点选择, DIRECT]}\nrules: ['MATCH,🐟 漏网之鱼']\n";
        let now = |e: &Engine| -> Vec<(String, String)> { e.groups().unwrap().into_iter().map(|g| (g.name, g.now)).collect() };
        let want = vec![("🚀 节点选择".to_owned(), "日本 01".to_owned()), ("🐟 漏网之鱼".to_owned(), "DIRECT".to_owned())];
        {
            let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
            engine.update_settings(17897, false, Take::PortOnly, false).unwrap();
            {
                let mut g = engine.lock();
                let m = g.store.add(sub.as_bytes(), Incoming { name: "t".into(), ..Default::default() }).unwrap();
                g.store.set_current(&m.id).unwrap();
            }
            engine.connect().unwrap();
            engine.select("🚀 节点选择", "日本 01").unwrap();
            engine.select("🐟 漏网之鱼", "DIRECT").unwrap();
            assert_eq!(now(&engine), want);
            // 退出时还有客户端经代理端口保持着连接
            let _held: Vec<_> = (0..3).map(|_| std::net::TcpStream::connect(("127.0.0.1", 17897)).unwrap()).collect();
            engine.shutdown();
        }
        let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        assert_eq!(now(&engine), want);
        engine.connect().unwrap();
        assert_eq!(now(&engine), want);
    }

    /// 每个订阅分别记住节点选择：切走再切回来恢复，重启后仍在，删除订阅时一并清理。
    #[test]
    fn selections_are_remembered_per_subscription() {
        let dir = tempfile::tempdir().unwrap();
        let sub = |n: &str| format!("proxies:\n  - {{name: {n}1, type: socks5, server: 127.0.0.1, port: 1}}\n  - {{name: {n}2, type: socks5, server: 127.0.0.1, port: 2}}\nproxy-groups:\n  - {{name: 节点选择, type: select, proxies: [{n}1, {n}2]}}\nrules: ['MATCH,节点选择']\n");
        let now = |e: &Engine| e.groups().unwrap()[0].now.clone();
        let (a, b) = {
            let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
            let (a, b) = {
                let mut g = engine.lock();
                let a = g.store.add(sub("a").as_bytes(), Incoming { name: "A".into(), ..Default::default() }).unwrap().id;
                let b = g.store.add(sub("b").as_bytes(), Incoming { name: "B".into(), ..Default::default() }).unwrap().id;
                (a, b)
            };
            engine.use_profile(&a).unwrap();
            engine.select("节点选择", "a2").unwrap();
            engine.use_profile(&b).unwrap();
            assert_eq!(now(&engine), "b1", "另一个订阅不沿用同名分组的选择");
            engine.select("节点选择", "b2").unwrap();
            engine.use_profile(&a).unwrap();
            assert_eq!(now(&engine), "a2", "切回来恢复");
            (a, b)
        };
        let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        assert_eq!(now(&engine), "a2", "重启后保留");
        engine.use_profile(&b).unwrap();
        assert_eq!(now(&engine), "b2");
        engine.use_profile(&a).unwrap();
        engine.remove_subscription(&a).unwrap();
        assert_eq!(engine.lock().store.current_id(), Some(b.as_str()));
        assert_eq!(now(&engine), "b2", "删除当前订阅后换上新的当前订阅的选择");
        assert!(engine.lock().settings.saved_selections.is_empty());
    }

    #[test]
    fn port_busy_only_when_someone_listens() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(port_busy(port, false) && port_busy(port, true));
        drop(l);
        assert!(!port_busy(port, false) && !port_busy(port, true));
    }

    #[test]
    fn fallback_domains_survive_restart_and_can_be_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FALLBACK_FILE);
        {
            let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
            engine
                .conns
                .lock()
                .unwrap()
                .apply_log("[TCP] 127.0.0.1:5000 --> x.example.com:443 match Match using DIRECT");
            assert_eq!(engine.fallback_domains(10).len(), 1);
        } // 退出时写盘
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        let l = engine.fallback_domains(10);
        assert_eq!(l.iter().map(|d| (d.domain.as_str(), d.count)).collect::<Vec<_>>(), [("x.example.com", 1)]);

        engine.clear_fallback_domains().unwrap();
        assert!(engine.fallback_domains(10).is_empty());
        assert!(!path.exists());
        drop(engine);
        assert!(!path.exists(), "清空后退出不应再写回");
        engine_clear_is_idempotent(dir.path());
    }

    fn engine_clear_is_idempotent(root: &std::path::Path) {
        let engine = Engine::new_ephemeral(root.to_path_buf(), None).unwrap();
        assert!(engine.fallback_domains(10).is_empty());
        engine.clear_fallback_domains().unwrap();
    }

    #[test]
    fn ai_judge_end_to_end_with_mock_service() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        let verdict = r#"{"service":"GitHub","category":"开发","region":"global","suggestion":"proxy","confidence":0.9,"reason":"境外服务","rule":{"type":"domain-suffix","value":"githubusercontent.com"}}"#;
        // 第一次：接口不支持 JSON 输出模式（400），去掉后重试成功
        let (url, seen) = mock_ai(vec![
            (400, r#"{"error":{"message":"response_format is not supported"}}"#.into()),
            (200, completion(verdict)),
            (401, r#"{"error":{"message":"invalid api key"}}"#.into()),
        ]);
        let q = ai::Query { domain: "raw.githubusercontent.com".into(), port: 443, current_route: ai::Route::Proxy, matched_rule_type: "MATCH".into() };

        // 未开启 / 未填 Key 时拒绝发送
        assert!(matches!(engine.ai_judge(&q, "zh-Hans"), Err(CoreError::AiDisabled)));
        let mut s = ai::AiSettings { enabled: true, provider: "custom".into(), base_url: url, model: "mock".into() };
        engine.set_ai_config(s.clone(), None).unwrap();
        assert!(matches!(engine.ai_judge(&q, "zh-Hans"), Err(CoreError::AiNoKey)));
        assert!(matches!(engine.set_ai_config(ai::AiSettings { base_url: "ftp://x".into(), ..s.clone() }, None), Err(CoreError::AiBadUrl)));
        assert!(engine.set_ai_config(s.clone(), Some("sk-test-secret".into())).unwrap().has_key);

        let v = engine.ai_judge(&q, "zh-Hans").unwrap();
        assert_eq!((v.service.as_str(), v.suggestion, v.rule_value.as_str()), ("GitHub", ai::Suggestion::Proxy, "githubusercontent.com"));

        // 请求只包含约定的字段；Key 只出现在认证头里
        let reqs = seen.lock().unwrap().clone();
        assert_eq!(reqs.len(), 2);
        assert!(reqs[0].contains("response_format") && !reqs[1].contains("response_format"));
        let (head, body) = reqs[1].split_once("\n\n").unwrap();
        assert!(head.contains("authorization: Bearer sk-test-secret") || head.contains("Authorization: Bearer sk-test-secret"));
        assert!(!body.contains("sk-test-secret"));
        let body: Value = serde_json::from_str(body).unwrap();
        let user: Value = serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(user, serde_json::to_value(&q).unwrap());

        // 结果已缓存（换语言则没有）；缓存文件落盘
        assert!(engine.ai_cached(&q, "zh-Hans").is_some());
        assert!(engine.ai_cached(&q, "en").is_none());
        assert!(dir.path().join(AI_CACHE).exists());

        // Key 无效：给出服务返回的原因，不包含 Key
        let err = engine.ai_judge(&q, "en").unwrap_err();
        assert!(matches!(&err, CoreError::Ai(m) if m.contains("401") && m.contains("invalid api key") && !m.contains("sk-test")));

        // 删除 Key、清空缓存
        s.enabled = false;
        assert!(!engine.set_ai_config(s, Some(String::new())).unwrap().has_key);
        engine.clear_ai_cache().unwrap();
        assert!(engine.ai_cached(&q, "zh-Hans").is_none());
    }

    #[test]
    fn parses_rule_lines() {
        let r = parse_rule_line("DOMAIN-SUFFIX,google.com,Proxy").unwrap();
        assert_eq!((r.kind.as_str(), r.payload.as_str(), r.proxy.as_str()), ("DOMAIN-SUFFIX", "google.com", "Proxy"));
        let r = parse_rule_line("IP-CIDR,10.0.0.0/8,DIRECT,no-resolve").unwrap();
        assert_eq!((r.payload.as_str(), r.proxy.as_str()), ("10.0.0.0/8", "DIRECT"));
        let r = parse_rule_line("MATCH,🐟 漏网之鱼").unwrap();
        assert_eq!((r.kind.as_str(), r.payload.as_str(), r.proxy.as_str()), ("MATCH", "", "🐟 漏网之鱼"));
        let r = parse_rule_line("AND,((DOMAIN,a.com),(NETWORK,UDP)),REJECT").unwrap();
        assert_eq!((r.kind.as_str(), r.payload.as_str(), r.proxy.as_str()), ("AND", "((DOMAIN,a.com),(NETWORK,UDP))", "REJECT"));
        assert!(parse_rule_line("garbage").is_none());
    }

    #[test]
    fn normalizes_rule_kinds() {
        assert_eq!(rule_kind("DomainSuffix"), "DOMAIN-SUFFIX");
        assert_eq!(rule_kind("DomainKeyword"), "DOMAIN-KEYWORD");
        assert_eq!(rule_kind("IPCIDR"), "IP-CIDR");
        assert_eq!(rule_kind("GeoIP"), "GEOIP");
        assert_eq!(rule_kind("RuleSet"), "RULE-SET");
        assert_eq!(rule_kind("Match"), "MATCH");
        assert_eq!(rule_kind("ProcessName"), "PROCESS-NAME");
    }

    #[test]
    fn test_group_tests_each_node_independently() {
        if mihomo::find(None).is_none() {
            eprintln!("缺少 vendor/mihomo，跳过");
            return;
        }
        let good = smart::tests::fake(1_000_000);
        let sub = format!(
            "proxies:\n  - {{name: 香港 好, type: socks5, server: 127.0.0.1, port: {}}}\n  - {{name: 香港 坏, type: socks5, server: 127.0.0.1, port: 1}}\nproxy-groups:\n  - {{name: 主, type: select, proxies: [香港 好, 香港 坏, DIRECT]}}\nrules: ['MATCH,主']\n",
            good.port
        );
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        e.update_settings(17899, false, Take::PortOnly, false).unwrap();
        {
            let mut g = e.lock();
            let m = g.store.add(sub.as_bytes(), Incoming { name: "t".into(), ..Default::default() }).unwrap();
            g.store.set_current(&m.id).unwrap();
            g.settings.test_url = "http://delay.test/".into();
        }
        e.connect().unwrap();
        let groups = e.test_group("主").unwrap();
        let main = groups.iter().find(|g| g.name == "主").unwrap();
        let delay = |name: &str| main.nodes.iter().find(|n| n.name == name).unwrap().delay_ms;
        assert!(delay("香港 好").is_some_and(|d| d > 0), "可用节点应测出正延迟: {:?}", delay("香港 好"));
        assert_eq!(delay("香港 坏"), Some(0), "不可用节点应为 0（超时）");
        assert_eq!(delay("DIRECT"), None, "DIRECT 不参与测速");
        e.disconnect().unwrap();
    }

    #[test]
    fn migrates_old_default_test_url_but_keeps_custom() {
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.json");
        std::fs::write(&settings_path, format!(r#"{{"test_url":"{OLD_DEFAULT_TEST_URL}"}}"#)).unwrap();
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        assert_eq!(e.settings().test_url, DEFAULT_TEST_URL);

        std::fs::write(&settings_path, r#"{"test_url":"http://cp.cloudflare.com/generate_204"}"#).unwrap();
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        assert_eq!(e.settings().test_url, "http://cp.cloudflare.com/generate_204");
    }

    #[test]
    fn traffic_history_keeps_recent_seconds() {
        let t = TrafficState::default();
        (0..400).for_each(|i| t.record(i, 1, 2));
        let h = t.history.lock().unwrap();
        assert_eq!((h.len(), h[0].at, h[299].at), (300, 100, 399));
    }

    #[test]
    fn parses_rfc3339() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2024-03-01T08:00:00+08:00"), Some(1_709_251_200));
        assert_eq!(parse_rfc3339("2024-03-01T00:00:00.123456789Z"), Some(1_709_251_200));
        assert_eq!(parse_rfc3339("2024-02-29T23:00:00-01:00"), Some(1_709_251_200));
    }
}
