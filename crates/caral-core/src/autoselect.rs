//! 自动选路的判断逻辑：什么时候怀疑节点出了问题、什么时候值得换。
//! 只做计算，不碰网络；测速与切换在 `engine_auto.rs`。时间都由调用方传入，便于测试。

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// 候选节点的延迟是否明显更低：至少快 30% 且至少 50 毫秒，小于这个差距多半是波动。
pub fn much_faster(current: u32, other: u32) -> bool {
    u64::from(other) * 13 <= u64::from(current) * 10 && current - other >= 50
}

/// 连接失败的累计，判断要不要去确认节点是否故障。误报无妨：确认时会实测节点。
#[derive(Default)]
pub struct Failures {
    /// （时间, 是否明确为连不上节点服务器, 目标）
    recent: VecDeque<(Instant, bool, String)>,
}

impl Failures {
    pub fn push(&mut self, at: Instant, node_error: bool, host: &str) {
        self.recent.push_back((at, node_error, host.to_owned()));
        if self.recent.len() > 100 {
            self.recent.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.recent.clear();
    }

    /// 10 秒内 3 次明确连不上节点服务器。
    pub fn node_down(&self, now: Instant) -> bool {
        self.recent.iter().filter(|(t, node, _)| *node && now.saturating_duration_since(*t) <= Duration::from_secs(10)).count() >= 3
    }

    /// [`Self::node_down`]，或 15 秒内 5 次其他失败且涉及 3 个以上目标（只有一两个目标时多半是对方网站的问题）。
    pub fn suspicious(&mut self, now: Instant) -> bool {
        self.recent.retain(|(t, ..)| now.saturating_duration_since(*t) <= Duration::from_secs(15));
        let hosts: HashSet<&str> = self.recent.iter().map(|(_, _, h)| h.as_str()).collect();
        self.node_down(now) || (self.recent.len() >= 5 && hosts.len() >= 3)
    }
}

/// 择优：同一个候选连续几轮都明显更快才算数，偶尔快一次不换。
#[derive(Default)]
pub struct Streaks(HashMap<String, u32>);

impl Streaks {
    pub const ROUNDS: u32 = 3;

    /// 记录一轮测速，返回可以切换过去的节点。
    pub fn round(&mut self, current: u32, others: &[(String, u32)]) -> Option<String> {
        let faster: Vec<&(String, u32)> = others.iter().filter(|(_, d)| much_faster(current, *d)).collect();
        self.0.retain(|n, _| faster.iter().any(|(f, _)| f == n));
        for (n, _) in &faster {
            *self.0.entry(n.clone()).or_default() += 1;
        }
        faster.into_iter().filter(|(n, _)| self.0[n] >= Self::ROUNDS).min_by_key(|(_, d)| *d).map(|(n, _)| n.clone())
    }

    /// 有候选正在累计：下一轮应尽快进行。
    pub fn pending(&self) -> bool {
        !self.0.is_empty()
    }
}

/// 一条活动连接到目前为止的流量。
pub struct Flow<'a> {
    pub id: &'a str,
    pub host: &'a str,
    pub down: u64,
    pub up: u64,
    /// 经过正在观察的节点
    pub mine: bool,
}

/// 怀疑变慢的下载。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slow {
    pub host: String,
    /// 现在的速度与本来应有的速度（字节/秒）
    pub now: u64,
    pub before: u64,
}

/// 一个网站在这个节点上的下载情况。
#[derive(Default)]
struct Site {
    /// 最近 10 次（约 10 秒）每秒收到与发出的字节
    recent: VecDeque<(u64, u64)>,
    /// 近 10 分钟持续下载时的速度
    past: VecDeque<(Instant, u64)>,
    /// 查过，是网站自己慢：它现在就是这个速度，比这明显更慢才再次怀疑
    normal: Option<(Instant, u64)>,
    /// 下载得最多的一条连接收到了多少
    largest: u64,
}

