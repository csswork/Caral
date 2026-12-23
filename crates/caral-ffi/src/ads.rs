//! 「拦截广告」的接口：开关、强度、按应用与域名的例外、暂停、名单与今天的统计。

use caral_core as core;

use crate::{CaralEngine, R};

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AdDomainInfo {
    pub domain: String,
    pub count: u32,
    /// 广告平台的名字；不认识时为空
    pub platform: String,
    pub allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AdAppInfo {
    /// 包名 / 程序名；空 = 系统没说明来自哪个应用
    pub app: String,
    pub count: u32,
    /// 最近一次拦截，Unix 秒
    pub last: i64,
    /// 用户设为不拦截
    pub off: bool,
    pub domains: Vec<AdDomainInfo>,
}

/// 放行的域名（含子域名）。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AdAllowInfo {
    pub domain: String,
    /// 只在这个应用里放行；空 = 所有应用
    pub app: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AdSourceInfo {
    /// `builtin`、`awavenue`、`anti-ad`
    pub id: String,
    /// 条数；0 = 还没下载
    pub count: u32,
    /// 上次确认是最新的时间；随包的名单为 nil
    pub checked_at: Option<i64>,
    pub in_use: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AdsInfo {
    pub enabled: bool,
    pub strong: bool,
    /// 暂停还剩多少秒；0 = 没有暂停
    pub paused_secs: u32,
    pub today: u32,
    /// 今天拦截过的应用，次数多的在前，不清楚来源的在最后
    pub apps: Vec<AdAppInfo>,
    pub apps_off: Vec<String>,
    pub allow: Vec<AdAllowInfo>,
    pub sources: Vec<AdSourceInfo>,
}

#[uniffi::export]
impl CaralEngine {
    pub fn ads(&self, lang: String) -> AdsInfo {
        let v: core::AdsView = self.engine.ads(&lang);
        AdsInfo {
            enabled: v.enabled,
            strong: v.strong,
            paused_secs: v.paused_secs,
            today: v.today,
            apps: v
                .apps
                .into_iter()
                .map(|a| AdAppInfo {
                    app: a.app,
                    count: a.count,
                    last: a.last,
                    off: a.off,
                    domains: a.domains.into_iter().map(|d| AdDomainInfo { domain: d.domain, count: d.count, platform: d.platform, allowed: d.allowed }).collect(),
                })
                .collect(),
            apps_off: v.apps_off,
            allow: v.allow.into_iter().map(|a| AdAllowInfo { domain: a.domain, app: a.app }).collect(),
            sources: v.sources.into_iter().map(|s| AdSourceInfo { id: s.id, count: s.count, checked_at: s.checked_at, in_use: s.in_use }).collect(),
        }
    }

    /// 开关与强度，立即生效。要用的名单还没下载时会先下载（最多等 25 秒，下载不到也会开启）。
    pub fn set_ads(&self, enabled: bool, strong: bool) -> R<()> {
        Ok(self.engine.set_ads(enabled, strong)?)
    }

    /// 是否拦截某个应用的广告。
    pub fn set_ads_app(&self, app: String, block: bool) -> R<()> {
        Ok(self.engine.set_ads_app(&app, block)?)
    }

    /// 放行 / 恢复拦截一个域名（含子域名）；`app` 为空时对所有应用。
    pub fn set_ads_allow(&self, domain: String, app: String, allow: bool) -> R<()> {
        Ok(self.engine.set_ads_allow(&domain, &app, allow)?)
    }

    /// 对所有应用暂停一段时间；0 = 立即恢复。需要已连接，不会中断连接。
    pub fn pause_ads(&self, secs: u32) -> R<()> {
        Ok(self.engine.pause_ads(secs)?)
    }

    /// 立即检查名单更新。
    pub fn update_ads_lists(&self) -> R<()> {
        Ok(self.engine.update_ads_lists()?)
    }
}
