//! 走直连却很慢的网站：从平时的下载里发现，不发出任何请求，也不改线路，只列出来由用户决定。
//!
//! 订阅里常把一些境外服务写成直连，写规则的人那里快，不代表这里也快。一个网站连续 20 秒都在下载、
//! 又一直很慢，就记下来；用户改走代理之后，再记下代理的速度，好看出有没有变快。

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::autoselect::Flow;
use crate::paths::write_private;

const FILE: &str = "slow-direct.json";
/// 连续下载这么久才判断直连慢不慢
const WINDOW: Duration = Duration::from_secs(20);
/// 改走代理后，下载这么久就可以记下速度
const PROXIED_WINDOW: Duration = Duration::from_secs(5);
/// 隔这么久没有数据就不算连续。内核的计数是成批增加的，很慢的连接要两三秒才动一次
const GAP: Duration = Duration::from_secs(4);
/// 低于它算很慢（字节/秒）
const SLOW: u64 = 500_000;
/// 低于它多半不是下载，而是零碎的消息
const TRICKLE: u64 = 20_000;
/// 同时有别的下载超过它时不判断：带宽可能被占用了
const BUSY: u64 = 1_000_000;
const MAX_SITES: usize = 30;
/// 这么久没再出现就不再列出；忽略的网站过了这么久可以再次出现（秒）
const TTL: i64 = 30 * 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlowSite {
    /// 域名，含子域名
    pub domain: String,
    /// 直连的速度（字节/秒）
    pub direct: u64,
    /// 改走代理之后的速度；还没下载过时为空
    #[serde(default)]
    pub proxied: Option<u64>,
    /// 最近一次发现直连很慢的时间（Unix 秒）
    pub at: i64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    sites: Vec<SlowSite>,
    /// 用户忽略的域名 → 什么时候忽略的
    ignored: HashMap<String, i64>,
}

/// 一个网站经直连（或代理）下载的最近一段。
#[derive(Default)]
struct Track {
    /// 每次读到数据时：（时间, 新收到, 新发出, 同时段其他连接收到的）
    recent: VecDeque<(Instant, u64, u64, u64)>,
    /// 最近一次有数据
    data_at: Option<Instant>,
}

impl Track {
    fn push(&mut self, now: Instant, down: u64, up: u64, others: u64, window: Duration) {
        if down > 0 {
            if self.data_at.is_some_and(|t| now.saturating_duration_since(t) > GAP) {
                self.recent.clear();
            }
            self.data_at = Some(now);
        }
        self.recent.push_back((now, down, up, others));
        while self.recent.get(1).is_some_and(|r| now.saturating_duration_since(r.0) >= window) {
            self.recent.pop_front();
        }
    }

    /// 连续下载满 `window` 时，返回这段时间每秒的（收到, 发出, 其他连接收到）。
    fn rates(&self, window: Duration) -> Option<(u64, u64, u64)> {
        let (from, to) = (self.recent.front()?.0, self.recent.back()?.0);
        let span = to.saturating_duration_since(from);
        if span < window || self.data_at != Some(to) {
            return None;
        }
        // 第一条是在这段时间之前收到的
        let sum = self.recent.iter().skip(1).fold((0, 0, 0), |s, r| (s.0 + r.1, s.1 + r.2, s.2 + r.3));
        let rate = |bytes: u64| (bytes as f64 / span.as_secs_f64()) as u64;
        Some((rate(sum.0), rate(sum.1), rate(sum.2)))
    }
}

pub struct SlowDirect {
    path: PathBuf,
    data: Data,
    /// 连接 → 上次看到的累计收发；None 表示还没开始看
    seen: Option<HashMap<String, (u64, u64)>>,
    /// （网站, 是否直连）→ 最近一段下载
    tracks: HashMap<(String, bool), Track>,
    /// 查过的域名是不是国内网站
    domestic: HashMap<String, bool>,
}

impl SlowDirect {
    pub fn load(root: &Path, at: i64) -> Self {
        let path = root.join(FILE);
        let mut data: Data = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        data.sites.retain(|s| at - s.at < TTL);
        data.ignored.retain(|_, t| at - *t < TTL);
        Self { path, data, seen: None, tracks: HashMap::new(), domestic: HashMap::new() }
    }

    pub fn sites(&self) -> &[SlowSite] {
        &self.data.sites
    }

    /// 停止观察：下次重新开始时，已有的连接从那时算起。
    pub fn pause(&mut self) {
        self.seen = None;
        self.tracks.clear();
    }