impl Site {
    /// 最近 10 次的中位数。偶尔快一下或停一下都不影响。
    fn level(&self) -> u64 {
        median(self.recent.iter().map(|r| r.0))
    }

    fn best(&self) -> Option<u64> {
        self.past.iter().map(|(_, s)| *s).max()
    }
}

fn median(v: impl Iterator<Item = u64>) -> u64 {
    let mut v: Vec<u64> = v.collect();
    v.sort_unstable();
    v.get(v.len() / 2).copied().unwrap_or(0)
}

/// 「用着用着变慢」：一个网站的下载持续远低于应有的速度。
///
/// 按网站分别看，因为速度变低大多不是节点的问题：下载完了、视频缓冲够了、换了个本来就慢的网站。
/// 所以只看一直有数据、又始终快不起来的下载；查过是网站自己慢的，记住它的速度，不再反复怀疑。
#[derive(Default)]
pub struct SlowWatch {
    /// 连接 → 上次看到的累计收发
    seen: HashMap<String, (u64, u64)>,
    sites: HashMap<String, Site>,
    /// 最近 10 次全部连接（含直连和其他线路）的下载速度：带宽被别的下载占满时，不能怪节点
    total: VecDeque<u64>,
    last: Option<Instant>,
    /// 节点刚确认过没问题，先不查别的网站
    fine_until: Option<Instant>,
    /// 查过但没有更好的节点，或没能查：等一阵再查，间隔逐次加倍
    retry: Option<(Instant, Duration)>,
}

impl SlowWatch {
    const WINDOW: usize = 10;
    /// 应有的速度低于它时不判断：本来就慢，或没有像样的下载
    const MIN_SPEED: u64 = 500_000;
    /// 还不了解的网站，有连接下载了这么多才算在下载，而不是零碎的消息
    const DOWNLOAD: u64 = 2 * 1024 * 1024;
    /// 还不了解的网站，每秒不到这么多的不当作下载
    const TRICKLE: u64 = 50_000;
    const MINUTE: Duration = Duration::from_secs(60);

