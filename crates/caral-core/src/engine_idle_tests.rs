//! AnyTLS 复用连接带来的问题：失联的旧连接（「保留连接」），以及测速时连接新旧不同。
//! 两个真实内核互连，一个当 AnyTLS 服务端，一个由引擎启动；中间的转发可以让已有的连接失联，也模拟 TCP 逐步提速。

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};

use super::super::Take;
use super::super::smart::SmartSettings;
use super::super::smart::tests::{FakeNode, fake};
use super::*;
use crate::store::Incoming;

const NODE: &str = "香港 01";
/// 转发模拟的一个来回
const RTT: Duration = Duration::from_millis(100);

/// 失联之后，已有的连接不再传数据，也不断开——和换了网络、或移动网络丢掉空闲连接时一样。新连接正常。
///
/// 下行按 TCP 的样子提速：一条新连接每个来回能传的量从很少开始翻倍，直到节点的上限；连接复用时接着之前的速度。
struct Relay {
    port: u16,
    accepted: AtomicUsize,
    cuts: AtomicUsize,
    /// 上限，字节/秒
    limit: AtomicUsize,
}

fn relay(to: u16) -> Arc<Relay> {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let relay = Arc::new(Relay { port: l.local_addr().unwrap().port(), accepted: AtomicUsize::new(0), cuts: AtomicUsize::new(0), limit: AtomicUsize::new(30_000_000) });
    let r = relay.clone();
    std::thread::spawn(move || {
        for a in l.incoming().flatten() {
            let Ok(b) = TcpStream::connect(("127.0.0.1", to)) else { continue };
            r.accepted.fetch_add(1, Ordering::SeqCst);
            let born = r.cuts.load(Ordering::SeqCst);
            for (down, mut from, mut into) in [(false, a.try_clone().unwrap(), b.try_clone().unwrap()), (true, b, a)] {
                let r = r.clone();
                std::thread::spawn(move || {
                    let alive = || r.cuts.load(Ordering::SeqCst) == born;
                    let mut buf = vec![0; 65536];
                    let (mut window, mut sent, mut started) = (40_000, 0, Instant::now());
                    while let Ok(n @ 1..) = from.read(&mut buf) {
                        if alive() && into.write_all(&buf[..n]).is_err() {
                            break;
                        }
                        // 这个来回能传的量用完了，等下一个
                        sent += n;
                        if started.elapsed() >= RTT {
                            (sent, started) = (n, Instant::now());
                        }
                        if down && sent >= window {
                            std::thread::sleep(RTT.saturating_sub(started.elapsed()));
                            window = (window * 2).min(r.limit.load(Ordering::SeqCst) / 10);
                            (sent, started) = (0, Instant::now());
                        }
                    }
                    if alive() {
                        let _ = into.shutdown(Shutdown::Both);
                    }
                });
            }
        }
    });
    relay
}

struct Rig {
    e: Engine,
    relays: Vec<Arc<Relay>>,
    /// 服务端把流量交给它，由它回应任何网址
    site: Arc<FakeNode>,
    server: Child,
    port: u16,
    dir: tempfile::TempDir,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = self.e.disconnect();
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

impl Rig {
    fn new(port: u16) -> Option<Self> {
        Self::with(port, &[NODE])
    }

    /// 几个节点各有自己的转发，背后是同一个服务端。没有内核、或没有 openssl（用来生成临时证书）时返回 None。
    fn with(port: u16, names: &[&str]) -> Option<Self> {
        let Some(bin) = crate::mihomo::find(None) else {
            eprintln!("缺少 vendor/mihomo，跳过");
            return None;
        };
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("server");
        std::fs::create_dir(&home).unwrap();
        let cert = Command::new("openssl")
            .args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-subj", "/CN=test", "-keyout", "key.pem", "-out", "cert.pem"])
            .current_dir(&home)
            .stderr(Stdio::null())
            .status();
        if !cert.is_ok_and(|s| s.success()) {
            eprintln!("缺少 openssl，跳过");
            return None;
        }
        let site = fake(40_000_000);
        let listen = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let config = format!(
            "mode: rule\nipv6: false\nlisteners: [{{name: in, type: anytls, port: {listen}, listen: 127.0.0.1, users: {{u: pw}}, certificate: ./cert.pem, private-key: ./key.pem}}]\nproxies: [{{name: up, type: socks5, server: 127.0.0.1, port: {}}}]\nrules: ['MATCH,up']\n",
            site.port
        );
        std::fs::write(home.join("config.yaml"), config).unwrap();
        let server = Command::new(bin).arg("-d").arg(&home).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let relays: Vec<_> = names.iter().map(|_| relay(listen)).collect();
        let nodes: String = names.iter().zip(&relays).map(|(n, r)| format!("  - {{name: {n}, type: anytls, server: 127.0.0.1, port: {}, password: pw, skip-cert-verify: true}}\n", r.port)).collect();
        let sub = format!("proxies:\n{nodes}proxy-groups: [{{name: 主, type: select, proxies: [{}]}}]\nrules: ['MATCH,主']\n", names.join(", "));
        let e = Engine::new_ephemeral(dir.path().join("app"), None).unwrap();
        e.update_settings(port, false, Take::PortOnly, false).unwrap();
        {
            let mut g = e.lock();
            let m = g.store.add(sub.as_bytes(), Incoming { name: "t".into(), ..Default::default() }).unwrap();
            g.store.set_current(&m.id).unwrap();
            g.settings.test_url = "http://delay.test/".into();
            // 只看保留连接，不让自动选路插手
            g.settings.smart = SmartSettings { enabled: true, auto_best: false, failover: false, speed_url: "http://speed.test/f".into(), ..Default::default() };
        }
        let r = Self { e, relays, site, server, port, dir };
        r.e.connect().unwrap();
        // 端口能连上时内核可能还没开始转发：等到真的能打开网页。此后正好留有一条空闲连接
        let t = Instant::now();
        while TcpStream::connect(("127.0.0.1", listen)).is_err() || r.fetch(1).0 == 0 {
            assert!(t.elapsed() < Duration::from_secs(15), "内核没有就绪");
            std::thread::sleep(ms(50));
        }
        assert_eq!(r.accepted(), 1);
        Some(r)
    }