    /// 每次读到新的连接数据时调用一次（约每秒）。`flows` 里 `mine` 表示走直连；
    /// `domestic` 判断一个域名是不是国内网站，它们走代理不会更快。返回列表是否有变化。
    pub fn observe(&mut self, now: Instant, at: i64, flows: &[Flow], domestic: impl Fn(&str) -> bool) -> bool {
        let mut seen = HashMap::with_capacity(flows.len());
        let mut sums: HashMap<(String, bool), (u64, u64)> = HashMap::new();
        let mut total = 0;
        for f in flows {
            let (down, up) = self.seen.as_ref().and_then(|s| s.get(f.id)).copied().unwrap_or_default();
            let (down, up) = (f.down.saturating_sub(down), f.up.saturating_sub(up));
            seen.insert(f.id.to_owned(), (f.down, f.up));
            total += down;
            if let Some(site) = site_of(f.host) {
                let s = sums.entry((site, f.mine)).or_default();
                *s = (s.0 + down, s.1 + up);
            }
        }
        // 第一次只记下起点：已有的连接之前下载了多少，不是这一秒的速度
        if self.seen.replace(seen).is_none() {
            return false;
        }
        self.tracks.retain(|k, _| sums.contains_key(k));
        let mut changed = false;
        for (key, (down, up)) in sums {
            let listed = self.data.sites.iter().position(|s| s.domain == key.0);
            // 走代理的，只关心列表里的网站
            if !key.1 && listed.is_none() {
                continue;
            }
            let window = if key.1 { WINDOW } else { PROXIED_WINDOW };
            let track = self.tracks.entry(key.clone()).or_default();
            track.push(now, down, up, total - down, window);
            let Some((down, up, others)) = track.rates(window).filter(|r| r.0 >= TRICKLE) else { continue };
            let (domain, direct) = key;
            if !direct {
                let s = &mut self.data.sites[listed.unwrap()];
                // 开头还在提速，取最好的一段；提高一成以上才更新，免得一直写盘
                if s.proxied.is_none_or(|p| down > p + p / 10) {
                    s.proxied = Some(down);
                    changed = true;
                }
            } else if down >= SLOW {
                // 直连又快了：不用再提示
                if down >= 2 * SLOW && let Some(i) = listed {
                    self.data.sites.remove(i);
                    changed = true;
                }
            } else if others < BUSY && up * 10 <= down && !self.data.ignored.contains_key(&domain) {
                match listed {
                    Some(i) => {
                        let s = &mut self.data.sites[i];
                        if at - s.at >= 60 {
                            (s.direct, s.at) = (down, at);
                            changed = true;
                        }
                    }
                    None if *self.domestic.entry(domain.clone()).or_insert_with(|| domestic(&domain)) => {}
                    None => {
                        self.data.sites.push(SlowSite { domain, direct: down, proxied: None, at });
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.data.sites.sort_by_key(|s| std::cmp::Reverse(s.at));
            self.data.sites.truncate(MAX_SITES);
            self.save();
        }
        changed
    }

    /// 不再提示这个网站（一个月内）；已经改走代理的，线路不变。
    pub fn ignore(&mut self, domain: &str, at: i64) {
        self.data.sites.retain(|s| s.domain != domain);
        self.data.ignored.insert(domain.to_owned(), at);
        self.save();
    }

    fn save(&self) {
        if let Ok(b) = serde_json::to_vec(&self.data) {
            let _ = write_private(&self.path, &b);
        }
    }
}

/// 按哪个域名归拢和改线路。四段以上时去掉第一段：它常常每次都不一样
/// （`productionresultssa7.blob.core.windows.net` → `blob.core.windows.net`）。IP 和局域网名称不参与。
fn site_of(host: &str) -> Option<String> {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    let local = [".local", ".lan", ".home", ".internal", ".arpa"].iter().any(|s| h.ends_with(s));
    if local || !h.contains('.') || h.contains(':') || h.parse::<IpAddr>().is_ok() {
        return None;
    }
    match h.split_once('.') {
        Some((_, rest)) if h.matches('.').count() >= 3 => Some(rest.to_owned()),
        _ => Some(h),
    }
}

/// `domain` 是不是 `rule`，或它的子域名。
pub fn covers(rule: &str, domain: &str) -> bool {
    domain.strip_suffix(rule).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KB: u64 = 1000;

    struct Sim {
        w: SlowDirect,
        t: Instant,
        at: i64,
        /// 连接 → （网站, 是否直连, 累计收到, 累计发出）
        conns: HashMap<&'static str, (&'static str, bool, u64, u64)>,
        _dir: tempfile::TempDir,
    }

    impl Sim {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let mut s = Self { w: SlowDirect::load(dir.path(), 1_000_000), t: Instant::now(), at: 1_000_000, conns: HashMap::new(), _dir: dir };
            s.step(&[]);
            s
        }

        fn step(&mut self, now: &[(&'static str, &'static str, bool, u64, u64)]) {
            for (id, host, direct, down, up) in now {
                let c = self.conns.entry(id).or_insert((host, *direct, 0, 0));
                (c.2, c.3) = (c.2 + down, c.3 + up);
            }
            (self.t, self.at) = (self.t + Duration::from_secs(1), self.at + 1);
            let flows: Vec<Flow> = self.conns.iter().map(|(id, (host, mine, down, up))| Flow { id, host, down: *down, up: *up, mine: *mine }).collect();
            self.w.observe(self.t, self.at, &flows, |d| d.ends_with("cn.com"));
        }

        fn run(&mut self, secs: u64, at: impl Fn(u64) -> Vec<(&'static str, &'static str, bool, u64, u64)>) -> Vec<(String, u64, Option<u64>)> {
            (1..=secs).for_each(|i| self.step(&at(i)));
            self.w.sites().iter().map(|s| (s.domain.clone(), s.direct / KB, s.proxied.map(|p| p / KB))).collect()
        }
    }

    #[test]
    fn finds_overseas_download_that_crawls_over_direct() {
        // 内核的计数每两秒才动一次
        let azure = |i: u64| vec![("a", "productionresultssa7.blob.core.windows.net", true, if i % 2 == 0 { 96 * KB } else { 0 }, 0)];
        let mut m = Sim::new();
        assert!(m.run(18, azure).is_empty(), "不到 20 秒先不下结论");
        let found = m.run(8, azure);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "blob.core.windows.net", "每次都不同的第一段去掉");
        assert!((40..=56).contains(&found[0].1), "{found:?}");

        // 改走代理之后，记下代理的速度，好作对比
        m.conns.clear();
        let after = m.run(12, |i| vec![("b", "productionresultssa3.blob.core.windows.net", false, if i < 3 { 200 * KB } else { 2200 * KB }, 0)]);
        assert_eq!(after[0].0, "blob.core.windows.net");
        assert!(after[0].2.is_some_and(|p| (2000..=2200).contains(&p)), "{after:?}");

        // 忽略后不再出现；重新载入也一样
        m.w.ignore("blob.core.windows.net", m.at);
        m.conns.clear();
        assert!(m.run(60, azure).is_empty());
        let again = SlowDirect::load(m._dir.path(), m.at);
        assert!(again.sites().is_empty() && again.data.ignored.len() == 1);
        assert!(SlowDirect::load(m._dir.path(), m.at + TTL + 1).data.ignored.is_empty());
    }

