//! 连接记录：活动连接（轮询内核 `/connections`）、已结束的连接（从活动列表消失的），
//! 以及拨号失败（解析内核警告日志）。这是诊断「为什么打不开 / 为什么慢」的数据来源。
//!
//! 不到 1 秒就结束的短连接，轮询看不到；内核为每条连接写的 info 日志能补上：
//! 日志里的连接先暂存，轮询在几秒内看到同一来源端口就合并（以轮询数据为准，带流量），否则记为已结束。

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::adstats::{AdStats, Hit};

/// 已结束的连接最多保留条数
const MAX_CLOSED: usize = 500;
/// 失败记录最多保留条数
const MAX_FAILED: usize = 200;
/// 日志里出现、但轮询还没看到的连接，等这么久再记为已结束
const PENDING_GRACE: Duration = Duration::from_secs(3);
/// 规则测试的试连在这段时间内不计入连接记录
const PROBE_TTL: Duration = Duration::from_secs(15);
/// 兜底域名最多保留个数，超出时淘汰最久没出现的
const MAX_FALLBACK: usize = 2000;
/// 兜底域名多久没再出现就清理（秒）
const FALLBACK_TTL_SECS: i64 = 90 * 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnState {
    #[default]
    Active,
    Closed,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Conn {
    /// 内核给的连接 ID；失败记录为 `failed-序号`
    pub id: String,
    pub state: ConnState,
    /// 域名；没有域名时为目标 IP
    pub host: String,
    pub port: String,
    /// tcp / udp
    pub network: String,
    /// 发起连接的进程名（内核能识别时）
    pub process: String,
    /// 命中的规则类型，配置文件写法（DOMAIN-SUFFIX、MATCH…）
    pub rule: String,
    pub rule_payload: String,
    /// 线路：从策略分组到最终节点，如 ["🚀 节点选择", "香港 01"]
    pub chain: Vec<String>,
    pub upload: u64,
    pub download: u64,
    /// 字节/秒，仅活动连接
    pub up_speed: u64,
    pub down_speed: u64,
    /// Unix 秒
    pub start: i64,
    pub end: Option<i64>,
    /// 失败原因，仅失败记录
    pub error: Option<String>,
    /// 来源地址（ip:端口），用于把日志与轮询到的同一条连接对应起来
    pub source: String,
}

/// 一次拨号失败，供自动选路判断节点是否故障。与失败记录不同，内核重试产生的每一条都算。
#[derive(Debug, Clone)]
pub struct DialFail {
    pub at: Instant,
    /// 规则命中的分组
    pub group: String,
    /// 连不上的节点服务器（地址:端口）；其他原因的失败为 None
    pub server: Option<String>,
    pub host: String,
}

/// 一条活动连接的使用情况，供自动选路判断。
#[derive(Debug, Clone)]
pub struct LiveUse {
    pub id: String,
    pub chain: Vec<String>,
    pub host: String,
    pub port: String,
    pub upload: u64,
    pub download: u64,
    pub down_speed: u64,
    /// 已建立多久
    pub age: Duration,
    /// 多久没有收发数据
    pub idle: Duration,
}

/// 落到兜底规则（MATCH）的域名汇总：没有命中任何具体规则、走了默认策略。AI 批量判断的对象。
/// 每出现一条新连接累计一次，持久化保存（见 [`ConnStore::take_fallback_if_dirty`]）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FallbackDomain {
    pub domain: String,
    /// 最近一次连接的端口
    pub port: String,
    /// 出现次数
    pub count: u32,
    pub last_seen: i64,
    /// 最近一次走的最终出口（节点名或 DIRECT / REJECT），用于推断当前大致走向
    pub exit: String,
    /// 最近一次发起连接的程序
    #[serde(default)]
    pub process: String,
    /// `today` 属于哪一天，见 [`local_day`]
    #[serde(default)]
    pub day: i32,
    #[serde(default)]
    pub today: u32,
}

impl FallbackDomain {
    /// 今天出现的次数。
    pub fn used_today(&self) -> u32 {
        if self.day == local_day() { self.today } else { 0 }
    }
}

/// 今天各分组的连接次数，持久化保存。只有分组名和次数，不含域名。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    day: i32,
    counts: HashMap<String, u32>,
}

#[derive(Default)]
pub struct ConnStore {
    live: HashMap<String, Conn>,
    /// 日志里出现、轮询尚未看到的连接
    pending: Vec<(Instant, Conn)>,
    closed: VecDeque<Conn>,
    failed: VecDeque<Conn>,
    last_poll: Option<Instant>,
    failed_seq: u64,
    /// 规则测试发起的试连（来源地址 → 发起时间）：日志结果交给测试，不计入连接记录
    probe_sources: HashMap<String, Instant>,
    probe_results: HashMap<String, Conn>,
    /// 兜底域名（持久化），按域名累计
    fallback: HashMap<String, FallbackDomain>,
    fallback_dirty: bool,
    usage: Usage,
    ads: AdStats,
    ads_dirty: bool,
    dial_fails: VecDeque<DialFail>,
    /// 活动连接 → （首次看到, 最近一次有数据）
    activity: HashMap<String, (Instant, Instant)>,
    /// 最近一次读到连接数据的时间
    polled: Option<Instant>,
}

