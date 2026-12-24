//! 「直连很慢的网站」：把连接数据交给 `slowdirect.rs`，并把结果和用户的分流设置对上。
//! 改走代理用的是分流里「单独指定域名」（[`Engine::set_domain_route`]），这里只负责发现和忽略。

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use caral_profile::custom::{CustomKind, Target};

use super::{Engine, Inner, Route, smart};
use crate::autoselect::Flow;
use crate::connections::ConnStore;
use crate::geosite;
use crate::slowdirect::{SlowDirect, covers};

/// 列表里的一个网站。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlowSiteStatus {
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

pub(super) struct Shared {
    on: AtomicBool,
    watch: Mutex<SlowDirect>,
    geosite: PathBuf,
}

impl Shared {
    pub(super) fn load(root: &Path, run: &Path) -> Self {
        Self { on: AtomicBool::new(false), watch: Mutex::new(SlowDirect::load(root, smart::unix_now())), geosite: run.join("geosite.dat") }
    }

    fn watch(&self) -> std::sync::MutexGuard<'_, SlowDirect> {
        self.watch.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn set_on(&self, on: bool) {
        if self.on.swap(on, Ordering::Relaxed) && !on {
            self.watch().pause();
        }
    }

    /// 每次读到新的连接数据时调用。返回列表是否有变化。
    pub(super) fn observe(&self, conns: &Mutex<ConnStore>) -> bool {
        if !self.on.load(Ordering::Relaxed) {
            return false;
        }
        let live = conns.lock().unwrap_or_else(|e| e.into_inner()).live_use();
        let flows: Vec<Flow> =
            live.iter().map(|c| Flow { id: &c.id, host: &c.host, down: c.download, up: c.upload, mine: c.chain.last().is_some_and(|n| n == "DIRECT") }).collect();
        self.watch().observe(Instant::now(), smart::unix_now(), &flows, |d| geosite::belongs(&self.geosite, "CN", d))
    }
}

impl Engine {
    /// 直连很慢的网站，还没处理的在前。用户自己指定直连的不列出。
    pub(super) fn slow_sites(g: &Inner) -> Vec<SlowSiteStatus> {
        let s = &g.settings;
        if !s.smart.enabled || !s.smart.slow_direct {
            return Vec::new();
        }
        let hosts = Self::hosts_rules(g);
        let wants_direct = |d: &str| {
            let custom = s.custom_rules.iter().filter(|r| r.enabled && r.target == Target::Direct).any(|r| match r.kind {
                CustomKind::DomainSuffix => covers(&r.value, d),
                CustomKind::Domain => r.value == d,
                CustomKind::DomainKeyword => d.contains(&r.value),
                _ => false,
            });
            custom || s.routing.domains.iter().any(|x| x.route == Route::Direct && covers(&x.domain, d)) || hosts.iter().any(|r| r.split(',').nth(1) == Some(d))
        };
        let mut out: Vec<SlowSiteStatus> = g
            .slow
            .watch()
            .sites()
            .iter()
            .filter(|x| !wants_direct(&x.domain))
            .map(|x| SlowSiteStatus {
                switched: s.routing.domains.iter().any(|r| r.route != Route::Direct && covers(&r.domain, &x.domain)),
                domain: x.domain.clone(),
                direct: x.direct,
                proxied: x.proxied,
                at: x.at,
            })
            .collect();
        out.sort_by_key(|x| x.switched); // 稳定排序，同类里仍是最近的在前
        out
    }

    /// 不再提示这个网站。已经改走代理的，线路不变。
    pub fn ignore_slow_site(&self, domain: &str) {
        let g = self.lock();
        g.slow.watch().ignore(domain, smart::unix_now());
        g.auto.touch();
    }
}

#[cfg(test)]
#[path = "engine_slow_tests.rs"]
mod tests;
