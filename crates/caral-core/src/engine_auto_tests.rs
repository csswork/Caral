//! 用真实内核与可控的假节点验证自动切换。时间参数调短，判断规则不变。

use std::io::{Read, Write};
use std::net::TcpStream;

use super::super::smart::SmartSettings;
use super::super::smart::tests::{FakeNode, fake};
use super::super::Take;
use super::*;
use crate::store::Incoming;

struct Rig {
    e: Arc<Engine>,
    nodes: Vec<Arc<FakeNode>>,
    port: u16,
    stop: Arc<AtomicBool>,
    _dir: tempfile::TempDir,
}

const NAMES: [&str; 4] = ["香港 01", "香港 02", "香港 03", "日本 01"];

impl Rig {
    /// 4 个节点（3 个香港、1 个日本），外层分组引用主分组。没有内核时返回 None。
    fn new(port: u16, smart: SmartSettings, timing: Timing) -> Option<Self> {
        if crate::mihomo::find(None).is_none() {
            eprintln!("缺少 vendor/mihomo，跳过");
            return None;
        }
        let nodes: Vec<_> = NAMES.iter().map(|_| fake(4_000_000)).collect();
        let proxies: String = NAMES.iter().zip(&nodes).map(|(n, f)| format!("  - {{name: {n}, type: socks5, server: 127.0.0.1, port: {}}}\n", f.port)).collect();
        let sub = format!("proxies:\n{proxies}proxy-groups:\n  - {{name: 主, type: select, proxies: [{}]}}\n  - {{name: 漏网, type: select, proxies: [主, DIRECT]}}\nrules: ['MATCH,漏网']\n", NAMES.join(", "));
        let dir = tempfile::tempdir().unwrap();
        let e = Arc::new(Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap());
        e.update_settings(port, false, Take::PortOnly, false).unwrap();
        {
            let mut g = e.lock();
            let m = g.store.add(sub.as_bytes(), Incoming { name: "t".into(), ..Default::default() }).unwrap();
            g.store.set_current(&m.id).unwrap();
            g.settings.test_url = "http://delay.test/".into();
            g.settings.smart = SmartSettings { enabled: true, speed_url: "http://speed.test/f".into(), ..smart };
            *lock(&g.auto.timing) = timing;
        }
        e.connect().unwrap();
        // 控制接口先于代理端口就绪
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            std::thread::sleep(ms(50));
        }
        Some(Self { e, nodes, port, stop: Arc::default(), _dir: dir })
    }

    fn now(&self) -> String {
        self.e.groups().unwrap()[0].now.clone()
    }

    fn open(port: u16, host: &str) -> std::io::Result<TcpStream> {
        let mut s = TcpStream::connect(("127.0.0.1", port))?;
        s.set_read_timeout(Some(Duration::from_secs(8)))?;
        write!(s, "CONNECT {host}:80 HTTP/1.1\r\nHost: {host}:80\r\n\r\n")?;
        let mut b = [0; 256];
        let _ = s.read(&mut b)?;
        write!(s, "GET / HTTP/1.1\r\nHost: {host}\r\n\r\n")?;
        Ok(s)
    }

    /// 能否打开一个网页（收到响应）。
    fn fetch(port: u16, host: &str) -> bool {
        let mut b = [0; 64];
        Self::open(port, host).and_then(|mut s| s.read(&mut b)).is_ok_and(|n| b[..n].starts_with(b"HTTP/1.1 200"))
    }

    /// 后台持续打开网页，模拟正常上网。
    fn browse(&self) {
        let (port, stop) = (self.port, self.stop.clone());
        std::thread::spawn(move || {
            let mut i = 0;
            while !stop.load(Ordering::Relaxed) {
                i += 1;
                std::thread::spawn(move || Self::fetch(port, &format!("site{}.test", i % 7)));
                std::thread::sleep(Duration::from_millis(300));
            }
        });
    }

    fn wait(&self, secs: u64, what: &str, ok: impl Fn(&Self) -> bool) -> Duration {
        let t = Instant::now();
        while !ok(self) {
            assert!(t.elapsed() < Duration::from_secs(secs), "{what}：超时，当前节点 {}，记录 {:?}", self.now(), self.e.smart_status().events);
            std::thread::sleep(Duration::from_millis(100));
        }
        let t = t.elapsed();
        std::thread::sleep(Duration::from_millis(300)); // 等切换记录写完
        t
    }

    fn kill(&self, i: usize, dead: bool) {
        self.nodes[i].dead.store(dead, Ordering::SeqCst);
    }

    fn reasons(&self) -> Vec<SwitchReason> {
        self.e.smart_status().events.iter().map(|e| e.reason).collect()
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.e.disconnect();
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// 不做定期择优与检查，只看故障触发。
fn failures_only() -> Timing {
    Timing { tick: ms(200), health: ms(3_600_000), round: ms(3_600_000), recheck: ms(3_600_000), dwell: ms(3_600_000) }
}

#[test]
fn fails_over_and_rescues_waiting_request_but_not_when_offline() {
    let Some(r) = Rig::new(17871, SmartSettings::default(), failures_only()) else { return };
    r.browse();
    std::thread::sleep(ms(2500));
    assert_eq!(r.now(), "香港 01");

    r.kill(0, true);
    let port = r.port;
    let waiting = std::thread::spawn(move || Rig::fetch(port, "waiting.test"));
    let t = r.wait(6, "故障后切换", |r| r.now() != "香港 01");
    eprintln!("故障切换用时 {t:?}");
    assert!(waiting.join().unwrap(), "故障时正在等待的请求应当自动成功");
    assert!(r.now().starts_with("香港"), "只在同一地区内切换");
    let st = r.e.smart_status();
    assert_eq!((st.rescued, st.events[0].group.as_str(), st.events[0].reason), (1, "主", SwitchReason::Failed));
    assert_eq!(st.timeline.last().map(|s| s.node.clone()), Some(r.now()));
    // 用户自己的选择没有被改写
    assert!(r.e.settings().selections.is_empty());

    // 全部不通（本机断网）：不乱切
    let before = r.now();
    (0..4).for_each(|i| r.kill(i, true));
    std::thread::sleep(ms(6000));
    assert_eq!((r.now(), r.reasons().len()), (before.clone(), 1));
    (0..4).for_each(|i| r.kill(i, false));
    r.wait(8, "网络恢复", |r| Rig::fetch(r.port, "back.test"));

    // 更新规则等引起的热重载不会跳回旧节点；关闭后回到用户的节点
    r.e.set_custom_rules(vec![]).unwrap();
    assert_eq!(r.now(), before);
    r.e.set_smart_settings(SmartSettings { auto_best: false, failover: false, ..r.e.smart_settings() }).unwrap();
    assert_eq!(r.now(), "香港 01");
}

#[test]
fn pinned_node_is_replaced_temporarily_and_comes_back() {
    let timing = Timing { health: ms(400), ..failures_only() };
    let Some(r) = Rig::new(17872, SmartSettings::default(), timing) else { return };
    r.e.select("主", "香港 02").unwrap();
    assert!(r.e.smart_status().groups[0].pinned, "手动点选表示固定");
    r.browse();
    std::thread::sleep(ms(2000));
    r.kill(1, true);
    r.wait(8, "固定的节点故障", |r| r.now() != "香港 02");
    assert!(r.e.smart_status().groups[0].temporary);
    r.kill(1, false);
    r.wait(12, "恢复后换回", |r| r.now() == "香港 02");
    assert_eq!(r.reasons(), [SwitchReason::Recovered, SwitchReason::Failed]);
    assert!(!r.e.smart_status().groups[0].temporary);
}

#[test]
fn leaves_node_that_became_slow_without_breaking_download() {
    let Some(r) = Rig::new(17873, SmartSettings::default(), failures_only()) else { return };
    let mut dl = Rig::open(r.port, "big.test").unwrap();
    let got = Arc::new(AtomicU64::new(0));
    let (g2, stop) = (got.clone(), r.stop.clone());
    let reader = std::thread::spawn(move || {
        let mut b = vec![0; 65536];
        while !stop.load(Ordering::Relaxed) {
            match dl.read(&mut b) {
                Ok(n) if n > 0 => g2.fetch_add(n as u64, Ordering::Relaxed),
                _ => return false,
            };
        }
        true
    });
    std::thread::sleep(ms(14_000));
    assert_eq!(r.now(), "香港 01", "正常下载时不切换");
    r.nodes[0].rate.store(600_000, Ordering::SeqCst);
    let t = r.wait(30, "变慢后切换", |r| r.now() != "香港 01");
    eprintln!("变慢切换用时 {t:?}");
    assert_eq!(r.reasons(), [SwitchReason::Slow]);
    let before = got.load(Ordering::Relaxed);
    std::thread::sleep(ms(3000));
    assert!(got.load(Ordering::Relaxed) > before + 1_000_000, "正在进行的下载应继续");
    r.stop.store(true, Ordering::Relaxed);
    assert!(reader.join().unwrap());
}

/// 网站自己慢：查一次就知道不是节点的问题，不切换，之后也不再反复下载对比。
#[test]
fn slow_site_is_not_blamed_on_the_node() {
    let Some(r) = Rig::new(17878, SmartSettings::default(), failures_only()) else { return };
    let download = |host: &'static str| {
        let stop = Arc::new(AtomicBool::new(false));
        let (mut s, stop2) = (Rig::open(r.port, host).unwrap(), stop.clone());
        std::thread::spawn(move || {
            let mut b = vec![0; 65536];
            while !stop2.load(Ordering::Relaxed) && s.read(&mut b).is_ok_and(|n| n > 0) {}
        });
        stop
    };
    let fast = download("big.test");
    std::thread::sleep(ms(14_000));
    fast.store(true, Ordering::Relaxed);
    let slow = download("slow.test");
    std::thread::sleep(ms(26_000));
    slow.store(true, Ordering::Relaxed);
    assert_eq!((r.now().as_str(), r.reasons().len()), ("香港 01", 0));
    let tested: Vec<_> = r.nodes.iter().map(|n| n.tested.load(Ordering::SeqCst)).collect();
    assert_eq!(tested, [1, 0, 0, 0], "只对当前节点查一次，不用测备用节点");
}

