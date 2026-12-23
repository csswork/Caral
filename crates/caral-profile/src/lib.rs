//! Caral 订阅处理：把机场订阅（Clash YAML 或 URI 列表）解析成统一的 [`Profile`]，
//! 校验引用关系，再按白名单生成交给 mihomo 内核运行的配置。
//!
//! 安全原则：订阅内容视为不可信输入。订阅只能提供节点、分组、规则、DNS 等"路由数据"，
//! 端口、控制接口、TUN、监听器等"本机行为"一律由 Caral 决定。

pub mod ads;
pub mod custom;
mod error;
mod fakeip;
#[cfg(feature = "fetch")]
pub mod fetch;
mod parse;
pub mod routing;
pub mod rule;
pub mod sanitize;
mod uri;
pub mod userinfo;
pub mod validate;

pub use error::{Error, Result};
pub use parse::{Profile, ProfileSummary, SourceFormat, parse};
