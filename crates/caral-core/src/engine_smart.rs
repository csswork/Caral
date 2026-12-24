//! 智能选路：开关，以及手动触发的「找最快节点」。
//!
//! 找最快节点分两步：先逐个测延迟筛出少量候选，再依次经这些节点实际下载，比较速度。
//! 下载流量靠配置里的测速通道（隐藏分组 + 一条域名规则，见 `sanitize::SpeedRoute`）走指定节点，
//! 不影响其他流量。只给出结果，是否切换由用户决定。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use caral_profile::Profile;
use caral_profile::custom::{self, CustomKind, CustomRule, Target};
use caral_profile::sanitize::{is_anytls, multi_group_name};

use super::{Engine, Inner, MultiRoute, ProxyMode, Settings, SpeedRoute, speed_group_name};
use crate::controller::Controller;
use crate::error::{CoreError, Result};
use crate::paths::write_private;
use crate::region::Regions;

const DEFAULT_SPEED_URL: &str = "https://speed.cloudflare.com/__down?bytes=4194304";
/// 找最快节点时每次下载多少、最多多久。加上复核最多下载 7 次，总共不超过 40 MB
const TEST_BYTES: u64 = 5_700_000;
const TEST_TIME: Duration = Duration::from_secs(3);
/// 自动选路对比时每次下载多少、最多多久。再少就分不清节点是到了上限，还是仍在提速
const SAMPLE_BYTES: u64 = 4_000_000;
const SAMPLE_TIME: Duration = Duration::from_millis(3500);
/// 建立连接到收到响应头的上限
const HEAD_TIMEOUT: Duration = Duration::from_secs(6);
/// 速度至少按结束前这么久来算：数据是一批一批到的，看得太短会忽高忽低
const TAIL: f64 = 0.3;
/// 测延迟的并发数。同时测全部节点会互相抢带宽，结果偏高
const SCREEN_WORKERS: usize = 8;
const SCREEN_TIMEOUT_MS: u32 = 5000;
/// 除当前节点外，下载测速的候选数
const FINALISTS: usize = 4;
const HISTORY_FILE: &str = "speed-tests.json";
const MAX_HISTORY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartSettings {
    /// 总开关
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
    /// 多节点并行：`parallel_sites` 的连接轮流分给几个节点
    pub parallel: bool,
    /// 使用多节点并行的网站域名（含子域名）
    pub parallel_sites: Vec<String>,
    /// 下载测速地址
    pub speed_url: String,
}