impl ConnStore {
    /// 用一次 `/connections` 的结果更新：新连接加入、已有连接更新流量与速度、消失的连接移入已结束。
    pub fn apply_snapshot(&mut self, v: &Value) {
        self.apply_snapshot_at(v, Instant::now());
    }

    /// 最近一次读到连接数据的时间：两次之间 [`Self::live_use`] 的流量不会变。
    pub fn polled(&self) -> Option<Instant> {
        self.polled
    }

    fn apply_snapshot_at(&mut self, v: &Value, now: Instant) {
        self.polled = Some(now);
        let secs = self.last_poll.map_or(1.0, |t| now.duration_since(t).as_secs_f64().max(0.2));
        self.last_poll = Some(now);

        self.probe_sources.retain(|_, t| now.duration_since(*t) < PROBE_TTL);
        let probes = &self.probe_sources;
        self.probe_results.retain(|s, _| probes.contains_key(s));

        let mut seen = HashMap::new();
        for c in v["connections"].as_array().into_iter().flatten() {
            let Some(mut conn) = parse_connection(c) else { continue };
            if self.probe_sources.contains_key(&conn.source) {
                continue;
            }
            let is_new = !self.live.contains_key(&conn.id) && !self.pending.iter().any(|(_, p)| p.source == conn.source);
            if is_new {
                self.note_route(&conn);
            }
            // 内核的单连接计数是成批增长的（数据先进缓冲再整批转发），按 1 秒差值算会忽有忽无，
            // 这里与上一次的速度取平均做平滑
            if let Some(prev) = self.live.get(&conn.id) {
                let up = conn.upload.saturating_sub(prev.upload) as f64 / secs;
                let down = conn.download.saturating_sub(prev.download) as f64 / secs;
                conn.up_speed = ((up + prev.up_speed as f64) / 2.0) as u64;
                conn.down_speed = ((down + prev.down_speed as f64) / 2.0) as u64;
            }
            let moved = self.live.get(&conn.id).is_none_or(|p| p.upload != conn.upload || p.download != conn.download);
            let a = self.activity.entry(conn.id.clone()).or_insert((now, now));
            if moved {
                a.1 = now;
            }
            seen.insert(conn.id.clone(), conn);
        }
        self.activity.retain(|id, _| seen.contains_key(id));
        let ended = unix_now();
        let gone: Vec<String> = self.live.keys().filter(|id| !seen.contains_key(*id)).cloned().collect();
        for id in gone {
            if let Some(c) = self.live.remove(&id) {
                self.push_closed(c, ended);
            }
        }
        // 暂存的日志连接：轮询已看到的丢弃（以轮询数据为准），等太久仍没看到的是短连接，记为已结束
        let live_sources: HashSet<&str> = seen.values().map(|c| c.source.as_str()).collect();
        let pending = std::mem::take(&mut self.pending);
        for (t, c) in pending {
            if live_sources.contains(c.source.as_str()) {
                continue;
            }
            if now.duration_since(t) >= PENDING_GRACE {
                let start = c.start;
                self.push_closed(c, start);
            } else {
                self.pending.push((t, c));
            }
        }
        self.live = seen;
    }

    /// 处理一行内核日志：拨号失败记为失败；新连接先暂存，等轮询确认。
    pub fn apply_log(&mut self, line: &str) {
        let parsed = if line.contains(" error: ") { parse_dial_error(line) } else { parse_connect_log(line) };
        if let Some(c) = &parsed
            && self.probe_sources.contains_key(&c.source)
        {
            self.probe_results.entry(c.source.clone()).or_insert_with(|| c.clone());
            return;
        }
        if line.contains(" error: ") {
            if let Some(c) = &parsed {
                // 「地址:端口 connect error: …」是内核各协议连不上节点服务器时的固定写法
                let server = c.error.as_deref().and_then(|e| e.split_once(" connect error")).map(|(s, _)| s.to_owned());
                self.dial_fails.push_back(DialFail {
                    at: Instant::now(),
                    group: c.chain.first().cloned().unwrap_or_default(),
                    server,
                    host: c.host.clone(),
                });
                if self.dial_fails.len() > 200 {
                    self.dial_fails.pop_front();
                }
            }
            self.apply_warning(line);
            return;
        }
        let Some(c) = parsed else { return };
        if self.live.values().any(|l| l.source == c.source) || self.pending.iter().any(|(_, p)| p.source == c.source) {
            return;
        }
        self.note_route(&c);
        self.pending.push((Instant::now(), c));
        if self.pending.len() > MAX_CLOSED {
            self.pending.remove(0);
        }
    }