    /// 每次读到新的连接数据时调用一次（约每秒）。
    pub fn tick(&mut self, now: Instant, flows: &[Flow]) -> Option<Slow> {
        let secs = self.last.replace(now).map(|t| now.saturating_duration_since(t).as_secs_f64().max(0.2));
        // 隔了太久（刚对比过、睡眠）：之前的不能和现在连起来看
        if secs.is_some_and(|s| s > 5.0) {
            self.forget_recent();
        }
        let mut total = 0;
        let mut sites: HashMap<&str, (u64, u64, u64)> = HashMap::new();
        let mut seen = HashMap::with_capacity(flows.len());
        for f in flows {
            let (down, up) = self.seen.get(f.id).copied().unwrap_or_default();
            let (down, up) = (f.down.saturating_sub(down), f.up.saturating_sub(up));
            seen.insert(f.id.to_owned(), (f.down, f.up));
            total += down;
            if f.mine {
                let s = sites.entry(f.host).or_default();
                *s = (s.0 + down, s.1 + up, s.2.max(f.down));
            }
        }
        self.seen = seen;
        // 第一次只记下起点：已有的连接之前下载了多少，不是这一秒的速度
        let secs = secs?;
        let rate = |bytes: u64| (bytes as f64 / secs) as u64;
        push(&mut self.total, rate(total));
        for (host, (down, up, largest)) in &sites {
            let s = self.sites.entry((*host).to_owned()).or_default();
            push(&mut s.recent, (rate(*down), *up));
            s.largest = *largest;
        }
        self.sites.retain(|host, s| {
            if !sites.contains_key(host.as_str()) {
                s.recent.clear();
            }
            s.past.retain(|(t, _)| now.saturating_duration_since(*t) < 10 * Self::MINUTE);
            s.normal = s.normal.filter(|(t, _)| now.saturating_duration_since(*t) < 360 * Self::MINUTE);
            !s.recent.is_empty() || !s.past.is_empty() || s.normal.is_some()
        });

        let node = self.sites.values().filter_map(Site::best).max().unwrap_or(0);
        let quiet = self.fine_until.is_some_and(|t| now < t) || self.retry.is_some_and(|(t, _)| now < t);
        let total = median(self.total.iter().copied());
        let mut slow: Option<Slow> = None;
        for (host, s) in self.sites.iter_mut().filter(|(_, s)| s.recent.len() == Self::WINDOW) {
            // 它自己也快过，才算了解
            let own = s.best().filter(|b| *b >= Self::MIN_SPEED);
            let level = s.level();
            let steady = s.recent.iter().filter(|r| r.0 > 0).count() >= 8;
            let before = match s.normal {
                // 半小时内查过：以它当时的速度为准；更早查过的只和它自己比
                Some((t, n)) if now.saturating_duration_since(t) < 30 * Self::MINUTE => n,
                Some((_, n)) => own.unwrap_or(0).max(n),
                None => own.unwrap_or(0).max(node),
            };
            // 最近 6 秒都快不起来，才算慢下来了
            let below = |from: usize| s.recent.range(from..).all(|r| r.0 < before / 10 * 7);
            let has = |from: usize, to: usize| s.recent.range(from..to).any(|r| r.0 > 0);
            let downloading = match own {
                // 还不了解的网站：要像是在下载，而不是 AI 对话那样一直有少量数据
                None => steady && s.largest >= Self::DOWNLOAD && level >= Self::TRICKLE,
                // 断断续续，又没有发出新的请求：还是之前那个下载，卡得厉害
                Some(_) => steady || below(0) && has(0, 3) && has(3, 7) && has(7, 10) && s.recent.iter().map(|r| r.1).sum::<u64>() <= 100,
            };
            let low = before >= Self::MIN_SPEED && level < before / 5 * 2 && below(4) && total < before / 10 * 6;
            if !quiet && downloading && low && slow.as_ref().is_none_or(|x| level > x.now) {
                slow = Some(Slow { host: host.clone(), now: level, before });
            }
            if steady {
                s.past.push_back((now, level));
            }
        }
        slow
    }

    /// 这个节点最近 3 秒的下载速度。
    pub fn speed(&self) -> u64 {
        self.sites.values().map(|s| s.recent.iter().rev().take(3).map(|r| r.0).sum::<u64>() / 3).sum()
    }

    /// 查过了，节点没问题，是这个网站自己慢。
    pub fn accept(&mut self, now: Instant, slow: &Slow) {
        if let Some(s) = self.sites.get_mut(&slow.host) {
            s.normal = Some((now, slow.now));
            s.past.clear();
        }
        self.fine_until = Some(now + 2 * Self::MINUTE);
        self.retry = None;
        self.forget_recent();
    }

    /// 没有更好的节点，或没能查：1 分钟后再查，之后间隔加倍，最长 10 分钟。半小时没再怀疑过就从头算。
    pub fn postpone(&mut self, now: Instant) {
        let wait = match self.retry {
            Some((at, d)) if now < at + 30 * Self::MINUTE => (d * 2).min(10 * Self::MINUTE),
            _ => Self::MINUTE,
        };
        self.retry = Some((now + wait, wait));
        self.forget_recent();
    }

    fn forget_recent(&mut self) {
        self.total.clear();
        self.sites.values_mut().for_each(|s| s.recent.clear());
    }
}

fn push<T>(v: &mut VecDeque<T>, x: T) {
    v.push_back(x);
    if v.len() > SlowWatch::WINDOW {
        v.pop_front();
    }
}

