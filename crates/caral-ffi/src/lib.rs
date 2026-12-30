//! 给原生界面（SwiftUI，之后 WinUI）用的 FFI 层。只做类型转换，逻辑都在 caral-core。
//! 所有方法同步阻塞，界面需在后台线程调用。

mod ads;
mod routing;
mod share;

use std::sync::Arc;

use caral_core as core;

uniffi::setup_scaffolding!();

/// 界面按 `code` 显示当前语言的文案，`detail` 是文案里的可变部分，`fallback` 为中文兜底。
/// （不能叫 `message`：生成的 Kotlin 异常类会与 `Throwable.message` 冲突，无法编译。）
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CaralError {
    #[error("{fallback}")]
    Failed {
        code: String,
        detail: String,
        fallback: String,
    },
}

impl From<core::CoreError> for CaralError {
    fn from(e: core::CoreError) -> Self {
        CaralError::Failed {
            code: e.code().to_owned(),
            detail: e.detail(),
            fallback: e.to_string(),
        }
    }
}

/// 回调到界面层（Kotlin / Swift）时出现意外错误。
impl From<uniffi::UnexpectedUniFFICallbackError> for CaralError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        CaralError::Failed { code: "secret".into(), detail: e.reason.clone(), fallback: e.reason }
    }
}

type R<T> = Result<T, CaralError>;

/// 平台凭据库，由界面层实现（安卓：Android Keystore 加密后存在应用私有存储里）。
/// 订阅链接、AI 密钥、局域网同步密钥按 `service` 区分。
#[uniffi::export(with_foreign)]
pub trait SecretBackend: Send + Sync {
    fn set(&self, service: String, key: String, value: String) -> R<()>;
    fn get(&self, service: String, key: String) -> R<Option<String>>;
    fn delete(&self, service: String, key: String) -> R<()>;
}

/// 把界面层的实现接到核心的凭据接口上。
struct ForeignSecrets(Arc<dyn SecretBackend>);

fn secret_err(e: CaralError) -> core::CoreError {
    let CaralError::Failed { fallback, .. } = e;
    core::CoreError::Secret(fallback)
}

impl core::SecretBackend for ForeignSecrets {
    fn set(&self, service: &str, key: &str, value: &str) -> core::Result<()> {
        self.0.set(service.into(), key.into(), value.into()).map_err(secret_err)
    }
    fn get(&self, service: &str, key: &str) -> core::Result<Option<String>> {
        self.0.get(service.into(), key.into()).map_err(secret_err)
    }
    fn delete(&self, service: &str, key: &str) -> core::Result<()> {
        self.0.delete(service.into(), key.into()).map_err(secret_err)
    }
}

/// 当前平台支持哪些功能，界面按它决定显示哪些入口。
#[derive(Debug, Clone, uniffi::Record)]
pub struct PlatformFeatures {
    pub system_proxy: bool,
    pub helper: bool,
    pub tun_fd: bool,
    pub system_hosts: bool,
    pub verge_import: bool,
    pub switchhosts_import: bool,
    pub lan_sync: bool,
}

