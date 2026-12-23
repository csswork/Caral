use super::*;
use crate::geosite::tests::build;
use crate::store::Incoming;
use crate::{Route, Take};

const SUB: &str = "find-process-mode: always
proxies:
  - {name: 香港 01, type: ss, server: 127.0.0.1, port: 9, cipher: aes-128-gcm, password: x}
proxy-groups:
  - {name: 主, type: select, proxies: [香港 01, DIRECT]}
rules: ['MATCH,DIRECT']
";

fn engine(dir: &Path) -> Engine {
    let e = Engine::new_ephemeral(dir.to_path_buf(), None).unwrap();
    {
        let mut g = e.lock();
        let dat = build(&[(GEOSITE_ADS, &[(2, "geo-ads.test")]), ("CN", &[(2, "cn.test")])]); // 内核用 CN 检查文件是否完好
        std::fs::write(g.paths.run().join("geosite.dat"), dat).unwrap();
        let id = g.store.add(SUB.as_bytes(), Incoming { name: "t".into(), ..Default::default() }).unwrap().id;
        g.store.set_current(&id).unwrap();
        // 预先放好名单，测试不联网
        for (l, body) in LISTS.iter().zip(["+.list-ads.test\nexact.test\n", "+.strong-ads.test\n"]) {
            std::fs::create_dir_all(&g.ads.dir).unwrap();
            std::fs::write(g.ads.file(l), body).unwrap();
            g.ads.save_meta(l, Meta { count: 2, checked_at: now(), tried_at: now(), ..Meta::default() });
        }
    }
    e
}

fn rules(e: &Engine) -> Vec<String> {
    let cfg = Engine::runtime_config(&e.lock(), "", None).unwrap();
    cfg["rules"].as_sequence().unwrap().iter().filter_map(|v| v.as_str().map(str::to_owned)).filter(|r| !r.ends_with(",__caral_geo")).collect()
}

fn block(e: &Engine, port: u16, app: &str, host: &str) {
    let who = if app.is_empty() { String::new() } else { format!("({app})") };
    lock(&e.conns).apply_log(&format!("[TCP] 198.18.0.1:{port}{who} --> {host}:443 match RuleSet(__caral_ads_awavenue) using __caral_ads[REJECT]"));
}

#[test]
fn off_leaves_config_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    assert_eq!(rules(&e), ["MATCH,DIRECT"]);
    e.set_ads_app("app.x", false).unwrap();
    assert_eq!(rules(&e), ["MATCH,DIRECT"], "关闭时例外不写进配置");
}

#[test]
fn rules_follow_strength_and_exceptions() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    e.set_ads(true, false).unwrap();
    assert_eq!(rules(&e), ["GEOSITE,CATEGORY-ADS-ALL,__caral_ads", "RULE-SET,__caral_ads_awavenue,__caral_ads", "MATCH,DIRECT"]);
    e.set_ads(true, true).unwrap();
    assert_eq!(rules(&e).len(), 4);
    // 用户单独指定过去向的域名优先
    e.set_domain_route("keep.list-ads.test", "", Some(Route::Direct)).unwrap();
    assert_eq!(rules(&e)[0], "DOMAIN-SUFFIX,keep.list-ads.test,DIRECT");
    e.set_ads_allow("https://A.List-Ads.test/x", "app.x", true).unwrap();
    assert!(rules(&e)[1].contains("(AND,((DOMAIN-SUFFIX,a.list-ads.test),(PROCESS-NAME,app.x)))"));
    assert!(e.set_ads_app("a),DIRECT", false).is_err());
    // 设置重启后仍在
    let saved = e.settings().ads;
    drop(e);
    assert_eq!(Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap().settings().ads, saved);
}

#[test]
fn stats_are_grouped_by_app() {
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    e.set_ads(true, false).unwrap();
    block(&e, 1, "com.weather", "mi.gdt.qq.com");
    block(&e, 2, "com.weather", "mi.gdt.qq.com");
    block(&e, 3, "", "ulogs.umeng.com");
    block(&e, 4, "", "ulogs.umeng.com");
    block(&e, 5, "", "x.list-ads.test");
    e.set_ads_app("com.weather", false).unwrap();
    e.set_ads_allow("umeng.com", "", true).unwrap();
    let v = e.ads("zh-Hans");
    assert_eq!((v.today, v.apps.len()), (5, 2));
    let a = &v.apps[0];
    assert_eq!((a.app.as_str(), a.count, a.off, a.domains[0].platform.as_str()), ("com.weather", 2, true, "优量汇"));
    assert_eq!((v.apps[1].app.as_str(), v.apps[1].domains[0].allowed, v.apps[1].domains[1].allowed), ("", true, false));
    assert!(v.sources[0].count == 1 && v.sources[1].in_use && !v.sources[2].in_use);
    let c = &e.connections()[0];
    assert_eq!((c.rule.as_str(), c.chain.last().unwrap().as_str()), ("ADS", "REJECT"));
    // 退出时写盘，重启后今天的统计还在
    e.disconnect().unwrap();
    drop(e);
    assert_eq!(Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap().ads("en").today, 5);
}

