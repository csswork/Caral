//! 自动选路：后台线程盯着正在使用的节点，故障时切换、变慢时对比、有明显更快的就换过去。
//! 判断规则在 `autoselect.rs`。
//!
//! 自动选中的节点只记在内存里（[`Overlay`]），不写进 `settings.selections`：后者是用户自己的选择，
//! 会随局域网同步到其他设备，关闭自动选路后也要回到它。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use caral_profile::Profile;
use caral_profile::custom;
use caral_profile::sanitize::MULTI_SLOTS;

use super::smart::{self, Measured, SpeedSource};
use super::routing::is_region_group;
use super::{Engine, Inner, MultiRoute, ProxyMode, SlowSiteStatus, SpeedRoute, is_internal_group};
use crate::autoselect::{Budget, Failures, Flow, Slow, SlowWatch, Streaks, Verdict, judge, much_faster, speed_allows};
use crate::connections::{ConnStore, LiveUse};
use crate::controller::Controller;
use crate::error::Result;
use crate::netmemory::NetMemory;
use crate::nodegeo::NodeRegions;
use crate::paths::write_private;
use crate::region::Regions;

const LOG_FILE: &str = "smart-log.json";
const MAX_EVENTS: usize = 300;
const DAY: i64 = 86_400;
/// 刚出过故障或变慢的节点，这段时间内不再选它
const COOLDOWN: Duration = Duration::from_secs(600);
/// 切换后，旧节点上的连接最多用这么久排空
const DRAIN: Duration = Duration::from_secs(300);
/// 判断故障时单个节点的测试上限。内核一次拨号总共等 5 秒，要在这之前切换才能救回正在等待的请求
const CONFIRM_TIMEOUT_MS: u32 = 2500;
/// 一个地区的节点全都不通时，多久再全部测一遍
const RETRY_ALL: Duration = Duration::from_secs(10);
/// 电脑睡了这么久，之前的空闲连接就不再用
const NAP: Duration = Duration::from_secs(60);
/// 手机睡了这么久，移动网络可能已经丢掉空闲的连接
const PHONE_NAP: Duration = Duration::from_secs(120);
/// 检查空闲连接的测试上限。内核等对方应答 3 秒，没有才关掉连接；测试比它先结束的话，失效的连接会被放回去继续用
const IDLE_TEST_MS: u32 = 4000;

/// 一个分组的自动选路方式（按订阅分别保存）。默认自动，范围为用户所选节点的地区。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupPolicy {
    /// 用户固定了节点：不择优，只在故障时临时切换
    pub pinned: bool,
    /// 自动选择的范围：空 = 用户所选节点的地区，`*` = 全部，其余为国家代码
    pub region: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SwitchReason {
    /// 节点连不上
    Failed,
    /// 用着用着变慢，实测备用节点明显更快
    Slow,
    /// 连续几轮都有明显更快的节点
    Faster,
    /// 原节点恢复，换回去
    Recovered,
    /// 重新连接或换了网络，用回上次在这个网络里最快的节点
    Remembered,
    /// 用户改了自动选择的国家
    Region,
    /// 用户手动选择，或关闭自动选路后恢复
    Manual,
    /// 连接（时间线的起点，不算切换）
    Start,
    /// 断开
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwitchEvent {
    pub at: i64,
    pub group: String,
    pub from: String,
    pub to: String,
    pub reason: SwitchReason,
}

/// 时间线上的一段：这段时间用的是哪个节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineSegment {
    pub node: String,
    pub start: i64,
    pub end: i64,
    /// 因为故障或变慢换过来的
    pub rescued: bool,
}

/// 一个手动分组当前的自动选路状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartGroup {
    pub name: String,
    pub pinned: bool,
    pub region: String,
    /// 正在临时使用备用节点（固定的节点出了故障）
    pub temporary: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SmartStatus {
    pub groups: Vec<SmartGroup>,
    /// 最近的切换，最新的在前（不含手动选择）
    pub events: Vec<SwitchEvent>,
    /// 主分组最近 24 小时的节点使用情况
    pub timeline: Vec<TimelineSegment>,
    /// 最近 24 小时避开的故障与变慢次数
    pub rescued: u32,
    /// 多节点并行正在使用的节点
    pub parallel: Vec<String>,
    /// 记住了多少个网络
    pub networks: u32,
    /// 走直连却很慢的网站
    pub slow_sites: Vec<SlowSiteStatus>,
}

#[derive(Debug, Clone)]
struct Overlay {
    profile: String,
    node: String,
    /// 自动切换之前用户所选的节点
    base: String,
    temporary: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Timing {
    tick: Duration,
    /// 正在使用的节点多久检查一次
    health: Duration,
    /// 择优测速的间隔；有候选在累计时用 `recheck`
    round: Duration,
    recheck: Duration,
    /// 切换后至少用这么久才会再次择优
    dwell: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        let s = Duration::from_secs;
        Self { tick: if cfg!(target_os = "android") { s(1) } else { Duration::from_millis(500) }, health: s(60), round: s(600), recheck: s(60), dwell: s(900) }
    }
}

/// 后台线程用的配置，由引擎在设置、订阅、选择变化时更新。
#[derive(Clone, Default)]
struct Cfg {
    /// 每次变化加一：线程按旧配置做的决定不再执行，不会盖掉用户刚做的选择
    epoch: u64,
    /// 自动选路应当运行
    on: bool,
    /// 可以执行切换；用户改动设置的过程中暂时为 false
    active: bool,
    /// 智能选路的总开关；关着时只管 `regions`
    smart: bool,
    /// 「分流」里正在使用的地区分组：始终自动挑最快的节点，坏了就换
    regions: HashSet<String>,
    auto_best: bool,
    failover: bool,
    remember: bool,
    profile: String,
    main: String,
    port: u16,
    test_url: String,
    speed_url: String,
    route: Option<SpeedRoute>,
    multi: Option<MultiRoute>,
    policies: HashMap<String, GroupPolicy>,
    selections: HashMap<String, String>,
    /// 节点服务器（地址:端口）→ 节点名
    servers: HashMap<String, Vec<String>>,
    /// 安卓：保留着空闲连接的节点，睡眠较久后要检查。其他平台用热重载清掉，见 [`Engine::set_network`]
    idle_nodes: HashSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Log {
    /// 按时间先后
    events: Vec<SwitchEvent>,
    /// 连接期间定期更新：App 被强制结束时据此补上断开时间
    alive: i64,
}

/// 换了网络、或电脑睡了一觉之后，内核里空闲的旧连接多半已经失效，再拿来用会白等几秒。
#[derive(Default)]
struct IdleWatch {
    /// 上次有网络时的特征
    network: String,
    seen: Option<SystemTime>,
}

impl IdleWatch {
    /// 界面层每秒报告一次当前网络（没有网络时为空），返回空闲连接是否该丢掉。
    fn note(&mut self, id: &str, now: SystemTime) -> bool {
        let slept = self.seen.replace(now).is_some_and(|t| now.duration_since(t).is_ok_and(|d| d >= NAP));
        // 断网后又连回同一个网络时，原来的连接还能用
        let moved = !id.is_empty() && !self.network.is_empty() && self.network != id;
        if !id.is_empty() {
            self.network = id.to_owned();
        }
        slept || moved
    }
}

pub(super) struct Shared {
    cfg: Mutex<Arc<Cfg>>,
    idle: Mutex<IdleWatch>,
    overlay: Mutex<HashMap<String, Overlay>>,
    log: Mutex<Log>,
    path: PathBuf,
    /// 多节点并行正在使用的节点
    parallel: Mutex<Vec<String>>,
    /// 地区分组 → 正在用的节点；None = 这个地区的节点全都连不上
    region_nodes: Mutex<HashMap<String, Option<String>>>,
    memory: Mutex<NetMemory>,
    /// 节点出口 IP 实际所在的地区
    pub(super) regions: Mutex<NodeRegions>,
    /// 正在后台查询节点出口地区
    pub(super) geo_busy: AtomicBool,
    /// 换过几次网络，后台线程据此察觉
    network_changes: AtomicU64,
    /// 状态变化计数，界面据此决定是否重新读取
    generation: AtomicU64,
    pub(super) timing: Mutex<Timing>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    pub(super) fn load(root: &Path) -> Self {
        let path = root.join(LOG_FILE);
        let mut log: Log = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if log.events.last().is_some_and(|e| e.reason != SwitchReason::Stop) {
            let last = log.events.last().unwrap();
            let stop = SwitchEvent { at: log.alive.max(last.at), group: last.group.clone(), from: last.to.clone(), to: String::new(), reason: SwitchReason::Stop };
            log.events.push(stop);
        }
        Self {
            cfg: Mutex::default(),
            idle: Mutex::default(),
            overlay: Mutex::default(),
            log: Mutex::new(log),
            path,
            parallel: Mutex::default(),
            region_nodes: Mutex::default(),
            memory: Mutex::new(NetMemory::load(root)),
            regions: Mutex::new(NodeRegions::load(root, smart::unix_now())),
            geo_busy: AtomicBool::new(false),
            network_changes: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            timing: Mutex::default(),
        }
    }