    /// 内核停止时，把所有活动连接移入已结束。
    pub fn close_all_live(&mut self) {
        let ended = unix_now();
        let mut live: Vec<Conn> = self.live.drain().map(|(_, c)| c).collect();
        live.extend(self.pending.drain(..).map(|(_, c)| c));
        for c in live {
            self.push_closed(c, ended);
        }
        self.last_poll = None;
    }

    fn push_closed(&mut self, mut c: Conn, ended: i64) {
        c.state = ConnState::Closed;
        c.end = Some(ended);
        c.up_speed = 0;
        c.down_speed = 0;
        self.closed.push_front(c);
        self.closed.truncate(MAX_CLOSED);
    }

    /// 处理一行警告日志；是拨号失败时记一条失败记录。
    /// 内核会为一次失败的拨号连写多条相同的警告（内部重试），10 秒内同目标、同线路、同原因的只记一条。
    pub fn apply_warning(&mut self, line: &str) {
        let Some(mut c) = parse_dial_error(line) else { return };
        if self.failed.front().is_some_and(|last| {
            last.host == c.host && last.port == c.port && last.chain == c.chain && last.error == c.error && c.start - last.start < 10
        }) {
            return;
        }
        self.failed_seq += 1;
        c.id = format!("failed-{}", self.failed_seq);
        self.failed.push_front(c);
        self.failed.truncate(MAX_FAILED);
    }

    /// 全部记录，最新的在前。
    /// 活动连接数。
    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    pub fn list(&self) -> Vec<Conn> {
        let mut all: Vec<Conn> = self.live.values().cloned().collect();
        all.extend(self.pending.iter().map(|(_, c)| c.clone()));
        all.extend(self.closed.iter().cloned());
        all.extend(self.failed.iter().cloned());
        all.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| a.id.cmp(&b.id)));
        all
    }

    /// 登记一次规则测试的试连，其日志结果留给 [`take_probe`](Self::take_probe)。
    pub fn begin_probe(&mut self, source: &str) {
        self.probe_sources.insert(source.to_owned(), Instant::now());
    }

    /// 取走试连在日志里留下的结果（命中规则、线路、失败原因）。
    pub fn take_probe(&mut self, source: &str) -> Option<Conn> {
        self.probe_results.remove(source)
    }

    /// 一条新连接：命中兜底规则的域名累计一次；之后命中了具体规则的域名（如订阅更新后新增了规则）移出兜底列表。
    fn note_route(&mut self, c: &Conn) {
        let day = local_day();
        let blocked = crate::engine::is_blocked(c);
        if blocked {
            self.ads.add(day, &c.process, c.host.to_lowercase(), c.start);
            self.ads_dirty = true;
        }
        if !blocked
            && c.rule != "MATCH"
            && let Some(group) = c.chain.first().filter(|g| !matches!(g.as_str(), "DIRECT" | "REJECT" | "REJECT-DROP"))
        {
            if self.usage.day != day {
                self.usage = Usage { day, counts: HashMap::new() };
            }
            *self.usage.counts.entry(group.clone()).or_default() += 1;
            self.fallback_dirty = true;
        }
        if !c.host.chars().any(|ch| ch.is_ascii_alphabetic()) || c.host.contains(':') {
            return; // IP 不参与
        }
        let domain = c.host.to_lowercase();
        if c.rule != "MATCH" {
            if self.fallback.remove(&domain).is_some() {
                self.fallback_dirty = true;
            }
            return;
        }
        let exit = c.chain.last().cloned().unwrap_or_default();
        let e = self.fallback.entry(domain.clone()).or_insert_with(|| FallbackDomain {
            domain,
            port: c.port.clone(),
            count: 0,
            last_seen: c.start,
            exit: exit.clone(),
            process: String::new(),
            day,
            today: 0,
        });
        e.count = e.count.saturating_add(1);
        if e.day != day {
            (e.day, e.today) = (day, 0);
        }
        e.today += 1;
        if !c.process.is_empty() {
            e.process = c.process.clone();
        }
        if c.start >= e.last_seen {
            e.last_seen = c.start;
            e.port = c.port.clone();
            e.exit = exit;
        }
        self.fallback_dirty = true;
        if self.fallback.len() > MAX_FALLBACK {
            self.prune_fallback(unix_now());
        }
    }

    /// 清理过期的，并在超出上限时淘汰最久没出现的。
    fn prune_fallback(&mut self, now: i64) {
        let before = self.fallback.len();
        self.fallback.retain(|_, d| now - d.last_seen < FALLBACK_TTL_SECS);
        if self.fallback.len() > MAX_FALLBACK {
            let mut seen: Vec<i64> = self.fallback.values().map(|d| d.last_seen).collect();
            seen.sort_unstable_by(|a, b| b.cmp(a));
            let cutoff = seen[MAX_FALLBACK - 1];
            self.fallback.retain(|_, d| d.last_seen >= cutoff);
            // 同一时刻的过多时再按域名截断，保证不超过上限
            if self.fallback.len() > MAX_FALLBACK {
                let mut keys: Vec<String> = self.fallback.keys().cloned().collect();
                keys.sort();
                for k in keys.into_iter().skip(MAX_FALLBACK) {
                    self.fallback.remove(&k);
                }
            }
        }
        if self.fallback.len() != before {
            self.fallback_dirty = true;
        }
    }

    /// 载入上次保存的兜底域名（启动时）。
    pub fn load_fallback(&mut self, list: Vec<FallbackDomain>) {
        self.fallback = list.into_iter().map(|d| (d.domain.clone(), d)).collect();
        self.prune_fallback(unix_now());
        self.fallback_dirty = false;
    }

    /// 有变化时取出全部兜底域名用于写盘，并清除变化标记。
    pub fn take_fallback_if_dirty(&mut self) -> Option<Vec<FallbackDomain>> {
        if !self.fallback_dirty {
            return None;
        }
        self.fallback_dirty = false;
        Some(self.fallback.values().cloned().collect())
    }

    pub fn load_usage(&mut self, u: Usage) {
        self.usage = u;
    }

    pub fn usage(&self) -> &Usage {
        &self.usage
    }

    pub fn load_ads(&mut self, s: AdStats) {
        self.ads = s;
    }

    /// 有变化时取出广告拦截统计用于写盘。
    pub fn take_ads_if_dirty(&mut self) -> Option<AdStats> {
        std::mem::take(&mut self.ads_dirty).then(|| self.ads.clone())
    }

    /// 今天拦截广告的总次数，以及 应用 → 域名 → 次数。
    pub fn ads_today(&self) -> (u32, HashMap<String, HashMap<String, Hit>>) {
        self.ads.today(local_day())
    }

    /// 今天各分组的连接次数。
    pub fn usage_today(&self) -> HashMap<String, u32> {
        if self.usage.day == local_day() { self.usage.counts.clone() } else { HashMap::new() }
    }

    /// 清空兜底域名（保存的文件由调用方删除，所以不标记为需要写盘）。
    pub fn clear_fallback(&mut self) {
        self.fallback.clear();
        self.fallback_dirty = false;
    }

    /// 兜底域名，按出现次数、再按最近时间排序。
    pub fn fallback_domains(&self, limit: usize) -> Vec<FallbackDomain> {
        let mut list: Vec<FallbackDomain> = self.fallback.values().cloned().collect();
        list.sort_by(|a, b| b.count.cmp(&a.count).then(b.last_seen.cmp(&a.last_seen)).then(a.domain.cmp(&b.domain)));
        list.truncate(limit);
        list
    }

    /// 取走上次以来的拨号失败。
    pub fn take_dial_fails(&mut self) -> Vec<DialFail> {
        self.dial_fails.drain(..).collect()
    }

    /// 活动连接的使用情况。
    pub fn live_use(&self) -> Vec<LiveUse> {
        let now = Instant::now();
        self.live
            .values()
            .map(|c| {
                let (first, last) = self.activity.get(&c.id).copied().unwrap_or((now, now));
                LiveUse {
                    id: c.id.clone(),
                    chain: c.chain.clone(),
                    host: c.host.clone(),
                    port: c.port.clone(),
                    upload: c.upload,
                    download: c.download,
                    down_speed: c.down_speed,
                    age: now.saturating_duration_since(first),
                    idle: now.saturating_duration_since(last),
                }
            })
            .collect()
    }

    /// 清空已结束与失败记录（活动连接保留）。
    pub fn clear_history(&mut self) {
        self.closed.clear();
        self.failed.clear();
    }
}