/// 有实测速度时，择优不能只看延迟：当前节点实测过，候选也要实测过且不比它慢多少才考虑。
/// `speeds` 为（速度, 是否只是下限）：候选没有测到上限时不排除，换之前还会下载对比。
pub fn speed_allows(speeds: &HashMap<String, (u64, bool)>, current: &str, other: &str) -> bool {
    speeds.get(current).is_none_or(|(c, _)| speeds.get(other).is_some_and(|(o, at_least)| *at_least || *o >= c * 4 / 5))
}

/// 限制一段时间内的次数。
pub struct Budget {
    used: VecDeque<Instant>,
    max: usize,
    per: Duration,
}

impl Budget {
    pub fn new(max: usize, per: Duration) -> Self {
        Self { used: VecDeque::new(), max, per }
    }

    pub fn available(&mut self, now: Instant) -> bool {
        self.used.retain(|t| now.saturating_duration_since(*t) < self.per);
        self.used.len() < self.max
    }

    pub fn spend(&mut self, now: Instant) {
        self.used.push_back(now);
    }
}

/// 确认故障时的结论。
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 当前节点能用：只是短暂抖动
    Fine,
    /// 备用节点也全都不通：多半是本机断网，不切换
    Offline,
    /// 换到这个节点
    Switch(String),
}