    pub(super) fn forget_profile(&self, id: &str) {
        lock(&self.memory).forget_profile(id);
        lock(&self.regions).forget_profile(id);
    }

    /// 这个订阅里各节点所属的地区（查过出口 IP 的用实测结果）。
    pub(super) fn regions(&self, profile: &str) -> Regions {
        lock(&self.regions).regions(profile)
    }

    /// 各地区分组正在用的节点。
    pub(super) fn region_nodes(&self) -> HashMap<String, Option<String>> {
        lock(&self.region_nodes).clone()
    }

    fn set_region_node(&self, group: &str, node: Option<&str>) {
        let node = node.map(str::to_owned);
        if lock(&self.region_nodes).insert(group.to_owned(), node.clone()) != Some(node) {
            self.touch();
        }
    }

    /// 状态有变化，界面会重新读取分组与自动选路状态。
    pub(super) fn touch(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    fn save_log(&self, log: &Log) {
        if let Ok(b) = serde_json::to_vec(log) {
            let _ = write_private(&self.path, &b);
        }
    }

    fn record(&self, group: &str, from: &str, to: &str, reason: SwitchReason) {
        let mut log = lock(&self.log);
        let at = smart::unix_now();
        log.events.push(SwitchEvent { at, group: group.into(), from: from.into(), to: to.into(), reason });
        log.alive = at;
        let extra = log.events.len().saturating_sub(MAX_EVENTS);
        log.events.drain(..extra);
        self.save_log(&log);
        drop(log);
        self.touch();
    }

    /// 用户正要改动选择或配置：先让线程手上的决定作废。
    pub(super) fn invalidate(&self) {
        let mut c = lock(&self.cfg);
        let c = Arc::make_mut(&mut c);
        c.epoch += 1;
        c.active = false;
    }

    /// 断开连接。
    pub(super) fn stopped(&self) {
        self.invalidate();
        self.close_timeline();
        lock(&self.parallel).clear();
        lock(&self.region_nodes).clear();
    }

    fn close_timeline(&self) {
        let open = lock(&self.log).events.last().filter(|e| e.reason != SwitchReason::Stop).cloned();
        if let Some(e) = open {
            self.record(&e.group, &e.to, "", SwitchReason::Stop);
        }
    }

    /// 分组改由用户在「分流」里设置：不再保留自动选中的节点。
    pub(super) fn release(&self, group: &str) {
        lock(&self.overlay).remove(group);
    }

    /// 线程执行一次切换。配置已经变化时放弃。
    fn commit(&self, ctl: &Controller, cfg: &Cfg, s: &Switch) -> bool {
        let now = lock(&self.cfg);
        if now.epoch != cfg.epoch || ctl.select(&s.group, &s.to).is_err() {
            return false;
        }
        let mut overlay = lock(&self.overlay);
        let base = overlay.get(&s.group).map_or_else(|| cfg.selections.get(&s.group).cloned().unwrap_or_else(|| s.from.clone()), |o| o.base.clone());
        if base == s.to {
            overlay.remove(&s.group);
        } else {
            let o = Overlay { profile: cfg.profile.clone(), node: s.to.clone(), base, temporary: s.temporary };
            overlay.insert(s.group.clone(), o);
        }
        drop(overlay);
        drop(now);
        if is_region_group(&s.group) {
            // 不记入智能选路的切换记录：那里只展示主线路
            crate::applog::log(format!("分流：{} 换到更合适的节点（{:?}）", s.group.trim_start_matches("__caral_region_"), s.reason));
            self.set_region_node(&s.group, Some(&s.to));
            return true;
        }
        crate::applog::log(format!("自动选路：切换节点（{:?}）", s.reason));
        if cfg.remember && !s.temporary {
            lock(&self.memory).remember(&cfg.profile, &s.group, &s.to, smart::unix_now());
        }
        self.record(&s.group, &s.from, &s.to, s.reason);
        true
    }
}

struct Switch {
    group: String,
    from: String,
    to: String,
    reason: SwitchReason,
    temporary: bool,
}

fn timeline(events: &[SwitchEvent], now: i64) -> Vec<TimelineSegment> {
    // 起点只为主分组记录，最近一次的就是现在的主分组
    let Some(group) = events.iter().rev().find(|e| e.reason == SwitchReason::Start).map(|e| e.group.clone()) else { return Vec::new() };
    let since = now - DAY;
    let mut out: Vec<TimelineSegment> = Vec::new();
    let mut open: Option<TimelineSegment> = None;
    for e in events.iter().filter(|e| e.group == group) {
        if let Some(mut s) = open.take() {
            s.end = e.at;
            out.push(s);
        }
        if e.reason != SwitchReason::Stop {
            let rescued = matches!(e.reason, SwitchReason::Failed | SwitchReason::Slow);
            open = Some(TimelineSegment { node: e.to.clone(), start: e.at, end: now, rescued });
        }
    }
    out.retain(|s| s.end > since && s.end > s.start);
    out.extend(open); // 正在用的节点总是列出
    for s in &mut out {
        s.start = s.start.max(since);
    }
    out
}

impl Engine {
    /// 把当前设置交给自动选路线程。
    pub(super) fn sync_auto(g: &Inner, running: bool) {
        let s = &g.settings;
        g.slow.set_on(running && s.smart.enabled && s.smart.slow_direct && s.mode == ProxyMode::Rule);
        let profile = g.store.current_id().and_then(|id| Some((id.to_owned(), Self::active_profile(g).ok()?)));
        let mut c = lock(&g.auto.cfg);
        let c = Arc::make_mut(&mut c);
        c.epoch += 1;
        (c.on, c.active) = (false, false);
        let Some((id, p)) = profile else { return };
        // 非「智能分流」模式下分组不起作用，测速通道也不可用
        c.multi = Self::multi_route(s, &p);
        c.regions = Self::routed_regions(g, &p);
        c.smart = s.smart.enabled && (s.smart.auto_best || s.smart.failover || c.multi.is_some());
        c.on = running && s.mode == ProxyMode::Rule && (c.smart || !c.regions.is_empty());
        c.active = c.on;
        c.auto_best = s.smart.enabled && s.smart.auto_best;
        c.failover = s.smart.enabled && s.smart.failover;
        c.remember = c.auto_best && s.smart.remember;
        lock(&g.auto.region_nodes).retain(|n, _| c.regions.contains(n));
        c.main = custom::main_group(&p).unwrap_or_default();
        c.port = s.mixed_port;
        c.test_url = s.test_url.clone();
        c.speed_url = s.smart.speed_url.clone();
        c.route = Self::speed_route(s, &p);
        c.policies = s.smart_groups.get(&id).cloned().unwrap_or_default();
        c.selections = s.selections.clone();
        // 用户在「分流」里设置过去向的分组：不择优，只在固定的节点出故障时临时切换
        for (group, member) in Self::routed_groups(g, &p) {
            c.policies.insert(group.clone(), GroupPolicy { pinned: true, region: String::new() });
            c.selections.insert(group, member);
        }
        c.servers = servers(&p);
        c.idle_nodes = if cfg!(target_os = "android") && smart::idle_secs(s, true).is_some() { smart::anytls_nodes(&p) } else { HashSet::new() };
        c.profile = id;
        g.auto.touch();
    }

