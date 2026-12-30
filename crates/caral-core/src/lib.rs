//! Caral 核心：订阅存储、mihomo 内核进程管理、控制接口客户端、系统代理。
//! 界面层（SwiftUI / WinUI）只通过 [`engine::Engine`] 使用这里的能力。

mod adstats;
pub mod ai;
mod appcatalog;
mod applog;
mod autoselect;
pub mod connections;
mod controller;
pub mod engine;
mod error;
mod geosite;
#[cfg(target_os = "macos")]
pub mod helper;
pub mod hosts;
mod legacy;
mod mihomo;
mod netmemory;
mod nodegeo;
pub mod paths;
pub mod platform;
mod region;
mod secrets;
mod slowdirect;
pub mod store;
pub mod sync;
pub mod sysproxy;
pub mod verge;
#[cfg(windows)]
mod winpipe;

pub use caral_profile::custom::{CustomKind, CustomRule, RuleIssue, Target};
pub use connections::{Conn, ConnState};
pub use engine::{AdAllow, AdApp, AdDomain, AdSettings, AdSource, AdsView, BypassInfo, HostsState, check_bypass, FakeIp, check_fake_ip_domain, CatalogItem, RegionChoice, Route, RoutingApp, RoutingView, SeenDomain, SlowSiteStatus, UnknownSource, parse_rule_lines, IpInfo, LanDevice, LanInfo, ShareInfo, ShareItem, ShareKind, ShareState, ShareTransfer, lan_addresses, AiConfig, CustomRules, Probe, Engine, Group, Node, ProxyMode, Rule, RuleProvider, Settings, GroupPolicy, SmartGroup, SmartSettings, SmartStatus, SwitchEvent, SwitchReason, TimelineSegment, SpeedNode, SpeedProgress, SpeedReport, SpeedStage, Status, Take, Traffic, TrafficPoint};
pub use error::{CoreError, Result};
pub use platform::PlatformFeatures;
pub use secrets::SecretBackend;
pub use store::ProfileMeta;
pub use verge::VergeProfile;
