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
            })
            .collect())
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