/// `current` 为当前节点的延迟，`backups` 为同时测的备用节点，None 表示不通。
pub fn judge(current: Option<u32>, backups: &[(String, Option<u32>)]) -> Verdict {
    if current.is_some() {
        return Verdict::Fine;
    }
    match backups.iter().filter_map(|(n, d)| Some((n, (*d)?))).min_by_key(|(_, d)| *d) {
        Some((n, _)) => Verdict::Switch(n.clone()),
        None => Verdict::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn suspects_node_only_on_repeated_failures() {
        let t = Instant::now();
        let mut f = Failures::default();
        f.push(t, true, "a.com");
        f.push(t + s(1), true, "a.com");
        assert!(!f.suspicious(t + s(1)));
        f.push(t + s(2), true, "a.com");
        assert!(f.suspicious(t + s(2)));
        assert!(!f.suspicious(t + s(30)), "过期的失败不算");
        // 只有一个网站打不开：是网站的问题
        for i in 0..8 {
            f.push(t + s(40 + i), false, "down.com");
        }
        assert!(!f.suspicious(t + s(48)));
        f.push(t + s(48), false, "b.com");
        f.push(t + s(48), false, "c.com");
        assert!(f.suspicious(t + s(48)));
    }

    #[test]
    fn switches_only_after_three_consistent_rounds() {
        let r = |v: &[(&str, u32)]| v.iter().map(|(n, d)| ((*n).to_owned(), *d)).collect::<Vec<_>>();
        let mut st = Streaks::default();
        assert_eq!(st.round(300, &r(&[("a", 100), ("b", 280)])), None);
        assert!(st.pending());
        assert_eq!(st.round(300, &r(&[("a", 290), ("b", 100)])), None); // a 这轮不快，重新累计
        assert_eq!(st.round(300, &r(&[("a", 100), ("b", 120)])), None);
        assert_eq!(st.round(300, &r(&[("a", 100), ("b", 120)])), Some("b".into()));
        // 差距小于 50 毫秒的不换
        assert!(!much_faster(60, 20));
        assert!(!much_faster(300, 240));
        assert!(much_faster(300, 200));
    }

    const MB: u64 = 1_000_000;

    /// 按秒推进的连接：`run` 里给出每条连接这一秒收到、发出多少。
    struct Sim {
        w: SlowWatch,
        t: Instant,
        /// 连接 → （网站, 累计收到, 累计发出, 是否经过这个节点）
        conns: HashMap<&'static str, (&'static str, u64, u64, bool)>,
    }

    impl Sim {
        fn new() -> Self {
            let mut s = Self { w: SlowWatch::default(), t: Instant::now(), conns: HashMap::new() };
            s.step(&[]);
            s
        }

        fn step(&mut self, now: &[(&'static str, &'static str, u64, u64, bool)]) -> Option<Slow> {
            for (id, host, down, up, mine) in now {
                let c = self.conns.entry(id).or_insert((host, 0, 0, *mine));
                (c.1, c.2) = (c.1 + down, c.2 + up);
            }
            self.t += s(1);
            let flows: Vec<Flow> = self.conns.iter().map(|(id, (host, down, up, mine))| Flow { id, host, down: *down, up: *up, mine: *mine }).collect();
            self.w.tick(self.t, &flows)
        }

        /// 运行 `secs` 秒，返回第一次怀疑变慢是第几秒。
        fn run(&mut self, secs: u64, at: impl Fn(u64) -> Vec<(&'static str, &'static str, u64, u64, bool)>) -> Option<(u64, Slow)> {
            (1..=secs).find_map(|i| Some((i, self.step(&at(i))?)))
        }

        fn close(&mut self, id: &str) {
            self.conns.remove(id);
        }
    }

    /// 一条连接以固定速度下载。
    fn at(id: &'static str, host: &'static str, rate: u64) -> Vec<(&'static str, &'static str, u64, u64, bool)> {
        vec![(id, host, rate, 0, true)]
    }

    #[test]
    fn notices_download_that_slows_down() {
        let mut m = Sim::new();
        assert_eq!(m.run(30, |_| at("a", "dl.com", 5 * MB)), None);
        let (secs, slow) = m.run(20, |i| at("a", "dl.com", MB / 2 + i % 3 * 100_000)).expect("应当怀疑");
        assert!((6..=8).contains(&secs), "{secs} 秒才发现");
        assert_eq!((slow.host.as_str(), slow.before), ("dl.com", 5 * MB));
        // 没有更好的节点：过一阵再查，间隔逐次加倍，不因为中间快过一下就重来
        m.w.postpone(m.t);
        assert_eq!(m.run(55, |_| at("a", "dl.com", MB / 2)), None);
        assert!(m.run(20, |_| at("a", "dl.com", MB / 2)).is_some(), "仍然慢，过一阵再查");
        m.w.postpone(m.t);
        assert_eq!(m.run(15, |_| at("a", "dl.com", 5 * MB)), None);
        assert_eq!(m.run(90, |_| at("a", "dl.com", MB / 2)), None);

        // 几乎卡死：断断续续、没有发出新请求
        let mut m = Sim::new();
        m.run(20, |_| at("a", "dl.com", 5 * MB));
        assert!(m.run(15, |i| at("a", "dl.com", if i % 2 == 0 { 8_000 } else { 0 })).is_some());

        // 节点变慢之后才开始的下载：和这个节点刚达到过的速度比
        let mut m = Sim::new();
        m.run(20, |_| at("a", "dl.com", 5 * MB));
        m.close("a");
        assert!(m.run(20, |_| at("b", "new.com", 300_000)).is_some());
    }

    #[test]
    fn ordinary_browsing_is_not_a_slowdown() {
        // 下载完了：连接还开着，偶尔有点小请求
        for up in [60, 600] {
            let mut m = Sim::new();
            m.run(30, |_| at("a", "dl.com", 8 * MB));
            assert_eq!(m.run(120, |i| vec![("a", "dl.com", if i % 4 == 0 { 3_000 } else { 0 }, if i % 4 == 0 { up } else { 0 }, true)]), None, "{up}");
        }
        // 刚下载过别的，又在用 AI 对话：同一条连接加载过网页，之后一直有少量数据
        let mut m = Sim::new();
        m.run(20, |_| at("a", "dl.com", 8 * MB));
        m.close("a");
        assert_eq!(m.run(300, |i| at("s", "ai.com", if i == 1 { 5 * MB } else { 3_000 })), None);
        // 看视频：先猛下一阵，之后每隔几秒下一段
        let video = |i: u64| vec![("v", "video.com", if i <= 12 || i % 8 < 2 { 6 * MB } else { 0 }, if i % 8 == 0 { 900 } else { 0 }, true)];
        let mut m = Sim::new();
        assert_eq!(m.run(300, video), None);
        // 下载之后逛网页：零碎的消息、小图片
        assert_eq!(m.run(120, |i| vec![("w", "chat.com", 2_000, 100, true), ("p", "pic.com", if i % 5 == 0 { 400_000 } else { 0 }, 500, true)]), None);
        // 本来就慢
        let mut m = Sim::new();
        assert_eq!(m.run(20, |_| at("a", "a.com", 300_000)), None);
        assert_eq!(m.run(20, |_| at("a", "a.com", 50_000)), None);
        // 带宽被另一个下载占了，不管它走不走这个节点
        for mine in [true, false] {
            let mut m = Sim::new();
            m.run(20, |_| at("a", "dl.com", 10 * MB));
            assert_eq!(m.run(60, |_| vec![("a", "dl.com", 2 * MB, 0, true), ("b", "game.com", 8 * MB, 0, mine)]), None, "{mine}");
        }
    }

    #[test]
    fn slow_site_is_checked_only_once() {
        let mut m = Sim::new();
        m.run(20, |_| at("a", "dl.com", 8 * MB));
        m.close("a");
        let (_, slow) = m.run(30, |_| at("b", "slow.com", 400_000)).expect("和节点刚达到过的速度差很多，查一次");
        m.w.accept(m.t, &slow);
        assert_eq!(m.run(1200, |i| at("b", "slow.com", 350_000 + i % 5 * 30_000)), None, "是网站自己慢，不再反复查");
        // 换一条连接、中间又有别的快速下载，也一样
        m.close("b");
        m.run(20, |_| at("c", "dl.com", 8 * MB));
        m.close("c");
        assert_eq!(m.run(600, |_| at("d", "slow.com", 400_000)), None);
        // 节点刚确认过没问题的两分钟里，不查别的网站；之后照常
        let mut m = Sim::new();
        m.run(20, |_| at("a", "dl.com", 8 * MB));
        m.close("a");
        let (_, slow) = m.run(30, |_| at("b", "slow.com", 400_000)).unwrap();
        m.w.accept(m.t, &slow);
        m.close("b");
        let (secs, _) = m.run(300, |_| at("e", "other.com", 400_000)).unwrap();
        assert!(secs >= 118, "{secs}");
    }

    #[test]
    fn does_not_switch_when_offline() {
        let b = |a: Option<u32>, b: Option<u32>| vec![("a".to_owned(), a), ("b".to_owned(), b)];
        assert_eq!(judge(Some(900), &b(Some(10), None)), Verdict::Fine);
        assert_eq!(judge(None, &b(None, None)), Verdict::Offline);
        assert_eq!(judge(None, &b(Some(90), Some(40))), Verdict::Switch("b".into()));
    }

    #[test]
    fn measured_speed_outranks_latency() {
        let m = HashMap::from([("cur".to_owned(), (1000, false)), ("slow".to_owned(), (500, false)), ("ok".to_owned(), (900, false)), ("more".to_owned(), (500, true))]);
        assert!(speed_allows(&m, "cur", "ok"));
        assert!(!speed_allows(&m, "cur", "slow"));
        assert!(speed_allows(&m, "cur", "more"), "候选没有测到上限，留到换之前再对比");
        assert!(!speed_allows(&m, "cur", "unknown"));
        assert!(speed_allows(&m, "unknown", "slow"), "当前节点没实测过时不限制");
    }

    #[test]
    fn budget_recovers_over_time() {
        let t = Instant::now();
        let mut b = Budget::new(2, s(3600));
        b.spend(t);
        b.spend(t + s(1));
        assert!(!b.available(t + s(2)));
        assert!(b.available(t + s(3600)));
    }
}
