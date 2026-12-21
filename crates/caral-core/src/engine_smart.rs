//! 智能选路：开关，以及手动触发的「找最快节点」。
//!
//! 找最快节点分两步：先逐个测延迟筛出少量候选，再依次经这些节点实际下载，比较速度。
//! 下载流量靠配置里的测速通道（隐藏分组 + 一条域名规则，见 `sanitize::SpeedRoute`）走指定节点，
//! 不影响其他流量。只给出结果，是否切换由用户决定。

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use caral_profile::Profile;
use caral_profile::custom::{self, CustomKind, CustomRule, Target};
use caral_profile::sanitize::multi_group_name;

use super::{Engine, Inner, MultiRoute, ProxyMode, Settings, SpeedRoute, speed_group_name};
use crate::controller::Controller;
use crate::error::{CoreError, Result};
use crate::paths::write_private;
use crate::region::Regions;

const DEFAULT_SPEED_URL: &str = "https://speed.cloudflare.com/__down?bytes=4194304";
/// 每个节点测几轮。出口网络会波动，只测一次容易误判；第二轮倒序，避免总是先测的占便宜
const ROUNDS: usize = 2;
/// 每轮最多下载多少字节、下载多久
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TIME: Duration = Duration::from_secs(2);
/// 建立连接到收到响应头的上限
const HEAD_TIMEOUT: Duration = Duration::from_secs(6);
/// 丢弃开头这段时间的数据：TCP 还在提速，不代表稳定速度
const WARMUP: Duration = Duration::from_millis(500);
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
    /// 多节点并行：`parallel_sites` 的连接轮流分给几个节点
    pub parallel: bool,
    /// 使用多节点并行的网站域名（含子域名）
    pub parallel_sites: Vec<String>,
    /// 下载测速地址
    pub speed_url: String,
}