    fn open(port: u16) -> std::io::Result<TcpStream> {
        let mut s = TcpStream::connect(("127.0.0.1", port))?;
        s.set_read_timeout(Some(Duration::from_secs(8)))?;
        write!(s, "CONNECT a.test:80 HTTP/1.1\r\nHost: a.test:80\r\n\r\n")?;
        let _ = s.read(&mut [0; 256])?;
        write!(s, "GET / HTTP/1.1\r\nHost: a.test\r\n\r\n")?;
        Ok(s)
    }

    /// 同时打开几个网页，返回成功的个数与总用时。
    fn fetch(&self, count: usize) -> (usize, Duration) {
        let (t, port) = (Instant::now(), self.port);
        let one = move || {
            let mut b = [0; 64];
            Self::open(port).and_then(|mut s| s.read(&mut b)).is_ok_and(|n| b[..n].starts_with(b"HTTP/1.1 200"))
        };
        let all: Vec<_> = (0..count).map(|_| std::thread::spawn(one)).collect();
        let ok = all.into_iter().map(|h| h.join().unwrap()).filter(|ok| *ok).count();
        let t = t.elapsed();
        std::thread::sleep(ms(300)); // 用完的连接放回去要一点时间
        (ok, t)
    }

    fn accepted(&self) -> usize {
        self.relays[0].accepted.load(Ordering::SeqCst)
    }