    /// 内核启动或重载后：隐藏的测速分组指回主分组，恢复自动选中的节点。
    pub(super) fn after_core_ready(g: &Inner, ctl: &Controller) {
        Self::apply_routing(g, ctl);
        Self::apply_ads(g, ctl);
        Self::reset_speed_group(g, ctl);
        Self::reset_geo_group(g, ctl);
        let id = g.store.current_id().unwrap_or_default();
        lock(&g.auto.overlay).retain(|group, o| (g.settings.smart.enabled || is_region_group(group)) && o.profile == id && ctl.select(group, &o.node).is_ok());
        Self::sync_auto(g, true);
    }

    /// 设置变化后，把不该再由自动选路决定的分组恢复成用户所选的节点。
    pub(super) fn settle_auto(g: &Inner) {
        let s = &g.settings;
        let ctl = g.running.as_ref().map(|r| r.core.controller());
        let policies = g.store.current_id().and_then(|id| s.smart_groups.get(id));
        let mut restored = Vec::new();
        lock(&g.auto.overlay).retain(|group, o| {
            let pinned = policies.and_then(|p| p.get(group)).is_some_and(|p| p.pinned);
            let keep = is_region_group(group) || s.smart.enabled && ((s.smart.auto_best && !pinned) || (s.smart.failover && o.temporary));
            if !keep {
                let base = s.selections.get(group).unwrap_or(&o.base).clone();
                if ctl.is_some_and(|c| c.select(group, &base).is_ok()) {
                    restored.push((group.clone(), o.node.clone(), base));
                }
            }
            keep
        });
        for (group, from, to) in restored {
            g.auto.record(&group, &from, &to, SwitchReason::Manual);
        }
    }

    /// 用户手动选了节点（已生效）。
    pub(super) fn note_manual_select(g: &Inner, group: &str, from: Option<String>, node: &str) {
        lock(&g.auto.overlay).remove(group);
        if let Some(from) = from.filter(|f| f != node) {
            g.auto.record(group, &from, node, SwitchReason::Manual);
        }
    }

    /// 用户采用了测速结果：在这个网络里也记住它。固定的节点不记，那是用户自己的选择。
    pub(super) fn remember_choice(g: &Inner, group: &str, node: &str) {
        let s = &g.settings;
        let Some(id) = g.store.current_id().filter(|_| s.smart.enabled && s.smart.auto_best && s.smart.remember) else { return };
        let pinned = s.smart_groups.get(id).and_then(|p| p.get(group)).is_some_and(|p| p.pinned);
        let is_node = Self::active_profile(g).is_ok_and(|p| p.seq("proxies").iter().any(|v| v["name"].as_str() == Some(node)));
        if !pinned && is_node {
            lock(&g.auto.memory).remember(id, group, node, smart::unix_now());
        }
    }

    /// 界面层告知当前网络的特征（网关等；没有网络时传空）。只保存哈希。
    /// 电脑上每秒调用一次，据此发现换了网络或刚睡醒；安卓只在网络变化时调用。
    pub fn set_network(&self, id: &str) {
        let id = id.trim();
        let g = self.lock();
        if lock(&g.auto.memory).set_current(id) {
            g.auto.network_changes.fetch_add(1, Ordering::Relaxed);
        }
        let stale = lock(&g.auto.idle).note(id, SystemTime::now());
        if stale {
            self.drop_idle(g);
        }
    }

    /// 丢掉内核里空闲的旧连接：按同样的设置热重载，内核会换上全新的节点对象，正在用的连接不受影响。
    /// 没有「保留连接」时，内核自己很快就会清理。安卓的内核不能热重载，但那里断网时系统会关掉旧网络上的连接，
    /// 睡眠由后台线程检查（[`Worker::recheck_idle`]）。
    fn drop_idle(&self, mut g: MutexGuard<'_, Inner>) {
        let reloadable = g.running.as_ref().is_some_and(|r| r.tun_fd.is_none());
        let kept = smart::idle_secs(&g.settings, false).is_some() && Self::active_profile(&g).is_ok_and(|p| !smart::anytls_nodes(&p).is_empty());
        if !reloadable || !kept {
            return;
        }
        match Self::reload_if_running(&mut g) {
            Ok(false) => crate::applog::log("换了网络或刚唤醒，已清掉空闲的旧连接"),
            Ok(true) => {
                drop(g);
                let _ = self.connect();
            }
            Err(e) => {
                crate::applog::log(format!("清理空闲的旧连接失败：{e}"));
                Self::sync_auto(&g, g.running.is_some());
            }
        }
    }

    pub(super) fn current_network(&self) -> String {
        let auto = self.lock().auto.clone();
        let m = lock(&auto.memory);
        m.current().to_owned()
    }

    /// 忘掉所有网络的最快节点。
    pub fn clear_network_memory(&self) {
        let auto = self.lock().auto.clone();
        lock(&auto.memory).clear();
        auto.touch();
    }

    /// 设置一个分组由自动选路管理（可指定国家），或固定在用户所选的节点。
    pub fn set_group_policy(&self, group: &str, policy: GroupPolicy) -> Result<()> {
        let mut g = self.lock();
        let Some(id) = g.store.current_id().map(str::to_owned) else { return Ok(()) };
        g.auto.invalidate();
        g.settings.smart_groups.entry(id).or_default().insert(group.to_owned(), policy);
        Self::save_settings(&g)?;
        Self::settle_auto(&g);
        Self::sync_auto(&g, g.running.is_some());
        Ok(())
    }

    /// 自动选路的状态变化计数；变了就重新读取 [`Engine::smart_status`] 与分组。
    pub fn smart_generation(&self) -> u64 {
        self.lock().auto.generation.load(Ordering::Relaxed)
    }

