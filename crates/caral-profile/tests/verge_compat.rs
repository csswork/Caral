//! 兼容性回归：用本机 Clash Verge 里已下载的订阅跑完整流程
//! （解析 → 引用校验 → 生成运行配置 → 用 mihomo `-t` 实际校验）。
//!
//! 默认读取 macOS 上 Clash Verge Rev 的数据目录；目录不存在时自动跳过。
//! 可用环境变量覆盖：
//!   CARAL_VERGE_DIR  Clash Verge 数据目录（含 profiles/ 和 geo 数据文件）
//!   CARAL_MIHOMO     mihomo 可执行文件路径
//!
//! 输出只含文件 ID 与统计数字，不打印节点地址、密码或订阅链接。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use caral_profile::sanitize::{Controller, Mode, RuntimeOptions, build_runtime_config};
use caral_profile::validate::validate;
use caral_profile::{SourceFormat, parse};

fn verge_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("CARAL_VERGE_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join("Library/Application Support/io.github.clash-verge-rev.clash-verge-rev")
            })
        })?;
    dir.join("profiles").is_dir().then_some(dir)
}

/// 找一个真实可用的 mihomo。注意：Clash Verge 包里可能放着 0 字节的占位文件，必须过滤掉。
fn mihomo() -> Option<PathBuf> {
    let mac = "/Applications/Clash Verge.app/Contents/MacOS";
    let candidates = std::env::var_os("CARAL_MIHOMO")
        .map(|p| vec![PathBuf::from(p)])
        .unwrap_or_else(|| {
            vec![
                // 优先用 scripts/fetch-mihomo.sh 下载的官方稳定版，其次借用 Clash Verge 的内核
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/mihomo/mihomo"),
                format!("{mac}/verge-mihomo").into(),
                format!("{mac}/verge-mihomo-alpha").into(),
            ]
        });
    candidates.into_iter().find(|p| {
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 1024)
            && Command::new(p)
                .arg("-v")
                .output()
                .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("Mihomo"))
    })
}

fn opts(work: &Path) -> RuntimeOptions {
    RuntimeOptions {
        mixed_port: 17890,
        allow_lan: false,
        mode: Mode::Rule,
        log_level: "warning",
        controller: Controller::UnixSocket(work.join("ctl.sock")),
        secret: "test-secret".into(),
        tun: false,
        tun_fd: None,
        ipv6: false,
        fake_ip: false,
        fake_ip_exclude: vec![],
        prepend_rules: vec![],
        speed_route: None,
        multi_route: None,
        routing: None,
        ads: None,
        geo_route: None,
        anytls_idle: None,
    }
}

#[test]
fn local_verge_subscriptions_are_compatible() {
    let Some(dir) = verge_dir() else {
        eprintln!("未找到 Clash Verge 数据目录，跳过兼容性测试");
        return;
    };
    let mihomo = mihomo();
    match &mihomo {
        Some(p) => eprintln!("使用 mihomo：{}", p.display()),
        None => eprintln!("未找到可用的 mihomo，跳过内核校验步骤（只做解析和引用校验）"),
    }

    let mut files: Vec<_> = std::fs::read_dir(dir.join("profiles"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "yaml"))
        .collect();
    files.sort();

    let mut seen = HashSet::new();
    let (mut ok, mut skipped, mut failures) = (0, 0, Vec::new());
    for path in files {
        let bytes = std::fs::read(&path).unwrap();
        if !seen.insert(bytes.clone()) {
            continue; // 相同内容只测一次
        }
        let id = path.file_stem().unwrap().to_string_lossy().into_owned();

        let t = Instant::now();
        let profile = match parse(&bytes) {
            Ok(p) => p,
            Err(_) => {
                skipped += 1; // Merge / Script / 增强模板等非订阅文件
                continue;
            }
        };
        assert_eq!(profile.format, SourceFormat::ClashYaml);
        let issues = validate(&profile);
        let work = tempfile::tempdir().unwrap();
        let (cfg, report) = build_runtime_config(&profile, &opts(work.path()));
        let yaml = serde_yaml_ng::to_string(&cfg).unwrap();
        let elapsed = t.elapsed();

        let s = profile.summary();
        eprintln!(
            "[{id}] {:>5} KB  节点 {:>4} {:?}  分组 {:>3}  规则 {:>6}  丢弃字段 {:?}  用时 {:?}",
            bytes.len() / 1024,
            s.proxies,
            s.proxy_types,
            s.groups,
            s.rules,
            report.dropped_keys,
            elapsed
        );
        if !issues.is_empty() {
            let shown: Vec<_> = issues.iter().take(3).map(ToString::to_string).collect();
            failures.push(format!(
                "[{id}] 引用校验发现 {} 个问题：{shown:?}",
                issues.len()
            ));
            continue;
        }

        if let Some(bin) = &mihomo {
            // 提供本地 geo 数据，避免 mihomo 校验时联网下载
            for f in ["Country.mmdb", "geoip.dat", "geosite.dat", "ASN.mmdb"] {
                let src = dir.join(f);
                if src.is_file() {
                    std::os::unix::fs::symlink(&src, work.path().join(f)).unwrap();
                }
            }
            let cfg_path = work.path().join("config.generated.yaml");
            std::fs::write(&cfg_path, &yaml).unwrap();
            let out = Command::new(bin)
                .arg("-t")
                .arg("-d")
                .arg(work.path())
                .arg("-f")
                .arg(&cfg_path)
                .output()
                .unwrap();
            // 只认 mihomo 明确输出的成功标志，退出码为 0 不足以说明校验真的执行了
            if !out.status.success()
                || !String::from_utf8_lossy(&out.stdout).contains("test is successful")
            {
                let msg = String::from_utf8_lossy(&out.stdout);
                let last = msg
                    .lines()
                    .rfind(|l| l.contains("level=error") || l.contains("failed"))
                    .unwrap_or("");
                failures.push(format!("[{id}] mihomo 校验失败：{last}"));
                continue;
            }
        }
        ok += 1;
    }

    eprintln!("通过 {ok} 个订阅，跳过 {skipped} 个非订阅文件");
    assert!(failures.is_empty(), "兼容性失败：\n{}", failures.join("\n"));
    assert!(ok > 0, "没有找到任何可测试的订阅");
}