/// 真实内核：规则写法能加载，拦截、暂停、例外、更新名单都起作用。
#[test]
fn real_core_blocks_and_skips() {
    if crate::mihomo::find(None).is_none() {
        eprintln!("缺少 vendor/mihomo，跳过");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let e = engine(dir.path());
    let port = 17853;
    e.update_settings(port, false, Take::PortOnly, false).unwrap();
    e.set_ads(true, false).unwrap();
    e.connect().unwrap();
    // 返回内核是否按广告拦下（看连接记录），以及发起的程序
    let ask = |host: &str| -> (bool, String) {
        e.clear_connection_history();
        let _ = std::process::Command::new("curl").args(["-s", "-m", "3", "-x", &format!("http://127.0.0.1:{port}"), &format!("https://{host}/")]).status();
        for _ in 0..100 {
            if let Some(c) = e.connections().into_iter().find(|c| c.host == host) {
                return (c.rule == "ADS", c.process);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("没有 {host} 的记录");
    };
    std::thread::sleep(Duration::from_millis(800)); // 等日志线程接上
    let (blocked, me) = ask("a.geo-ads.test");
    assert!(blocked);
    // 部分环境里 macOS 不让内核看到发起的程序，这时跳过按应用的部分
    let by_app = !me.is_empty();
    assert!(ask("b.list-ads.test").0 && ask("exact.test").0);
    assert!(!ask("x.exact.test").0 && !ask("c.strong-ads.test").0);

    e.pause_ads(60).unwrap();
    assert!(e.ads("en").paused_secs > 50 && !ask("d.list-ads.test").0);
    e.pause_ads(0).unwrap();
    assert!(e.ads("en").paused_secs == 0 && ask("e.list-ads.test").0);
    e.pause_ads(1).unwrap();
    std::thread::sleep(Duration::from_millis(3200));
    assert!(ask("f.list-ads.test").0, "到时间自动恢复");

    e.set_ads_allow("ok.list-ads.test", "", true).unwrap();
    if by_app {
        e.set_ads_allow("mine.list-ads.test", &me, true).unwrap();
        assert!(!ask("mine.list-ads.test").0);
    }
    e.set_ads_allow("theirs.list-ads.test", "other.app", true).unwrap();
    assert!(!ask("g.ok.list-ads.test").0);
    assert!(ask("theirs.list-ads.test").0 && ask("h.list-ads.test").0);
    e.set_ads_app("other.app", false).unwrap();
    assert!(ask("o.list-ads.test").0);
    if by_app {
        e.set_ads_app(&me, false).unwrap();
        assert!(!ask("i.list-ads.test").0 && !ask("j.geo-ads.test").0);
        e.set_ads_app(&me, true).unwrap();
    }
    e.set_ads(true, true).unwrap();
    assert!(ask("k.strong-ads.test").0);

    // 名单文件更新后让内核重读，不用重启
    let (file, ctl) = {
        let g = e.lock();
        (g.ads.file(&LISTS[0]), g.running.as_ref().unwrap().core.controller().clone())
    };
    std::fs::write(file, "+.new-ads.test\n").unwrap();
    ctl.update_rule_provider(LISTS[0].provider).unwrap();
    assert!(ask("l.new-ads.test").0 && !ask("m.list-ads.test").0);
    assert!(e.rule_providers().unwrap().is_empty() && e.rules().unwrap().len() == 1, "内部名单与规则不展示");
    e.set_ads(false, true).unwrap();
    assert!(!ask("n.new-ads.test").0);
    e.disconnect().unwrap();
}

/// 联网检查两份名单的地址与格式：`cargo test -p caral-core downloads_real_lists -- --ignored`
#[test]
#[ignore]
fn downloads_real_lists() {
    let dir = tempfile::tempdir().unwrap();
    let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
    e.set_ads(true, true).unwrap();
    let v = e.ads("en");
    eprintln!("{:?}", v.sources);
    assert!(v.sources[1..].iter().all(|s| s.count > 200 && s.checked_at.is_some()));
    e.update_ads_lists().unwrap(); // 第二次应为 304 或内容相同
}