    pub fn smart_status(&self) -> SmartStatus {
        let (auto, groups, slow_sites) = {
            let g = self.lock();
            let policies = g.store.current_id().and_then(|id| g.settings.smart_groups.get(id).cloned()).unwrap_or_default();
            let profile = Self::active_profile(&g).ok();
            let overlay = lock(&g.auto.overlay);
            let groups = profile.map(|p| {
                let names = p.seq("proxy-groups").iter().filter(|v| v["type"].as_str() == Some("select")).filter_map(|v| v["name"].as_str());
                names
                    .map(|n| {
                        let policy = policies.get(n).cloned().unwrap_or_default();
                        SmartGroup { name: n.into(), pinned: policy.pinned, region: policy.region, temporary: overlay.get(n).is_some_and(|o| o.temporary) }
                    })
                    .collect()
            });
            (g.auto.clone(), groups.unwrap_or_default(), Self::slow_sites(&g))
        };
        let log = lock(&auto.log);
        let now = smart::unix_now();
        use SwitchReason::{Failed, Faster, Recovered, Region, Remembered, Slow};
        SmartStatus {
            groups,
            events: log.events.iter().rev().filter(|e| matches!(e.reason, Failed | Slow | Faster | Recovered | Remembered | Region)).take(50).cloned().collect(),
            timeline: timeline(&log.events, now),
            rescued: log.events.iter().filter(|e| e.at > now - DAY && matches!(e.reason, Failed | Slow)).count() as u32,
            parallel: lock(&auto.parallel).clone(),
            networks: lock(&auto.memory).count() as u32,
            slow_sites,
        }
    }

    /// 清空切换记录与时间线。
    pub fn clear_smart_log(&self) {
        let auto = self.lock().auto.clone();
        let mut log = lock(&auto.log);
        // 保留主分组当前这一段的起点，时间线从现在重新开始
        let open = timeline(&log.events, smart::unix_now() + 1).pop().filter(|_| log.events.last().is_some_and(|e| e.reason != SwitchReason::Stop));
        let group = log.events.iter().rev().find(|e| e.reason == SwitchReason::Start).map(|e| e.group.clone());
        log.events.clear();
        if let (Some(s), Some(group)) = (open, group) {
            log.events.push(SwitchEvent { at: smart::unix_now(), group, from: String::new(), to: s.node, reason: SwitchReason::Start });
        }
        auto.save_log(&log);
        drop(log);
        auto.touch();
    }

    pub(super) fn spawn_auto(&self, auto: Arc<Shared>, ctl: Controller, stop: Arc<AtomicBool>) {
        let w = self.auto_worker(auto, ctl, stop);
        std::thread::Builder::new().name("caral-auto".into()).spawn(move || w.run()).expect("创建自动选路线程失败");
    }

    fn auto_worker(&self, auto: Arc<Shared>, ctl: Controller, stop: Arc<AtomicBool>) -> Worker {
        let changes = auto.network_changes.load(Ordering::Relaxed);
        Worker {
            ctl,
            stop,
            conns: self.conns.clone(),
            speed: self.smart.clone(),
            auto,
            epoch: 0,
            topo: Topo::default(),
            topo_at: None,
            groups: HashMap::new(),
            known: HashMap::new(),
            cooldown: HashMap::new(),
            compares: Budget::new(6, Duration::from_secs(3600)),
            quiet_until: None,
            started: false,
            multi: MultiState::default(),
            network: changes,
            recall: None,
            polled: None,
        }
    }
}

/// 订阅里的节点服务器 → 节点名（同一服务器可能有多个节点）。
fn servers(p: &Profile) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for v in p.seq("proxies") {
        let port = v["port"].as_u64().map(|n| n.to_string()).or_else(|| v["port"].as_str().map(str::to_owned));
        if let (Some(name), Some(server), Some(port)) = (v["name"].as_str(), v["server"].as_str(), port) {
            let host = if server.contains(':') { format!("[{server}]") } else { server.to_owned() };
            out.entry(format!("{host}:{port}")).or_default().push(name.to_owned());
        }
    }
    out
}

/// 分组之间的引用关系与各分组当前的节点。
#[derive(Default)]
struct Topo {
    /// 分组 → 真正选中节点的那个手动分组
    leaf: HashMap<String, String>,
    /// 手动分组 → 当前节点
    now: HashMap<String, String>,
    /// 手动分组 → 其中的节点
    members: HashMap<String, Vec<String>>,
}

impl Topo {
    /// `regions`：由我们挑选节点的地区分组，虽然也是隐藏的。
    fn read(all: &Value, regions: &HashSet<String>) -> Self {
        let mut t = Self::default();
        for (name, v) in all.as_object().into_iter().flatten().filter(|(n, v)| v["all"].is_array() && *n != "GLOBAL") {
            let mut at = name.as_str();
            let mut seen = HashSet::new();
            while seen.insert(at) {
                let Some(next) = all[at]["now"].as_str() else { break };
                if smart::is_node(all, next) {
                    // 由 url-test 等分组自己挑的节点不归我们管
                    if all[at]["type"] == "Selector" {
                        t.leaf.insert(name.clone(), at.to_owned());
                    }
                    break;
                }
                at = next;
            }
            // 隐藏分组只用来找到它跟随的分组（失败日志里写的是它的名字），自己不参与自动选路
            if t.leaf.get(name).is_some_and(|l| is_internal_group(l) && !regions.contains(l)) {
                t.leaf.remove(name);
            } else if t.leaf.get(name) == Some(name) {
                t.now.insert(name.clone(), v["now"].as_str().unwrap_or_default().to_owned());
                let nodes = v["all"].as_array().into_iter().flatten().filter_map(Value::as_str);
                t.members.insert(name.clone(), nodes.filter(|n| smart::is_real_node(all, n)).map(str::to_owned).collect());
            }
        }
        t
    }
}

/// 切换后逐步断开旧节点上的空闲连接，让应用用新节点重连；正在传输的保留。
struct Drain {
    node: String,
    until: Instant,
    /// 旧节点已确认不可用：没有数据的连接很快断开
    dead: bool,
}

struct GroupState {
    node: String,
    /// 最近一次更换节点的时间；None 表示连接以来没换过
    since: Option<Instant>,
    used: Option<Instant>,
    fails: Failures,
    streaks: Streaks,
    slow: SlowWatch,
    /// 变慢检查用过的最近一次连接数据
    slow_at: Option<Instant>,
    next_health: Instant,
    next_round: Instant,
    next_confirm: Instant,
    /// 确认时节点又好了的时间：反复抖动的节点也要换掉
    flaky: Vec<Instant>,
    /// 临时切换后，原节点连续检查正常的次数
    base_ok: u32,
    screened: bool,
    switches: Budget,
    drain: Option<Drain>,
}

impl GroupState {
    fn new(node: &str, now: Instant, t: &Timing) -> Self {
        Self {
            node: node.to_owned(),
            since: None,
            used: None,
            fails: Failures::default(),
            streaks: Streaks::default(),
            slow: SlowWatch::default(),
            slow_at: None,
            next_health: now + t.health,
            next_round: now + t.recheck,
            next_confirm: now,
            flaky: Vec::new(),
            base_ok: 0,
            screened: false,
            switches: Budget::new(2, Duration::from_secs(3600)),
            drain: None,
        }
    }

