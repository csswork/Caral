//! 拦截广告：开关、强度、按应用与域名的例外、暂停、名单下载与更新、今天的统计。
//!
//! 名单有三份，和订阅无关：内核自带分类库里的广告分类（随包）、秋风广告规则（针对手机应用）、
//! anti-AD（条数最多，只在「加强」时使用）。后两份在运行时下载到内核工作目录，不随包分发。
//! 只在智能分流（规则）模式下起作用；全局与直连模式不走规则。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use caral_profile::ads::{self, ADS_GROUP, AdsPlan, Skip};
use caral_profile::custom::{self, CustomKind, RuleIssue};
use serde::{Deserialize, Serialize};

use super::{Engine, Inner};
use crate::adstats;
use crate::connections::Conn;
use crate::controller::Controller;
use crate::error::{CoreError, Result};
use crate::paths::write_private;
use crate::store::now;

const GEOSITE_ADS: &str = "CATEGORY-ADS-ALL";
/// 名单的下载记录（数据目录下）
const META_FILE: &str = "ads.json";
/// 多久检查一次更新（秒）
const REFRESH_SECS: i64 = 86_400;
/// 下载失败后多久再试（秒）；一次都没下载成功过时重试得勤一些
const RETRY_SECS: i64 = 1800;
const FIRST_RETRY_SECS: i64 = 300;
/// 名单体积上限，anti-AD 约 2.8 MB
const MAX_LIST: usize = 16 * 1024 * 1024;
/// 开启时等名单下载的上限：下不下来也先开启，稍后在后台重试
const ENABLE_WAIT: Duration = Duration::from_secs(25);

struct List {
    id: &'static str,
    provider: &'static str,
    /// 只在「加强」时使用
    strong: bool,
    /// 少于这个条数说明下载到的不是名单（登录页、错误页等）
    min: usize,
    urls: &'static [&'static str],
}

const LISTS: &[List] = &[
    List {
        id: "awavenue",
        provider: "__caral_ads_awavenue",
        strong: false,
        min: 200,
        urls: &[
            "https://cdn.jsdelivr.net/gh/TG-Twilight/AWAvenue-Ads-Rule@main/Filters/AWAvenue-Ads-Rule-Clash.yaml",
            "https://raw.githubusercontent.com/TG-Twilight/AWAvenue-Ads-Rule/main/Filters/AWAvenue-Ads-Rule-Clash.yaml",
        ],
    },
    List {
        id: "anti-ad",
        provider: "__caral_ads_antiad",
        strong: true,
        min: 20_000,
        urls: &["https://anti-ad.net/clash.yaml", "https://cdn.jsdelivr.net/gh/privacy-protection-tools/anti-AD@master/anti-ad-clash.yaml"],
    },
];

/// 保存在设置里的部分。各设备各自管理，不参与局域网同步。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdSettings {
    pub enabled: bool,
    /// 「加强」：再加上 anti-AD
    pub strong: bool,
    /// 不拦截的应用（包名 / 程序名）
    pub apps_off: Vec<String>,
    pub allow: Vec<AdAllow>,
}