impl Default for SmartSettings {
    fn default() -> Self {
        Self { enabled: false, auto_best: true, failover: true, remember: true, keep_idle: true, slow_direct: true, parallel: false, parallel_sites: Vec::new(), speed_url: DEFAULT_SPEED_URL.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedNode {
    pub name: String,
    /// 测速时正在使用的节点
    pub current: bool,
    pub delay_ms: Option<u32>,
    /// 下载速度，字节/秒；失败时为空
    pub speed: Option<u64>,
    /// 下完时还在提速，没有测到上限：`speed` 只是下限。是当前节点时，说明不用换
    #[serde(default)]
    pub at_least: bool,
}

/// 一次「找最快节点」的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedReport {
    pub profile_id: String,
    /// 实际要切换的分组（选中的是另一个分组时，为引用链末端的那个）
    pub group: String,
    /// 测速时指定的地区范围，取值见 [`Engine::find_fastest`]
    #[serde(default)]
    pub region: String,
    pub tested_at: i64,
    /// 在哪个网络里测的（哈希）
    #[serde(default)]
    pub network: String,
    /// 参与延迟初筛的节点数
    pub screened: u32,
    /// 实测下载的节点，按速度从快到慢，失败的在最后
    pub nodes: Vec<SpeedNode>,
    /// 共下载的字节数
    pub bytes: u64,
    /// 有节点两次的速度相差一倍以上：网络波动大，结果仅供参考
    #[serde(default)]
    pub unstable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeedStage {
    #[default]
    Idle,
    /// 测延迟
    Screening,
    /// 下载测速
    Downloading,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpeedProgress {
    pub stage: SpeedStage,
    pub done: u32,
    pub total: u32,
    /// 正在下载测速的节点
    pub node: String,
}

pub(super) struct Runtime {
    busy: AtomicBool,
    cancel: AtomicBool,
    progress: Mutex<SpeedProgress>,
    /// 最新的在前
    reports: Mutex<Vec<SpeedReport>>,
    path: PathBuf,
}

impl Runtime {
    pub(super) fn load(root: &Path) -> Self {
        let path = root.join(HISTORY_FILE);
        let reports = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { busy: AtomicBool::new(false), cancel: AtomicBool::new(false), progress: Mutex::default(), reports: Mutex::new(reports), path }
    }

    /// 24 小时内在这个网络里实测过的下载速度（节点 → 字节/秒、是否只是下限），同一节点取最近一次。
    pub(super) fn recent_speeds(&self, profile: &str, network: &str) -> std::collections::HashMap<String, (u64, bool)> {
        let since = unix_now() - 86_400;
        let reports = self.reports.lock().unwrap_or_else(|e| e.into_inner());
        let recent = reports.iter().rev().filter(|r| r.profile_id == profile && r.network == network && r.tested_at > since);
        recent.flat_map(|r| &r.nodes).map(|n| (n.name.clone(), (n.speed.unwrap_or(0), n.at_least))).collect()
    }

    fn set_progress(&self, p: SpeedProgress) {
        *self.progress.lock().unwrap_or_else(|e| e.into_inner()) = p;
    }
}

/// 测速期间占用运行状态，结束（含出错）时复位。
struct Busy<'a>(&'a Runtime);

impl<'a> Busy<'a> {
    fn acquire(r: &'a Runtime) -> Result<Self> {
        if r.busy.swap(true, Ordering::SeqCst) {
            return Err(CoreError::SmartBusy);
        }
        r.cancel.store(false, Ordering::SeqCst);
        Ok(Self(r))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set_progress(SpeedProgress::default());
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

/// 测速期间隐藏分组会指向各个候选，结束（含出错、取消）时指回主分组。
struct RestoreRoute<'a> {
    ctl: &'a Controller,
    route: &'a SpeedRoute,
}

impl Drop for RestoreRoute<'_> {
    fn drop(&mut self) {
        let _ = self.ctl.select(&self.route.group, &self.route.main);
    }
}

/// 「保留连接」开着时，AnyTLS 节点的空闲连接保留多久（秒）；None 表示用内核的默认值。
/// 安卓上短一些：那里的内核不发保活包，移动网络过几分钟就会丢掉没有动静的连接。
pub(super) fn idle_secs(s: &Settings, android: bool) -> Option<u32> {
    (s.smart.enabled && s.smart.keep_idle).then_some(if android { 120 } else { 300 })
}

/// 订阅里的 AnyTLS 节点。
pub(super) fn anytls_nodes(p: &Profile) -> HashSet<String> {
    p.seq("proxies").iter().filter(|v| is_anytls(v)).filter_map(|v| v["name"].as_str().map(str::to_owned)).collect()
}

pub(super) fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// 自动选路在怀疑变慢时用的小流量测速：占用测速通道，结束时还原。
pub(super) struct SpeedSource<'a> {
    _restore: RestoreRoute<'a>,
    _busy: Busy<'a>,
    rt: tokio::runtime::Runtime,
    port: u16,
    url: &'a str,
}

impl<'a> SpeedSource<'a> {
    /// 用户正在手动测速时返回错误。
    pub(super) fn open(r: &'a Runtime, ctl: &'a Controller, route: &'a SpeedRoute, port: u16, url: &'a str) -> Result<Self> {
        let busy = Busy::acquire(r)?;
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        Ok(Self { _restore: RestoreRoute { ctl, route }, _busy: busy, rt, port, url })
    }

    /// 经 `node` 下载一小段（最多 4 MB、3.5 秒），返回接近结束时的速度。
    pub(super) fn sample(&self, node: &str, stop: &AtomicBool) -> Option<Measured> {
        self._restore.ctl.select(&self._restore.route.group, node).ok()?;
        let d = measure(&self.rt, self.port, self.url, SAMPLE_BYTES, SAMPLE_TIME, stop);
        tail_speed(&d.samples, d.finished)
    }
}

/// 测速地址的域名。只接受 https 与域名（规则按域名匹配）。
fn speed_host(url: &str) -> Option<String> {
    let u = reqwest::Url::parse(url.trim()).ok()?;
    let host = u.host_str()?;
    let is_ip = host.starts_with('[') || host.parse::<std::net::IpAddr>().is_ok();
    (u.scheme() == "https" && !is_ip && host.contains('.')).then(|| host.to_owned())
}

/// 校验并规范化网站域名（可以直接粘贴网址），去掉重复的。
fn parallel_sites(raw: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for s in raw.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let host = crate::connections::parse_target(s).map_or_else(|| s.to_owned(), |(h, _)| h);
        let rule = CustomRule { kind: CustomKind::DomainSuffix, value: host, target: Target::Proxy, enabled: true };
        let site = custom::check(&rule).map_err(CoreError::InvalidRule)?.value;
        if !out.contains(&site) {
            out.push(site);
        }
    }
    Ok(out)
}

/// 「剩余流量」「到期时间」等订阅用来展示信息的假节点。
pub(super) fn is_info_entry(name: &str) -> bool {
    const WORDS: &[&str] = &["剩余", "到期", "过期时间", "官网", "套餐", "重置", "流量：", "流量:", "expire", "traffic:"];
    let lower = name.to_lowercase();
    WORDS.iter().any(|w| lower.contains(w))
}

/// 内核 `/proxies` 里的 `n` 是不是真正的代理节点（不是分组、直连、拒绝等）。
pub(super) fn is_node(all: &Value, n: &str) -> bool {
    all[n]["all"].is_null()
        && !matches!(all[n]["type"].as_str(), None | Some("Direct" | "Reject" | "RejectDrop" | "Compatible" | "Pass" | "Dns"))
}

/// 真正的代理节点，且不是订阅的信息条目。
pub(super) fn is_real_node(all: &Value, n: &str) -> bool {
    is_node(all, n) && !is_info_entry(n)
}

/// 分组成员所属的地区，供界面按国家归类；分组、直连、订阅的信息条目不归类，返回空字符串。
pub(super) fn member_region(all: &Value, n: &str, regions: &Regions) -> String {
    if is_real_node(all, n) { regions.code(n) } else { String::new() }
}

/// 同 [`member_region`]，用于未连接时：`kind` 为订阅里写的节点类型，不是节点时为 None。
pub(super) fn profile_region(n: &str, kind: Option<&str>, regions: &Regions) -> String {
    let real = kind.is_some_and(|k| !matches!(k, "direct" | "reject" | "dns"));
    if real && !is_info_entry(n) { regions.code(n) } else { String::new() }
}

#[derive(Debug, PartialEq)]
struct Candidates {
    group: String,
    current: Option<String>,
    nodes: Vec<String>,
}

/// 找出要比较的节点。`all` 为内核 `/proxies` 的内容。
/// 分组选中的可能是另一个分组：沿引用找到真正选中节点的那个手动分组。
/// `region` 的取值见 [`Engine::find_fastest`]。
fn candidates(all: &Value, group: &str, region: &str, regions: &Regions) -> Option<Candidates> {
    let members = |g: &str| -> Vec<String> {
        all[g]["all"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
    };
    let is_node = |n: &str| is_node(all, n);
    let (mut at, mut target) = (group.to_owned(), None);
    let mut seen = std::collections::HashSet::new();
    let current = loop {
        if all[&at]["all"].is_null() {
            break is_node(&at).then_some(at);
        }
        if !seen.insert(at.clone()) {
            break None;
        }
        if all[&at]["type"] == "Selector" {
            target = Some(at.clone());
        }
        at = all[&at]["now"].as_str()?.to_owned();
    };
    let target = target?;
    // 没有正在用的节点时不限地区
    let want = match region {
        "*" => None,
        "" => current.as_deref().map(|c| regions.code(c)),
        r => Some(r.to_owned()),
    };
    let nodes: Vec<String> = members(&target)
        .into_iter()
        .filter(|n| is_node(n))
        .filter(|n| current.as_ref() == Some(n) || !is_info_entry(n))
        .filter(|n| want.as_ref().is_none_or(|r| regions.code(n) == *r))
        .collect();
    // 正在用的节点不在比较范围内（指定了其他国家）时，不拿它作对照
    let current = current.filter(|c| nodes.contains(c));
    (!nodes.is_empty()).then_some(Candidates { group: target, current, nodes })
}

/// 从延迟结果里选出要下载测速的节点：当前节点（能连上时）+ 延迟最低的几个。
fn finalists(delays: &[(String, Option<u32>)], current: Option<&str>) -> Vec<(String, u32)> {
    let mut alive: Vec<(String, u32)> = delays.iter().filter_map(|(n, d)| Some((n.clone(), (*d).filter(|d| *d > 0)?))).collect();
    alive.sort_by_key(|(_, d)| *d);
    let (mut out, others): (Vec<_>, Vec<_>) = alive.into_iter().partition(|(n, _)| Some(n.as_str()) == current);
    out.extend(others.into_iter().take(FINALISTS));
    out
}

/// 一次下载测出的速度。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Measured {
    /// 字节/秒
    pub speed: u64,
    /// 下完时还在提速：真实的上限更高，`speed` 只是当时达到的速度
    pub rising: bool,
}

impl Measured {
    pub(super) const FAILED: Self = Self { speed: 0, rising: false };
}

/// 由（距响应头的时间, 累计字节）算下载接近结束时的速度。
///
/// 连接刚建立时要好几个来回才能提到满速，全程平均量到的主要是离得多远；而 AnyTLS 会复用已经提过速的连接，
/// 同一个节点因此能差 8 倍。所以只看后面：从「收到一半」与「结束前 0.3 秒」里较早的时刻算到结束。
/// 几 MB 不一定够快的节点提到满速，这时再和之前同样长的一段比，明显更快就说明还在提速，没有测到上限。
///
/// `finished` 表示下完了要的大小；到了时限才停的，不会是还在提速。
fn tail_speed(samples: &[(Duration, u64)], finished: bool) -> Option<Measured> {
    let points: Vec<(f64, f64)> = std::iter::once((0.0, 0.0)).chain(samples.iter().map(|(t, b)| (t.as_secs_f64(), *b as f64))).collect();
    let &(end, total) = points.last().filter(|(_, b)| *b > 0.0)?;
    let between = |(x0, y0): (f64, f64), (x1, y1): (f64, f64), x: f64| if x1 > x0 { y0 + (y1 - y0) * (x - x0) / (x1 - x0) } else { y1 };
    let received = |t: f64| {
        let i = points.partition_point(|p| p.0 < t).clamp(1, points.len() - 1);
        between(points[i - 1], points[i], t)
    };
    let half = points.iter().position(|p| p.1 >= total / 2.0)?.max(1);
    let half = between((points[half - 1].1, points[half - 1].0), (points[half].1, points[half].0), total / 2.0);
    let from = half.min(end - TAIL);
    if from <= 0.0 {
        return Some(Measured { speed: (total / end.max(0.001)) as u64, rising: finished });
    }
    let speed = (total - received(from)) / (end - from);
    let before = (2.0 * from - end).max(0.0);
    let earlier = (received(from) - received(before)) / (from - before);
    Some(Measured { speed: speed as u64, rising: finished && speed >= earlier * 1.8 })
}

/// 合并同一个节点的几次结果：取最好的一次（短暂拥堵只会拉低速度），并判断是否波动过大。
/// 还在提速的不参与判断：那时的速度取决于连接的新旧，不是波动。
fn merge_visits(visits: &[Option<Measured>]) -> (Option<Measured>, bool) {
    let best = visits.iter().flatten().max_by_key(|m| m.speed).map(|b| Measured { speed: b.speed, rising: visits.iter().flatten().any(|m| m.rising) });
    let unstable = best.is_some_and(|b| visits.iter().any(|v| v.is_none_or(|m| !m.rising && m.speed < b.speed / 2)));
    (best, unstable)
}

/// 值不值得从 `current` 换到 `best`。当前节点下载时还在提速，说明它没有拖后腿；
/// 只有差得很远时才算慢，因为连接新旧、远近造成的差别到不了 3 倍。
fn worth_switching(current: Option<Measured>, best: Measured) -> bool {
    current.is_none_or(|c| best.speed as f64 >= c.speed as f64 * if c.rising { 3.0 } else { 1.15 })
}

/// Cloudflare 的测速地址可以指定大小：要多少请求多少，免得提前断开时，已经在路上的几 MB 白白用掉。其他地址原样使用。
fn sized(url: &str, bytes: u64) -> String {
    match reqwest::Url::parse(url) {
        Ok(mut u) if u.host_str() == Some("speed.cloudflare.com") && u.path() == "/__down" => {
            u.set_query(Some(&format!("bytes={bytes}")));
            u.into()
        }
        _ => url.to_owned(),
    }
}

impl Engine {
    /// 测速通道；总开关关闭、测速地址无效或订阅没有分组时为 None。
    pub(super) fn speed_route(s: &Settings, profile: &Profile) -> Option<SpeedRoute> {
        // 分流里的地区自动选择也要用它对比下载速度
        if !s.smart.enabled && !super::routing::uses_region(s) {
            return None;
        }
        Some(SpeedRoute {
            group: speed_group_name(profile),
            main: custom::main_group(profile)?,
            host: reqwest::Url::parse(&s.smart.speed_url).ok()?.host_str()?.to_owned(),
        })
    }

