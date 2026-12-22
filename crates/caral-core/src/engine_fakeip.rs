//! FakeIP 开关与排除域名。只在虚拟网卡模式下起作用：其他接管方式不接管系统 DNS。

use std::net::IpAddr;

use caral_profile::custom::{self, CustomKind, RuleIssue};

use super::{Engine, Take};
use crate::error::{CoreError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeIp {
    pub enabled: bool,
    /// 仍返回真实 IP 的域名（含子域名）
    pub exclude: Vec<String>,
}

/// 校验并规范化一个域名：去掉协议、路径、端口和前导 `*.` `+.`。IP 不经过域名解析，不接受。
pub fn check_fake_ip_domain(entry: &str) -> Result<String> {
    let e = entry.trim();
    let d = custom::normalize(CustomKind::DomainSuffix, e.strip_prefix("+.").unwrap_or(e)).map_err(CoreError::InvalidRule)?;
    if d.parse::<IpAddr>().is_ok() {
        return Err(CoreError::InvalidRule(RuleIssue::BadDomain));
    }
    Ok(d)
}

impl Engine {
    pub fn fake_ip(&self) -> FakeIp {
        let g = self.lock();
        FakeIp { enabled: g.settings.fake_ip, exclude: g.settings.fake_ip_exclude.clone() }
    }

    /// 保存并立即生效；没能应用到内核时恢复原设置。
    pub fn set_fake_ip(&self, enabled: bool, exclude: Vec<String>) -> Result<FakeIp> {
        let mut list: Vec<String> = Vec::new();
        for e in exclude.iter().filter(|e| !e.trim().is_empty()) {
            let d = check_fake_ip_domain(e)?;
            if !list.contains(&d) {
                list.push(d);
            }
        }
        let mut g = self.lock();
        let old = (g.settings.fake_ip, g.settings.fake_ip_exclude.clone());
        let new = FakeIp { enabled, exclude: list.clone() };
        if old == (enabled, list.clone()) {
            return Ok(new);
        }
        // 关着的时候改名单不影响运行中的配置
        let reload = (g.settings.take == Take::Tun || g.running.as_ref().is_some_and(|r| r.tun_fd.is_some())) && (enabled || old.0);
        g.settings.fake_ip = enabled;
        g.settings.fake_ip_exclude = list;
        Self::save_settings(&g)?;
        crate::applog::log(format!("FakeIP {}", if enabled { "开启" } else { "关闭" }));
        if reload {
            match Self::reload_if_running(&mut g) {
                Ok(false) => {}
                Ok(true) => {
                    drop(g);
                    self.connect()?;
                }
                Err(e) => {
                    (g.settings.fake_ip, g.settings.fake_ip_exclude) = old;
                    Self::save_settings(&g)?;
                    return Err(e);
                }
            }
        }
        Ok(new)
    }
}