#[test]
fn moves_to_consistently_faster_node_and_follows_region_choice() {
    let timing = Timing { round: ms(1000), recheck: ms(500), ..failures_only() };
    let smart = SmartSettings::default();
    let Some(r) = Rig::new(17874, smart, timing) else { return };
    r.nodes[0].delay_ms.store(250, Ordering::SeqCst);
    r.nodes[1].delay_ms.store(120, Ordering::SeqCst);
    // 香港 03 延迟最低，但下载很慢，不应选它
    r.nodes[2].rate.store(200_000, Ordering::SeqCst);
    r.browse();
    r.wait(40, "换到更快的节点", |r| r.now() == "香港 02");
    assert_eq!(r.reasons(), [SwitchReason::Faster]);

    // 指定国家：立即换到那个国家；固定后恢复用户的节点
    r.e.set_group_policy("主", GroupPolicy { pinned: false, region: "JP".into() }).unwrap();
    r.wait(8, "换到日本", |r| r.now() == "日本 01");
    r.e.set_group_policy("主", GroupPolicy { pinned: true, region: String::new() }).unwrap();
    assert_eq!(r.now(), "香港 01");
    // 采用测速结果不算固定
    r.e.set_group_policy("主", GroupPolicy::default()).unwrap();
    r.e.select_keep_auto("主", "香港 03").unwrap();
    assert!(!r.e.smart_status().groups[0].pinned);
}

