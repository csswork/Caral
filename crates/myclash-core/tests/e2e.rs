//! 端到端：导入本机 Clash Verge 订阅 → 启动真实 mihomo → 切换模式/节点 → 经本地端口访问网络 → 断开。
//! 不修改系统代理（使用"仅本地端口"模式），订阅链接只存内存。
//! 需要本机有 Clash Verge 数据和 vendor/mihomo，默认忽略：
//!   cargo test -p myclash-core --test e2e -- --ignored --nocapture

use std::process::Command;

use myclash_core::{Engine, ProxyMode, Take};

fn curl_via(port: u16) -> bool {
    Command::new("curl")
        .args([
            "-s",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            "--max-time",
            "8",
            "-x",
        ])
        .arg(format!("http://127.0.0.1:{port}"))
        .arg("https://www.apple.com/library/test/success.html")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout) == "200")
}

#[test]
#[ignore]
fn full_flow_with_real_core() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
    let port = 17891;
    engine
        .update_settings(port, false, Take::PortOnly, false)
        .unwrap();

    let n = engine.import_from_verge().unwrap();
    eprintln!("从 Clash Verge 导入 {n} 个订阅");
    assert!(n > 0);

    // 选节点最多的订阅
    let best = engine
        .profiles()
        .into_iter()
        .max_by_key(|p| p.nodes)
        .unwrap();
    engine.use_profile(&best.id).unwrap();
    eprintln!("使用订阅：{} 个节点", best.nodes);

    let offline = engine.groups().unwrap();
    assert!(!offline.is_empty());

    let t = std::time::Instant::now();
    engine.connect().unwrap();
    let st = engine.status();
    eprintln!("连接耗时 {:?}，内核 {}", t.elapsed(), st.core_version);
    assert!(st.connected);

    // 直连模式：不依赖节点可用性，验证"内核 + 本地端口"链路
    engine.set_mode(ProxyMode::Direct).unwrap();
    assert!(curl_via(port), "直连模式下经本地端口访问失败");

    // 规则模式 + 测速
    engine.set_mode(ProxyMode::Rule).unwrap();
    let groups = engine.groups().unwrap();
    let g = groups
        .iter()
        .find(|g| g.selectable && g.nodes.len() > 2)
        .expect("没有可选分组");
    let tested = engine.test_group(&g.name).unwrap();
    let tg = tested.iter().find(|x| x.name == g.name).unwrap();
    let alive: Vec<_> = tg
        .nodes
        .iter()
        .filter(|n| n.delay_ms.is_some_and(|d| d > 0))
        .collect();
    eprintln!(
        "分组 {} 个，测速：{}/{} 个节点可用",
        groups.len(),
        alive.len(),
        tg.nodes.len()
    );

    if let Some(fast) = alive.iter().min_by_key(|n| n.delay_ms) {
        engine.select(&g.name, &fast.name).unwrap();
        let now = engine
            .groups()
            .unwrap()
            .into_iter()
            .find(|x| x.name == g.name)
            .unwrap()
            .now;
        assert_eq!(now, fast.name);
        eprintln!(
            "规则模式经代理访问：{}",
            if curl_via(port) {
                "成功"
            } else {
                "失败（节点或规则问题）"
            }
        );
    }

    std::thread::sleep(std::time::Duration::from_millis(1500));
    eprintln!("累计流量：{:?}", engine.traffic());

    engine.disconnect().unwrap();
    assert!(!engine.status().connected);
    assert!(!dir.path().join("run/core.sock").exists());
}
