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

/// 「用着用着变慢」：持续下载时速度长时间远低于这个节点近期的水平。
#[derive(Default)]
pub struct SlowWatch {
    window: VecDeque<u64>,
    /// 近 10 分钟的 10 秒平均速度
    past: VecDeque<(Instant, u64)>,
    /// 对比过但没有更好的节点：等一阵再查，间隔逐次加倍
    retry: Option<(Instant, Duration)>,
}

impl SlowWatch {
    const WINDOW: usize = 10;
    /// 近期水平低于它时不判断：本来就慢，或没有像样的下载
    const MIN_PEAK: u64 = 500_000;

    /// 每秒调用一次。`downloading` 表示有连接正在持续下载大量数据。
    pub fn tick(&mut self, now: Instant, speed: u64, downloading: bool) -> bool {
        if !downloading {
            self.window.clear();
            return false;
        }
        self.window.push_back(speed);
        if self.window.len() < Self::WINDOW {
            return false;
        }
        while self.window.len() > Self::WINDOW {
            self.window.pop_front();
        }
        let avg = self.window.iter().sum::<u64>() / self.window.len() as u64;
        self.past.retain(|(t, _)| now.saturating_duration_since(*t) < Duration::from_secs(600));
        let peak = self.peak();
        self.past.push_back((now, avg));
        let slow = peak >= Self::MIN_PEAK && avg < peak * 2 / 5;
        if !slow {
            self.retry = None;
        }
        slow && self.retry.is_none_or(|(at, _)| now >= at)
    }

    /// 最近 3 秒的平均速度。10 秒窗口里还混着变慢之前的数据，不能代表现在。
    pub fn recent(&self) -> u64 {
        self.window.iter().rev().take(3).sum::<u64>() / 3
    }

    /// 近 10 分钟的最好水平
    pub fn peak(&self) -> u64 {
        self.past.iter().map(|(_, s)| *s).max().unwrap_or(0)
    }

    /// 对比后没有明显更快的节点（可能是对方网站或本机网络慢）：1 分钟后再查，之后间隔加倍，最长 10 分钟。
    pub fn postpone(&mut self, now: Instant) {
        let wait = self.retry.map_or(Duration::from_secs(60), |(_, d)| (d * 2).min(Duration::from_secs(600)));
        self.retry = Some((now + wait, wait));
    }
}

/// 有实测速度时，择优不能只看延迟：当前节点实测过，候选也要实测过且不比它慢多少才考虑。
pub fn speed_allows(speeds: &HashMap<String, u64>, current: &str, other: &str) -> bool {
    speeds.get(current).is_none_or(|c| speeds.get(other).is_some_and(|o| *o >= c * 4 / 5))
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

    #[test]
    fn detects_slowdown_but_not_light_use() {
        let t = Instant::now();
        let mut w = SlowWatch::default();
        let mut at = 0;
        let mut run = |w: &mut SlowWatch, n: u64, speed: u64, dl: bool| {
            (0..n).any(|_| {
                at += 1;
                w.tick(t + s(at), speed, dl)
            })
        };
        assert!(!run(&mut w, 30, 5_000_000, true));
        assert!(!run(&mut w, 60, 10_000, false), "没有下载时速度低很正常");
        assert!(!run(&mut w, 9, 1_000_000, true), "不足 10 秒");
        assert!(run(&mut w, 3, 1_000_000, true));
        assert_eq!(w.recent(), 1_000_000);
        w.postpone(t + s(200));
        assert!(!run(&mut w, 60, 1_000_000, true), "刚对比过，先不查");
        assert!(run(&mut w, 120, 1_000_000, true), "仍然慢，过一阵再查");
        let mut w = SlowWatch::default();
        assert!(!run(&mut w, 20, 300_000, true));
        assert!(!run(&mut w, 20, 50_000, true), "本来就慢的不判断");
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
        let m = HashMap::from([("cur".to_owned(), 1000), ("slow".to_owned(), 500), ("ok".to_owned(), 900)]);
        assert!(speed_allows(&m, "cur", "ok"));
        assert!(!speed_allows(&m, "cur", "slow"));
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
