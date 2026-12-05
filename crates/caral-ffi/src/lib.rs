//! 给原生界面（SwiftUI，之后 WinUI）用的 FFI 层。只做类型转换，逻辑都在 caral-core。
//! 所有方法同步阻塞，界面需在后台线程调用。

use std::sync::Arc;

use caral_core as core;

uniffi::setup_scaffolding!();

/// 界面按 `code` 显示当前语言的文案，`detail` 是文案里的可变部分，`message` 为中文兜底。
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CaralError {
    #[error("{message}")]
    Failed {
        code: String,
        detail: String,
        message: String,
    },
}

impl From<core::CoreError> for CaralError {
    fn from(e: core::CoreError) -> Self {
        CaralError::Failed {
            code: e.code().to_owned(),
            detail: e.detail(),
            message: e.to_string(),
        }
    }
}

type R<T> = Result<T, CaralError>;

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

#[derive(Debug, Clone, uniffi::Record)]
pub struct CoreStatus {
    pub connected: bool,
    pub mode: ProxyMode,
    pub take_over: TakeOver,
    pub uptime_secs: u64,
    pub mixed_port: u16,
    pub profile_id: Option<String>,
    pub core_version: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct TrafficInfo {
    pub up: u64,
    pub down: u64,
    pub total_up: u64,
    pub total_down: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProxyNode {
    pub name: String,
    pub kind: String,
    /// nil = 未测速；0 = 超时
    pub delay_ms: Option<u32>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProxyGroup {
    pub name: String,
    pub kind: String,
    pub selectable: bool,
    pub now: String,
    pub nodes: Vec<ProxyNode>,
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
                })
                .collect(),
        })
        .collect()
}

#[derive(uniffi::Object)]
pub struct CaralEngine {
    engine: core::Engine,
}

#[uniffi::export]
impl CaralEngine {
    /// `data_dir`：nil 用默认位置；`resources_dir`：App 包内 Resources 目录（含 mihomo 与 geo 数据）。
    #[uniffi::constructor]
    pub fn new(data_dir: Option<String>, resources_dir: Option<String>) -> R<Arc<Self>> {
        let engine = core::Engine::new(data_dir.map(Into::into), resources_dir.map(Into::into))?;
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
        }
    }

    pub fn connect(&self) -> R<()> {
        Ok(self.engine.connect()?)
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
    pub fn helper_state(&self) -> HelperState {
        match self.engine.helper_state() {
            core::helper::HelperState::NotInstalled => HelperState::NotInstalled,
            core::helper::HelperState::NeedsUpdate => HelperState::NeedsUpdate,
            core::helper::HelperState::Ready => HelperState::Ready,
        }
    }

    /// 安装/更新特权助手，会弹出系统管理员授权框；`prompt` 是框内说明（随界面语言）。
    pub fn install_helper(&self, prompt: String) -> R<()> {
        Ok(self.engine.install_helper(&prompt)?)
    }

    pub fn uninstall_helper(&self, prompt: String) -> R<()> {
        Ok(self.engine.uninstall_helper(&prompt)?)
    }

    pub fn shutdown(&self) {
        self.engine.shutdown()
    }
}