    /// 多节点并行；没有启用、没有填网站或订阅没有分组时为 None。
    pub(super) fn multi_route(s: &Settings, profile: &Profile) -> Option<MultiRoute> {
        if !s.smart.enabled || !s.smart.parallel || s.smart.parallel_sites.is_empty() {
            return None;
        }
        Some(MultiRoute {
            group: multi_group_name(profile),
            main: custom::main_group(profile)?,
            sites: s.smart.parallel_sites.clone(),
            test_url: s.test_url.clone(),
        })
    }

    /// 内核会记住隐藏分组上次的选择（如测速中途退出），连接与重载后指回主分组。
    pub(super) fn reset_speed_group(g: &Inner, ctl: &Controller) {
        if let Some(r) = Self::active_profile(g).ok().and_then(|p| Self::speed_route(&g.settings, &p)) {
            let _ = ctl.select(&r.group, &r.main);
        }
    }

    pub fn smart_settings(&self) -> SmartSettings {
        self.lock().settings.smart.clone()
    }

    /// 保存智能选路设置并立即生效；没能应用到内核时恢复原设置。测速地址留空表示用默认地址。
    pub fn set_smart_settings(&self, mut new: SmartSettings) -> Result<SmartSettings> {
        new.speed_url = new.speed_url.trim().to_owned();
        if new.speed_url.is_empty() {
            new.speed_url = DEFAULT_SPEED_URL.into();
        }
        new.parallel_sites = parallel_sites(&new.parallel_sites)?;
        let mut g = self.lock();
        let old = g.settings.smart.clone();
        if new.speed_url != old.speed_url && speed_host(&new.speed_url).is_none() {
            return Err(CoreError::SmartBadUrl);
        }
        if !new.enabled {
            self.cancel_speed_test();
        }
        g.auto.invalidate();
        let multi = |s: &SmartSettings| (s.parallel && !s.parallel_sites.is_empty()).then(|| s.parallel_sites.clone());
        let idle = new.keep_idle != old.keep_idle && Self::active_profile(&g).is_ok_and(|p| !anytls_nodes(&p).is_empty());
        let reload = new.enabled != old.enabled || (new.enabled && (new.speed_url != old.speed_url || multi(&new) != multi(&old) || idle));
        g.settings.smart = new.clone();
        Self::save_settings(&g)?;
        if reload {
            match Self::reload_if_running(&mut g) {
                Ok(false) => {}
                Ok(true) => {
                    drop(g);
                    self.connect()?;
                    g = self.lock();
                }
                Err(e) => {
                    g.settings.smart = old;
                    Self::save_settings(&g)?;
                    return Err(e);
                }
            }
        }
        Self::settle_auto(&g);
        Self::sync_auto(&g, g.running.is_some());
        Ok(new)
    }