#[test]
fn builds_timeline_for_last_day() {
    let ev = |at, from: &str, to: &str, reason| SwitchEvent { at, group: "主".into(), from: from.into(), to: to.into(), reason };
    let now = 1_000_000;
    let mut events = vec![
        ev(now - 2 * DAY, "", "a", SwitchReason::Start),
        ev(now - DAY + 100, "a", "b", SwitchReason::Failed),
        ev(now - 500, "b", "", SwitchReason::Stop),
        ev(now - 300, "", "a", SwitchReason::Start),
    ];
    events.push(SwitchEvent { group: "其他".into(), ..ev(now - 200, "x", "y", SwitchReason::Failed) });
    let got: Vec<_> = timeline(&events, now).into_iter().map(|s| (s.node, s.start - now, s.end - now, s.rescued)).collect();
    assert_eq!(got, [("a".into(), -DAY, -DAY + 100, false), ("b".into(), -DAY + 100, -500, true), ("a".into(), -300, 0, false)]);
}

/// 下载占满节点时延迟测试会超时，这不是故障。
#[test]
fn saturated_node_is_not_treated_as_dead() {
    let timing = Timing { health: ms(1000), ..failures_only() };
    let Some(r) = Rig::new(17875, SmartSettings::default(), timing) else { return };
    let mut dl = Rig::open(r.port, "big.test").unwrap();
    let stop = r.stop.clone();
    std::thread::spawn(move || {
        let mut b = vec![0; 65536];
        while !stop.load(Ordering::Relaxed) && dl.read(&mut b).is_ok_and(|n| n > 0) {}
    });
    std::thread::sleep(ms(3000));
    r.nodes[0].delay_ms.store(20_000, Ordering::SeqCst); // 新请求迟迟没有响应，正在进行的下载不受影响
    r.browse();
    std::thread::sleep(ms(12_000));
    assert_eq!((r.now().as_str(), r.reasons().len()), ("香港 01", 0));
}

