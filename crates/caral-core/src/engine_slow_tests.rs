//! 用真实内核验证：发现直连很慢的网站，用户改走代理后显示新的速度。

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use super::super::smart::SmartSettings;
use super::super::smart::tests::fake;
use super::super::{ProxyMode, Take};
use super::*;
use crate::store::Incoming;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// 本机的网站，每条连接每秒发送 `rate` 字节。
fn site(rate: usize) -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            std::thread::spawn(move || {
                let _ = s.read(&mut [0; 512]);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000000\r\n\r\n");
                while s.write_all(&vec![0; rate / 10]).is_ok() {
                    std::thread::sleep(ms(100));
                }
            });
        }
    });
    port
}

/// 经代理端口一直下载，直到连接断开或 `stop`。
fn download(port: u16, host: &str) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "CONNECT {host} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let _ = s.read(&mut [0; 256]).unwrap();
    write!(s, "GET / HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    let stop2 = stop.clone();
    std::thread::spawn(move || {
        let mut b = vec![0; 65536];
        while !stop2.load(Ordering::Relaxed) && s.read(&mut b).is_ok_and(|n| n > 0) {}
    });
    stop
}

#[test]
fn lists_slow_direct_site_and_shows_speed_after_switching() {
    if crate::mihomo::find(None).is_none() {
        eprintln!("缺少 vendor/mihomo，跳过");
        return;
    }
    let (node, web, port) = (fake(3_000_000), site(60_000), 17865);
    let host = format!("eu7.files.example.com:{web}");
    let sub = format!(
        "proxies: [{{name: 香港 01, type: socks5, server: 127.0.0.1, port: {}}}]\nproxy-groups: [{{name: 主, type: select, proxies: [香港 01]}}]\nhosts: {{eu7.files.example.com: 127.0.0.1}}\nrules: ['DOMAIN-SUFFIX,example.com,DIRECT', 'MATCH,主']\n",
        node.port
    );
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
    e.update_settings(port, false, Take::PortOnly, false).unwrap();
    {
        let mut g = e.lock();
        let m = g.store.add(sub.as_bytes(), Incoming { name: "t".into(), ..Default::default() }).unwrap();
        g.store.set_current(&m.id).unwrap();
        g.settings.smart = SmartSettings { enabled: true, auto_best: false, failover: false, ..Default::default() };
    }
    e.connect().unwrap();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        std::thread::sleep(ms(50));
    }
    std::thread::sleep(ms(1500));
    let sites = || e.smart_status().slow_sites;
    let wait = |secs: u64, ok: &dyn Fn(&[SlowSiteStatus]) -> bool| {
        let t = Instant::now();
        while !ok(&sites()) {
            assert!(t.elapsed() < Duration::from_secs(secs), "超时：{:?}", sites());
            std::thread::sleep(ms(200));
        }
        t.elapsed()
    };

    let before = e.smart_generation();
    let _dl = download(port, &host);
    let t = wait(35, &|s| !s.is_empty());
    let found = sites();
    eprintln!("{t:?} 后发现 {found:?}");
    assert!(t > Duration::from_secs(18));
    assert_eq!((found[0].domain.as_str(), found[0].switched, found[0].proxied), ("files.example.com", false, None));
    assert!((45_000..75_000).contains(&found[0].direct));
    assert_ne!(e.smart_generation(), before, "界面靠它知道要刷新");
    assert!(e.settings().routing.domains.is_empty(), "只提示，不自动改线路");

    // 用户自己指定了直连：不再列出
    let direct = caral_profile::custom::CustomRule { kind: CustomKind::DomainSuffix, value: "example.com".into(), target: Target::Direct, enabled: true };
    e.set_custom_rules(vec![direct]).unwrap();
    assert!(sites().is_empty());
    e.set_custom_rules(vec![]).unwrap();
    assert_eq!(sites().len(), 1);

    // 改走代理：重新下载后显示代理的速度
    e.set_domain_route("files.example.com", "", Some(Route::Main)).unwrap();
    assert!(sites()[0].switched && sites()[0].proxied.is_none());
    let dl = download(port, &host);
    wait(15, &|s| s[0].proxied.is_some_and(|p| p > 2_000_000));
    eprintln!("改走代理后 {:?}", sites());
    dl.store(true, Ordering::Relaxed);

    // 恢复直连后回到原来的状态；关掉开关、非智能分流模式下都不观察
    e.set_domain_route("files.example.com", "", None).unwrap();
    assert!(!sites()[0].switched);
    e.set_smart_settings(SmartSettings { slow_direct: false, ..e.smart_settings() }).unwrap();
    assert!(sites().is_empty() && !e.lock().slow.on.load(Ordering::Relaxed));
    e.set_smart_settings(SmartSettings { slow_direct: true, ..e.smart_settings() }).unwrap();
    assert!(sites().len() == 1 && e.lock().slow.on.load(Ordering::Relaxed));
    e.set_mode(ProxyMode::Direct).unwrap();
    assert!(!e.lock().slow.on.load(Ordering::Relaxed));

    // 忽略：不再列出，重启后也一样
    e.ignore_slow_site("files.example.com");
    assert!(sites().is_empty());
    e.disconnect().unwrap();
    drop(e);
    let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
    assert!(e.smart_status().slow_sites.is_empty());
}

/// 国内网站走代理不会更快，不提示。
#[test]
fn recognizes_domestic_sites() {
    let geo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/geo/geosite.dat");
    if !geo.exists() {
        eprintln!("缺少 vendor/geo，跳过");
        return;
    }
    for (domain, cn) in [("d1.music.126.net", true), ("mirrors.tuna.tsinghua.edu.cn", true), ("blob.core.windows.net", false), ("steamcdn-a.akamaihd.net", false), ("cdn-apple.com", false)] {
        assert_eq!(geosite::belongs(&geo, "CN", domain), cn, "{domain}");
    }
    assert!(!geosite::belongs(Path::new("/nonexistent"), "CN", "a.com"));
}