/// 本地日期，只用来判断是不是同一天。
fn local_day() -> i32 {
    // SAFETY：传入的都是本函数栈上的有效地址
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let now = unix_now() as libc::time_t;
        #[cfg(windows)]
        libc::localtime_s(&mut tm, &now);
        #[cfg(not(windows))]
        libc::localtime_r(&now, &mut tm);
        tm
    };
    tm.tm_year * 1000 + tm.tm_yday
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn parse_connection(c: &Value) -> Option<Conn> {
    let m = &c["metadata"];
    let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let host = [&m["host"], &m["sniffHost"], &m["destinationIP"]]
        .iter()
        .map(|v| v.as_str().unwrap_or_default())
        .find(|h| !h.is_empty())
        .unwrap_or_default()
        .to_owned();
    let process = match m["process"].as_str() {
        Some(p) if !p.is_empty() => p.to_owned(),
        _ => m["processPath"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_owned(),
    };
    // 内核的 chains 是「最终节点 … 策略分组」，界面按「分组 → 节点」显示
    let mut chain: Vec<String> = c["chains"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect();
    chain.reverse();
    Some(Conn {
        id: c["id"].as_str()?.to_owned(),
        state: ConnState::Active,
        host,
        port: s(&m["destinationPort"]),
        network: s(&m["network"]),
        process,
        rule: crate::engine::rule_kind(c["rule"].as_str().unwrap_or_default()),
        rule_payload: s(&c["rulePayload"]),
        chain,
        upload: c["upload"].as_u64().unwrap_or(0),
        download: c["download"].as_u64().unwrap_or(0),
        up_speed: 0,
        down_speed: 0,
        start: c["start"].as_str().and_then(crate::engine::parse_rfc3339).unwrap_or_else(unix_now),
        end: None,
        error: None,
        source: format!("{}:{}", s(&m["sourceIP"]), s(&m["sourcePort"])),
    })
}

/// 解析内核为每条连接写的 info 日志（mihomo tunnel 的固定格式）：
/// `[TCP] 127.0.0.1:62369(Safari) --> www.baidu.com:443 match GeoSite(CN) using 🎯 Direct[DIRECT]`
/// 线路写作「分组[节点]」；全局 / 直连模式下为 `--> host:port using GLOBAL`。
pub fn parse_connect_log(line: &str) -> Option<Conn> {
    let (network, rest) = match line.strip_prefix("[TCP] ") {
        Some(r) => ("tcp", r),
        None => ("udp", line.strip_prefix("[UDP] ")?),
    };
    let (source, rest) = rest.split_once(" --> ")?;
    let (remote, rest) = rest.split_once(' ')?;
    let (rule, payload, route) = if let Some(m) = rest.strip_prefix("match ") {
        let (matched, route) = m.split_once(" using ")?;
        match matched.split_once('(') {
            Some((k, p)) => (k, p.strip_suffix(')').unwrap_or(p), route),
            None => (matched, "", route),
        }
    } else if let Some(route) = rest.strip_prefix("using ") {
        ("", "", route)
    } else {
        ("", "", rest.strip_prefix("doesn't match any rule using ")?)
    };
    let chain = match route.strip_suffix(']').and_then(|r| r.split_once('[')) {
        Some((group, node)) => vec![group.to_owned(), node.to_owned()],
        None => vec![route.to_owned()],
    };
    let (addr, process) = match source.split_once('(') {
        Some((a, p)) => (a, p.strip_suffix(')').unwrap_or(p)),
        None => (source, ""),
    };
    let (host, port) = split_host_port(remote);
    Some(Conn {
        id: format!("log-{addr}"),
        state: ConnState::Active,
        host: host.to_owned(),
        port: port.to_owned(),
        network: network.to_owned(),
        process: process.to_owned(),
        rule: if rule.is_empty() { String::new() } else { crate::engine::rule_kind(rule) },
        rule_payload: payload.to_owned(),
        chain,
        upload: 0,
        download: 0,
        up_speed: 0,
        down_speed: 0,
        start: unix_now(),
        end: None,
        error: None,
        source: addr.to_owned(),
    })
}

/// 解析内核的拨号失败日志（mihomo tunnel 的固定格式）：
/// `[TCP] dial 节点选择 (match DomainSuffix/google.com) 127.0.0.1:5000(Safari) --> www.google.com:443 error: …`
/// `[UDP] dial DIRECT 127.0.0.1:5000 --> 1.2.3.4:53 error: …`
pub fn parse_dial_error(line: &str) -> Option<Conn> {
    let (network, rest) = match line.strip_prefix("[TCP] dial ") {
        Some(r) => ("tcp", r),
        None => ("udp", line.strip_prefix("[UDP] dial ")?),
    };
    let (left, right) = rest.split_once(" --> ")?;
    let (remote, message) = right.split_once(" error: ")?;

    let (proxy, rule, payload, source) = match left.split_once(" (match ") {
        Some((proxy, after)) => {
            let (matched, source) = after.split_once(") ")?;
            let (rule, payload) = matched.split_once('/').unwrap_or((matched, ""));
            (proxy, rule, payload, source)
        }
        None => {
            let (proxy, source) = left.rsplit_once(' ')?;
            (proxy, "", "", source)
        }
    };
    let process = source
        .split_once('(')
        .and_then(|(_, p)| p.strip_suffix(')'))
        .unwrap_or_default();
    let (host, port) = split_host_port(remote);
    let now = unix_now();
    Some(Conn {
        id: String::new(),
        state: ConnState::Failed,
        host: host.to_owned(),
        port: port.to_owned(),
        network: network.to_owned(),
        process: process.to_owned(),
        rule: if rule.is_empty() { String::new() } else { crate::engine::rule_kind(rule) },
        rule_payload: payload.to_owned(),
        chain: vec![proxy.to_owned()],
        upload: 0,
        download: 0,
        up_speed: 0,
        down_speed: 0,
        start: now,
        end: Some(now),
        error: Some(message.trim().to_owned()),
        source: source.split_once('(').map_or(source, |(a, _)| a).to_owned(),
    })
}

/// 解析规则测试的输入：网址、域名、IP、带端口的地址都可以。
/// 端口缺省时按协议推断（http 为 80，其余 443）。返回小写主机名与端口。
pub fn parse_target(input: &str) -> Option<(String, u16)> {
    let s = input.trim();
    let (scheme, rest) = match s.split_once("://") {
        Some((sch, r)) => (sch.to_lowercase(), r),
        None => (String::new(), s),
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit_once('@').map_or(authority, |(_, a)| a);
    let default_port = if scheme == "http" { 80 } else { 443 };
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (h, after) = inner.split_once(']')?;
        let port = after.strip_prefix(':').map(str::parse).transpose().ok()?.unwrap_or(default_port);
        (h.to_owned(), port)
    } else if authority.matches(':').count() > 1 {
        (authority.to_owned(), default_port) // 不带方括号的 IPv6
    } else {
        match authority.split_once(':') {
            Some((h, p)) => (h.to_owned(), p.parse().ok()?),
            None => (authority.to_owned(), default_port),
        }
    };
    let host = host.trim_end_matches('.').to_lowercase();
    let valid = !host.is_empty()
        && host.len() <= 253
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    (valid && port > 0).then_some((host, port))
}

/// "host:443" / "[::1]:443" → (host, port)
fn split_host_port(s: &str) -> (&str, &str) {
    if let Some(rest) = s.strip_prefix('[')
        && let Some((h, p)) = rest.split_once("]:")
    {
        return (h, p);
    }
    s.rsplit_once(':').unwrap_or((s, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_dial_errors() {
        let c = parse_dial_error(
            "[TCP] dial 🚀 节点选择 (match DomainSuffix/google.com) 127.0.0.1:52345(Safari) --> www.google.com:443 error: dial tcp 1.2.3.4:443: i/o timeout",
        )
        .unwrap();
        assert_eq!((c.host.as_str(), c.port.as_str(), c.network.as_str()), ("www.google.com", "443", "tcp"));
        assert_eq!((c.rule.as_str(), c.rule_payload.as_str()), ("DOMAIN-SUFFIX", "google.com"));
        assert_eq!(c.chain, vec!["🚀 节点选择"]);
        assert_eq!(c.process, "Safari");
        assert_eq!(c.error.as_deref(), Some("dial tcp 1.2.3.4:443: i/o timeout"));

        let c = parse_dial_error("[UDP] dial DIRECT 127.0.0.1:5000 --> [2001:db8::1]:53 error: network unreachable").unwrap();
        assert_eq!((c.host.as_str(), c.port.as_str()), ("2001:db8::1", "53"));
        assert_eq!(c.rule, "");
        assert_eq!(c.chain, vec!["DIRECT"]);

        // mihomo v1.19.34 实际输出
        let c = parse_dial_error("[TCP] dial 🎯 Direct (match IPCIDR/127.0.0.0/8) 127.0.0.1:60975 --> 127.0.0.1:1 error: dial tcp 127.0.0.1:1: connect: connection refused").unwrap();
        assert_eq!((c.rule.as_str(), c.rule_payload.as_str()), ("IP-CIDR", "127.0.0.0/8"));
        assert_eq!(c.chain, vec!["🎯 Direct"]);
        assert_eq!(c.error.as_deref(), Some("dial tcp 127.0.0.1:1: connect: connection refused"));

        assert!(parse_dial_error("[TCP] 127.0.0.1:5000 --> a.com:443 match DomainSuffix(a.com) using DIRECT").is_none());
        assert!(parse_dial_error("Start initial configuration in progress").is_none());
    }

    #[test]
    fn summarizes_fallback_domains() {
        let mut s = ConnStore::default();
        for line in [
            "[TCP] 127.0.0.1:1 --> a.example.com:443 match Match using 🐟 漏网之鱼[香港 01]",
            "[TCP] 127.0.0.1:2 --> A.example.com:443 match Match using 🐟 漏网之鱼[香港 01]",
            "[TCP] 127.0.0.1:3 --> b.example.com:80 match Match using DIRECT",
            "[TCP] 127.0.0.1:4 --> 1.2.3.4:443 match Match using DIRECT",
            "[TCP] 127.0.0.1:5 --> github.com:443 match DomainSuffix(github.com) using 🚀 节点选择[香港 01]",
        ] {
            s.apply_log(line);
        }
        let l = s.fallback_domains(10);
        assert_eq!(l.iter().map(|d| d.domain.as_str()).collect::<Vec<_>>(), ["a.example.com", "b.example.com"]);
        assert_eq!((l[0].count, l[0].exit.as_str()), (2, "香港 01"));
        assert_eq!((l[1].port.as_str(), l[1].exit.as_str()), ("80", "DIRECT"));
        assert_eq!(s.fallback_domains(1).len(), 1);
    }

    #[test]
    fn fallback_counts_each_connection_once_and_persists() {
        let mut s = ConnStore::default();
        let t0 = Instant::now();
        // 同一条连接：日志先到、轮询随后看到 → 只计一次
        let mut c = conn("a", 10);
        c["metadata"]["host"] = json!("x.example.com");
        s.apply_log("[TCP] 127.0.0.1:5000 --> x.example.com:443 match Match using 🐟 漏网之鱼[香港 01]");
        s.apply_snapshot_at(&snapshot(json!([c.clone()])), t0);
        s.apply_snapshot_at(&snapshot(json!([c])), t0 + Duration::from_secs(1));
        let l = s.fallback_domains(10);
        assert_eq!(l.iter().map(|d| (d.domain.as_str(), d.count)).collect::<Vec<_>>(), [("x.example.com", 1)]);

        // 有变化才需要写盘；写盘后再载入，结果一致
        let saved = s.take_fallback_if_dirty().unwrap();
        assert!(s.take_fallback_if_dirty().is_none());
        let mut restored = ConnStore::default();
        restored.load_fallback(saved);
        assert_eq!(restored.fallback_domains(10), l);

        // 之后命中了具体规则 → 移出兜底列表
        restored.apply_log("[TCP] 127.0.0.1:6000 --> x.example.com:443 match DomainSuffix(example.com) using DIRECT");
        assert!(restored.fallback_domains(10).is_empty());
        assert!(restored.take_fallback_if_dirty().is_some());

        // 过期的在载入时清理
        let old = FallbackDomain { domain: "old.com".into(), port: "443".into(), count: 3, last_seen: unix_now() - FALLBACK_TTL_SECS - 1, exit: "DIRECT".into(), process: String::new(), day: 0, today: 0 };
        restored.load_fallback(vec![old]);
        assert!(restored.fallback_domains(10).is_empty());
    }

    #[test]
    fn fallback_is_capped() {
        let mut s = ConnStore::default();
        let now = unix_now();
        let list = (0..MAX_FALLBACK + 50)
            .map(|i| FallbackDomain { domain: format!("d{i}.com"), port: "443".into(), count: 1, last_seen: now - i as i64, exit: String::new(), process: String::new(), day: 0, today: 0 })
            .collect();
        s.load_fallback(list);
        s.apply_log("[TCP] 127.0.0.1:1 --> new.com:443 match Match using DIRECT");
        let all = s.fallback_domains(usize::MAX);
        assert_eq!(all.len(), MAX_FALLBACK);
        assert!(all.iter().any(|d| d.domain == "new.com"), "新出现的保留");
        assert!(all.iter().all(|d| d.domain != format!("d{}.com", MAX_FALLBACK + 49)), "最久没出现的被淘汰");
    }

    #[test]
    fn parses_probe_targets() {
        let t = |s: &str| parse_target(s);
        assert_eq!(t("github.com"), Some(("github.com".into(), 443)));
        assert_eq!(t("https://WWW.GitHub.com/anthropics?x=1"), Some(("www.github.com".into(), 443)));
        assert_eq!(t("http://example.com"), Some(("example.com".into(), 80)));
        assert_eq!(t("example.com:8443"), Some(("example.com".into(), 8443)));
        assert_eq!(t("1.2.3.4"), Some(("1.2.3.4".into(), 443)));
        assert_eq!(t("[2001:db8::1]:80"), Some(("2001:db8::1".into(), 80)));
        assert_eq!(t("2001:db8::1"), Some(("2001:db8::1".into(), 443)));
        assert_eq!(t(""), None);
        assert_eq!(t("bad host.com"), None);
        assert_eq!(t("a.com:0"), None);
        assert_eq!(t("a.com:99999"), None);
    }

    #[test]
    fn probes_stay_out_of_records() {
        let mut s = ConnStore::default();
        s.begin_probe("127.0.0.1:7000");
        s.apply_log("[TCP] 127.0.0.1:7000 --> github.com:443 match DomainSuffix(github.com) using 🔰 手动选择[香港 01]");
        s.apply_log("[TCP] 127.0.0.1:7001 --> other.com:443 match Match using DIRECT");
        let p = s.take_probe("127.0.0.1:7000").unwrap();
        assert_eq!((p.rule.as_str(), p.rule_payload.as_str()), ("DOMAIN-SUFFIX", "github.com"));
        assert_eq!(p.chain, vec!["🔰 手动选择", "香港 01"]);
        assert!(s.list().iter().all(|c| c.host != "github.com"), "试连不计入连接记录");
        assert_eq!(s.list().len(), 1);
        // 失败的试连也交给测试，不记为失败
        s.begin_probe("127.0.0.1:7002");
        s.apply_log("[TCP] dial 🎯 Direct (match IPCIDR/127.0.0.0/8) 127.0.0.1:7002 --> 127.0.0.1:1 error: connection refused");
        assert_eq!(s.take_probe("127.0.0.1:7002").unwrap().error.as_deref(), Some("connection refused"));
        assert!(s.list().iter().all(|c| c.state != ConnState::Failed));
    }

    #[test]
    fn parses_connect_logs() {
        // mihomo v1.19.34 实际输出
        let c = parse_connect_log("[TCP] 127.0.0.1:62382 --> github.com:443 match DomainSuffix(github.com) using 🔰 手动选择[1 官网 tcp.bet]").unwrap();
        assert_eq!((c.host.as_str(), c.port.as_str(), c.source.as_str()), ("github.com", "443", "127.0.0.1:62382"));
        assert_eq!((c.rule.as_str(), c.rule_payload.as_str()), ("DOMAIN-SUFFIX", "github.com"));
        assert_eq!(c.chain, vec!["🔰 手动选择", "1 官网 tcp.bet"]);
        let c = parse_connect_log("[TCP] 127.0.0.1:62369(Google Chrome Helper) --> www.baidu.com:443 match GeoSite(CN) using 🎯 Direct[DIRECT]").unwrap();
        assert_eq!((c.rule.as_str(), c.rule_payload.as_str(), c.process.as_str()), ("GEOSITE", "CN", "Google Chrome Helper"));
        let c = parse_connect_log("[UDP] 127.0.0.1:5000 --> 8.8.8.8:53 using GLOBAL").unwrap();
        assert_eq!((c.network.as_str(), c.rule.as_str()), ("udp", ""));
        assert_eq!(c.chain, vec!["GLOBAL"]);
        let c = parse_connect_log("[TCP] 127.0.0.1:5000 --> a.com:443 match Match using 🐟 漏网之鱼[香港 01]").unwrap();
        assert_eq!((c.rule.as_str(), c.rule_payload.as_str()), ("MATCH", ""));
        assert!(parse_connect_log("[DNS] resolve a.com A from udp://8.8.8.8:53").is_none());
    }

    #[test]
    fn merges_logged_connections_with_polling() {
        let mut s = ConnStore::default();
        let t0 = Instant::now();
        // 长连接：日志先到，轮询随后看到同一来源端口 → 只留一条（轮询数据）
        s.apply_log("[TCP] 127.0.0.1:5000 --> 1.2.3.4:443 match Match using 🚀 节点选择[香港 01]");
        // 短连接：只在日志里出现
        s.apply_log("[TCP] 127.0.0.1:6000 --> short.com:443 match DomainSuffix(short.com) using DIRECT");
        assert_eq!(s.list().len(), 2);
        s.apply_snapshot_at(&snapshot(json!([conn("a", 10)])), t0);
        assert_eq!(s.list().len(), 2, "长连接合并为一条");
        // 宽限期过后，短连接记为已结束
        s.apply_snapshot_at(&snapshot(json!([conn("a", 20)])), t0 + PENDING_GRACE + Duration::from_secs(1));
        let l = s.list();
        assert_eq!(l.len(), 2);
        let short = l.iter().find(|c| c.host == "short.com").unwrap();
        assert_eq!(short.state, ConnState::Closed);
        assert_eq!(short.rule, "DOMAIN-SUFFIX");
    }

    fn snapshot(conns: Value) -> Value {
        json!({ "connections": conns })
    }

    fn conn(id: &str, down: u64) -> Value {
        json!({
            "id": id,
            "metadata": { "network": "tcp", "host": "", "sniffHost": "", "destinationIP": "1.2.3.4", "destinationPort": "443", "sourceIP": "127.0.0.1", "sourcePort": "5000", "processPath": "/Applications/Safari.app/Contents/MacOS/Safari" },
            "upload": 10, "download": down,
            "start": "2026-01-01T00:00:00Z",
            "chains": ["香港 01", "🚀 节点选择"],
            "rule": "Match", "rulePayload": ""
        })
    }

    #[test]
    fn tracks_live_and_closed_connections() {
        let mut s = ConnStore::default();
        s.apply_snapshot(&snapshot(json!([conn("a", 100), conn("b", 0)])));
        let l = s.list();
        assert_eq!(l.len(), 2);
        let a = l.iter().find(|c| c.id == "a").unwrap();
        assert_eq!(a.host, "1.2.3.4");
        assert_eq!(a.process, "Safari");
        assert_eq!(a.rule, "MATCH");
        assert_eq!(a.chain, vec!["🚀 节点选择", "香港 01"]);

        // a 继续、b 结束
        s.apply_snapshot(&snapshot(json!([conn("a", 600)])));
        let l = s.list();
        let a = l.iter().find(|c| c.id == "a").unwrap();
        assert_eq!(a.state, ConnState::Active);
        assert!(a.down_speed > 0);
        let b = l.iter().find(|c| c.id == "b").unwrap();
        assert_eq!(b.state, ConnState::Closed);
        assert!(b.end.is_some());

        // 内核为一次失败连写多条相同警告，只记一条；不同目标另记
        for _ in 0..10 {
            s.apply_warning("[TCP] dial DIRECT (match Match/) 127.0.0.1:1 --> x.com:443 error: refused");
        }
        assert_eq!(s.list().iter().filter(|c| c.state == ConnState::Failed).count(), 1);
        s.apply_warning("[TCP] dial DIRECT (match Match/) 127.0.0.1:1 --> y.com:443 error: refused");
        assert_eq!(s.list().iter().filter(|c| c.state == ConnState::Failed).count(), 2);

        s.close_all_live();
        assert!(s.list().iter().all(|c| c.state != ConnState::Active));
        s.clear_history();
        assert!(s.list().is_empty());
    }
}