#[test]
fn spreads_downloads_of_chosen_sites_over_nodes() {
    let smart = SmartSettings { parallel: true, parallel_sites: vec!["dl.test".into()], ..Default::default() };
    let Some(r) = Rig::new(17876, smart, failures_only()) else { return };
    r.nodes.iter().for_each(|n| n.rate.store(1_000_000, Ordering::SeqCst));
    r.wait(8, "分配节点", |r| r.e.smart_status().parallel.len() == 3);
    let nodes = r.e.smart_status().parallel;
    assert!(nodes.iter().all(|n| n.starts_with("香港")), "{nodes:?}");

    // 同时开几个连接下载，返回总速度（MB/s）
    let speed = |host: &'static str, count: usize| {
        let got = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        for _ in 0..count {
            let (got, stop, port) = (got.clone(), stop.clone(), r.port);
            std::thread::spawn(move || {
                let Ok(mut s) = Rig::open(port, host) else { return };
                let mut b = vec![0; 65536];
                while !stop.load(Ordering::Relaxed) {
                    let Ok(n @ 1..) = s.read(&mut b) else { return };
                    got.fetch_add(n as u64, Ordering::Relaxed);
                }
            });
        }
        std::thread::sleep(ms(1000));
        let before = got.load(Ordering::Relaxed);
        std::thread::sleep(ms(2000));
        let mbps = (got.load(Ordering::Relaxed) - before) as f64 / 2e6;
        stop.store(true, Ordering::Relaxed);
        std::thread::sleep(ms(300));
        mbps
    };
    let (one, three, other) = (speed("a.dl.test", 1), speed("a.dl.test", 3), speed("other.test", 3));
    eprintln!("并行网站 1 个连接 {one:.2}、3 个连接 {three:.2}；其他网站 3 个连接 {other:.2} MB/s");
    assert!(one < 1.3 && other < 1.3, "单个连接、没有指定的网站不叠加");
    assert!(three > 2.5);
    // 隐藏分组不出现在界面上
    assert!(r.e.connections().iter().all(|c| c.chain.iter().all(|n| !is_internal_group(n))));
    assert!(r.e.rules().unwrap().iter().all(|x| !is_internal_group(&x.proxy)));

    // 一个节点坏了：请求仍然成功，并换掉它
    let bad = NAMES.iter().position(|n| *n == nodes[0]).unwrap();
    r.kill(bad, true);
    let port = r.port;
    let ok: Vec<bool> = (0..6).map(|_| std::thread::spawn(move || Rig::fetch(port, "b.dl.test"))).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect();
    assert!(ok.iter().all(|x| *x), "{ok:?}");
    r.wait(40, "换掉坏节点", |r| {
        Rig::fetch(r.port, "c.dl.test");
        !r.e.smart_status().parallel.contains(&nodes[0])
    });

    // 关闭后恢复
    r.e.set_smart_settings(SmartSettings { parallel: false, ..r.e.smart_settings() }).unwrap();
    r.wait(5, "关闭", |r| r.e.smart_status().parallel.is_empty());
}

#[test]
fn recalls_fastest_node_of_each_network() {
    let timing = Timing { round: ms(1000), recheck: ms(500), ..failures_only() };
    let Some(r) = Rig::new(17877, SmartSettings::default(), timing) else { return };
    r.e.set_network("wifi|192.168.1.1");
    r.nodes[0].delay_ms.store(250, Ordering::SeqCst);
    r.nodes[2].delay_ms.store(250, Ordering::SeqCst);
    r.browse();
    r.wait(30, "家里换到更快的节点", |r| r.now() == "香港 02");
    assert_eq!(r.e.smart_status().networks, 1);

    // 断开重连：App 重启后内存里的选择已丢失，直接用回记住的节点，不用重新比较几轮
    r.e.disconnect().unwrap();
    lock(&r.e.lock().auto.overlay).clear();
    *lock(&r.e.lock().auto.timing) = failures_only();
    r.e.lock().settings.selections.insert("主".into(), "香港 01".into());
    r.e.connect().unwrap();
    r.wait(12, "重连后用回记住的节点", |r| r.now() == "香港 02");
    assert_eq!(r.reasons()[0], SwitchReason::Remembered);

    // 换到新网络：没有记录，保持不动；在这里采用另一个节点
    r.e.set_network("cell|46000");
    std::thread::sleep(ms(5000));
    assert_eq!(r.now(), "香港 02");
    r.nodes[2].delay_ms.store(0, Ordering::SeqCst);
    r.e.select_keep_auto("主", "香港 03").unwrap();
    assert_eq!(r.e.smart_status().networks, 2);
    // 回到家里的网络：换回家里最快的；再切到流量：换回流量下最快的
    r.e.set_network("wifi|192.168.1.1");
    r.wait(12, "回到家里", |r| r.now() == "香港 02");
    r.e.set_network("cell|46000");
    r.wait(12, "回到流量", |r| r.now() == "香港 03");

    // 记住的节点坏了就不用它
    r.kill(1, true);
    r.e.set_network("wifi|192.168.1.1");
    std::thread::sleep(ms(8000));
    assert_ne!(r.now(), "香港 02");
    r.kill(1, false);
    // 固定的节点不受影响；关闭后不再恢复
    r.e.select("主", "香港 01").unwrap();
    r.e.set_network("cell|46000");
    std::thread::sleep(ms(6000));
    assert_eq!(r.now(), "香港 01");
    r.e.clear_network_memory();
    assert_eq!(r.e.smart_status().networks, 0);
}