    pub fn speed_progress(&self) -> SpeedProgress {
        self.smart.progress.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn cancel_speed_test(&self) {
        self.smart.cancel.store(true, Ordering::SeqCst);
    }

    /// 当前订阅的测速历史，最新的在前。
    pub fn speed_reports(&self) -> Vec<SpeedReport> {
        let id = self.lock().store.current_id().map(str::to_owned);
        let all = self.smart.reports.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().filter(|r| Some(&r.profile_id) == id.as_ref()).cloned().collect()
    }

    /// `region` 为比较范围：空 = 当前节点所在地区，`*` = 全部地区，`other` = 识别不出地区的节点，其余为国家代码。
    /// 找最快节点：阻塞到测完，约 15–40 秒。进度用 [`Engine::speed_progress`] 查询。
    pub fn find_fastest(&self, group: &str, region: &str) -> Result<SpeedReport> {
        let (ctl, route, port, s, profile_id, regions) = {
            let g = self.lock();
            let s = g.settings.clone();
            if !s.smart.enabled {
                return Err(CoreError::SmartOff);
            }
            let r = g.running.as_ref().ok_or(CoreError::NotRunning)?;
            if s.mode != ProxyMode::Rule {
                return Err(CoreError::SmartNeedsRule); // 测速通道靠规则生效
            }
            let id = g.store.current_id().ok_or(CoreError::NoProfile)?.to_owned();
            let route = Self::speed_route(&s, &Self::active_profile(&g)?).ok_or(CoreError::SmartNoNodes)?;
            let regions = g.auto.regions(&id);
            (r.core.controller().clone(), route, s.mixed_port, s, id, regions)
        };
        let busy = Busy::acquire(&self.smart)?;
        let cancelled = || self.smart.cancel.load(Ordering::SeqCst);

        let all = ctl.proxies()?;
        let c = candidates(&all["proxies"], group, region, &regions).ok_or(CoreError::SmartNoNodes)?;
        let delays = self.screen(&ctl, &c.nodes, &s.test_url);
        if cancelled() {
            return Err(CoreError::Cancelled);
        }
        let picked = finalists(&delays, c.current.as_deref());
        if picked.is_empty() {
            return Err(CoreError::SmartAllFailed);
        }

        let mut bytes = 0;
        let mut visits = vec![Vec::with_capacity(2); picked.len()];
        let current = picked.iter().position(|(n, _)| Some(n) == c.current.as_ref());
        {
            let _restore = RestoreRoute { ctl: &ctl, route: &route };
            // 有当前节点可比时，预留两次复核
            let total = picked.len() + if current.is_some() && picked.len() > 1 { 2 } else { 0 };
            let mut order: std::collections::VecDeque<usize> = (0..picked.len()).collect();
            let mut done = 0;
            while let Some(i) = order.pop_front() {
                let name = &picked[i].0;
                if cancelled() {
                    return Err(CoreError::Cancelled);
                }
                self.smart.set_progress(SpeedProgress { stage: SpeedStage::Downloading, done: done as u32, total: total as u32, node: name.clone() });
                ctl.select(&route.group, name)?;
                let d = measure(&self.rt, port, &s.smart.speed_url, TEST_BYTES, TEST_TIME, &self.smart.cancel);
                bytes += d.bytes;
                visits[i].push(tail_speed(&d.samples, d.finished));
                done += 1;
                // 各测一次之后，要说「有更快的」之前，把最快的和当前的再各测一次，免得被一时的波动骗了
                if done == picked.len()
                    && let Some(cur) = current
                    && let Some((best, speed)) = (0..picked.len()).filter(|i| *i != cur).filter_map(|i| Some((i, visits[i][0]?))).max_by_key(|(_, m)| m.speed)
                    && worth_switching(visits[cur][0], speed)
                {
                    order.extend([best, cur]);
                }
            }
        }
        if cancelled() {
            return Err(CoreError::Cancelled);
        }
        let mut unstable = false;
        let mut nodes: Vec<SpeedNode> = picked
            .into_iter()
            .zip(&visits)
            .map(|((name, delay), visits)| {
                let (m, shaky) = merge_visits(visits);
                unstable |= shaky;
                SpeedNode { current: c.current.as_ref() == Some(&name), name, delay_ms: Some(delay), speed: m.map(|m| m.speed), at_least: m.is_some_and(|m| m.rising) }
            })
            .collect();
        // 当前节点连不上时也列出来，说明为什么该换
        if let Some(cur) = c.current.filter(|cur| nodes.iter().all(|n| n.name != *cur)) {
            nodes.push(SpeedNode { name: cur, current: true, delay_ms: None, speed: None, at_least: false });
        }
        if nodes.iter().all(|n| n.speed.is_none()) {
            return Err(CoreError::SmartAllFailed);
        }
        nodes.sort_by_key(|n| std::cmp::Reverse(n.speed));
        // 当前节点还在提速，却比最快的差得很远：仍然算慢
        let fastest = Measured { speed: nodes[0].speed.unwrap_or(0), rising: false };
        for n in nodes.iter_mut().filter(|n| n.current && n.at_least) {
            n.at_least = !worth_switching(n.speed.map(|speed| Measured { speed, rising: true }), fastest);
        }
        drop(busy);

        let report = SpeedReport {
            profile_id,
            group: c.group,
            region: region.to_owned(),
            tested_at: unix_now(),
            network: self.current_network(),
            screened: c.nodes.len() as u32,
            nodes,
            bytes,
            unstable,
        };
        let mut reports = self.smart.reports.lock().unwrap_or_else(|e| e.into_inner());
        reports.insert(0, report.clone());
        reports.truncate(MAX_HISTORY);
        if let Ok(b) = serde_json::to_vec_pretty(&*reports) {
            let _ = write_private(&self.smart.path, &b);
        }
        Ok(report)
    }

    /// 逐个测延迟（限制并发），返回 节点名 → 毫秒（不通为 None）。取消后剩余的直接跳过。
    fn screen(&self, ctl: &Controller, nodes: &[String], test_url: &str) -> Vec<(String, Option<u32>)> {
        let total = nodes.len() as u32;
        self.smart.set_progress(SpeedProgress { stage: SpeedStage::Screening, done: 0, total, node: String::new() });
        let next = AtomicUsize::new(0);
        let out = Mutex::new(Vec::with_capacity(nodes.len()));
        std::thread::scope(|scope| {
            for _ in 0..SCREEN_WORKERS.min(nodes.len()) {
                scope.spawn(|| {
                    while let Some(n) = nodes.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if self.smart.cancel.load(Ordering::SeqCst) {
                            return;
                        }
                        let d = ctl.proxy_delay(n, test_url, SCREEN_TIMEOUT_MS).ok().flatten();
                        let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
                        o.push((n.clone(), d));
                        self.smart.set_progress(SpeedProgress { stage: SpeedStage::Screening, done: o.len() as u32, total, node: String::new() });
                    }
                });
            }
        });
        out.into_inner().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Default)]
struct Download {
    /// 各时刻（从收到响应头算起）累计的字节数
    samples: Vec<(Duration, u64)>,
    bytes: u64,
    /// 下完了要的大小，而不是到了时限
    finished: bool,
}

/// 经本地代理端口下载。每次新建客户端，不复用上一个节点的连接。
fn measure(rt: &tokio::runtime::Runtime, port: u16, url: &str, max_bytes: u64, max_time: Duration, stop: &AtomicBool) -> Download {
    let url = sized(url, max_bytes);
    let _rt = rt.enter();
    let client = reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).and_then(|p| {
        caral_profile::fetch::client_builder()
            .proxy(p)
            .redirect(reqwest::redirect::Policy::none()) // 跳到别的域名就不走测速通道了
            .no_gzip() // 按实际传输的字节计速
            .http1_only() // 避开 HTTP/2 的流量窗口限制
            .user_agent(concat!("Caral/", env!("CARGO_PKG_VERSION")))
            .build()
    });
    let Ok(client) = client else { return Download::default() };
    let mut total = 0;
    let mut samples = Vec::new();
    let mut finished = false;
    rt.block_on(async {
        let Ok(Ok(mut resp)) = tokio::time::timeout(HEAD_TIMEOUT, client.get(url).send()).await else { return };
        if !resp.status().is_success() {
            return;
        }
        let start = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            if total >= max_bytes {
                finished = true;
                break;
            }
            let Some(left) = max_time.checked_sub(start.elapsed()) else { break };
            match tokio::time::timeout(left, resp.chunk()).await {
                Ok(Ok(Some(b))) => {
                    total += b.len() as u64;
                    samples.push((start.elapsed(), total));
                }
                // 到时间了：把等待的时间也算进去，中途卡住的节点不会显得很快
                Err(_) => {
                    samples.push((start.elapsed(), total));
                    break;
                }
                Ok(Ok(None)) => {
                    finished = true;
                    break;
                }
                // 下载中途断开：不可靠，按失败算
                Ok(Err(_)) => {
                    samples.clear();
                    break;
                }
            }
        }
    });
    Download { samples, bytes: total, finished }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use serde_json::json;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn proxies() -> Value {
        json!({
            "漏网": {"type": "Selector", "now": "主", "all": ["主", "直连", "香港 01"]},
            "主": {"type": "Selector", "now": "香港 01", "all": ["剩余流量：5 GB", "香港 01", "香港 02", "日本 01", "自动", "DIRECT"]},
            "自动": {"type": "URLTest", "now": "日本 01", "all": ["日本 01"]},
            "直连": {"type": "Selector", "now": "DIRECT", "all": ["DIRECT"]},
            "DIRECT": {"type": "Direct"},
            "剩余流量：5 GB": {"type": "Vless"},
            "香港 01": {"type": "Vless"}, "香港 02": {"type": "AnyTLS"}, "日本 01": {"type": "Vless"},
        })
    }

    #[test]
    fn follows_nested_groups_and_limits_region() {
        let none = Regions::default();
        let c = candidates(&proxies(), "漏网", "", &none).unwrap();
        assert_eq!(c, Candidates { group: "主".into(), current: Some("香港 01".into()), nodes: vec!["香港 01".into(), "香港 02".into()] });
        let c = candidates(&proxies(), "主", "*", &none).unwrap();
        assert_eq!(c.nodes, ["香港 01", "香港 02", "日本 01"]);
        // 指定其他国家：只比较那个国家的节点，不混入当前节点
        let c = candidates(&proxies(), "漏网", "JP", &none).unwrap();
        assert_eq!((c.group.as_str(), c.current, c.nodes), ("主", None, vec!["日本 01".to_owned()]));
        assert_eq!(candidates(&proxies(), "主", "US", &none), None);
        // 直连分组没有节点可比
        assert_eq!(candidates(&proxies(), "直连", "*", &none), None);
        // 选中自动分组时，切换的仍是外层的手动分组
        let mut p = proxies();
        p["主"]["now"] = "自动".into();
        let c = candidates(&p, "主", "", &none).unwrap();
        assert_eq!((c.group.as_str(), c.current.as_deref()), ("主", Some("日本 01")));
        // 互相引用不会死循环
        p["主"]["now"] = "漏网".into();
        assert_eq!(candidates(&p, "漏网", "", &none).unwrap().current, None);
    }

    #[test]
    fn measured_regions_override_names_when_limiting_region() {
        // 「香港 02」实测出口在日本：按日本比较时算进来，按当前节点（香港）比较时排除
        let measured = Regions::new([("香港 02".to_owned(), "JP".to_owned())].into());
        let c = candidates(&proxies(), "主", "JP", &measured).unwrap();
        assert_eq!(c.nodes, ["香港 02", "日本 01"]);
        let c = candidates(&proxies(), "主", "", &measured).unwrap();
        assert_eq!(c.nodes, ["香港 01"]);
    }

    #[test]
    fn finalists_keep_current_and_lowest_delays() {
        let d: Vec<_> = [("a", Some(90)), ("cur", Some(300)), ("b", Some(50)), ("dead", None), ("c", Some(70)), ("d", Some(80)), ("e", Some(95))]
            .into_iter()
            .map(|(n, d)| (n.to_owned(), d))
            .collect();
        let names = |v: Vec<(String, u32)>| v.into_iter().map(|(n, _)| n).collect::<Vec<_>>();
        assert_eq!(names(finalists(&d, Some("cur"))), ["cur", "b", "c", "d", "a"]);
        assert_eq!(names(finalists(&d, Some("dead"))), ["b", "c", "d", "a"]);
    }

    /// 模拟一条连接下载 `size` 字节：每个来回能收到的数据从 `first` 开始翻倍，直到 `rate`（字节/秒）。
    fn download(size: u64, rtt: f64, first: f64, rate: f64) -> Vec<(Duration, u64)> {
        let (mut t, mut got, mut window) = (0.0, 0.0, first);
        let mut out = Vec::new();
        while got < size as f64 {
            let n = window.min(rate * rtt);
            for _ in 0..10 {
                if got >= size as f64 {
                    break;
                }
                t += rtt / 10.0;
                got += n / 10.0;
                out.push((Duration::from_secs_f64(t), got as u64));
            }
            window *= 2.0;
        }
        out
    }

    #[test]
    fn speed_does_not_depend_on_how_warm_the_connection_is() {
        let mb = |m: Option<Measured>| m.map(|m| ((m.speed as f64 / 1e6).round() as u64, m.rising)).unwrap();
        // 上限 2 MB/s 的节点：新连接和已经提过速的连接测出来一样，并且知道是到了上限
        let slow = |first| mb(tail_speed(&download(5_700_000, 0.16, first, 2e6), true));
        assert_eq!((slow(15e3), slow(4e6)), ((2, false), (2, false)));
        // 很快的节点：几 MB 不够新连接提到满速，两种结果都标明没有测到上限
        let fast = |first| mb(tail_speed(&download(5_700_000, 0.16, first, 30e6), true));
        assert!(fast(15e3).1 && fast(4e6).1, "{:?} {:?}", fast(15e3), fast(4e6));
        // 自动选路只下 4 MB，也分得清
        assert_eq!(mb(tail_speed(&download(4_000_000, 0.16, 15e3, 2e6), true)), (2, false));
        assert!(mb(tail_speed(&download(4_000_000, 0.16, 15e3, 30e6), true)).1);
        assert!(mb(tail_speed(&download(4_000_000, 0.05, 15e3, 30e6), true)).1);
        // 到了时限才停的不算还在提速；中途卡住的时间计入
        assert_eq!(tail_speed(&[(ms(1000), 500_000), (ms(2000), 1_000_000), (ms(3000), 2_000_000)], false).map(|m| (m.speed, m.rising)), Some((1_000_000, false)));
        assert_eq!(tail_speed(&[(ms(500), 1000), (ms(3000), 1000)], false).map(|m| m.rising), Some(false));
        assert!(tail_speed(&[(ms(500), 1000), (ms(3000), 1000)], false).unwrap().speed < 400);
        assert_eq!(tail_speed(&[], false), None);
        assert_eq!(tail_speed(&[(ms(3000), 0)], false), None);
    }

    #[test]
    fn suggests_switching_only_when_current_node_is_the_limit() {
        let m = |mb: u64, rising| Measured { speed: mb * 1_000_000, rising };
        assert!(worth_switching(Some(m(5, false)), m(14, true)));
        assert!(!worth_switching(Some(m(10, false)), m(11, false)), "相差不到 15%");
        assert!(!worth_switching(Some(m(14, true)), m(25, true)), "当前节点还在提速，只是连接比较新");
        assert!(worth_switching(Some(m(2, true)), m(14, true)), "差得太远");
        assert!(worth_switching(None, m(1, false)), "当前节点下载失败");

        assert_eq!(merge_visits(&[Some(m(3, false)), Some(m(14, true))]), (Some(m(14, true)), true));
        assert_eq!(merge_visits(&[Some(m(10, false)), Some(m(7, false))]), (Some(m(10, false)), false));
        assert_eq!(merge_visits(&[Some(m(12, true)), Some(m(30, true))]), (Some(m(30, true)), false), "还在提速时的差别不是波动");
        assert_eq!(merge_visits(&[None, Some(m(4, false))]), (Some(m(4, false)), true));
        assert_eq!(merge_visits(&[None]), (None, false));
    }

    #[test]
    fn asks_cloudflare_for_exactly_what_is_needed() {
        assert_eq!(sized(DEFAULT_SPEED_URL, 4_000_000), "https://speed.cloudflare.com/__down?bytes=4000000");
        assert_eq!(sized("https://dl.example.com/a.bin?bytes=1", 5), "https://dl.example.com/a.bin?bytes=1");
    }

    #[test]
    fn normalizes_parallel_sites() {
        let v = |s: &[&str]| parallel_sites(&s.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(v(&["https://DL.Example.com/a.zip", " dl.example.com ", "", "hf.co"]).unwrap(), ["dl.example.com", "hf.co"]);
        assert!(matches!(v(&["a b"]), Err(CoreError::InvalidRule(_))));
    }

    #[test]
    fn validates_speed_url_and_toggle_persists() {
        for bad in ["http://a.com/x", "https://1.2.3.4/x", "https://[::1]/x", "https://localhost/x", "abc"] {
            assert_eq!(speed_host(bad), None, "{bad}");
        }
        assert_eq!(speed_host(DEFAULT_SPEED_URL).as_deref(), Some("speed.cloudflare.com"));
        let dir = tempfile::tempdir().unwrap();
        {
            let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
            assert!(!e.smart_settings().enabled);
            assert!(matches!(e.find_fastest("G", ""), Err(CoreError::SmartOff)));
            let bad = SmartSettings { speed_url: "http://a.com".into(), ..Default::default() };
            assert!(matches!(e.set_smart_settings(bad), Err(CoreError::SmartBadUrl)));
            e.set_smart_settings(SmartSettings { speed_url: " ".into(), enabled: true, ..Default::default() }).unwrap();
            assert!(matches!(e.find_fastest("G", ""), Err(CoreError::NotRunning)));
        }
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        assert_eq!(e.smart_settings(), SmartSettings { enabled: true, ..Default::default() });
    }

    /// 可以随时改变速度、延迟、故障状态的假节点。
    pub(in crate::engine) struct FakeNode {
        pub port: u16,
        pub rate: AtomicUsize,
        pub delay_ms: AtomicUsize,
        pub dead: AtomicBool,
        /// 被下载测速了几次
        pub tested: AtomicUsize,
        /// 同一节点的全部连接共用带宽：下一块数据最早的发送时间
        next: Mutex<Instant>,
    }

    /// SOCKS5 服务，不管目标是什么都自己回 HTTP 响应，按给定速度发送。故障时直接断开新连接，已有连接不再有数据。
    /// `slow.` 开头的网站自己就慢，每秒约 300 KB。
    pub(in crate::engine) fn fake(bytes_per_sec: usize) -> std::sync::Arc<FakeNode> {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let node = std::sync::Arc::new(FakeNode {
            port: l.local_addr().unwrap().port(),
            rate: AtomicUsize::new(bytes_per_sec),
            delay_ms: AtomicUsize::new(0),
            dead: AtomicBool::new(false),
            tested: AtomicUsize::new(0),
            next: Mutex::new(Instant::now()),
        });
        let shared = node.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let n = shared.clone();
                if n.dead.load(Ordering::SeqCst) {
                    continue;
                }
                std::thread::spawn(move || -> std::io::Result<()> {
                    let lag = || std::thread::sleep(ms(n.delay_ms.load(Ordering::SeqCst) as u64));
                    let mut s = s;
                    let mut b = [0u8; 512];
                    s.read_exact(&mut b[..2])?;
                    let k = b[1] as usize;
                    s.read_exact(&mut b[..k])?;
                    s.write_all(&[5, 0])?;
                    s.read_exact(&mut b[..5])?;
                    let rest = match b[3] { 1 => 4 + 1, 4 => 16 + 1, _ => b[4] as usize + 2 };
                    s.read_exact(&mut b[..rest])?;
                    s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])?;
                    let mut req = Vec::new();
                    while let Ok(k) = s.read(&mut b) {
                        if k == 0 { break }
                        req.extend_from_slice(&b[..k]);
                        if !req.ends_with(b"\r\n\r\n") { continue }
                        lag();
                        if req.starts_with(b"HEAD") {
                            s.write_all(b"HTTP/1.1 204 No Content\r\n\r\n")?;
                        } else {
                            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000000\r\n\r\n")?;
                            let req = String::from_utf8_lossy(&req).to_ascii_lowercase();
                            n.tested.fetch_add(usize::from(req.contains("host: speed.test")), Ordering::SeqCst);
                            while req.contains("host: slow.") {
                                std::thread::sleep(ms(20));
                                s.write_all(&[0u8; 6000])?;
                            }
                            loop {
                                if n.dead.load(Ordering::SeqCst) {
                                    std::thread::sleep(ms(20));
                                    continue;
                                }
                                let at = {
                                    let mut next = n.next.lock().unwrap();
                                    let at = (*next).max(Instant::now());
                                    *next = at + ms(20);
                                    at
                                };
                                std::thread::sleep(at.saturating_duration_since(Instant::now()));
                                s.write_all(&vec![0u8; n.rate.load(Ordering::SeqCst) / 50])?;
                            }
                        }
                        req.clear();
                    }
                    Ok(())
                });
            }
        });
        node
    }

    /// 用真实内核走完整流程：开关热重载、按节点分流下载、隐藏分组不外露、关闭后配置还原。
    #[test]
    fn finds_fastest_node_through_real_core() {
        if crate::mihomo::find(None).is_none() {
            eprintln!("缺少 vendor/mihomo，跳过");
            return;
        }
        let (slow, fast) = (fake(400_000).port, fake(4_000_000).port);
        let sub = format!("proxies:\n  - {{name: 香港 慢, type: socks5, server: 127.0.0.1, port: {slow}}}\n  - {{name: 香港 快, type: socks5, server: 127.0.0.1, port: {fast}}}\n  - {{name: 香港 坏, type: socks5, server: 127.0.0.1, port: 1}}\nproxy-groups:\n  - {{name: 主, type: select, proxies: [香港 慢, 香港 快, 香港 坏]}}\nrules: ['MATCH,主']\n");
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        e.update_settings(17893, false, super::super::Take::PortOnly, false).unwrap();
        {
            let mut g = e.lock();
            let m = g.store.add(sub.as_bytes(), crate::store::Incoming { name: "t".into(), ..Default::default() }).unwrap();
            g.store.set_current(&m.id).unwrap();
            g.settings.test_url = "http://delay.test/".into();
            g.settings.smart.speed_url = "http://speed.test/file".into(); // 假节点没有证书，绕过 https 校验
        }
        e.connect().unwrap();
        let config = || std::fs::read_to_string(dir.path().join("run/config.yaml")).unwrap();
        let before = config();
        assert!(!before.contains("__caral_speed"));

        let on = SmartSettings { enabled: true, auto_best: false, failover: false, ..e.smart_settings() };
        e.set_smart_settings(on.clone()).unwrap();
        assert!(config().contains("__caral_speed"));
        let regions = |e: &Engine| e.groups().unwrap()[0].nodes.iter().map(|n| n.region.clone()).collect::<Vec<_>>();
        assert_eq!(regions(&e), ["HK", "HK", "HK"]);
        assert!(matches!(e.find_fastest("主", "US"), Err(CoreError::SmartNoNodes)));
        let r = e.find_fastest("主", "HK").unwrap();
        eprintln!("{r:?}");
        assert_eq!(r.group, "主");
        assert_eq!(r.screened, 3);
        assert!(!r.unstable);
        let names: Vec<_> = r.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["香港 快", "香港 慢"]);
        assert!(r.nodes[1].current && !r.nodes[0].current);
        assert!(r.nodes[0].speed.unwrap() > r.nodes[1].speed.unwrap() * 3);
        assert_eq!(e.speed_progress(), SpeedProgress::default());
        assert_eq!(e.speed_reports(), [r]);

        // 不改变用户的选择；隐藏分组已指回主分组，且不出现在界面数据里
        assert_eq!(e.groups().unwrap().iter().map(|g| (g.name.as_str(), g.now.as_str())).collect::<Vec<_>>(), [("主", "香港 慢")]);
        assert!(e.rules().unwrap().iter().all(|r| r.payload != "speed.test"));
        let ctl = e.lock().running.as_ref().unwrap().core.controller().clone();
        assert_eq!(ctl.proxies().unwrap()["proxies"]["__caral_speed"]["now"], "主");
        e.set_mode(ProxyMode::Global).unwrap();
        assert!(matches!(e.find_fastest("主", ""), Err(CoreError::SmartNeedsRule)));
        assert!(e.groups().unwrap()[0].nodes.iter().all(|n| !n.name.starts_with("__caral")));
        e.set_mode(ProxyMode::Rule).unwrap();

        e.set_smart_settings(SmartSettings { enabled: false, ..on }).unwrap();
        assert_eq!(config(), before);
        assert!(ctl.proxies().unwrap()["proxies"]["__caral_speed"].is_null());
    }
}