    fn used_within(&self, now: Instant, d: Duration) -> bool {
        self.used.is_some_and(|t| now.saturating_duration_since(t) <= d)
    }
}

/// 多节点并行的状态
#[derive(Default)]
struct MultiState {
    /// 按哪个版本的配置分配的节点
    epoch: u64,
    /// 下一次重新挑选节点的时间
    next: Option<Instant>,
    used: Option<Instant>,
    picked: Option<Instant>,
    /// 有连接失败：至少隔多久（距上次挑选）重新挑选。内核会自己绕开坏节点，这里换一个补上
    recheck: Option<Duration>,
}

struct Worker {
    ctl: Controller,
    stop: Arc<AtomicBool>,
    conns: Arc<Mutex<ConnStore>>,
    speed: Arc<smart::Runtime>,
    auto: Arc<Shared>,
    epoch: u64,
    topo: Topo,
    topo_at: Option<Instant>,
    /// 手动分组 → 状态
    groups: HashMap<String, GroupState>,
    /// 节点最近一次的延迟；None 表示不通
    known: HashMap<String, Option<u32>>,
    cooldown: HashMap<String, Instant>,
    /// 变慢时的下载对比次数（费流量，限制每小时几次）
    compares: Budget,
    quiet_until: Option<Instant>,
    started: bool,
    multi: MultiState,
    /// 已经处理到第几次网络变化
    network: u64,
    /// 要用回记住的节点：从什么时候开始等的
    recall: Option<Instant>,
    /// 最近一次读到连接数据的时间
    polled: Option<Instant>,
}

impl Worker {
    fn run(mut self) {
        let mut alive = Instant::now();
        while !self.stop.load(Ordering::Relaxed) {
            let t = *lock(&self.auto.timing);
            let wall = SystemTime::now();
            std::thread::sleep(t.tick);
            // 睡眠唤醒、切换网络后的头几秒连接普遍失败，不是节点的问题
            let slept = wall.elapsed().unwrap_or_default();
            if slept > t.tick + Duration::from_secs(5) {
                self.quiet_until = Some(Instant::now() + Duration::from_secs(15));
            }
            let cfg = lock(&self.auto.cfg).clone();
            if slept > PHONE_NAP && !cfg.idle_nodes.is_empty() {
                self.recheck_idle(&cfg);
            }
            let now = Instant::now();
            if !cfg.on {
                if std::mem::take(&mut self.started) {
                    self.auto.close_timeline();
                }
                self.groups.clear();
                self.epoch = 0;
                self.step_multi(&cfg, &[], &t); // 清掉界面上的节点
                self.recall = None;
                continue;
            }
            if cfg.epoch != self.epoch || self.topo_at.is_none_or(|at| now.saturating_duration_since(at) > Duration::from_secs(60)) {
                self.refresh(&cfg, now, &t);
            }
            if now.saturating_duration_since(alive) > Duration::from_secs(60) {
                alive = now;
                let mut log = lock(&self.auto.log);
                log.alive = smart::unix_now();
                self.auto.save_log(&log);
            }
            let changes = self.auto.network_changes.load(Ordering::Relaxed);
            if changes != self.network {
                self.network = changes;
                self.network_changed(now, &t);
            }
            let (fails, live) = {
                let mut c = lock(&self.conns);
                self.polled = c.polled();
                (c.take_dial_fails(), c.live_use())
            };
            if !cfg.active {
                continue;
            }
            if self.quiet_until.is_some_and(|q| now < q) {
                continue;
            }
            if self.recall.is_some() {
                self.recall_nodes(&cfg, now);
            }
            for f in fails {
                if cfg.multi.as_ref().is_some_and(|m| m.group == f.group) {
                    // 明确连不上节点时快一些；其他失败也可能是网站的问题
                    let wait = Duration::from_secs(if f.server.is_some() { 10 } else { 30 });
                    self.multi.recheck = Some(self.multi.recheck.map_or(wait, |w| w.min(wait)));
                    continue;
                }
                let Some(leaf) = self.topo.leaf.get(&f.group) else { continue };
                let Some(g) = self.groups.get_mut(leaf) else { continue };
                // 报错的是换掉之前的节点：不算到现在的节点头上
                let stale = f.server.as_ref().and_then(|s| cfg.servers.get(s)).is_some_and(|n| !n.contains(&g.node));
                if !stale {
                    g.fails.push(f.at, f.server.is_some(), &f.host);
                }
            }
            let names: Vec<String> = self.groups.keys().cloned().collect();
            for name in names {
                if self.stop.load(Ordering::Relaxed) {
                    return;
                }
                self.step(&cfg, &name, &live, &t);
            }
            self.step_multi(&cfg, &live, &t);
        }
    }

    /// 手机睡了一阵，正在用的节点留着的空闲连接可能已经失效，而内核并不知道。先试一条；
    /// 不通就同时多占几条，让内核发现并关掉它们，免得应用的请求撞上。
    fn recheck_idle(&self, cfg: &Cfg) {
        let live = lock(&self.conns).live_use();
        let used = live.iter().filter_map(|c| c.chain.last()).chain(self.topo.now.values());
        let nodes: HashSet<&String> = used.filter(|n| cfg.idle_nodes.contains(*n)).collect();
        std::thread::scope(|s| {
            for node in nodes {
                s.spawn(move || {
                    let works = |tests: usize| self.delay(cfg, &vec![node.clone(); tests], IDLE_TEST_MS).iter().any(|(_, d)| d.is_some());
                    if !works(1) {
                        works(8);
                        works(1); // 界面上显示的是最近一次结果，别停在「超时」
                    }
                });
            }
        });
    }

    /// 重新读取分组关系与当前节点。
    fn refresh(&mut self, cfg: &Cfg, now: Instant, t: &Timing) {
        let Ok(all) = self.ctl.proxies() else { return };
        self.topo = Topo::read(&all["proxies"], &cfg.regions);
        self.topo_at = Some(now);
        self.epoch = cfg.epoch;
        self.groups.retain(|g, _| self.topo.now.contains_key(g));
        for (g, node) in &self.topo.now {
            let known = self.groups.get(g).map(|s| s.node != *node);
            if known != Some(false) {
                let mut s = GroupState::new(node, now, t);
                s.since = known.map(|_| now); // 用户刚换的节点先用一阵再说
                self.groups.insert(g.clone(), s);
            }
        }
        if cfg.smart
            && !self.started
            && let Some(leaf) = self.topo.leaf.get(&cfg.main)
        {
            self.started = true;
            self.recall = Some(now);
            self.auto.record(leaf, "", &self.topo.now[leaf], SwitchReason::Start);
        }
    }

    /// 换了网络：之前测的延迟、冷却都不算数，各节点重新摸底。
    fn network_changed(&mut self, now: Instant, t: &Timing) {
        self.known.clear();
        self.cooldown.clear();
        self.multi = MultiState::default();
        for g in self.groups.values_mut() {
            let drain = g.drain.take();
            *g = GroupState::new(&g.node.clone(), now, t);
            g.drain = drain;
        }
        // 刚连上新网络时普遍连不通，先等一下
        self.quiet_until = Some(now + Duration::from_secs(3));
        self.recall = Some(now);
    }

    /// 用回上次在这个网络里最快的节点。网络还没就绪时稍后再试，最多等半分钟。
    fn recall_nodes(&mut self, cfg: &Cfg, now: Instant) {
        let waited = self.recall.map_or(Duration::ZERO, |s| now.saturating_duration_since(s));
        let (network, wanted) = {
            let m = lock(&self.auto.memory);
            let at = smart::unix_now();
            let wanted: Vec<(String, String)> =
                self.topo.now.keys().filter(|g| !cfg.regions.contains(*g)).filter_map(|g| Some((g.clone(), m.recall(&cfg.profile, g, at)?.to_owned()))).collect();
            (m.current().to_owned(), wanted)
        };
        // 刚启动时界面层可能还没告知是哪个网络
        if network.is_empty() && waited < Duration::from_secs(5) {
            return;
        }
        let mut retry = false;
        for (group, node) in wanted.into_iter().filter(|_| cfg.remember) {
            let policy = cfg.policies.get(&group).cloned().unwrap_or_default();
            let current = self.topo.now[&group].clone();
            if policy.pinned || node == current {
                continue;
            }
            let base = lock(&self.auto.overlay).get(&group).map_or_else(|| cfg.selections.get(&group).unwrap_or(&current).clone(), |o| o.base.clone());
            if !self.scope(cfg, &group, &base, &policy.region).contains(&node) {
                continue; // 订阅里没有了，或不在现在允许的范围里
            }
            let results = self.delay(cfg, &[current.clone(), node.clone()], 3000);
            self.known.extend(results.iter().cloned());
            let of = |n: &str| results.iter().find(|(r, _)| r == n).and_then(|(_, d)| *d);
            match (of(&current), of(&node)) {
                (None, None) => retry = true,
                (Some(c), Some(d)) if much_faster(d, c) => {} // 现在明显不如当前节点
                (_, Some(_)) => {
                    self.switch(cfg, &group, &current, &node, SwitchReason::Remembered, false);
                }
                _ => {}
            }
        }
        if retry && waited < Duration::from_secs(30) {
            self.quiet_until = Some(now + Duration::from_secs(2));
        } else {
            self.recall = None;
        }
    }