/// 放行的域名（含子域名）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdAllow {
    pub domain: String,
    /// 只在这个应用里放行；空 = 所有应用
    #[serde(default)]
    pub app: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdDomain {
    pub domain: String,
    pub count: u32,
    /// 广告平台的名字；不认识时为空
    pub platform: String,
    pub allowed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdApp {
    /// 包名 / 程序名；空 = 系统没说明来自哪个应用
    pub app: String,
    pub count: u32,
    pub last: i64,
    pub off: bool,
    pub domains: Vec<AdDomain>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdSource {
    /// `builtin`、`awavenue`、`anti-ad`
    pub id: String,
    /// 条数；0 = 还没下载
    pub count: u32,
    /// 上次确认是最新的时间；随包的名单为 None
    pub checked_at: Option<i64>,
    pub in_use: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdsView {
    pub enabled: bool,
    pub strong: bool,
    /// 暂停还剩多少秒；0 = 没有暂停
    pub paused_secs: u32,
    pub today: u32,
    /// 今天拦截过的应用，次数多的在前
    pub apps: Vec<AdApp>,
    pub apps_off: Vec<String>,
    pub allow: Vec<AdAllow>,
    pub sources: Vec<AdSource>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Meta {
    count: u32,
    etag: String,
    checked_at: i64,
    /// 上次尝试下载的时间（含失败）
    tried_at: i64,
}

/// 与后台线程共用的状态。
pub(super) struct Shared {
    /// 名单所在目录（内核工作目录里，内核只读得到这里的文件）
    dir: PathBuf,
    meta_path: PathBuf,
    meta: Mutex<HashMap<String, Meta>>,
    pause_until: Mutex<Option<i64>>,
    /// 正在使用的设置（是否开启, 是否加强）
    wanted: Mutex<(bool, bool)>,
    /// 同一时间只下载一次
    downloading: Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    pub(super) fn load(root: &Path, run: &Path, s: &AdSettings) -> Self {
        let meta_path = root.join(META_FILE);
        let meta = std::fs::read(&meta_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { dir: run.join("ads"), meta_path, meta: Mutex::new(meta), pause_until: Mutex::default(), wanted: Mutex::new((s.enabled, s.strong)), downloading: Mutex::default() }
    }

    fn file(&self, l: &List) -> PathBuf {
        self.dir.join(format!("{}.txt", l.id))
    }

    fn meta_of(&self, l: &List) -> Meta {
        let m = lock(&self.meta).get(l.id).cloned().unwrap_or_default();
        // 文件被清掉时当作没下载过
        if m.count > 0 && !self.file(l).is_file() { Meta::default() } else { m }
    }

    fn save_meta(&self, l: &List, m: Meta) {
        let mut all = lock(&self.meta);
        all.insert(l.id.to_owned(), m);
        if let Ok(b) = serde_json::to_vec(&*all) {
            let _ = write_private(&self.meta_path, &b);
        }
    }

    /// 还没下载的名单先放一个占位文件，内核才能把它列进配置。
    fn ensure_file(&self, l: &List) -> std::io::Result<()> {
        let f = self.file(l);
        if !f.is_file() {
            std::fs::create_dir_all(&self.dir)?;
            write_private(&f, ads::render_list(&[]).as_bytes())?;
        }
        Ok(())
    }

    fn paused_secs(&self) -> u32 {
        lock(&self.pause_until).map_or(0, |t| (t - now()).clamp(0, i64::from(u32::MAX)) as u32)
    }

    fn due(&self) -> Vec<&'static List> {
        let (on, strong) = *lock(&self.wanted);
        let t = now();
        needed(on, strong)
            .filter(|l| {
                let m = self.meta_of(l);
                if m.count == 0 { t - m.tried_at >= FIRST_RETRY_SECS } else { t - m.checked_at >= REFRESH_SECS && t - m.tried_at >= RETRY_SECS }
            })
            .collect()
    }

    /// 下载这些名单，返回内容有变化的。`proxy`：已连接时本地代理的地址，直连失败后再试。
    async fn download(&self, lists: Vec<&'static List>, proxy: Option<String>) -> Vec<&'static List> {
        let mut changed = Vec::new();
        let mut jobs = tokio::task::JoinSet::new();
        for l in lists {
            let mut m = self.meta_of(l);
            m.tried_at = now();
            self.save_meta(l, m.clone());
            let proxy = proxy.clone();
            jobs.spawn(async move { (l, fetch_list(l, &m.etag, proxy.as_deref()).await) });
        }
        while let Some(Ok((l, r))) = jobs.join_next().await {
            let mut m = self.meta_of(l);
            (m.tried_at, m.checked_at) = (now(), now());
            match r {
                Ok(None) => self.save_meta(l, m),
                Ok(Some((domains, etag))) => {
                    let body = ads::render_list(&domains);
                    let f = self.file(l);
                    let same = std::fs::read(&f).is_ok_and(|old| old == body.as_bytes());
                    if !same && std::fs::create_dir_all(&self.dir).and_then(|()| write_private(&f, body.as_bytes())).is_err() {
                        continue;
                    }
                    (m.count, m.etag) = (domains.len() as u32, etag);
                    self.save_meta(l, m);
                    if !same {
                        changed.push(l);
                    }
                }
                Err(e) => crate::applog::log(format!("广告名单 {} 下载失败：{e}", l.id)),
            }
        }
        changed
    }
}

fn needed(on: bool, strong: bool) -> impl Iterator<Item = &'static List> {
    LISTS.iter().filter(move |l| on && (strong || !l.strong))
}

/// 依次尝试各个地址，先直连再走代理。Ok(None) = 没有变化。
async fn fetch_list(l: &List, etag: &str, proxy: Option<&str>) -> std::result::Result<Option<(Vec<String>, String)>, String> {
    let mut last = String::new();
    for url in l.urls {
        for via in std::iter::once(None).chain(proxy.map(Some)) {
            match get(url, etag, via).await {
                Ok(None) => return Ok(None),
                Ok(Some((text, tag))) => {
                    let domains = ads::parse_list(&text);
                    if domains.len() >= l.min {
                        return Ok(Some((domains, tag)));
                    }
                    last = format!("内容不对（只有 {} 条）", domains.len());
                }
                Err(e) => last = e,
            }
        }
    }
    Err(last)
}

async fn get(url: &str, etag: &str, proxy: Option<&str>) -> std::result::Result<Option<(String, String)>, String> {
    let err = |e: reqwest::Error| e.without_url().to_string();
    let b = caral_profile::fetch::client_builder().https_only(true).connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(40));
    let b = match proxy {
        Some(p) => b.proxy(reqwest::Proxy::all(p).map_err(err)?),
        None => b.no_proxy(),
    };
    let mut req = b.build().map_err(err)?.get(url);
    if !etag.is_empty() {
        req = req.header("If-None-Match", etag);
    }
    let mut resp = req.send().await.map_err(err)?;
    if resp.status().as_u16() == 304 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let tag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(err)? {
        if body.len() + chunk.len() > MAX_LIST {
            return Err("文件太大".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Some((String::from_utf8_lossy(&body).into_owned(), tag)))
}

/// 是不是被广告拦截规则拒绝的连接。
pub(crate) fn is_blocked(c: &Conn) -> bool {
    c.chain.first().is_some_and(|g| g == ADS_GROUP)
}

/// 连接记录里把内部的规则写法换成 `ADS`，界面据此显示「拦截广告」。
pub(super) fn relabel(c: &mut Conn) {
    if is_blocked(c) {
        c.rule = "ADS".into();
        c.rule_payload.clear();
    }
}

fn check_app(app: &str) -> Result<()> {
    if ads::is_safe_app(app) { Ok(()) } else { Err(CoreError::InvalidRule(RuleIssue::Empty)) }
}

impl Engine {
    /// 写进运行配置的内容。`helper`：内核由特权助手运行；`routed`：配置里有按应用分流的规则。
    pub(super) fn ads_plan(g: &Inner, helper: bool, routed: bool) -> Option<AdsPlan> {
        let s = &g.settings.ads;
        if !s.enabled {
            return None;
        }
        let geosite = Self::geo_index(g).and_then(|x| x.get(GEOSITE_ADS).map(|c| c.name.clone()));
        // 特权助手以 root 运行内核，读不到用户目录里的名单，只用分类库
        let lists = needed(!helper, s.strong)
            .filter(|l| g.ads.ensure_file(l).is_ok())
            .map(|l| (l.provider.to_owned(), format!("./ads/{}.txt", l.id)))
            .collect();
        let skip = s
            .apps_off
            .iter()
            .map(|a| Skip::App(a.clone()))
            .chain(s.allow.iter().map(|a| if a.app.is_empty() { Skip::Domain(a.domain.clone()) } else { Skip::DomainIn(a.domain.clone(), a.app.clone()) }))
            .collect();
        Some(AdsPlan { geosite, lists, skip, after: if routed { g.settings.routing.domains.len() } else { 0 } })
    }

    /// 内核启动或重载后，按是否暂停选择拦截分组。内核会记住上次的选择，所以每次都要明确选一次。
    pub(super) fn apply_ads(g: &Inner, ctl: &Controller) {
        if g.settings.ads.enabled {
            let _ = ctl.select(ADS_GROUP, if g.ads.paused_secs() > 0 { "PASS" } else { "REJECT" });
        }
    }

    pub fn ads(&self, lang: &str) -> AdsView {
        let zh = lang.starts_with("zh");
        let g = self.lock();
        let s = g.settings.ads.clone();
        let shared = g.ads.clone();
        let builtin = Self::geo_index(&g).and_then(|x| x.get(GEOSITE_ADS).map(|c| c.size)).unwrap_or(0);
        drop(g);
        let (today, hits) = lock(&self.conns).ads_today();
        let mut apps: Vec<AdApp> = hits
            .into_iter()
            .map(|(app, domains)| {
                let mut list: Vec<AdDomain> = domains
                    .iter()
                    .map(|(d, h)| AdDomain {
                        domain: d.clone(),
                        count: h.count,
                        platform: adstats::platform(d, zh).to_owned(),
                        allowed: s.allow.iter().any(|a| (a.app.is_empty() || a.app == app) && adstats::under(d, &a.domain)),
                    })
                    .collect();
                list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.domain.cmp(&b.domain)));
                AdApp { count: domains.values().map(|h| h.count).sum(), last: domains.values().map(|h| h.last).max().unwrap_or(0), off: s.apps_off.contains(&app), domains: list, app }
            })
            .collect();
        // 不清楚来源的放在最后
        apps.sort_by(|a, b| a.app.is_empty().cmp(&b.app.is_empty()).then(b.count.cmp(&a.count)).then_with(|| a.app.cmp(&b.app)));
        let mut sources = vec![AdSource { id: "builtin".into(), count: builtin, checked_at: None, in_use: s.enabled }];
        sources.extend(LISTS.iter().map(|l| {
            let m = shared.meta_of(l);
            AdSource { id: l.id.into(), count: m.count, checked_at: (m.checked_at > 0).then_some(m.checked_at), in_use: s.enabled && (s.strong || !l.strong) }
        }));
        AdsView { enabled: s.enabled, strong: s.strong, paused_secs: if s.enabled { shared.paused_secs() } else { 0 }, today, apps, apps_off: s.apps_off, allow: s.allow, sources }
    }

    /// 开关与强度。要用的名单还没下载时先下载，下载不到也会开启，之后在后台重试。
    pub fn set_ads(&self, enabled: bool, strong: bool) -> Result<()> {
        let (shared, proxy) = {
            let g = self.lock();
            (g.ads.clone(), g.running.as_ref().map(|_| format!("http://127.0.0.1:{}", g.settings.mixed_port)))
        };
        let missing: Vec<_> = needed(enabled, strong).filter(|l| shared.meta_of(l).count == 0).collect();
        if !missing.is_empty() {
            let _one = lock(&shared.downloading);
            let _ = self.rt.block_on(async { tokio::time::timeout(ENABLE_WAIT, shared.download(missing, proxy)).await });
        }
        // 重新开启就是要立即生效，不沿用之前的暂停
        *lock(&shared.pause_until) = None;
        self.change_ads(|s| {
            (s.enabled, s.strong) = (enabled, strong);
            Ok(())
        })
    }

    /// 是否拦截某个应用的广告。
    pub fn set_ads_app(&self, app: &str, block: bool) -> Result<()> {
        check_app(app)?;
        self.change_ads(|s| {
            s.apps_off.retain(|a| a != app);
            if !block {
                s.apps_off.push(app.to_owned());
            }
            Ok(())
        })
    }

    /// 放行 / 恢复拦截一个域名（含子域名）。`app` 为空时对所有应用。
    pub fn set_ads_allow(&self, domain: &str, app: &str, allow: bool) -> Result<()> {
        let domain = custom::normalize(CustomKind::DomainSuffix, domain).map_err(CoreError::InvalidRule)?;
        if !app.is_empty() {
            check_app(app)?;
        }
        self.change_ads(|s| {
            s.allow.retain(|a| a.domain != domain || a.app != app);
            if allow {
                s.allow.push(AdAllow { domain, app: app.to_owned() });
            }
            Ok(())
        })
    }

    /// 暂停一段时间，对所有应用；0 = 立即恢复。不重启内核，现有连接不中断。
    pub fn pause_ads(&self, secs: u32) -> Result<()> {
        let g = self.lock();
        let r = g.running.as_ref().ok_or(CoreError::NotRunning)?;
        *lock(&g.ads.pause_until) = (secs > 0).then(|| now() + i64::from(secs));
        r.core.controller().select(ADS_GROUP, if secs > 0 { "PASS" } else { "REJECT" })
    }

    /// 立即检查名单更新。
    pub fn update_ads_lists(&self) -> Result<()> {
        let (shared, ctl, proxy, s) = {
            let g = self.lock();
            let ctl = g.running.as_ref().map(|r| r.core.controller().clone());
            (g.ads.clone(), ctl, g.running.as_ref().map(|_| format!("http://127.0.0.1:{}", g.settings.mixed_port)), g.settings.ads.clone())
        };
        let lists: Vec<_> = needed(s.enabled, s.strong).collect();
        let started = now();
        let _one = lock(&shared.downloading);
        let changed = self.rt.block_on(shared.download(lists.clone(), proxy));
        if let Some(c) = &ctl {
            for l in changed {
                c.update_rule_provider(l.provider)?;
            }
        }
        match lists.iter().find(|l| shared.meta_of(l).checked_at < started) {
            Some(l) => Err(CoreError::AdList(l.id.into())),
            None => Ok(()),
        }
    }

    /// 修改并立即生效；没能应用到内核时恢复原设置。
    fn change_ads(&self, f: impl FnOnce(&mut AdSettings) -> Result<()>) -> Result<()> {
        let mut g = self.lock();
        let old = g.settings.ads.clone();
        let mut new = old.clone();
        f(&mut new)?;
        if new == old {
            return Ok(());
        }
        let reload = old.enabled || new.enabled;
        if old.enabled != new.enabled || old.strong != new.strong {
            crate::applog::log(format!("拦截广告：{}", if !new.enabled { "关闭" } else if new.strong { "加强" } else { "标准" }));
        }
        *lock(&g.ads.wanted) = (new.enabled, new.strong);
        g.settings.ads = new;
        Self::save_settings(&g)?;
        if !reload {
            return Ok(());
        }
        match Self::reload_if_running(&mut g) {
            Ok(false) => Ok(()),
            Ok(true) => {
                drop(g);
                self.connect()
            }
            Err(e) => {
                *lock(&g.ads.wanted) = (old.enabled, old.strong);
                g.settings.ads = old;
                Self::save_settings(&g)?;
                Err(e)
            }
        }
    }

    /// 连接期间：暂停到时间后恢复拦截，并每天检查一次名单更新。名单有变化时让内核重读文件，不用重启。
    pub(super) fn spawn_ads(shared: Arc<Shared>, ctl: Controller, port: u16, stop: Arc<AtomicBool>) {
        std::thread::Builder::new()
            .name("caral-ads".into())
            .spawn(move || {
                let mut tick = 0u32;
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_secs(1));
                    {
                        let mut p = lock(&shared.pause_until);
                        if p.is_some_and(|t| t <= now()) && ctl.select(ADS_GROUP, "REJECT").is_ok() {
                            *p = None;
                        }
                    }
                    tick += 1;
                    // 刚连接时先等网络稳定
                    if tick % 60 != 20 {
                        continue;
                    }
                    let due = shared.due();
                    if due.is_empty() {
                        continue;
                    }
                    // 界面正在下载时跳过这一轮
                    let Ok(_one) = shared.downloading.try_lock() else { continue };
                    let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { continue };
                    for l in rt.block_on(shared.download(due, Some(format!("http://127.0.0.1:{port}")))) {
                        let _ = ctl.update_rule_provider(l.provider);
                    }
                }
            })
            .expect("创建广告名单线程失败");
    }
}

#[cfg(test)]
#[path = "engine_ads_tests.rs"]
mod tests;