    /// 已有的连接全部失联。
    fn cut(&self) {
        self.relays[0].cuts.fetch_add(1, Ordering::SeqCst);
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("app/run/config.yaml")).unwrap()
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

const FAST: Duration = Duration::from_millis(1500);

#[test]
fn notices_network_change_and_long_sleep() {
    let mut w = IdleWatch::default();
    let t = SystemTime::now();
    let at = |s: u64| t + Duration::from_secs(s);
    assert!(!w.note("", at(0)), "刚启动还不知道是哪个网络");
    assert!(!w.note("home", at(1)));
    assert!(!w.note("home", at(2)));
    assert!(!w.note("", at(3)), "断网");
    assert!(!w.note("home", at(4)), "连回同一个网络");
    assert!(!w.note("", at(5)));
    assert!(w.note("office", at(6)), "中间断过网，仍然认得出换了网络");
    assert!(!w.note("office", at(7)));
    assert!(!w.note("office", at(40)), "短暂卡顿不算睡眠");
    assert!(w.note("office", at(140)));
    assert!(!w.note("office", at(100)), "系统时间被调回去");
}

#[test]
fn switch_controls_how_long_connections_are_kept() {
    let Some(r) = Rig::new(17861) else { return };
    assert!(r.config().contains("idle-session-timeout: 300"));
    let phone = Engine::runtime_config(&r.e.lock(), "", Some(0)).unwrap();
    assert_eq!(phone["proxies"][0]["idle-session-timeout"], 120);
    for off in [SmartSettings { keep_idle: false, ..r.e.smart_settings() }, SmartSettings { enabled: false, ..r.e.smart_settings() }] {
        let on = r.e.set_smart_settings(SmartSettings { enabled: true, keep_idle: true, ..r.e.smart_settings() }).unwrap();
        assert!(on.keep_idle && r.config().contains("idle-session-timeout: 300"));
        r.e.set_smart_settings(off).unwrap();
        assert!(!r.config().contains("idle-session-timeout"));
    }
    assert_eq!(r.fetch(1).0, 1);
}

#[test]
fn reuses_connections_but_drops_dead_ones_after_network_change() {
    let Some(r) = Rig::new(17862) else { return };
    r.e.set_network("home");
    assert_eq!((r.fetch(1).0, r.fetch(1).0, r.accepted()), (1, 1, 1), "应当一直复用同一条连接");

    // 正在进行的下载不受影响
    let mut dl = Rig::open(r.port).unwrap();
    let mut b = vec![0; 65536];
    assert!(dl.read(&mut b).unwrap() > 0);
    r.e.set_network("office");
    let t = Instant::now();
    let mut got = 0;
    while t.elapsed() < ms(2000) {
        got += dl.read(&mut b).unwrap();
    }
    assert!(got > 2_000_000, "清理空闲连接后，下载应当继续，2 秒只收到 {got}");
    drop(dl);

    // 不知道换了网络时：请求撞上失联的连接，白等 3 秒还失败
    assert_eq!(r.fetch(1).0, 1);
    r.cut();
    let (ok, t) = r.fetch(1);
    eprintln!("撞上失联的连接：成功 {ok}，用时 {t:?}");
    assert!(ok == 0 && t > ms(2500));

    // 换网络后先清掉：马上就能用
    assert_eq!(r.fetch(3).0, 3);
    r.cut();
    r.e.set_network("home");
    let (ok, t) = r.fetch(3);
    eprintln!("换网络并清理后：成功 {ok}，用时 {t:?}");
    assert!(ok == 3 && t < FAST);
    // 所选节点、自动选路的状态都还在
    assert_eq!(r.e.groups().unwrap()[0].now, NODE);
    assert!(lock(&r.e.lock().auto.cfg).profile.len() > 1);
}

#[test]
fn phone_rechecks_idle_connections_after_sleep() {
    let Some(r) = Rig::new(17863) else { return };
    r.site.delay_ms.store(300, Ordering::SeqCst); // 让 4 个请求同时进行，各用一条连接
    assert_eq!((r.fetch(4).0, r.accepted()), (4, 4));
    r.site.delay_ms.store(0, Ordering::SeqCst);

    let (auto, ctl) = {
        let g = r.e.lock();
        (g.auto.clone(), g.running.as_ref().unwrap().core.controller().clone())
    };
    let cfg = Cfg { idle_nodes: [NODE.to_owned()].into(), ..(**lock(&auto.cfg)).clone() };
    let mut w = r.e.auto_worker(auto.clone(), ctl, Arc::default());
    w.refresh(&cfg, Instant::now(), &Timing::default());

    // 连接都还好：只试一条，不多建连接
    let t = Instant::now();
    w.recheck_idle(&cfg);
    assert!(t.elapsed() < FAST && r.accepted() == 4);

    r.cut();
    let t = Instant::now();
    w.recheck_idle(&cfg);
    eprintln!("清掉失联的连接用时 {:?}", t.elapsed());
    let (ok, t) = r.fetch(4);
    eprintln!("之后同时打开 4 个网页：成功 {ok}，用时 {t:?}");
    assert!(ok == 4 && t < FAST);
    assert!(r.e.groups().unwrap()[0].nodes[0].delay_ms.is_some_and(|d| d > 0), "界面上不应停在「超时」");
}

/// 候选节点的连接已经提过速、当前节点用的是新连接时，不能因此说候选更快。
#[test]
fn speed_test_is_fair_to_new_and_reused_connections() {
    let Some(r) = Rig::with(17864, &[NODE, "香港 02"]) else { return };
    let show = |x: &super::super::SpeedReport| {
        let nodes: Vec<_> = x.nodes.iter().map(|n| format!("{}{} {:.1} MB/s{}", if n.current { "*" } else { "" }, n.name, n.speed.unwrap_or(0) as f64 / 1e6, if n.at_least { "+" } else { "" })).collect();
        eprintln!("{nodes:?}，用了 {:.1} MB", x.bytes as f64 / 1e6);
    };
    let first = r.e.find_fastest("主", "").unwrap();
    show(&first);
    // 当前节点同时开几个网页：连接池里最新的是还没提过速的连接，下次就会用它
    r.site.delay_ms.store(200, Ordering::SeqCst);
    assert_eq!(r.fetch(4).0, 4);
    r.site.delay_ms.store(0, Ordering::SeqCst);
    let again = r.e.find_fastest("主", "").unwrap();
    show(&again);
    for x in [&first, &again] {
        assert!(x.nodes.iter().find(|n| n.current).unwrap().at_least, "两个节点一样快，当前节点没有拖后腿");
        assert!(!x.unstable && x.bytes < 12_000_000, "不用复核");
    }

    // 当前节点真的只有 2 MB/s：两个都复核一次，再下结论
    r.relays[0].limit.store(2_000_000, Ordering::SeqCst);
    r.cut();
    r.e.set_network("home");
    r.e.set_network("office"); // 清掉旧连接
    let slow = r.e.find_fastest("主", "").unwrap();
    show(&slow);
    let cur = slow.nodes.iter().find(|n| n.current).unwrap();
    assert!(!cur.at_least && (1_500_000..3_000_000).contains(&cur.speed.unwrap()));
    assert!(slow.nodes[0].name == "香港 02" && slow.nodes[0].speed.unwrap() > cur.speed.unwrap() * 3);
    assert!(slow.bytes > 20_000_000 && !slow.unstable);
}