    fn step(&mut self, cfg: &Cfg, name: &str, live: &[LiveUse], t: &Timing) {
        let now = Instant::now();
        // 地区分组：成员就是这个地区的节点，全部可选
        let region = cfg.regions.contains(name);
        let policy = if region { GroupPolicy { pinned: false, region: "*".into() } } else { cfg.policies.get(name).cloned().unwrap_or_default() };
        let auto = region || (cfg.auto_best && !policy.pinned);
        let node = self.groups[name].node.clone();
        let overlay = lock(&self.auto.overlay).get(name).cloned();
        let base = overlay.as_ref().map_or_else(|| cfg.selections.get(name).unwrap_or(&node).clone(), |o| o.base.clone());
        let scope = self.scope(cfg, name, &base, if auto { &policy.region } else { "" });

        let on_node = |c: &&LiveUse, n: &str| c.chain.iter().any(|x| x == name) && c.chain.last().is_some_and(|x| x == n);
        let mine: Vec<&LiveUse> = live.iter().filter(|c| on_node(c, &node)).collect();
        let g = self.groups.get_mut(name).expect("状态已建立");
        if mine.iter().any(|c| c.idle < Duration::from_secs(5)) {
            if region && !g.used_within(now, Duration::from_secs(90)) {
                // 闲置了一阵又开始用：节点可能已经变了，马上检查，不等下一次定时
                g.next_health = now;
                g.next_round = g.next_round.min(now + Duration::from_secs(5));
            }
            g.used = Some(now);
        }
        if let Some(d) = &g.drain {
            let (until, idle) = (d.until, Duration::from_secs(if d.dead { 3 } else { 10 }));
            // SSH 等空闲很久也不该断；节点已经不通时断开反而更快恢复
            let old = live.iter().filter(|c| on_node(c, &d.node) && c.idle >= idle && (d.dead || c.port != "22")).take(8);
            for c in old {
                let _ = self.ctl.close_connection(&c.id);
            }
            if now >= until {
                g.drain = None;
            }
        }

        if !cfg.auto_best && !cfg.failover && !region {
            return;
        }
        // 刚选中、刚连接或换了网络：不等有流量，先把最快的挑出来
        if region && !self.groups[name].screened {
            if now >= self.groups[name].next_confirm {
                self.pick_fastest(cfg, name, &node, &scope, t);
            }
            return;
        }
        // 用户指定了国家，而现在的节点不在其中：立即换过去
        if auto && !policy.region.is_empty() && !scope.is_empty() && !scope.contains(&node) {
            self.screen(cfg, name, &scope);
            if let Some(to) = self.best(&scope, &node) {
                self.switch(cfg, name, &node, &to, SwitchReason::Region, false);
            }
            return;
        }
        let used = self.groups[name].used_within(now, Duration::from_secs(90));
        if scope.len() < 2 || (!used && !self.groups.get_mut(name).unwrap().fails.suspicious(now)) {
            return;
        }
        // 第一次用到时摸一遍底，之后出故障才有现成的备用节点
        if !self.groups[name].screened {
            self.screen(cfg, name, &scope);
            return;
        }

        if cfg.failover || region {
            let g = self.groups.get_mut(name).unwrap();
            // 发出请求后一直没有回应。涉及多个网站才算，只有一个时是对方的问题
            let silent: HashSet<&str> =
                mine.iter().filter(|c| c.upload > 0 && c.download == 0 && (5..30).contains(&c.age.as_secs())).map(|c| c.host.as_str()).collect();
            let stalled = silent.len() >= 3
                && !mine.iter().any(|c| c.download > 0 && c.idle < Duration::from_secs(5));
            // 节点正在正常传数据：满载时测延迟超时、个别网站打不开都很正常，只有明确连不上节点服务器才算数
            let busy = mine.iter().any(|c| c.down_speed > 50_000 && c.idle < Duration::from_secs(3));
            let mut doubt = if busy { g.fails.node_down(now) } else { g.fails.suspicious(now) || stalled };
            if now >= g.next_health {
                g.next_health = now + t.health;
                let d = self.delay(cfg, std::slice::from_ref(&node), 3000).pop().and_then(|(_, d)| d);
                self.known.insert(node.clone(), d);
                doubt |= d.is_none() && !busy;
                // 固定的节点临时换下来后，连续正常一段时间再换回去
                if let Some(o) = overlay.as_ref().filter(|o| o.temporary && !auto) {
                    let ok = self.delay(cfg, std::slice::from_ref(&o.base), 3000).pop().is_some_and(|(_, d)| d.is_some());
                    let g = self.groups.get_mut(name).unwrap();
                    g.base_ok = if ok { g.base_ok + 1 } else { 0 };
                    if g.base_ok >= 5 {
                        self.switch(cfg, name, &node, &o.base, SwitchReason::Recovered, false);
                        return;
                    }
                }
            }
            if doubt && now >= self.groups[name].next_confirm && self.confirm(cfg, name, &node, &scope, !auto) {
                return;
            }
        }
        if !auto {
            return;
        }

        // 用着用着变慢
        let g = self.groups.get_mut(name).unwrap();
        if let Some(at) = self.polled.filter(|p| g.slow_at != Some(*p)) {
            g.slow_at = Some(at);
            let flows: Vec<Flow> = live.iter().map(|c| Flow { id: &c.id, host: &c.host, down: c.download, up: c.upload, mine: on_node(&c, &node) }).collect();
            if let Some(slow) = g.slow.tick(at, &flows)
                && self.compare(cfg, name, &node, &scope, &slow)
            {
                return;
            }
        }

        // 定期择优
        // 正在大量下载时先不比：当前节点被占用，测出来偏慢
        let loaded = mine.iter().map(|c| c.down_speed).sum::<u64>() > 1_000_000;
        let g = self.groups.get_mut(name).unwrap();
        if !loaded && now >= g.next_round && g.since.is_none_or(|s| now.saturating_duration_since(s) >= t.dwell) {
            self.round(cfg, name, &node, &scope, t);
        }
    }