    #[test]
    fn several_connections_of_one_site_are_added_up() {
        let mut m = Sim::new();
        let parts = |_: u64| vec![("a", "dl.example.com", true, 200 * KB, 0), ("b", "dl.example.com", true, 200 * KB, 0), ("c", "dl.example.com", true, 200 * KB, 0)];
        assert!(m.run(40, parts).is_empty(), "合起来 600 KB/s，不算很慢");
    }

    #[test]
    fn ignores_what_is_not_a_slow_overseas_download() {
        let none = |what: &str, f: &dyn Fn(u64) -> Vec<(&'static str, &'static str, bool, u64, u64)>| {
            assert!(Sim::new().run(90, f).is_empty(), "{what}");
        };
        none("直连很快", &|_| vec![("a", "dl.example.com", true, 5000 * KB, 0)]);
        none("国内网站", &|_| vec![("a", "dl.cn.com", true, 100 * KB, 0)]);
        none("走代理", &|_| vec![("a", "dl.example.com", false, 100 * KB, 0)]);
        none("零碎的消息", &|_| vec![("a", "chat.example.com", true, 5 * KB, KB)]);
        none("一段一段的视频", &|i| vec![("a", "tv.example.com", true, if i % 8 == 0 { 900 * KB } else { 0 }, 0)]);
        none("视频通话", &|_| vec![("a", "call.example.com", true, 150 * KB, 120 * KB)]);
        none("带宽被别的下载占用", &|_| vec![("a", "dl.example.com", true, 100 * KB, 0), ("b", "game.example.net", false, 8000 * KB, 0)]);
        none("IP 与局域网", &|_| vec![("a", "203.0.113.5", true, 100 * KB, 0), ("b", "nas.local", true, 100 * KB, 0), ("c", "nas", true, 100 * KB, 0), ("d", "2001:db8::1", true, 100 * KB, 0)]);
    }

    #[test]
    fn site_disappears_when_direct_becomes_fast_again() {
        let mut m = Sim::new();
        assert_eq!(m.run(30, |_| vec![("a", "dl.example.com", true, 100 * KB, 0)]).len(), 1);
        assert_eq!(m.run(10, |_| vec![("a", "dl.example.com", true, 600 * KB, 0)]).len(), 1, "只快了一点，先留着");
        assert!(m.run(40, |_| vec![("a", "dl.example.com", true, 3000 * KB, 0)]).is_empty());
    }

    #[test]
    fn existing_connections_are_counted_from_when_watching_starts() {
        let mut m = Sim::new();
        m.conns.insert("a", ("dl.example.com", true, 900_000 * KB, 0));
        m.w.pause();
        m.step(&[]);
        let found = m.run(25, |_| vec![("a", "dl.example.com", true, 100 * KB, 0)]);
        assert_eq!(found, [("dl.example.com".to_owned(), 100, None)]);
    }

    #[test]
    fn matches_domains_and_their_subdomains() {
        assert!(covers("windows.net", "blob.core.windows.net") && covers("a.com", "a.com"));
        assert!(!covers("a.com", "aa.com") && !covers("b.a.com", "a.com"));
        assert_eq!(site_of("Download.Visualstudio.Microsoft.com").as_deref(), Some("visualstudio.microsoft.com"));
        assert_eq!(site_of("steamcdn-a.akamaihd.net").as_deref(), Some("steamcdn-a.akamaihd.net"), "共用的 CDN 域名不能去掉前面");
    }
}