impl Rig {
    /// 所有流量走「香港自动」，返回时已经选好节点。
    fn use_hk(&self) {
        self.e.set_other_route(Some(super::super::Route::Region("HK".into()))).unwrap();
        self.wait(10, "选出最快的节点", |r| r.hk().is_some());
    }

    /// 香港分组正在用的节点；外层 None = 还没选，内层 None = 全都不通。
    fn hk_state(&self) -> Option<Option<String>> {
        self.e.lock().auto.region_nodes().get("__caral_region_HK").cloned()
    }

    fn hk(&self) -> Option<String> {
        self.hk_state().flatten()
    }
}

/// 智能选路关着也一样：选了国家就用那里最快的节点，坏了换下一个最快的，只在这个国家里换。
#[test]
fn region_route_uses_fastest_node_and_replaces_dead_ones() {
    let Some(r) = Rig::new(17841, SmartSettings::default(), failures_only()) else { return };
    r.e.set_smart_settings(SmartSettings { enabled: false, ..r.e.smart_settings() }).unwrap();
    for (i, d) in [250, 60, 140, 5].into_iter().enumerate() {
        r.nodes[i].delay_ms.store(d, Ordering::SeqCst);
    }
    r.use_hk();
    assert_eq!(r.hk().as_deref(), Some("香港 02"), "延迟最低的香港节点，不是更快的日本节点");
    assert_eq!(r.now(), "香港 01", "主线路不受影响");
    r.browse();
    std::thread::sleep(ms(2000));
    assert!(r.e.connections().iter().any(|c| c.chain.last().is_some_and(|n| n == "香港 02")), "流量确实走这个节点");

    r.kill(1, true);
    let port = r.port;
    let waiting = std::thread::spawn(move || Rig::fetch(port, "waiting.test"));
    let t = r.wait(8, "故障后切换", |r| r.hk().as_deref() == Some("香港 03"));
    eprintln!("国家组故障切换用时 {t:?}");
    assert!(waiting.join().unwrap(), "故障时正在等待的请求应当自动成功");

    r.kill(2, true);
    r.wait(12, "再换一个", |r| r.hk().as_deref() == Some("香港 01"));
    // 更新规则等引起的热重载不影响已选的节点
    r.e.set_custom_rules(vec![]).unwrap();
    std::thread::sleep(ms(1000));
    assert_eq!(r.hk().as_deref(), Some("香港 01"));
    assert!(Rig::fetch(r.port, "after-reload.test"));

    // 这个国家全都不通：标记出来，不跑到别的国家；有节点恢复后自动用上（包括之前坏过的）
    r.kill(0, true);
    r.wait(15, "全部不通", |r| r.hk_state() == Some(None));
    r.kill(1, false);
    r.wait(25, "恢复", |r| r.hk().as_deref() == Some("香港 02"));
    r.wait(8, "恢复上网", |r| Rig::fetch(r.port, "back.test"));
    assert!(r.reasons().is_empty(), "不记入主线路的切换记录");
}

/// 使用中出现明显更快的节点时换过去。
#[test]
fn region_route_moves_to_faster_node() {
    let timing = Timing { round: ms(1000), recheck: ms(500), ..failures_only() };
    let Some(r) = Rig::new(17842, SmartSettings::default(), timing) else { return };
    for (i, d) in [60, 200, 200, 5].into_iter().enumerate() {
        r.nodes[i].delay_ms.store(d, Ordering::SeqCst);
    }
    r.use_hk();
    assert_eq!(r.hk().as_deref(), Some("香港 01"));
    r.browse();
    r.nodes[0].delay_ms.store(400, Ordering::SeqCst);
    r.nodes[2].delay_ms.store(50, Ordering::SeqCst);
    let t = r.wait(40, "换到更快的节点", |r| r.hk().as_deref() == Some("香港 03"));
    eprintln!("国家组择优用时 {t:?}");
}