impl Default for SmartSettings {
    fn default() -> Self {
        Self { enabled: false, auto_best: true, failover: true, remember: true, parallel: false, parallel_sites: Vec::new(), speed_url: DEFAULT_SPEED_URL.into() }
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
    /// 有节点两轮的速度相差一倍以上：网络波动大，结果仅供参考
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

    /// 24 小时内在这个网络里实测过的下载速度（节点 → 字节/秒），同一节点取最近一次。
    pub(super) fn recent_speeds(&self, profile: &str, network: &str) -> std::collections::HashMap<String, u64> {
        let since = unix_now() - 86_400;
        let reports = self.reports.lock().unwrap_or_else(|e| e.into_inner());
        let recent = reports.iter().rev().filter(|r| r.profile_id == profile && r.network == network && r.tested_at > since);
        recent.flat_map(|r| &r.nodes).map(|n| (n.name.clone(), n.speed.unwrap_or(0))).collect()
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

    /// 经 `node` 下载一小段（最多 3 MB、3.5 秒），返回其中最快一秒的速度：连接要几秒才能提到满速，取平均会严重低估。
    pub(super) fn sample(&self, node: &str, stop: &AtomicBool) -> Option<u64> {
        self._restore.ctl.select(&self._restore.route.group, node).ok()?;
        peak_speed(&measure(&self.rt, self.port, self.url, 3 * 1024 * 1024, Duration::from_millis(3500), stop).0)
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
fn is_info_entry(name: &str) -> bool {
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

/// 合并一个节点各轮的速度：取最好的一轮（短暂拥堵只会拉低速度），并判断是否波动过大。
fn merge_rounds(rounds: &[Option<u64>]) -> (Option<u64>, bool) {
    let best = rounds.iter().copied().flatten().max();
    let unstable = best.is_some_and(|b| rounds.iter().any(|r| r.unwrap_or(0) < b / 2));
    (best, unstable)
}

/// 由（距响应头的时间, 累计字节）算下载速度。下载够久时丢弃开头的提速阶段。
fn speed_of(samples: &[(Duration, u64)]) -> Option<u64> {
    let &(end, total) = samples.last()?;
    let (from, base) = samples
        .iter()
        .copied()
        .find(|(t, _)| *t >= WARMUP)
        .filter(|(t, _)| end.saturating_sub(*t) >= WARMUP)
        .unwrap_or((Duration::ZERO, 0));
    let secs = (end - from).as_secs_f64();
    (total > base && secs > 0.0).then(|| ((total - base) as f64 / secs) as u64)
}

/// 下载过程中最快一秒的速度；总共不到一秒时用全程平均。
fn peak_speed(samples: &[(Duration, u64)]) -> Option<u64> {
    const SPAN: Duration = Duration::from_millis(1000);
    let points: Vec<(Duration, u64)> = std::iter::once((Duration::ZERO, 0)).chain(samples.iter().copied()).collect();
    let mut from = 0;
    let mut best = 0.0f64;
    for (i, (t, b)) in points.iter().enumerate() {
        while from + 1 < i && *t - points[from + 1].0 >= SPAN {
            from += 1;
        }
        let dt = *t - points[from].0;
        if dt >= SPAN {
            best = best.max((b - points[from].1) as f64 / dt.as_secs_f64());
        }
    }
    if best == 0.0 {
        let (t, b) = points[points.len() - 1];
        best = b as f64 / t.as_secs_f64().max(0.001);
    }
    (best > 0.0).then_some(best as u64)
}

impl Engine {
    /// 测速通道；总开关关闭、测速地址无效或订阅没有分组时为 None。
    pub(super) fn speed_route(s: &Settings, profile: &Profile) -> Option<SpeedRoute> {
        if !s.smart.enabled {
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
        if !g.settings.smart.enabled {
            return;
        }
        if let Some(r) = g.store.current_id().and_then(|id| g.store.load(id).ok()).and_then(|p| Self::speed_route(&g.settings, &p)) {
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
        let reload = new.enabled != old.enabled || (new.enabled && (new.speed_url != old.speed_url || multi(&new) != multi(&old)));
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
            let route = Self::speed_route(&s, &g.store.load(&id)?).ok_or(CoreError::SmartNoNodes)?;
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
        let mut speeds = vec![Vec::with_capacity(ROUNDS); picked.len()];
        {
            let _restore = RestoreRoute { ctl: &ctl, route: &route };
            let order = (0..picked.len()).chain((0..picked.len()).rev());
            for (step, i) in order.enumerate() {
                let name = &picked[i].0;
                if cancelled() {
                    return Err(CoreError::Cancelled);
                }
                self.smart.set_progress(SpeedProgress {
                    stage: SpeedStage::Downloading,
                    done: step as u32,
                    total: (picked.len() * ROUNDS) as u32,
                    node: name.clone(),
                });
                ctl.select(&route.group, name)?;
                let (samples, n) = measure(&self.rt, port, &s.smart.speed_url, MAX_BYTES, MAX_TIME, &self.smart.cancel);
                let speed = speed_of(&samples);
                bytes += n;
                speeds[i].push(speed);
            }
        }
        if cancelled() {
            return Err(CoreError::Cancelled);
        }
        let mut unstable = false;
        let mut nodes: Vec<SpeedNode> = picked
            .into_iter()
            .zip(&speeds)
            .map(|((name, delay), rounds)| {
                let (speed, shaky) = merge_rounds(rounds);
                unstable |= shaky;
                SpeedNode { current: c.current.as_ref() == Some(&name), name, delay_ms: Some(delay), speed }
            })
            .collect();
        // 当前节点连不上时也列出来，说明为什么该换
        if let Some(cur) = c.current.filter(|cur| nodes.iter().all(|n| n.name != *cur)) {
            nodes.push(SpeedNode { name: cur, current: true, delay_ms: None, speed: None });
        }
        if nodes.iter().all(|n| n.speed.is_none()) {
            return Err(CoreError::SmartAllFailed);
        }
        nodes.sort_by_key(|n| std::cmp::Reverse(n.speed));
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

/// 经本地代理端口下载，返回（各时刻累计的字节数, 共下载的字节数）。每次新建客户端，不复用上一个节点的连接。
fn measure(rt: &tokio::runtime::Runtime, port: u16, url: &str, max_bytes: u64, max_time: Duration, stop: &AtomicBool) -> (Vec<(Duration, u64)>, u64) {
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
    let Ok(client) = client else { return (Vec::new(), 0) };
    let mut total = 0;
    let mut samples = Vec::new();
    rt.block_on(async {
        let Ok(Ok(mut resp)) = tokio::time::timeout(HEAD_TIMEOUT, client.get(url).send()).await else { return };
        if !resp.status().is_success() {
            return;
        }
        let start = Instant::now();
        while total < max_bytes && !stop.load(Ordering::Relaxed) {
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
                Ok(Ok(None)) => break,
                // 下载中途断开：不可靠，按失败算
                Ok(Err(_)) => {
                    samples.clear();
                    break;
                }
            }
        }
    });
    (samples, total)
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

    #[test]
    fn speed_skips_warmup_and_counts_stalls() {
        // 前 0.5 秒慢，之后 1000 字节/秒
        assert_eq!(speed_of(&[(ms(500), 100), (ms(1500), 1100), (ms(2500), 2100)]), Some(1000));
        // 很快下完：用全程
        assert_eq!(speed_of(&[(ms(100), 500), (ms(200), 1000)]), Some(5000));
        // 中途卡住直到超时：等待时间计入
        assert_eq!(speed_of(&[(ms(500), 1000), (ms(3000), 1000)]), None);
        assert_eq!(speed_of(&[]), None);
    }

    #[test]
    fn peak_speed_ignores_ramp_up() {
        let v: Vec<_> = [(500, 50), (1000, 200), (1500, 700), (2000, 1700), (2500, 2700), (3000, 3700)].map(|(t, b)| (ms(t), b)).into();
        assert_eq!(peak_speed(&v), Some(2000));
        assert_eq!(peak_speed(&[(ms(250), 500)]), Some(2000));
        assert_eq!(peak_speed(&[]), None);
    }

    #[test]
    fn merges_rounds_and_flags_fluctuation() {
        assert_eq!(merge_rounds(&[Some(900), Some(1000)]), (Some(1000), false));
        assert_eq!(merge_rounds(&[Some(1000), Some(400)]), (Some(1000), true));
        assert_eq!(merge_rounds(&[None, Some(400)]), (Some(400), true));
        assert_eq!(merge_rounds(&[None, None]), (None, false));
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
        /// 同一节点的全部连接共用带宽：下一块数据最早的发送时间
        next: Mutex<Instant>,
    }

    /// SOCKS5 服务，不管目标是什么都自己回 HTTP 响应，按给定速度发送。故障时直接断开新连接，已有连接不再有数据。
    pub(in crate::engine) fn fake(bytes_per_sec: usize) -> std::sync::Arc<FakeNode> {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let node = std::sync::Arc::new(FakeNode {
            port: l.local_addr().unwrap().port(),
            rate: AtomicUsize::new(bytes_per_sec),
            delay_ms: AtomicUsize::new(0),
            dead: AtomicBool::new(false),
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