    /// 多节点并行：从主分组可用的范围里挑最快的几个节点，分给各个槽位。
    /// 首次、使用中每 10 分钟、以及有节点连不上时重新挑选。已有的连接不受影响。
    fn step_multi(&mut self, cfg: &Cfg, live: &[LiveUse], t: &Timing) {
        let Some(m) = cfg.multi.as_ref().filter(|_| cfg.on) else {
            if !std::mem::take(&mut *lock(&self.auto.parallel)).is_empty() {
                self.auto.touch();
            }
            self.multi = MultiState::default();
            return;
        };
        let now = Instant::now();
        if live.iter().any(|c| c.idle < Duration::from_secs(5) && c.chain.contains(&m.group)) {
            self.multi.used = Some(now);
        }
        let used = self.multi.used.is_some_and(|u| now.saturating_duration_since(u) < Duration::from_secs(90));
        let due = self.multi.next.is_none_or(|n| now >= n) && used;
        let broken = self.multi.recheck.is_some_and(|w| self.multi.picked.is_none_or(|p| now.saturating_duration_since(p) > w));
        if self.multi.epoch == cfg.epoch && !due && !broken {
            return;
        }
        let Some(leaf) = self.topo.leaf.get(&cfg.main).cloned() else { return };
        let node = self.topo.now[&leaf].clone();
        self.multi.epoch = cfg.epoch;
        self.multi.next = Some(now + t.round);
        self.multi.picked = Some(now);
        self.multi.recheck = None;

        let policy = cfg.policies.get(&leaf).cloned().unwrap_or_default();
        let base = lock(&self.auto.overlay).get(&leaf).map_or_else(|| cfg.selections.get(&leaf).unwrap_or(&node).clone(), |o| o.base.clone());
        let region = if cfg.auto_best && !policy.pinned { policy.region.as_str() } else { "" };
        let scope = self.scope(cfg, &leaf, &base, region);
        let mut nodes = vec![node.clone()];
        nodes.extend(self.backups(&scope, &node).into_iter().take(9));
        let results = self.delay(cfg, &nodes, 3000);
        self.known.extend(results.iter().cloned());
        let mut alive: Vec<(String, u32)> = results.into_iter().filter_map(|(n, d)| Some((n, d?))).collect();
        alive.sort_by_key(|(_, d)| *d);
        let Some(limit) = alive.first().map(|(_, d)| d * 2 + 100) else { return }; // 全部不通：多半是断网，保持原样
        // 慢很多的节点会拖累分到它的那几个连接，宁可少用一个
        let picked: Vec<String> = alive.into_iter().filter(|(_, d)| *d <= limit).take(3).map(|(n, _)| n).collect();
        let current = lock(&self.auto.cfg);
        if current.epoch != cfg.epoch {
            self.multi.epoch = 0; // 配置刚变，下一轮按新配置再来
            return;
        }
        for i in 0..MULTI_SLOTS {
            let _ = self.ctl.select(&m.slot(i), &picked[i % picked.len()]);
        }
        drop(current);
        *lock(&self.auto.parallel) = picked;
        self.auto.touch();
    }

    /// 可以换过去的节点（含当前节点）。看不出地区的节点可能在任何国家，除非用户明确选了「全部」，否则不自动切换。
    fn scope(&self, cfg: &Cfg, group: &str, base: &str, want: &str) -> Vec<String> {
        let regions = self.auto.regions(&cfg.profile);
        let want = match want {
            "*" => None,
            "" => match regions.of(base) {
                Some(r) => Some(r),
                None => return Vec::new(),
            },
            r => Some(r.to_owned()),
        };
        let nodes = self.topo.members.get(group).into_iter().flatten();
        nodes.filter(|n| want.as_ref().is_none_or(|w| regions.code(n) == *w)).cloned().collect()
    }

    fn cooling(&self, node: &str) -> bool {
        self.cooldown.get(node).is_some_and(|until| Instant::now() < *until)
    }

    /// 备用节点：已知可用的按延迟从低到高，其余在后。
    fn backups(&self, scope: &[String], node: &str) -> Vec<String> {
        let mut v: Vec<&String> = scope.iter().filter(|n| *n != node && !self.cooling(n)).collect();
        v.sort_by_key(|n| match self.known.get(*n) {
            Some(Some(d)) => (0, *d),
            None => (1, 0),
            Some(None) => (2, 0),
        });
        v.into_iter().cloned().collect()
    }

    fn best(&self, scope: &[String], node: &str) -> Option<String> {
        self.backups(scope, node).into_iter().find(|n| matches!(self.known.get(n), Some(Some(_))))
    }

    /// 测延迟（限制并发），断开连接时提前结束。
    fn delay(&self, cfg: &Cfg, nodes: &[String], timeout_ms: u32) -> Vec<(String, Option<u32>)> {
        let next = AtomicUsize::new(0);
        let out = Mutex::new(Vec::with_capacity(nodes.len()));
        std::thread::scope(|s| {
            for _ in 0..nodes.len().min(16) {
                s.spawn(|| {
                    while let Some(n) = nodes.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if self.stop.load(Ordering::Relaxed) {
                            return;
                        }
                        let d = self.ctl.proxy_delay(n, &cfg.test_url, timeout_ms).ok().flatten().filter(|d| *d > 0);
                        lock(&out).push((n.clone(), d));
                    }
                });
            }
        });
        out.into_inner().unwrap_or_else(|e| e.into_inner())
    }

    fn screen(&mut self, cfg: &Cfg, name: &str, scope: &[String]) {
        self.known.extend(self.delay(cfg, scope, 3000));
        if let Some(g) = self.groups.get_mut(name) {
            g.screened = true;
        }
    }

    /// 地区分组：测全部节点，用延迟最低的。全都不通时过一会儿再试。
    fn pick_fastest(&mut self, cfg: &Cfg, name: &str, node: &str, scope: &[String], t: &Timing) {
        let results = self.delay(cfg, scope, 3000);
        self.known.extend(results.iter().cloned());
        let now = Instant::now();
        let current = results.iter().find(|(n, _)| n == node).and_then(|(_, d)| *d);
        let fastest = results.into_iter().filter_map(|(n, d)| Some((n, d?))).min_by_key(|(n, d)| (self.cooling(n), *d)); // 刚出过故障的排在后面，没有别的才用
        let Some((to, delay)) = fastest else {
            let g = self.groups.get_mut(name).unwrap();
            // 没有应用在用时少测几次，省电省流量
            g.next_confirm = now + if g.used_within(now, Duration::from_secs(90)) { RETRY_ALL } else { RETRY_ALL * 6 };
            self.auto.set_region_node(name, None);
            return;
        };
        // 相差无几时不换，已有的连接不用动
        if to != node && current.is_none_or(|c| delay + 20 <= c) && !self.switch(cfg, name, node, &to, SwitchReason::Faster, false) {
            return; // 配置刚变，按新配置再来
        }
        let g = self.groups.get_mut(name).unwrap();
        (g.screened, g.since, g.next_round) = (true, None, now + t.recheck);
        let node = g.node.clone();
        self.auto.set_region_node(name, Some(&node));
    }

    /// 怀疑节点故障：同时测当前节点与几个备用节点，据此决定。返回是否切换了。
    fn confirm(&mut self, cfg: &Cfg, name: &str, node: &str, scope: &[String], temporary: bool) -> bool {
        let region = cfg.regions.contains(name);
        let mut nodes = vec![node.to_owned()];
        let mut rest = self.backups(scope, node);
        nodes.extend(rest.drain(..rest.len().min(3)));
        let mut results = self.delay(cfg, &nodes, CONFIRM_TIMEOUT_MS);
        // 地区里还有别的节点就继续找，直到找到能用的
        if region && results.iter().all(|(_, d)| d.is_none()) {
            rest = scope.iter().filter(|n| !nodes.contains(n)).cloned().collect(); // 含刚出过故障、可能已经恢复的
            results.extend(self.delay(cfg, &rest, CONFIRM_TIMEOUT_MS));
        }
        self.known.extend(results.iter().cloned());
        let current = results.iter().find(|(n, _)| n == node).and_then(|(_, d)| *d);
        let backups: Vec<_> = results.into_iter().filter(|(n, _)| n != node).collect();
        let now = Instant::now();
        let g = self.groups.get_mut(name).unwrap();
        g.next_confirm = now + Duration::from_secs(3);
        let down = g.fails.node_down(now);
        g.fails.clear();
        let mut verdict = judge(current, &backups);
        // 没有明确连不上节点的证据时，可能只是网络卡了几秒：再测一次
        if matches!(verdict, Verdict::Switch(_)) && !down {
            let again = self.delay(cfg, std::slice::from_ref(&nodes[0]), 3000).pop().and_then(|(_, d)| d);
            if again.is_some() {
                self.known.insert(node.to_owned(), again);
                verdict = Verdict::Fine;
            }
        }
        let g = self.groups.get_mut(name).unwrap();
        if verdict == Verdict::Fine && down {
            // 一分钟内第三次「又好了」：节点反复抖动，也换掉
            g.flaky.retain(|t| now.saturating_duration_since(*t) < Duration::from_secs(60));
            g.flaky.push(now);
            if g.flaky.len() >= 3 {
                verdict = judge(None, &backups);
            }
        }
        match verdict {
            Verdict::Switch(to) => {
                self.cooldown.insert(node.to_owned(), now + COOLDOWN);
                self.switch(cfg, name, node, &to, SwitchReason::Failed, temporary)
            }
            Verdict::Offline if region => {
                // 整个地区都不通，或本机断网：隔一会儿把全部节点再测一遍
                let g = self.groups.get_mut(name).unwrap();
                (g.screened, g.next_confirm) = (false, now + RETRY_ALL);
                self.auto.set_region_node(name, None);
                false
            }
            Verdict::Fine | Verdict::Offline => false,
        }
    }