#[uniffi::export]
pub fn platform_features() -> PlatformFeatures {
    let f = core::PlatformFeatures::current();
    PlatformFeatures {
        system_proxy: f.system_proxy,
        helper: f.helper,
        tun_fd: f.tun_fd,
        system_hosts: f.system_hosts,
        verge_import: f.verge_import,
        switchhosts_import: f.switchhosts_import,
        lan_sync: f.lan_sync,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ProxyMode {
    Rule,
    Global,
    Direct,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TakeOver {
    SystemProxy,
    Tun,
    PortOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HelperState {
    NotInstalled,
    NeedsUpdate,
    Ready,
}

/// 安卓 VpnService 建立虚拟网卡所需的参数（必须与内核配置一致）。
#[derive(Debug, Clone, uniffi::Record)]
pub struct TunParams {
    pub address: String,
    pub prefix: u8,
    pub dns: String,
    pub mtu: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CoreStatus {
    pub connected: bool,
    pub mode: ProxyMode,
    pub take_over: TakeOver,
    pub uptime_secs: u64,
    pub mixed_port: u16,
    /// 主订阅：提供规则和分组
    pub profile_id: Option<String>,
    /// 正在使用的全部订阅，主订阅在最前
    pub active_profiles: Vec<String>,
    pub core_version: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TrafficInfo {
    pub up: u64,
    pub down: u64,
    pub total_up: u64,
    pub total_down: u64,
    /// 内核内存占用（字节）
    pub memory: u64,
    pub active_connections: u32,
}

/// 某一秒的速度（字节/秒）
#[derive(Debug, Clone, uniffi::Record)]
pub struct TrafficPointInfo {
    /// Unix 秒
    pub at: i64,
    pub up: u64,
    pub down: u64,
}

/// 出口 IP 信息
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct IpInfoRecord {
    pub ip: String,
    pub country: String,
    pub country_code: String,
    pub region: String,
    pub city: String,
    pub asn: String,
    pub org: String,
    pub isp: String,
    pub timezone: String,
    pub latitude: f64,
    pub longitude: f64,
    pub source: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProxyNode {
    pub name: String,
    pub kind: String,
    /// nil = 未测速；0 = 超时
    pub delay_ms: Option<u32>,
    /// 所属地区：国家代码，识别不出为 `other`；不是代理节点时为空
    pub region: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProxyGroup {
    pub name: String,
    pub kind: String,
    pub selectable: bool,
    pub now: String,
    pub nodes: Vec<ProxyNode>,
    /// 订阅里按用途分的组：在「分流」页设置，不在「线路」页展示
    pub purpose: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RuleItem {
    /// 配置文件写法，如 DOMAIN-SUFFIX、GEOIP、MATCH
    pub kind: String,
    /// MATCH 为空
    pub payload: String,
    pub proxy: String,
    /// 来自用户自定义规则
    pub custom: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CustomRuleKind {
    DomainSuffix,
    Domain,
    DomainKeyword,
    IpCidr,
    ProcessName,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RuleTarget {
    /// 当前订阅的主分组
    Proxy,
    Direct,
    Reject,
    Group { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CustomRuleItem {
    pub kind: CustomRuleKind,
    pub value: String,
    pub target: RuleTarget,
    pub enabled: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CustomRulesInfo {
    pub rules: Vec<CustomRuleItem>,
    /// 「代理」对应的分组（当前订阅的主分组）
    pub main_group: Option<String>,
    /// 当前订阅里找不到、已改用主分组的分组名
    pub fallback: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RuleProviderInfo {
    pub name: String,
    pub behavior: String,
    pub vehicle: String,
    /// 未连接时为 nil
    pub count: Option<u32>,
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConnectionState {
    Active,
    Closed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConnectionInfo {
    pub id: String,
    pub state: ConnectionState,
    pub host: String,
    pub port: String,
    pub network: String,
    pub process: String,
    pub rule: String,
    pub rule_payload: String,
    /// 从策略分组到最终节点
    pub chain: Vec<String>,
    pub upload: u64,
    pub download: u64,
    pub up_speed: u64,
    pub down_speed: u64,
    pub start: i64,
    pub end: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AiConfigInfo {
    pub enabled: bool,
    /// deepseek / custom
    pub provider: String,
    pub base_url: String,
    pub model: String,
    /// 钥匙串里是否已有 API Key（不返回内容）
    pub has_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AiRoute {
    Proxy,
    Direct,
    Reject,
    Unknown,
}

/// 一次 AI 判断要发送的全部数据（界面在发送前展示给用户）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AiQueryInfo {
    pub domain: String,
    pub port: u16,
    pub route: AiRoute,
    /// 命中的规则类型（如 MATCH、GEOSITE），不知道时为空
    pub matched_rule_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AiSuggestion {
    Proxy,
    Direct,
    Reject,
    Keep,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiVerdictInfo {
    pub service: String,
    pub category: String,
    /// cn / global / mixed / unknown
    pub region: String,
    pub suggestion: AiSuggestion,
    pub confidence: f32,
    pub reason: String,
    /// 建议添加的规则；为空表示没有合适的规则
    pub rule_kind: Option<CustomRuleKind>,
    pub rule_value: String,
}

/// 落到兜底规则（MATCH）的域名。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FallbackDomainInfo {
    pub domain: String,
    pub port: String,
    pub count: u32,
    pub last_seen: i64,
    /// 最近一次的最终出口（节点名或 DIRECT / REJECT）
    pub exit: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiBatchResult {
    pub domain: String,
    pub verdict: AiVerdictInfo,
}

fn ai_query_out(q: core::ai::Query) -> AiQueryInfo {
    AiQueryInfo {
        domain: q.domain,
        port: q.port,
        route: match q.current_route {
            core::ai::Route::Proxy => AiRoute::Proxy,
            core::ai::Route::Direct => AiRoute::Direct,
            core::ai::Route::Reject => AiRoute::Reject,
            core::ai::Route::Unknown => AiRoute::Unknown,
        },
        matched_rule_type: q.matched_rule_type,
    }
}

fn ai_batch_out(rs: Vec<(String, core::ai::Verdict)>) -> Vec<AiBatchResult> {
    rs.into_iter().map(|(domain, v)| AiBatchResult { domain, verdict: ai_verdict_out(v) }).collect()
}

fn ai_query_in(q: AiQueryInfo) -> core::ai::Query {
    core::ai::Query {
        domain: q.domain,
        port: q.port,
        current_route: match q.route {
            AiRoute::Proxy => core::ai::Route::Proxy,
            AiRoute::Direct => core::ai::Route::Direct,
            AiRoute::Reject => core::ai::Route::Reject,
            AiRoute::Unknown => core::ai::Route::Unknown,
        },
        matched_rule_type: q.matched_rule_type,
    }
}

fn ai_verdict_out(v: core::ai::Verdict) -> AiVerdictInfo {
    AiVerdictInfo {
        service: v.service,
        category: v.category,
        region: v.region,
        suggestion: match v.suggestion {
            core::ai::Suggestion::Proxy => AiSuggestion::Proxy,
            core::ai::Suggestion::Direct => AiSuggestion::Direct,
            core::ai::Suggestion::Reject => AiSuggestion::Reject,
            core::ai::Suggestion::Keep => AiSuggestion::Keep,
        },
        confidence: v.confidence,
        reason: v.reason,
        rule_kind: v.rule_kind.map(|k| match k {
            core::CustomKind::DomainSuffix => CustomRuleKind::DomainSuffix,
            core::CustomKind::Domain => CustomRuleKind::Domain,
            core::CustomKind::DomainKeyword => CustomRuleKind::DomainKeyword,
            core::CustomKind::IpCidr => CustomRuleKind::IpCidr,
            core::CustomKind::ProcessName => CustomRuleKind::ProcessName,
        }),
        rule_value: v.rule_value,
    }
}

fn ai_config_out(c: core::AiConfig) -> AiConfigInfo {
    AiConfigInfo {
        enabled: c.settings.enabled,
        provider: c.settings.provider,
        base_url: c.settings.base_url,
        model: c.settings.model,
        has_key: c.has_key,
    }
}

/// 规则测试结果：内核对目标的真实决定，以及试连是否成功。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProbeInfo {
    pub host: String,
    pub port: u16,
    pub rule: String,
    pub rule_payload: String,
    pub custom: bool,
    pub chain: Vec<String>,
    pub ok: bool,
    pub latency_ms: Option<u32>,
    pub error: Option<String>,
    pub matched: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProfileInfo {
    pub id: String,
    pub name: String,
    pub nodes: u32,
    pub updated_at: i64,
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub expire_at: Option<i64>,
    pub update_interval_hours: u32,
    pub remote: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct AppSettings {
    pub mixed_port: u16,
    pub allow_lan: bool,
    pub mode: ProxyMode,
    pub take_over: TakeOver,
    pub auto_connect: bool,
}

/// 智能选路的设置。`speed_url` 传空字符串表示恢复默认测速地址。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SmartSettingsInfo {
    pub enabled: bool,
    /// 自动优选：变慢或有明显更快的节点时自动切换
    pub auto_best: bool,
    /// 故障切换：节点连不上时换到备用节点
    pub failover: bool,
    /// 记住每个网络里最快的节点，重新连接或换网络时直接用
    pub remember: bool,
    /// 保留连接：AnyTLS 节点的空闲连接多留几分钟，停一会儿再打开网页时不用重新握手
    pub keep_idle: bool,
    /// 列出走直连却很慢的网站，由用户决定要不要改走代理
    pub slow_direct: bool,
    /// 多节点并行：`parallel_sites`（域名，含子域名）的连接轮流分给几个节点
    pub parallel: bool,
    pub parallel_sites: Vec<String>,
    pub speed_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpeedNodeInfo {
    pub name: String,
    /// 测速时正在使用的节点
    pub current: bool,
    pub delay_ms: Option<u32>,
    /// 字节/秒；失败时为空
    pub speed: Option<u64>,
    /// 下完时还在提速，没有测到上限：`speed` 只是下限。是当前节点时，说明不用换
    pub at_least: bool,
}

/// 一次「找最快节点」的结果，`nodes` 按速度从快到慢。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpeedReportInfo {
    /// 切换节点时要操作的分组
    pub group: String,
    /// 测速时指定的地区范围，取值见 `find_fastest`
    pub region: String,
    pub tested_at: i64,
    pub screened: u32,
    pub nodes: Vec<SpeedNodeInfo>,
    pub bytes: u64,
    /// 测速期间网络波动大，结果仅供参考
    pub unstable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SpeedStage {
    Idle,
    Screening,
    Downloading,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SpeedProgressInfo {
    pub stage: SpeedStage,
    pub done: u32,
    pub total: u32,
    pub node: String,
}

/// 一个手动分组的自动选路状态。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SmartGroupInfo {
    pub name: String,
    /// 用户固定了节点，不自动择优
    pub pinned: bool,
    /// 自动选择的范围：空 = 所选节点的地区，`*` = 全部，其余为国家代码
    pub region: String,
    /// 固定的节点出了故障，正在临时使用备用节点
    pub temporary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SwitchReason {
    Failed,
    Slow,
    Faster,
    Recovered,
    Remembered,
    Region,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SwitchEventInfo {
    pub at: i64,
    pub group: String,
    pub from_node: String,
    pub to_node: String,
    pub reason: SwitchReason,
}

/// 时间线上的一段：这段时间用的是哪个节点。`rescued` 表示因故障或变慢换过来的。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TimelineSegmentInfo {
    pub node: String,
    pub start: i64,
    pub end: i64,
    pub rescued: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SmartStatusInfo {
    pub groups: Vec<SmartGroupInfo>,
    /// 最近的自动切换，最新的在前
    pub events: Vec<SwitchEventInfo>,
    /// 主分组最近 24 小时的节点使用情况
    pub timeline: Vec<TimelineSegmentInfo>,
    /// 最近 24 小时避开的故障与变慢次数
    pub rescued: u32,
    /// 多节点并行正在使用的节点
    pub parallel: Vec<String>,
    /// 记住了多少个网络
    pub networks: u32,
    /// 走直连却很慢的网站，还没处理的在前
    pub slow_sites: Vec<SlowSiteInfo>,
}

/// 走直连却很慢的网站。改走代理用 `set_domain_route`，不再提示用 `ignore_slow_site`。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SlowSiteInfo {
    /// 域名，含子域名
    pub domain: String,
    /// 直连的速度（字节/秒）
    pub direct: u64,
    /// 改走代理之后的速度；还没下载过时为空
    pub proxied: Option<u64>,
    /// 用户已经让它走代理
    pub switched: bool,
    /// 最近一次发现直连很慢的时间（Unix 秒）
    pub at: i64,
}

fn reason_out(r: core::SwitchReason) -> SwitchReason {
    match r {
        core::SwitchReason::Failed => SwitchReason::Failed,
        core::SwitchReason::Slow => SwitchReason::Slow,
        core::SwitchReason::Faster => SwitchReason::Faster,
        core::SwitchReason::Recovered => SwitchReason::Recovered,
        core::SwitchReason::Remembered => SwitchReason::Remembered,
        core::SwitchReason::Region => SwitchReason::Region,
        // 连接、断开只用于时间线，不会出现在切换记录里
        core::SwitchReason::Manual | core::SwitchReason::Start | core::SwitchReason::Stop => SwitchReason::Manual,
    }
}

fn smart_out(s: core::SmartSettings) -> SmartSettingsInfo {
    SmartSettingsInfo { enabled: s.enabled, auto_best: s.auto_best, failover: s.failover, remember: s.remember, keep_idle: s.keep_idle, slow_direct: s.slow_direct, parallel: s.parallel, parallel_sites: s.parallel_sites, speed_url: s.speed_url }
}

fn report_out(r: core::SpeedReport) -> SpeedReportInfo {
    SpeedReportInfo {
        group: r.group,
        region: r.region,
        tested_at: r.tested_at,
        screened: r.screened,
        nodes: r
            .nodes
            .into_iter()
            .map(|n| SpeedNodeInfo { name: n.name, current: n.current, delay_ms: n.delay_ms, speed: n.speed, at_least: n.at_least })
            .collect(),
        bytes: r.bytes,
        unstable: r.unstable,
    }
}

fn mode_in(m: ProxyMode) -> core::ProxyMode {
    match m {
        ProxyMode::Rule => core::ProxyMode::Rule,
        ProxyMode::Global => core::ProxyMode::Global,
        ProxyMode::Direct => core::ProxyMode::Direct,
    }
}
fn mode_out(m: core::ProxyMode) -> ProxyMode {
    match m {
        core::ProxyMode::Rule => ProxyMode::Rule,
        core::ProxyMode::Global => ProxyMode::Global,
        core::ProxyMode::Direct => ProxyMode::Direct,
    }
}
fn take_in(t: TakeOver) -> core::Take {
    match t {
        TakeOver::SystemProxy => core::Take::SystemProxy,
        TakeOver::Tun => core::Take::Tun,
        TakeOver::PortOnly => core::Take::PortOnly,
    }
}
fn take_out(t: core::Take) -> TakeOver {
    match t {
        core::Take::SystemProxy => TakeOver::SystemProxy,
        core::Take::Tun => TakeOver::Tun,
        core::Take::PortOnly => TakeOver::PortOnly,
    }
}
fn profile_out(p: core::ProfileMeta) -> ProfileInfo {
    ProfileInfo {
        id: p.id,
        name: p.name,
        nodes: p.nodes,
        updated_at: p.updated_at,
        used_bytes: p.used_bytes,
        total_bytes: p.total_bytes,
        expire_at: p.expire_at,
        update_interval_hours: p.update_interval_hours,
        remote: p.remote,
    }
}
fn custom_in(r: CustomRuleItem) -> core::CustomRule {
    core::CustomRule {
        kind: match r.kind {
            CustomRuleKind::DomainSuffix => core::CustomKind::DomainSuffix,
            CustomRuleKind::Domain => core::CustomKind::Domain,
            CustomRuleKind::DomainKeyword => core::CustomKind::DomainKeyword,
            CustomRuleKind::IpCidr => core::CustomKind::IpCidr,
            CustomRuleKind::ProcessName => core::CustomKind::ProcessName,
        },
        value: r.value,
        target: match r.target {
            RuleTarget::Proxy => core::Target::Proxy,
            RuleTarget::Direct => core::Target::Direct,
            RuleTarget::Reject => core::Target::Reject,
            RuleTarget::Group { name } => core::Target::Group(name),
        },
        enabled: r.enabled,
    }
}

fn custom_out(r: core::CustomRule) -> CustomRuleItem {
    CustomRuleItem {
        kind: match r.kind {
            core::CustomKind::DomainSuffix => CustomRuleKind::DomainSuffix,
            core::CustomKind::Domain => CustomRuleKind::Domain,
            core::CustomKind::DomainKeyword => CustomRuleKind::DomainKeyword,
            core::CustomKind::IpCidr => CustomRuleKind::IpCidr,
            core::CustomKind::ProcessName => CustomRuleKind::ProcessName,
        },
        value: r.value,
        target: match r.target {
            core::Target::Proxy => RuleTarget::Proxy,
            core::Target::Direct => RuleTarget::Direct,
            core::Target::Reject => RuleTarget::Reject,
            core::Target::Group(name) => RuleTarget::Group { name },
        },
        enabled: r.enabled,
    }
}

fn custom_rules_out(c: core::CustomRules) -> CustomRulesInfo {
    CustomRulesInfo {
        rules: c.rules.into_iter().map(custom_out).collect(),
        main_group: c.main_group,
        fallback: c.fallback,
    }
}

fn rule_providers_out(ps: Vec<core::RuleProvider>) -> Vec<RuleProviderInfo> {
    ps.into_iter()
        .map(|p| RuleProviderInfo {
            name: p.name,
            behavior: p.behavior,
            vehicle: p.vehicle,
            count: p.count,
            updated_at: p.updated_at,
        })
        .collect()
}

fn groups_out(gs: Vec<core::Group>) -> Vec<ProxyGroup> {
    gs.into_iter()
        .map(|g| ProxyGroup {
            name: g.name,
            kind: g.kind,
            selectable: g.selectable,
            now: g.now,
            nodes: g
                .nodes
                .into_iter()
                .map(|n| ProxyNode {
                    name: n.name,
                    kind: n.kind,
                    delay_ms: n.delay_ms,
                    region: n.region,
                })
                .collect(),
            purpose: g.purpose,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LanDeviceInfo {
    pub id: String,
    pub name: String,
    /// 已配对（会自动同步）
    pub paired: bool,
    /// 当前在同一网络里
    pub online: bool,
    pub syncing: bool,
    /// 最近一次成功同步（Unix 秒）
    pub last_sync: Option<i64>,
    /// 对方关闭了「同步配置」
    pub config_off: bool,
    /// 最近一次失败的错误码（界面查本地化文案）与详情
    pub error_code: Option<String>,
    pub error_detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LanSyncInfo {
    pub enabled: bool,
    pub device_id: String,
    pub device_name: String,
    pub share_ai_key: bool,
    /// 同步配置（订阅、规则等），互传的子功能
    pub sync_config: bool,
    /// 正在配对：与附近同样开启了配对的设备自动连上
    pub pairing: bool,
    pub pairing_secs_left: u32,
    /// 刚刚配对成功的设备名
    pub just_paired: Option<String>,
    /// 其他设备的改动应用到本机的次数，变化时界面应重新读取数据
    pub generation: u64,
    pub devices: Vec<LanDeviceInfo>,
}

fn lan_out(i: core::LanInfo) -> LanSyncInfo {
    LanSyncInfo {
        enabled: i.enabled,
        device_id: i.device_id,
        device_name: i.device_name,
        share_ai_key: i.share_ai_key,
        sync_config: i.sync_config,
        pairing: i.pairing,
        pairing_secs_left: i.pairing_secs_left,
        just_paired: i.just_paired,
        generation: i.generation,
        devices: i
            .devices
            .into_iter()
            .map(|d| LanDeviceInfo {
                id: d.id,
                name: d.name,
                paired: d.paired,
                online: d.online,
                syncing: d.syncing,
                last_sync: d.last_sync,
                config_off: d.config_off,
                error_code: d.error_code,
                error_detail: d.error_detail,
            })
            .collect(),
    }
}

// ---------- hosts 与系统代理排除 ----------

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostsProfileInfo {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostsTarget {
    /// 方案名；空表示系统 hosts
    pub profile: String,
    pub ip: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostsConflictInfo {
    pub host: String,
    pub targets: Vec<HostsTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostsStateInfo {
    pub profiles: Vec<HostsProfileInfo>,
    pub system: String,
    pub applied_at: Option<i64>,
    pub pending: bool,
    pub conflicts: Vec<HostsConflictInfo>,
    pub active_hosts: u32,
    pub switchhosts_available: bool,
    pub took_over_switchhosts: bool,
    pub hosts_direct: bool,
}

/// 表格视图的一行：`note` 不为空时是注释 / 空行，原样保留
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostsRowInfo {
    pub enabled: bool,
    pub ip: String,
    pub hosts: Vec<String>,
    pub comment: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum HostsIssueKind {
    BadIp,
    NoHost,
    BadHost,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostsIssue {
    pub line: u32,
    pub kind: HostsIssueKind,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HostsParsed {
    pub rows: Vec<HostsRowInfo>,
    pub issues: Vec<HostsIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProxyBypassInfo {
    pub defaults: Vec<String>,
    pub custom: Vec<String>,
    pub include_defaults: bool,
    pub hosts_direct: bool,
    pub hosts: Vec<String>,
    pub effective: Vec<String>,
    pub guard: bool,
    pub guard_secs: u32,
}

fn bypass_out(b: core::BypassInfo) -> ProxyBypassInfo {
    ProxyBypassInfo {
        defaults: b.defaults,
        custom: b.custom,
        include_defaults: b.include_defaults,
        hosts_direct: b.hosts_direct,
        hosts: b.hosts,
        effective: b.effective,
        guard: b.guard,
        guard_secs: b.guard_secs,
    }
}

/// 虚拟网卡模式下的 FakeIP 设置。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FakeIpInfo {
    pub enabled: bool,
    /// 仍返回真实 IP 的域名（含子域名）
    pub exclude: Vec<String>,
}

fn fake_ip_out(f: core::FakeIp) -> FakeIpInfo {
    FakeIpInfo { enabled: f.enabled, exclude: f.exclude }
}

fn hosts_state_out(s: core::HostsState) -> HostsStateInfo {
    HostsStateInfo {
        profiles: s
            .profiles
            .into_iter()
            .map(|p| HostsProfileInfo { id: p.id, name: p.name, enabled: p.enabled, content: p.content })
            .collect(),
        system: s.system,
        applied_at: s.applied_at,
        pending: s.pending,
        conflicts: s
            .conflicts
            .into_iter()
            .map(|c| HostsConflictInfo {
                host: c.host,
                targets: c.targets.into_iter().map(|(profile, ip)| HostsTarget { profile, ip }).collect(),
            })
            .collect(),
        active_hosts: s.active_hosts,
        switchhosts_available: s.switchhosts_available,
        took_over_switchhosts: s.took_over_switchhosts,
        hosts_direct: s.hosts_direct,
    }
}

/// 文本 → 表格行（纯计算，可在主线程调用）。
#[uniffi::export]
pub fn hosts_parse(text: String) -> HostsParsed {
    use core::hosts::{HostsRow, IssueKind};
    let (rows, issues) = core::hosts::parse(&text);
    HostsParsed {
        rows: rows
            .into_iter()
            .map(|r| match r {
                HostsRow::Entry { enabled, ip, hosts, comment } => HostsRowInfo { enabled, ip, hosts, comment, note: None },
                HostsRow::Note(n) => HostsRowInfo { enabled: false, ip: String::new(), hosts: vec![], comment: String::new(), note: Some(n) },
            })
            .collect(),
        issues: issues
            .into_iter()
            .map(|i| HostsIssue {
                line: i.line,
                kind: match i.kind {
                    IssueKind::BadIp => HostsIssueKind::BadIp,
                    IssueKind::NoHost => HostsIssueKind::NoHost,
                    IssueKind::BadHost => HostsIssueKind::BadHost,
                },
            })
            .collect(),
    }
}

/// 表格行 → 文本（纯计算）。
#[uniffi::export]
pub fn hosts_render(rows: Vec<HostsRowInfo>) -> String {
    use core::hosts::HostsRow;
    let rows: Vec<HostsRow> = rows
        .into_iter()
        .map(|r| match r.note {
            Some(n) => HostsRow::Note(n),
            None => HostsRow::Entry { enabled: r.enabled, ip: r.ip, hosts: r.hosts, comment: r.comment },
        })
        .collect();
    core::hosts::render(&rows)
}

/// 校验一条系统代理排除项，返回规范化后的写法（纯计算）。
#[uniffi::export]
pub fn check_bypass_entry(entry: String) -> R<String> {
    Ok(core::check_bypass(&entry)?)
}

/// 校验一个使用真实 IP 的域名，返回规范化后的写法（纯计算）。
#[uniffi::export]
pub fn check_fake_ip_domain(entry: String) -> R<String> {
    Ok(core::check_fake_ip_domain(&entry)?)
}

#[derive(uniffi::Object)]
pub struct CaralEngine {
    engine: Arc<core::Engine>,
}

#[uniffi::export]
impl CaralEngine {
    /// `data_dir`：nil 用默认位置；`resources_dir`：App 包内 Resources 目录（含 mihomo 与 geo 数据）。
    #[uniffi::constructor]
    pub fn new(data_dir: Option<String>, resources_dir: Option<String>) -> R<Arc<Self>> {
        let engine = Arc::new(core::Engine::new(data_dir.map(Into::into), resources_dir.map(Into::into))?);
        engine.lan_resume(); // 上次开着局域网同步就恢复
        Ok(Arc::new(Self { engine }))
    }

    /// 凭据由界面层提供的平台凭据库保存（安卓必须用这个）。`data_dir` 必填：安卓为 `Context.filesDir`。
    #[uniffi::constructor]
    pub fn with_secret_backend(
        data_dir: String,
        resources_dir: Option<String>,
        secrets: Arc<dyn SecretBackend>,
    ) -> R<Arc<Self>> {
        let backend: Arc<dyn core::SecretBackend> = Arc::new(ForeignSecrets(secrets));
        let engine = Arc::new(core::Engine::with_backend(data_dir.into(), resources_dir.map(Into::into), backend)?);
        engine.lan_resume();
        Ok(Arc::new(Self { engine }))
    }

    pub fn status(&self) -> CoreStatus {
        let s = self.engine.status();
        CoreStatus {
            connected: s.connected,
            mode: mode_out(s.mode),
            take_over: take_out(s.take),
            uptime_secs: s.uptime_secs,
            mixed_port: s.mixed_port,
            profile_id: s.profile_id,
            active_profiles: s.active_profiles,
            core_version: s.core_version,
        }
    }

    pub fn traffic(&self) -> TrafficInfo {
        let t = self.engine.traffic();
        TrafficInfo {
            up: t.up,
            down: t.down,
            total_up: t.total_up,
            total_down: t.total_down,
            memory: t.memory,
            active_connections: t.active_connections,
        }
    }

    /// 最近几分钟每秒的速度，旧的在前。界面不在前台时不必轮询，回来后用它补上曲线。
    pub fn traffic_history(&self) -> Vec<TrafficPointInfo> {
        self.engine.traffic_history().into_iter().map(|p| TrafficPointInfo { at: p.at, up: p.up, down: p.down }).collect()
    }

    /// 测试访问网站，返回毫秒数（已连接时经代理）。
    pub fn test_site(&self, url: String) -> R<u32> {
        Ok(self.engine.test_site(&url)?)
    }

    /// 网站图标（图片原始字节，本地缓存 7 天）。
    pub fn site_icon(&self, url: String) -> R<Vec<u8>> {
        Ok(self.engine.site_icon(&url)?)
    }

    /// 出口 IP 的归属信息（已连接时经代理查询）。
    pub fn ip_info(&self) -> R<IpInfoRecord> {
        let i = self.engine.ip_info()?;
        Ok(IpInfoRecord {
            ip: i.ip,
            country: i.country,
            country_code: i.country_code,
            region: i.region,
            city: i.city,
            asn: i.asn,
            org: i.org,
            isp: i.isp,
            timezone: i.timezone,
            latitude: i.latitude,
            longitude: i.longitude,
            source: i.source,
        })
    }

    /// 本机在局域网中的 IPv4 地址。
    pub fn lan_addresses(&self) -> Vec<String> {
        core::lan_addresses()
    }

    pub fn connect(&self) -> R<()> {
        Ok(self.engine.connect()?)
    }

    /// 安卓：建立虚拟网卡前调用，取得网卡地址、DNS 与 MTU。
    pub fn tun_params(&self) -> R<TunParams> {
        let (addr, dns, mtu) = self.engine.tun_params()?;
        Ok(TunParams { address: addr.to_string(), prefix: 30, dns: dns.to_string(), mtu })
    }

    /// 安卓：用 VpnService 建好的虚拟网卡连接。`fd` 来自 `ParcelFileDescriptor.detachFd()`，所有权交给引擎。
    pub fn connect_tun_fd(&self, fd: i32) -> R<()> {
        #[cfg(unix)]
        return Ok(self.engine.connect_tun_fd(fd)?);
        #[cfg(not(unix))]
        {
            let _ = fd;
            Err(core::CoreError::Unsupported.into())
        }
    }

    pub fn disconnect(&self) -> R<()> {
        Ok(self.engine.disconnect()?)
    }

    pub fn set_mode(&self, mode: ProxyMode) -> R<()> {
        Ok(self.engine.set_mode(mode_in(mode))?)
    }

    pub fn settings(&self) -> AppSettings {
        let s = self.engine.settings();
        AppSettings {
            mixed_port: s.mixed_port,
            allow_lan: s.allow_lan,
            mode: mode_out(s.mode),
            take_over: take_out(s.take),
            auto_connect: s.auto_connect,
        }
    }

    /// 返回 true 表示需要重新连接才能生效。
    pub fn update_settings(
        &self,
        mixed_port: u16,
        allow_lan: bool,
        take_over: TakeOver,
        auto_connect: bool,
    ) -> R<bool> {
        Ok(self
            .engine
            .update_settings(mixed_port, allow_lan, take_in(take_over), auto_connect)?)
    }

    pub fn groups(&self) -> R<Vec<ProxyGroup>> {
        Ok(groups_out(self.engine.groups()?))
    }

    pub fn select(&self, group: String, node: String) -> R<()> {
        Ok(self.engine.select(&group, &node)?)
    }

    pub fn test_group(&self, group: String) -> R<Vec<ProxyGroup>> {
        Ok(groups_out(self.engine.test_group(&group)?))
    }

    pub fn test_node(&self, node: String) -> R<Vec<ProxyGroup>> {
        Ok(groups_out(self.engine.test_node(&node)?))
    }

    // ---------- 智能选路 ----------

    pub fn smart_settings(&self) -> SmartSettingsInfo {
        smart_out(self.engine.smart_settings())
    }

    /// 保存并立即生效，返回保存后的设置。
    pub fn set_smart_settings(&self, settings: SmartSettingsInfo) -> R<SmartSettingsInfo> {
        let s = core::SmartSettings {
            enabled: settings.enabled,
            auto_best: settings.auto_best,
            failover: settings.failover,
            remember: settings.remember,
            keep_idle: settings.keep_idle,
            slow_direct: settings.slow_direct,
            parallel: settings.parallel,
            parallel_sites: settings.parallel_sites,
            speed_url: settings.speed_url,
        };
        Ok(smart_out(self.engine.set_smart_settings(s)?))
    }

    /// 自动选路的状态变化计数：变了就重新读取 `smart_status` 与分组。
    pub fn smart_generation(&self) -> u64 {
        self.engine.smart_generation()
    }

    pub fn smart_status(&self) -> SmartStatusInfo {
        let s = self.engine.smart_status();
        SmartStatusInfo {
            groups: s
                .groups
                .into_iter()
                .map(|g| SmartGroupInfo { name: g.name, pinned: g.pinned, region: g.region, temporary: g.temporary })
                .collect(),
            events: s
                .events
                .into_iter()
                .map(|e| SwitchEventInfo { at: e.at, group: e.group, from_node: e.from, to_node: e.to, reason: reason_out(e.reason) })
                .collect(),
            timeline: s
                .timeline
                .into_iter()
                .map(|t| TimelineSegmentInfo { node: t.node, start: t.start, end: t.end, rescued: t.rescued })
                .collect(),
            rescued: s.rescued,
            parallel: s.parallel,
            networks: s.networks,
            slow_sites: s
                .slow_sites
                .into_iter()
                .map(|x| SlowSiteInfo { domain: x.domain, direct: x.direct, proxied: x.proxied, switched: x.switched, at: x.at })
                .collect(),
        }
    }

    /// 不再提示这个直连很慢的网站。已经改走代理的，线路不变。
    pub fn ignore_slow_site(&self, domain: String) {
        self.engine.ignore_slow_site(&domain);
    }

    /// 让分组自动选择（可指定国家），或固定在用户所选的节点。
    pub fn set_group_policy(&self, group: String, pinned: bool, region: String) -> R<()> {
        Ok(self.engine.set_group_policy(&group, core::GroupPolicy { pinned, region })?)
    }

    /// 采用测速结果：换到这个节点，但该分组仍可自动选择（列表里点选用 `select`，表示固定）。
    pub fn select_keep_auto(&self, group: String, node: String) -> R<()> {
        Ok(self.engine.select_keep_auto(&group, &node)?)
    }

    /// 告知当前网络的特征（网关等，不要包含 Wi-Fi 名称；没有网络时传空）。只保存加盐哈希。
    pub fn set_network(&self, id: String) {
        self.engine.set_network(&id);
    }

    /// 忘掉所有网络的最快节点。
    pub fn clear_network_memory(&self) {
        self.engine.clear_network_memory();
    }

    /// 清空切换记录与时间线。
    pub fn clear_smart_log(&self) {
        self.engine.clear_smart_log();
    }

    /// `region`：空 = 当前节点所在地区，`*` = 全部地区，`other` = 识别不出地区的节点，其余为国家代码。
    /// 找最快节点：阻塞到测完，期间用 `speed_progress` 查进度、`cancel_speed_test` 取消。
    pub fn find_fastest(&self, group: String, region: String) -> R<SpeedReportInfo> {
        Ok(report_out(self.engine.find_fastest(&group, &region)?))
    }

    pub fn speed_progress(&self) -> SpeedProgressInfo {
        let p = self.engine.speed_progress();
        SpeedProgressInfo {
            stage: match p.stage {
                core::SpeedStage::Idle => SpeedStage::Idle,
                core::SpeedStage::Screening => SpeedStage::Screening,
                core::SpeedStage::Downloading => SpeedStage::Downloading,
            },
            done: p.done,
            total: p.total,
            node: p.node,
        }
    }

    pub fn cancel_speed_test(&self) {
        self.engine.cancel_speed_test();
    }

    /// 当前订阅的测速历史，最新的在前。
    pub fn speed_reports(&self) -> Vec<SpeedReportInfo> {
        self.engine.speed_reports().into_iter().map(report_out).collect()
    }

    pub fn rules(&self) -> R<Vec<RuleItem>> {
        Ok(self
            .engine
            .rules()?
            .into_iter()
            .map(|r| RuleItem {
                kind: r.kind,
                payload: r.payload,
                proxy: r.proxy,
                custom: r.custom,
            })
            .collect())
    }

    /// 规则测试：经本地代理端口试连目标，返回命中的规则、线路与是否连通（需要已连接，耗时最多约 12 秒）。
    pub fn probe(&self, target: String) -> R<ProbeInfo> {
        let p = self.engine.probe(&target)?;
        Ok(ProbeInfo {
            host: p.host,
            port: p.port,
            rule: p.rule,
            rule_payload: p.rule_payload,
            custom: p.custom,
            chain: p.chain,
            ok: p.ok,
            latency_ms: p.latency_ms,
            error: p.error,
            matched: p.matched,
        })
    }

    pub fn ai_config(&self) -> AiConfigInfo {
        ai_config_out(self.engine.ai_config())
    }

    /// 保存 AI 配置。`api_key`：nil 表示不改，空字符串表示删除。
    pub fn set_ai_config(
        &self,
        enabled: bool,
        provider: String,
        base_url: String,
        model: String,
        api_key: Option<String>,
    ) -> R<AiConfigInfo> {
        let settings = core::ai::AiSettings { enabled, provider, base_url, model };
        Ok(ai_config_out(self.engine.set_ai_config(settings, api_key)?))
    }

    /// 将要发送给 AI 服务的内容（JSON 文本），发送前展示给用户。
    pub fn ai_preview(&self, query: AiQueryInfo) -> String {
        ai_query_in(query).preview()
    }

    /// 本地缓存的判断结果，不发送请求。
    pub fn ai_cached(&self, query: AiQueryInfo, lang: String) -> Option<AiVerdictInfo> {
        self.engine.ai_cached(&ai_query_in(query), &lang).map(ai_verdict_out)
    }

    /// 发送给 AI 服务判断（耗时数秒）。
    pub fn ai_judge(&self, query: AiQueryInfo, lang: String) -> R<AiVerdictInfo> {
        Ok(ai_verdict_out(self.engine.ai_judge(&ai_query_in(query), &lang)?))
    }

    /// 落到兜底规则的域名（来自连接记录），按出现次数排序。
    pub fn fallback_domains(&self, limit: u32) -> Vec<FallbackDomainInfo> {
        self.engine
            .fallback_domains(limit as usize)
            .into_iter()
            .map(|d| FallbackDomainInfo { domain: d.domain, port: d.port, count: d.count, last_seen: d.last_seen, exit: d.exit })
            .collect()
    }

    /// 清空兜底域名记录（同时删除本地保存的文件）。
    pub fn clear_fallback_domains(&self) -> R<()> {
        Ok(self.engine.clear_fallback_domains()?)
    }

    // ---------- hosts ----------

    pub fn hosts_state(&self) -> HostsStateInfo {
        hosts_state_out(self.engine.hosts_state())
    }

    /// 新建（id 为 nil）或保存方案，并写入系统 hosts。写入失败时方案仍已保存。返回方案 ID。
    pub fn hosts_save(&self, id: Option<String>, name: String, content: String) -> R<String> {
        Ok(self.engine.hosts_save(id, &name, &content)?)
    }

    pub fn hosts_set_enabled(&self, id: String, enabled: bool) -> R<()> {
        Ok(self.engine.hosts_set_enabled(&id, enabled)?)
    }

    pub fn hosts_remove(&self, id: String) -> R<()> {
        Ok(self.engine.hosts_remove(&id)?)
    }

    pub fn hosts_move(&self, id: String, to: u32) -> R<()> {
        Ok(self.engine.hosts_move(&id, to as usize)?)
    }

    /// 导入 SwitchHosts 的方案并接管它写入的内容，返回导入数量。
    pub fn hosts_import_switchhosts(&self) -> R<u32> {
        Ok(self.engine.hosts_import_switchhosts()?)
    }

    /// 重新写入系统 hosts。
    pub fn hosts_apply(&self) -> R<()> {
        Ok(self.engine.hosts_apply()?)
    }

    // ---------- 系统代理排除 ----------

    pub fn proxy_bypass(&self) -> ProxyBypassInfo {
        bypass_out(self.engine.proxy_bypass())
    }

    pub fn set_proxy_bypass(&self, custom: Vec<String>, include_defaults: bool, hosts_direct: bool) -> R<ProxyBypassInfo> {
        Ok(bypass_out(self.engine.set_proxy_bypass(custom, include_defaults, hosts_direct)?))
    }

    pub fn set_proxy_guard(&self, on: bool, secs: u32) -> R<ProxyBypassInfo> {
        Ok(bypass_out(self.engine.set_proxy_guard(on, secs)?))
    }

    // ---------- FakeIP（仅虚拟网卡模式） ----------

    pub fn fake_ip(&self) -> FakeIpInfo {
        fake_ip_out(self.engine.fake_ip())
    }

    /// 保存并立即生效（虚拟网卡运行中会重载内核配置）。
    pub fn set_fake_ip(&self, enabled: bool, exclude: Vec<String>) -> R<FakeIpInfo> {
        Ok(fake_ip_out(self.engine.set_fake_ip(enabled, exclude)?))
    }

    // ---------- 互传：设备、配对与同步配置 ----------

    pub fn lan_info(&self) -> LanSyncInfo {
        lan_out(self.engine.lan_info())
    }

    /// 开启或关闭互传。还没有配对过设备时，开启后直接进入配对。`device_name` 是其他设备看到的名字。
    pub fn lan_set_enabled(&self, enabled: bool, device_name: String) -> R<LanSyncInfo> {
        Ok(lan_out(self.engine.lan_set_enabled(enabled, &device_name)?))
    }

    /// 是否同步 AI 的 API Key（双方都打开才会传）。
    pub fn lan_set_share_ai_key(&self, on: bool) -> R<()> {
        Ok(self.engine.lan_set_share_ai_key(on)?)
    }

    /// 是否同步配置（订阅、规则、节点选择等）。打开后立即同步一次。
    pub fn lan_set_sync_config(&self, on: bool) -> R<()> {
        Ok(self.engine.lan_set_sync_config(on)?)
    }

    /// 开启配对（限时）：与附近同样开启了配对的设备自动连上，成功后同步一次配置。
    pub fn lan_begin_pairing(&self) -> R<()> {
        Ok(self.engine.lan_begin_pairing()?)
    }

    pub fn lan_cancel_pairing(&self) {
        self.engine.lan_cancel_pairing();
    }

    /// 立即同步：指定设备，或 nil 表示全部在线的已配对设备。
    pub fn lan_sync(&self, device_id: Option<String>) -> R<()> {
        Ok(self.engine.lan_sync(device_id.as_deref())?)
    }

    pub fn lan_unpair(&self, device_id: String) -> R<()> {
        Ok(self.engine.lan_unpair(&device_id)?)
    }

    /// 批量判断一次最多发送的域名数。
    pub fn ai_max_batch(&self) -> u32 {
        core::ai::MAX_BATCH as u32
    }

    /// 这些域名里还没有缓存的——批量判断实际会发送的内容（最多 ai_max_batch 个）。
    pub fn ai_uncached(&self, queries: Vec<AiQueryInfo>, lang: String) -> Vec<AiQueryInfo> {
        let qs: Vec<_> = queries.into_iter().map(ai_query_in).collect();
        self.engine.ai_uncached(&qs, &lang).into_iter().map(ai_query_out).collect()
    }

    /// 批量判断将要发送的内容（JSON 文本），发送前展示给用户。
    pub fn ai_batch_preview(&self, queries: Vec<AiQueryInfo>) -> String {
        let qs: Vec<_> = queries.into_iter().map(ai_query_in).collect();
        core::ai::batch_preview(&qs)
    }

    /// 已有缓存的结果，不发送请求。
    pub fn ai_cached_many(&self, queries: Vec<AiQueryInfo>, lang: String) -> Vec<AiBatchResult> {
        let qs: Vec<_> = queries.into_iter().map(ai_query_in).collect();
        ai_batch_out(self.engine.ai_cached_many(&qs, &lang))
    }

    /// 批量判断：只发送没有缓存的域名，一次请求完成，返回新得到的结果。
    pub fn ai_judge_batch(&self, queries: Vec<AiQueryInfo>, lang: String) -> R<Vec<AiBatchResult>> {
        let qs: Vec<_> = queries.into_iter().map(ai_query_in).collect();
        Ok(ai_batch_out(self.engine.ai_judge_batch(&qs, &lang)?))
    }

    pub fn clear_ai_cache(&self) -> R<()> {
        Ok(self.engine.clear_ai_cache()?)
    }

    /// 连接记录：活动、已结束与失败，最新的在前。
    pub fn connections(&self) -> Vec<ConnectionInfo> {
        self.engine
            .connections()
            .into_iter()
            .map(|c| ConnectionInfo {
                id: c.id,
                state: match c.state {
                    core::ConnState::Active => ConnectionState::Active,
                    core::ConnState::Closed => ConnectionState::Closed,
                    core::ConnState::Failed => ConnectionState::Failed,
                },
                host: c.host,
                port: c.port,
                network: c.network,
                process: c.process,
                rule: c.rule,
                rule_payload: c.rule_payload,
                chain: c.chain,
                upload: c.upload,
                download: c.download,
                up_speed: c.up_speed,
                down_speed: c.down_speed,
                start: c.start,
                end: c.end,
                error: c.error,
            })
            .collect()
    }

    pub fn close_connection(&self, id: String) -> R<()> {
        Ok(self.engine.close_connection(&id)?)
    }

    pub fn close_all_connections(&self) -> R<()> {
        Ok(self.engine.close_all_connections()?)
    }

    pub fn clear_connection_history(&self) {
        self.engine.clear_connection_history();
    }

    pub fn custom_rules(&self) -> CustomRulesInfo {
        custom_rules_out(self.engine.custom_rules())
    }

    /// 校验一条自定义规则，返回规范化后的结果（如从网址中提取域名）。
    pub fn check_custom_rule(&self, rule: CustomRuleItem) -> R<CustomRuleItem> {
        Ok(custom_out(self.engine.check_custom_rule(&custom_in(rule))?))
    }

    /// 整体替换自定义规则并立即生效。
    pub fn set_custom_rules(&self, rules: Vec<CustomRuleItem>) -> R<CustomRulesInfo> {
        Ok(custom_rules_out(
            self.engine
                .set_custom_rules(rules.into_iter().map(custom_in).collect())?,
        ))
    }

    pub fn rule_providers(&self) -> R<Vec<RuleProviderInfo>> {
        Ok(rule_providers_out(self.engine.rule_providers()?))
    }

    pub fn update_rule_provider(&self, name: String) -> R<Vec<RuleProviderInfo>> {
        Ok(rule_providers_out(self.engine.update_rule_provider(&name)?))
    }

    pub fn profiles(&self) -> Vec<ProfileInfo> {
        self.engine
            .profiles()
            .into_iter()
            .map(profile_out)
            .collect()
    }

    pub fn use_profile(&self, id: String) -> R<()> {
        Ok(self.engine.use_profile(&id)?)
    }

    /// 设置一起使用的订阅，第一个是主订阅，其余只贡献节点。已连接时立即生效。
    pub fn set_active_profiles(&self, ids: Vec<String>) -> R<()> {
        Ok(self.engine.set_active_profiles(&ids)?)
    }

    pub fn add_subscription(&self, url: String, name: Option<String>) -> R<ProfileInfo> {
        Ok(profile_out(self.engine.add_subscription(&url, name)?))
    }

    pub fn update_subscription(&self, id: String) -> R<ProfileInfo> {
        Ok(profile_out(self.engine.update_subscription(&id)?))
    }

    pub fn rename_subscription(&self, id: String, name: String) -> R<()> {
        Ok(self.engine.rename_subscription(&id, &name)?)
    }

    pub fn remove_subscription(&self, id: String) -> R<()> {
        Ok(self.engine.remove_subscription(&id)?)
    }

    pub fn verge_importable(&self) -> u32 {
        self.engine.verge_importable()
    }

    pub fn import_from_verge(&self) -> R<u32> {
        Ok(self.engine.import_from_verge()?)
    }

    /// 虚拟网卡特权助手状态。
    /// 只有 macOS 有特权助手；其他平台的接口保持一致，返回未安装 / 不支持。
    pub fn helper_state(&self) -> HelperState {
        #[cfg(target_os = "macos")]
        return match self.engine.helper_state() {
            core::helper::HelperState::NotInstalled => HelperState::NotInstalled,
            core::helper::HelperState::NeedsUpdate => HelperState::NeedsUpdate,
            core::helper::HelperState::Ready => HelperState::Ready,
        };
        #[cfg(not(target_os = "macos"))]
        HelperState::NotInstalled
    }

    /// 安装/更新特权助手，会弹出系统管理员授权框；`prompt` 是框内说明（随界面语言）。
    pub fn install_helper(&self, prompt: String) -> R<()> {
        #[cfg(target_os = "macos")]
        return Ok(self.engine.install_helper(&prompt)?);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = prompt;
            Err(core::CoreError::Unsupported.into())
        }
    }

    pub fn uninstall_helper(&self, prompt: String) -> R<()> {
        #[cfg(target_os = "macos")]
        return Ok(self.engine.uninstall_helper(&prompt)?);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = prompt;
            Err(core::CoreError::Unsupported.into())
        }
    }

    pub fn shutdown(&self) {
        self.engine.shutdown()
    }
}