    /// 经各节点依次下载一小段，返回速度；`enough` 对第一个节点的结果返回 true 时不再测后面的，省流量。
    /// 次数用完、或用户正在手动测速时返回 None。
    fn sample(&mut self, cfg: &Cfg, nodes: [&str; 2], enough: impl Fn(Measured) -> bool) -> Option<(Measured, Measured)> {
        let now = Instant::now();
        if !self.compares.available(now) {
            return None;
        }
        let src = SpeedSource::open(&self.speed, &self.ctl, cfg.route.as_ref()?, cfg.port, &cfg.speed_url).ok()?;
        self.compares.spend(now);
        let first = src.sample(nodes[0], &self.stop).unwrap_or(Measured::FAILED);
        let second = if enough(first) { Measured::FAILED } else { src.sample(nodes[1], &self.stop).unwrap_or(Measured::FAILED) };
        Some((first, second))
    }

    /// 怀疑变慢：各下载一小段，备用节点明显更快才换。返回是否切换了。
    fn compare(&mut self, cfg: &Cfg, name: &str, node: &str, scope: &[String], slow: &Slow) -> bool {
        // 当前节点上还有下载在进行，它占用的也是这个节点的能力
        let using = self.groups[name].slow.speed();
        // 节点其实还能更快：是对方网站慢
        let fine = |m: Measured| m.rising || using + m.speed >= slow.before / 5 * 3;
        let kb = |n: u64| n / 1024;
        let log = |why: String| crate::applog::log(format!("自动选路：下载从 {} 降到 {} KB/s，{why}", kb(slow.before), kb(slow.now)));
        let result = match self.best(scope, node) {
            None => Err("没有可用的备用节点"),
            Some(b) => self.sample(cfg, [node, &b], fine).map(|r| (r, b)).ok_or("本小时的对比次数已用完，或正在手动测速"),
        };
        let now = Instant::now();
        let backup = match result {
            Err(why) => {
                log(format!("但{why}"));
                None
            }
            Ok(((mine, _), _)) if fine(mine) => {
                log(format!("但节点还能到 {} KB/s，是网站自己慢，不切换", kb(using + mine.speed)));
                self.groups.get_mut(name).unwrap().slow.accept(now, slow);
                return false;
            }
            Ok(((mine, other), b)) => {
                let better = other.speed > 0 && other.speed >= (using + mine.speed) / 2 * 3;
                log(format!("对比当前与备用节点：{} / {} KB/s{}", kb(using + mine.speed), kb(other.speed), if better { "" } else { "，不切换" }));
                better.then_some(b)
            }
        };
        let Some(backup) = backup else {
            self.groups.get_mut(name).unwrap().slow.postpone(now);
            return false;
        };
        self.cooldown.insert(node.to_owned(), now + COOLDOWN);
        self.switch(cfg, name, node, &backup, SwitchReason::Slow, false)
    }

    fn round(&mut self, cfg: &Cfg, name: &str, node: &str, scope: &[String], t: &Timing) {
        let mut nodes = vec![node.to_owned()];
        nodes.extend(self.backups(scope, node).into_iter().take(8));
        let results = self.delay(cfg, &nodes, 3000);
        self.known.extend(results.iter().cloned());
        let now = Instant::now();
        let current = results.iter().find(|(n, _)| n == node).and_then(|(_, d)| *d);
        let network = lock(&self.auto.memory).current().to_owned();
        let speeds = self.speed.recent_speeds(&cfg.profile, &network);
        let others: Vec<(String, u32)> = results.iter().filter(|(n, _)| n != node && speed_allows(&speeds, node, n)).filter_map(|(n, d)| Some((n.clone(), (*d)?))).collect();
        let g = self.groups.get_mut(name).unwrap();
        // 当前节点这轮没测通：交给故障检查处理
        let pick = current.and_then(|c| g.streaks.round(c, &others));
        g.next_round = now + if g.streaks.pending() { t.recheck } else { t.round };
        // 没有更快的：现在这个就是这个网络里最快的
        if current.is_some() && !g.streaks.pending() && cfg.remember && !cfg.regions.contains(name) {
            lock(&self.auto.memory).remember(&cfg.profile, name, node, smart::unix_now());
        }
        if let Some(to) = pick
            && g.switches.available(now)
        {
            // 延迟低不代表下载快：确认不会更慢再换。候选还在提速时没有测到上限，不算慢
            let slower = match self.sample(cfg, [node, &to], |_| false) {
                Some((current, other)) => other.speed == 0 || (!other.rising && other.speed < current.speed / 10 * 9),
                // 没法对比（次数用完等）：地区分组按延迟换，主线路等下一轮
                None if cfg.regions.contains(name) => false,
                None => return,
            };
            if slower {
                self.cooldown.insert(to, now + COOLDOWN * 3);
                return;
            }
            self.groups.get_mut(name).unwrap().switches.spend(now);
            self.switch(cfg, name, node, &to, SwitchReason::Faster, false);
        }
    }

    fn switch(&mut self, cfg: &Cfg, name: &str, from: &str, to: &str, reason: SwitchReason, temporary: bool) -> bool {
        let s = Switch { group: name.into(), from: from.into(), to: to.into(), reason, temporary };
        if !self.auto.commit(&self.ctl, cfg, &s) {
            return false;
        }
        let now = Instant::now();
        self.topo.now.insert(name.into(), to.into());
        let t = *lock(&self.auto.timing);
        let old = self.groups.remove(name);
        let mut g = GroupState::new(to, now, &t);
        g.since = Some(now);
        g.next_round = now + t.round;
        g.used = Some(now);
        g.screened = true;
        if reason == SwitchReason::Remembered {
            // 只是用回上次的结果，范围内其他节点还没测过，很快再比一轮
            (g.since, g.screened, g.next_round) = (None, false, now + t.recheck);
        }
        if let Some(old) = old {
            g.switches = old.switches;
        }
        // 只是找到更快的节点时旧节点仍然好用，让连接自然结束
        if matches!(reason, SwitchReason::Failed | SwitchReason::Slow) {
            g.drain = Some(Drain { node: from.into(), until: now + DRAIN, dead: reason == SwitchReason::Failed });
        }
        self.groups.insert(name.into(), g);
        true
    }
}

#[cfg(test)]
#[path = "engine_auto_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "engine_idle_tests.rs"]
mod idle_tests;
