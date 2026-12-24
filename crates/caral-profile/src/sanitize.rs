//! 把订阅变成 mihomo 运行配置：订阅只贡献白名单里的"路由数据"，
//! 端口、控制接口、TUN、监听器、外部面板等本机行为全部由 [`RuntimeOptions`] 决定。

use std::path::PathBuf;

use serde_yaml_ng::{Mapping, Value};

use crate::parse::Profile;

/// 允许订阅提供的顶层字段。其余字段（端口、external-controller、secret、listeners、tun、
/// external-ui、geox-url、authentication 等）一律丢弃，防止恶意订阅开放端口或改写本机行为。
pub const ALLOWED_KEYS: &[&str] = &[
    "proxies",
    "proxy-groups",
    "rules",
    "rule-providers",
    "proxy-providers",
    "sub-rules",
    "dns",
    "hosts",
    "sniffer",
    "global-client-fingerprint",
    "unified-delay",
    "tcp-concurrent",
    "keep-alive-interval",
    "find-process-mode",
];

/// DNS 段中不允许订阅设置的字段（listen 会在本机开放 DNS 端口）。
const DNS_DENIED: &[&str] = &["listen"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rule,
    Global,
    Direct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Controller {
    /// macOS / Linux：仅当前用户可访问的 Unix socket
    UnixSocket(PathBuf),
    /// Windows：命名管道
    NamedPipe(String),
}

#[derive(Debug, Clone)]
pub struct RuntimeOptions {
    pub mixed_port: u16,
    pub allow_lan: bool,
    pub mode: Mode,
    pub log_level: &'static str,
    pub controller: Controller,
    /// 每次启动随机生成
    pub secret: String,
    pub tun: bool,
    /// 安卓：由 VpnService 建好的虚拟网卡文件描述符。有值时内核直接使用它，
    /// 不再自己创建网卡、改路由（这两件事需要 root）。
    pub tun_fd: Option<i32>,
    pub ipv6: bool,
    /// 虚拟网卡模式下是否使用 FakeIP；关闭时返回真实 IP。其他接管方式不接管系统 DNS，不受影响
    pub fake_ip: bool,
    /// 使用 FakeIP 时仍返回真实 IP 的域名（含子域名），已规范化
    pub fake_ip_exclude: Vec<String>,
    /// 插在订阅规则之前的规则（用户自定义规则，已渲染为 mihomo 规则行）
    pub prepend_rules: Vec<String>,
    /// 智能选路的下载测速通道；None 时生成的配置与没有这个功能时完全一致
    pub speed_route: Option<SpeedRoute>,
    /// 智能选路的多节点并行；None 表示没有启用
    pub multi_route: Option<MultiRoute>,
    /// 按应用分流；None 表示没有设置
    pub routing: Option<crate::routing::RoutingPlan>,
    /// 拦截广告；None 表示没有开启
    pub ads: Option<crate::ads::AdsPlan>,
    /// 查询节点出口地区的通道，做法同测速通道：隐藏分组 + 一条只匹配查询域名的规则
    pub geo_route: Option<SpeedRoute>,
    /// AnyTLS 节点的空闲连接保留多久（秒）；None 用内核的默认值（30 秒）
    pub anytls_idle: Option<u32>,
}

/// 下载测速通道：一个隐藏的手动分组，加一条只匹配测速域名的规则。
/// 测某个节点时把隐藏分组指向它，再经本地代理端口下载；平时指向主分组，用户自己访问该域名不受影响。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeedRoute {
    /// 隐藏分组名，见 [`speed_group_name`]
    pub group: String,
    /// 平时指向的分组（订阅的主分组）
    pub main: String,
    /// 测速域名
    pub host: String,
}

/// 隐藏测速分组的名称前缀，界面据此过滤。
const SPEED_GROUP: &str = "__caral_speed";
const GEO_GROUP: &str = "__caral_geo";

/// Caral 自己注入的隐藏分组，不在界面上展示。
pub fn is_internal_group(name: &str) -> bool {
    name.starts_with("__caral_")
}

/// 多节点并行：指定网站的连接轮流分给几个节点，让多线程下载用上它们的总带宽。
///
/// 内核的负载均衡分组成员是写死在配置里的，换成员要重载。这里让它的成员是几个隐藏的手动分组（槽位），
/// 运行中把每个槽位指向挑好的节点即可，不用重载。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiRoute {
    pub group: String,
    /// 槽位的初始指向（订阅的主分组）
    pub main: String,
    /// 网站域名（含子域名）
    pub sites: Vec<String>,
    /// 健康检查地址
    pub test_url: String,
}

/// 槽位数。能被 1、2、3 整除，节点依次填满后每个节点分到的连接一样多。
pub const MULTI_SLOTS: usize = 6;

impl MultiRoute {
    pub fn slot(&self, i: usize) -> String {
        format!("{}_{}", self.group, i + 1)
    }
}

/// 多节点并行的分组名；订阅里已有同名的分组或节点时加后缀避开。
pub fn multi_group_name(profile: &Profile) -> String {
    free_name(profile, "__caral_multi")
}

/// 隐藏测速分组的名称；订阅里已有同名的分组或节点时加后缀避开。
pub fn speed_group_name(profile: &Profile) -> String {
    free_name(profile, SPEED_GROUP)
}

/// 查询节点出口地区用的隐藏分组名；订阅里已有同名的分组或节点时加后缀避开。
pub fn geo_group_name(profile: &Profile) -> String {
    free_name(profile, GEO_GROUP)
}

fn free_name(profile: &Profile, base: &str) -> String {
    let taken = |n: &str| ["proxy-groups", "proxies"].iter().any(|k| profile.seq(k).iter().any(|v| v["name"].as_str().is_some_and(|v| v.starts_with(n))));
    let mut name = base.to_owned();
    while taken(&name) {
        name.push('_');
    }
    name
}

/// 对生成结果的说明，供界面展示（只含字段名，不含值）。
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub dropped_keys: Vec<String>,
    pub rewritten_provider_paths: Vec<String>,
    pub dropped_dns_keys: Vec<String>,
    /// 因写法无效被移除的 DNS 分流域名数量
    pub dropped_dns_policies: usize,
}

pub fn build_runtime_config(profile: &Profile, opts: &RuntimeOptions) -> (Mapping, Report) {
    let mut report = Report::default();
    let mut out = Mapping::new();

    // 1. 本机行为：全部由 Caral 设置
    let mode = match opts.mode {
        Mode::Rule => "rule",
        Mode::Global => "global",
        Mode::Direct => "direct",
    };
    let put = |m: &mut Mapping, k: &str, v: Value| {
        m.insert(k.into(), v);
    };
    put(&mut out, "mixed-port", opts.mixed_port.into());
    put(&mut out, "allow-lan", opts.allow_lan.into());
    put(&mut out, "bind-address", "*".into());
    // 允许局域网连接时只接受本机与私有网段的来源：这台电脑直接暴露在公网时，不会变成开放代理
    if opts.allow_lan {
        put(
            &mut out,
            "lan-allowed-ips",
            Value::Sequence(LAN_ALLOWED_IPS.iter().map(|&s| s.into()).collect()),
        );
    }
    put(&mut out, "mode", mode.into());
    put(&mut out, "log-level", opts.log_level.into());
    put(&mut out, "ipv6", opts.ipv6.into());
    match &opts.controller {
        Controller::UnixSocket(p) => put(
            &mut out,
            "external-controller-unix",
            p.to_string_lossy().into_owned().into(),
        ),
        Controller::NamedPipe(n) => put(&mut out, "external-controller-pipe", n.as_str().into()),
    }
    put(&mut out, "secret", opts.secret.as_str().into());
    let mut tun = Mapping::new();
    put(&mut tun, "enable", opts.tun.into());
    if opts.tun {
        match opts.tun_fd {
            // 安卓：system 协议栈要把 TCP 改写后送回本机的监听端口，而监听者（内核子进程）
            // 与 App 同属被 VPN 排除的 UID，回流的包会被系统丢掉，所以全部交给用户态的 gVisor
            Some(_) => put(&mut tun, "stack", "gvisor".into()),
            None => put(&mut tun, "stack", "mixed".into()),
        }
        match opts.tun_fd {
            Some(fd) => {
                put(&mut tun, "file-descriptor", fd.into());
                put(&mut tun, "mtu", TUN_MTU.into());
                // 必须显式关闭：mihomo 省略时默认为 true，而这两项要用 netlink 监听网络变化，
                // 安卓禁止普通应用使用 netlink，内核会因此无法启动虚拟网卡
                put(&mut tun, "auto-route", false.into());
                put(&mut tun, "auto-detect-interface", false.into());
            }
            None => {
                put(&mut tun, "auto-route", true.into());
                put(&mut tun, "auto-detect-interface", true.into());
            }
        }
        put(
            &mut tun,
            "dns-hijack",
            Value::Sequence(vec!["any:53".into()]),
        );
    }
    put(&mut out, "tun", Value::Mapping(tun));
    let mut profile_opts = Mapping::new();
    put(&mut profile_opts, "store-selected", true.into());
    put(&mut out, "profile", Value::Mapping(profile_opts));

    // 2. 路由数据：按白名单从订阅拷贝
    for (k, v) in &profile.doc {
        let Some(key) = k.as_str() else { continue };
        if !ALLOWED_KEYS.contains(&key) {
            report.dropped_keys.push(key.to_owned());
            continue;
        }
        let mut v = v.clone();
        match key {
            "dns" => sanitize_dns(&mut v, &mut report),
            "rule-providers" | "proxy-providers" => sanitize_providers(key, &mut v, &mut report),
            _ => {}
        }
        out.insert(k.clone(), v);
    }
    // 测速只计算连接建好之后的一次请求，不含握手（与 Clash Verge 等客户端的默认口径一致）；
    // 订阅自己写了 unified-delay 时以订阅为准
    if !out.contains_key("unified-delay") {
        put(&mut out, "unified-delay", true.into());
    }
    if let Some(secs) = opts.anytls_idle {
        keep_anytls_idle(&mut out, secs);
    }
    // 先于自定义规则插入，所以排在它们之后：用户自己写的规则优先
    if let Some(r) = &opts.multi_route {
        add_multi_route(&mut out, r);
    }
    if let Some(r) = &opts.routing {
        crate::routing::apply(&mut out, r);
    }
    if let Some(a) = &opts.ads {
        crate::ads::apply(&mut out, a);
        if opts.tun_fd.is_some() {
            // 安卓：每条连接都查一次属于哪个应用，才能按应用统计
            put(&mut out, "find-process-mode", "always".into());
        }
    }
    if !opts.prepend_rules.is_empty() {
        let mut rules: Vec<Value> = opts.prepend_rules.iter().map(|r| Value::from(r.as_str())).collect();
        if let Some(Value::Sequence(existing)) = out.get("rules") {
            rules.extend(existing.iter().cloned());
        }
        out.insert("rules".into(), Value::Sequence(rules));
    }
    if let Some(r) = &opts.speed_route {
        add_speed_route(&mut out, r);
    }
    if let Some(r) = &opts.geo_route {
        add_speed_route(&mut out, r);
    }
    if opts.tun_fd.is_some() {
        replace_system_dns(&mut out);
    }
    if opts.tun {
        ensure_tun_dns(&mut out);
        crate::fakeip::apply(&mut out, opts.fake_ip, &opts.fake_ip_exclude);
    }
    (out, report)
}

/// 是不是 AnyTLS 节点。这种协议用完一条连接后会留着给下一个请求用，不必重新握手。
pub fn is_anytls(node: &Value) -> bool {
    node["type"].as_str() == Some("anytls")
}

/// 让 AnyTLS 节点的空闲连接多留一会儿。订阅自己写了更长的时间时以订阅为准。
fn keep_anytls_idle(out: &mut Mapping, secs: u32) {
    let Some(Value::Sequence(nodes)) = out.get_mut("proxies") else { return };
    for node in nodes.iter_mut().filter(|n| is_anytls(n)).filter_map(Value::as_mapping_mut) {
        let own = node.get("idle-session-timeout").and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()));
        if own.is_none_or(|t| t < u64::from(secs)) {
            node.insert("idle-session-timeout".into(), secs.into());
        }
    }
}

fn add_speed_route(out: &mut Mapping, r: &SpeedRoute) {
    inject(out, vec![hidden_selector(&r.group, &r.main)], vec![format!("DOMAIN,{},{}", r.host, r.group)]);
}

fn add_multi_route(out: &mut Mapping, r: &MultiRoute) {
    let slots: Vec<String> = (0..MULTI_SLOTS).map(|i| r.slot(i)).collect();
    let mut groups: Vec<Value> = slots.iter().map(|s| hidden_selector(s, &r.main)).collect();
    let mut lb = Mapping::new();
    lb.insert("name".into(), r.group.as_str().into());
    lb.insert("type".into(), "load-balance".into());
    lb.insert("strategy".into(), "round-robin".into());
    lb.insert("hidden".into(), true.into());
    lb.insert("url".into(), r.test_url.as_str().into());
    lb.insert("interval".into(), 300.into());
    lb.insert("lazy".into(), true.into());
    lb.insert("proxies".into(), Value::Sequence(slots.iter().map(|s| s.as_str().into()).collect()));
    groups.push(Value::Mapping(lb));
    inject(out, groups, r.sites.iter().map(|s| format!("DOMAIN-SUFFIX,{s},{}", r.group)).collect());
}

/// 隐藏的手动分组，可以指向任意节点，默认指向 `main`。
fn hidden_selector(name: &str, main: &str) -> Value {
    let mut group = Mapping::new();
    group.insert("name".into(), name.into());
    group.insert("type".into(), "select".into());
    group.insert("hidden".into(), true.into());
    // 第一项是默认选中项；include-all 再加入全部节点（含节点集里的）
    group.insert("proxies".into(), Value::Sequence(vec![main.into()]));
    group.insert("include-all".into(), true.into());
    Value::Mapping(group)
}

/// 追加分组，并把规则插到最前面。
fn inject(out: &mut Mapping, new_groups: Vec<Value>, new_rules: Vec<String>) {
    let mut groups = match out.get("proxy-groups") {
        Some(Value::Sequence(s)) => s.clone(),
        _ => Vec::new(),
    };
    groups.extend(new_groups);
    out.insert("proxy-groups".into(), Value::Sequence(groups));

    let mut rules: Vec<Value> = new_rules.into_iter().map(Value::from).collect();
    if let Some(Value::Sequence(existing)) = out.get("rules") {
        rules.extend(existing.iter().cloned());
    }
    out.insert("rules".into(), Value::Sequence(rules));
}

/// 安卓上用的 cmfa 版内核，系统 DNS 解析器要靠 App 通过 JNI 注入；作为子进程运行时它是空的，
/// 订阅里写的 `system` 会导致解析全部失败。换成国内可用的公共 DNS；整组只剩它时用默认值补上。
const ANDROID_SYSTEM_DNS: &[&str] = &["223.5.5.5", "119.29.29.29"];

fn replace_system_dns(out: &mut Mapping) {
    fn is_system(v: &Value) -> bool {
        v.as_str().is_some_and(|s| {
            let s = s.trim();
            s == "system" || s.starts_with("system://") || s.starts_with("dhcp://")
        })
    }
    fn fix(v: &mut Value) {
        match v {
            Value::Sequence(seq) if seq.iter().any(is_system) => {
                seq.retain(|x| !is_system(x));
                if seq.is_empty() {
                    seq.extend(ANDROID_SYSTEM_DNS.iter().map(|s| Value::from(*s)));
                }
            }
            v if is_system(v) => {
                *v = Value::Sequence(ANDROID_SYSTEM_DNS.iter().map(|s| Value::from(*s)).collect());
            }
            _ => {}
        }
    }
    let Some(Value::Mapping(dns)) = out.get_mut("dns") else { return };
    for key in ["default-nameserver", "nameserver", "fallback", "proxy-server-nameserver", "direct-nameserver"] {
        if let Some(v) = dns.get_mut(key) {
            fix(v);
        }
    }
    if let Some(Value::Mapping(policy)) = dns.get_mut("nameserver-policy") {
        for (_, v) in policy.iter_mut() {
            fix(v);
        }
    }
}

/// 安卓虚拟网卡的 MTU（与 mihomo 的默认值一致，VpnService 一侧必须设成同一个值）。
pub const TUN_MTU: u32 = 9000;

/// 内核使用的虚拟网卡 IPv4 地址：mihomo 取 `dns.fake-ip-range`（默认 198.18.0.1/16）的地址部分，
/// 前缀固定为 /30（见 mihomo `config.parseTun`）。安卓的 VpnService 必须给网卡配同一个地址，
/// DNS 服务器用下一个地址（会被 dns-hijack 劫持给内核）。返回 (网卡地址, DNS 地址)。
pub fn tun_inet4(cfg: &Mapping) -> (std::net::Ipv4Addr, std::net::Ipv4Addr) {
    let default = std::net::Ipv4Addr::new(198, 18, 0, 1);
    let addr = cfg
        .get("dns")
        .and_then(|d| d.get("fake-ip-range"))
        .and_then(Value::as_str)
        .and_then(|r| r.split('/').next())
        .and_then(|a| a.trim().parse().ok())
        .unwrap_or(default);
    let dns = std::net::Ipv4Addr::from(u32::from(addr).wrapping_add(1));
    (addr, dns)
}

/// 虚拟网卡会劫持所有 DNS 查询（dns-hijack），内核的 DNS 模块必须开启，否则全部域名解析失败。
/// 订阅没有提供可用的 DNS 配置时，补上一份国内可用的默认配置。
fn ensure_tun_dns(out: &mut Mapping) {
    let enabled = out
        .get("dns")
        .and_then(|d| d.get("enable"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if enabled {
        return;
    }
    let seq = |xs: &[&str]| Value::Sequence(xs.iter().map(|s| Value::from(*s)).collect());
    let mut dns = Mapping::new();
    dns.insert("enable".into(), true.into());
    dns.insert("ipv6".into(), false.into());
    dns.insert("enhanced-mode".into(), "fake-ip".into());
    dns.insert("fake-ip-range".into(), "198.18.0.1/16".into());
    dns.insert(
        "fake-ip-filter".into(),
        seq(crate::fakeip::DEFAULT_FILTER),
    );
    dns.insert(
        "default-nameserver".into(),
        seq(&["223.5.5.5", "119.29.29.29"]),
    );
    dns.insert(
        "nameserver".into(),
        seq(&[
            "https://dns.alidns.com/dns-query",
            "https://doh.pub/dns-query",
        ]),
    );
    out.insert("dns".into(), Value::Mapping(dns));
}

/// 允许连接本地代理端口的来源：回环、私有网段、运营商级 NAT、链路本地与 IPv6 唯一本地地址。
pub const LAN_ALLOWED_IPS: &[&str] = &[
    "127.0.0.0/8",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "100.64.0.0/10",
    "169.254.0.0/16",
    "::1/128",
    "fc00::/7",
    "fe80::/10",
];

/// 由以 root 运行的特权助手调用：对 App 发来的运行配置再做一遍强制约束。
/// App 进程以普通用户身份运行，它写的配置不能被当作可信——否则普通用户（或冒充 App 的恶意程序）
/// 就能借 root 内核在任意位置写文件、开放端口。约束内容：
/// - 顶层字段只保留白名单；控制接口强制为助手指定的 socket；虚拟网卡参数由助手决定
/// - 规则集/节点集路径改写到工作目录内，禁止读取本机文件
/// - 本地端口必须在 1025–65535
pub fn harden_for_root(
    doc: &mut Mapping,
    controller_socket: &str,
) -> std::result::Result<(), String> {
    const RUNTIME_KEYS: &[&str] = &[
        "mixed-port",
        "allow-lan",
        "bind-address",
        "lan-allowed-ips",
        "mode",
        "log-level",
        "ipv6",
        "secret",
        "profile",
    ];
    let mut report = Report::default();
    doc.retain(|k, _| {
        k.as_str()
            .is_some_and(|k| ALLOWED_KEYS.contains(&k) || RUNTIME_KEYS.contains(&k))
    });

    let port = doc
        .get("mixed-port")
        .and_then(Value::as_u64)
        .ok_or("缺少本地端口")?;
    if !(1025..=65535).contains(&port) {
        return Err(format!("本地端口 {port} 不在允许范围内"));
    }
    if let Some(p) = doc.get_mut("profile").and_then(Value::as_mapping_mut) {
        p.retain(|k, _| k.as_str() == Some("store-selected"));
    }
    for kind in ["rule-providers", "proxy-providers"] {
        if let Some(v) = doc.get_mut(kind) {
            sanitize_providers(kind, v, &mut report);
        }
    }
    if let Some(v) = doc.get_mut("dns") {
        sanitize_dns(v, &mut report);
    }

    doc.insert("external-controller-unix".into(), controller_socket.into());
    let mut tun = Mapping::new();
    tun.insert("enable".into(), true.into());
    tun.insert("stack".into(), "mixed".into());
    tun.insert("auto-route".into(), true.into());
    tun.insert("auto-detect-interface".into(), true.into());
    tun.insert("dns-hijack".into(), Value::Sequence(vec!["any:53".into()]));
    doc.insert("tun".into(), Value::Mapping(tun));
    ensure_tun_dns(doc);
    Ok(())
}

fn sanitize_dns(v: &mut Value, report: &mut Report) {
    let Some(m) = v.as_mapping_mut() else { return };
    for k in DNS_DENIED {
        if m.remove(*k).is_some() {
            report.dropped_dns_keys.push((*k).to_owned());
        }
    }
    if let Some(policy) = m
        .get_mut("nameserver-policy")
        .and_then(Value::as_mapping_mut)
    {
        report.dropped_dns_policies += clean_nameserver_policy(policy);
    }
}

/// 新版 mihomo 对 `nameserver-policy` 的域名写法更严格（如 `+.bilivideo.+` 会让整个配置加载失败），
/// 而旧内核能容忍。逐个检查，去掉无效写法；整条都无效就删掉这条（这些域名改走默认 DNS）。
/// 返回被移除的域名写法数量。
fn clean_nameserver_policy(policy: &mut Mapping) -> usize {
    let mut removed = 0;
    let entries: Vec<(Value, Value)> = std::mem::take(policy).into_iter().collect();
    for (k, v) in entries {
        let Some(key) = k.as_str() else {
            policy.insert(k, v);
            continue;
        };
        let parts: Vec<&str> = key
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let valid: Vec<&str> = parts
            .iter()
            .copied()
            .filter(|p| valid_policy_domain(p))
            .collect();
        removed += parts.len() - valid.len();
        if !valid.is_empty() {
            policy.insert(valid.join(",").into(), v);
        }
    }
    removed
}

fn valid_policy_domain(p: &str) -> bool {
    // geosite:xx、rule-set:xx 等引用写法交给内核判断
    if p.contains(':') {
        return true;
    }
    // "+" 通配只能作为第一段，例如 +.example.com
    p.split('.')
        .enumerate()
        .all(|(i, label)| !label.contains('+') || (i == 0 && label == "+"))
}

/// 提供者的 `path` 由订阅决定时可能指向任意位置（`../../.zshrc`、绝对路径）。
/// 统一改写到工作目录下的 `providers/<类别>/<名称哈希>.<扩展名>`。
fn sanitize_providers(kind: &str, v: &mut Value, report: &mut Report) {
    let Some(map) = v.as_mapping_mut() else {
        return;
    };
    let dir = if kind == "rule-providers" {
        "rules"
    } else {
        "proxies"
    };
    for (name, p) in map.iter_mut() {
        let Some(pm) = p.as_mapping_mut() else {
            continue;
        };
        let name = name.as_str().unwrap_or_default();
        let ptype = pm
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if ptype == "file" {
            // 本地文件型提供者：订阅无权让我们读取本机任意文件，改成空的内联提供者
            pm.insert("type".into(), "inline".into());
            pm.remove("path");
            pm.insert("payload".into(), Value::Sequence(vec![]));
            report.rewritten_provider_paths.push(name.to_owned());
            continue;
        }
        let ext = match pm.get("format").and_then(Value::as_str) {
            Some("mrs") => "mrs",
            Some("text") => "txt",
            _ => "yaml",
        };
        let safe = format!("./providers/{dir}/{:016x}.{ext}", fnv1a(name.as_bytes()));
        if pm.get("path").and_then(Value::as_str) != Some(safe.as_str()) {
            if pm.contains_key("path") {
                report.rewritten_provider_paths.push(name.to_owned());
            }
            pm.insert("path".into(), safe.into());
        }
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn opts() -> RuntimeOptions {
        RuntimeOptions {
            mixed_port: 7890,
            allow_lan: false,
            mode: Mode::Rule,
            log_level: "warning",
            controller: Controller::UnixSocket("/tmp/caral.sock".into()),
            secret: "s3cret".into(),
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
    fn keeps_idle_anytls_connections_only_when_asked() {
        let p = parse(
            b"
proxies:
  - {name: a, type: anytls, server: s, port: 1, password: p}
  - {name: short, type: anytls, server: s, port: 1, password: p, idle-session-timeout: 30}
  - {name: text, type: anytls, server: s, port: 1, password: p, idle-session-timeout: '60'}
  - {name: long, type: anytls, server: s, port: 1, password: p, idle-session-timeout: 900}
  - {name: ss, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}
proxy-groups: [{name: G, type: select, proxies: [a, short, text, long, ss]}]
rules: ['MATCH,G']
",
        )
        .unwrap();
        let idle = |cfg: &Mapping| -> Vec<Option<u64>> { cfg["proxies"].as_sequence().unwrap().iter().map(|n| n["idle-session-timeout"].as_u64()).collect() };
        let (mut cfg, _) = build_runtime_config(&p, &RuntimeOptions { anytls_idle: Some(300), ..opts() });
        assert_eq!(idle(&cfg), [Some(300), Some(300), Some(300), Some(900), None]);
        // 虚拟网卡助手只认白名单里的内容，这一项不能被去掉
        harden_for_root(&mut cfg, "/tmp/root.sock").unwrap();
        assert_eq!(idle(&cfg)[0], Some(300));
        // 没有开启时订阅原样保留
        let (off, _) = build_runtime_config(&p, &opts());
        assert_eq!(off["proxies"], p.doc["proxies"]);
    }

    #[test]
    fn geo_route_coexists_with_speed_route() {
        let p = parse(b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['MATCH,G']\n").unwrap();
        let speed = SpeedRoute { group: speed_group_name(&p), main: "G".into(), host: "speed.example.com".into() };
        let geo = SpeedRoute { group: geo_group_name(&p), main: "G".into(), host: "geo.example.com".into() };
        assert!(is_internal_group(&geo.group));
        let (cfg, _) = build_runtime_config(&p, &RuntimeOptions { speed_route: Some(speed), geo_route: Some(geo), ..opts() });
        let rules: Vec<&str> = cfg["rules"].as_sequence().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(rules, ["DOMAIN,geo.example.com,__caral_geo", "DOMAIN,speed.example.com,__caral_speed", "MATCH,G"]);
        let groups: Vec<&str> = cfg["proxy-groups"].as_sequence().unwrap().iter().filter_map(|g| g["name"].as_str()).collect();
        assert_eq!(groups, ["G", "__caral_speed", "__caral_geo"]);
    }

    #[test]
    fn custom_rules_go_before_subscription_rules() {
        let p = parse(b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['DOMAIN,x.com,DIRECT', 'MATCH,G']\n").unwrap();
        let (cfg, _) = build_runtime_config(
            &p,
            &RuntimeOptions {
                prepend_rules: vec!["DOMAIN-SUFFIX,github.com,G".into()],
                ..opts()
            },
        );
        let rules: Vec<&str> = cfg["rules"].as_sequence().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(rules, ["DOMAIN-SUFFIX,github.com,G", "DOMAIN,x.com,DIRECT", "MATCH,G"]);
    }

    #[test]
    fn speed_route_is_hidden_first_and_survives_root_hardening() {
        let p = parse(b"proxies: [{name: __caral_speed, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [__caral_speed]}]\nrules: ['MATCH,G']\n").unwrap();
        let name = speed_group_name(&p);
        assert_eq!(name, "__caral_speed_");
        assert!(is_internal_group(&name));
        let route = SpeedRoute { group: name.clone(), main: "G".into(), host: "speed.example.com".into() };
        let (mut cfg, _) = build_runtime_config(
            &p,
            &RuntimeOptions { prepend_rules: vec!["DOMAIN-SUFFIX,example.com,DIRECT".into()], speed_route: Some(route), ..opts() },
        );
        let check = |cfg: &Mapping| {
            let rules: Vec<&str> = cfg["rules"].as_sequence().unwrap().iter().filter_map(Value::as_str).collect();
            assert_eq!(rules, ["DOMAIN,speed.example.com,__caral_speed_", "DOMAIN-SUFFIX,example.com,DIRECT", "MATCH,G"]);
            let g = cfg["proxy-groups"].as_sequence().unwrap().last().unwrap();
            assert_eq!(g["name"].as_str(), Some(name.as_str()));
            assert_eq!(g["hidden"], true);
            assert_eq!(g["include-all"], true);
            assert_eq!(g["proxies"][0], "G");
        };
        check(&cfg);
        harden_for_root(&mut cfg, "/tmp/root.sock").unwrap();
        check(&cfg);
    }

    #[test]
    fn multi_route_spreads_sites_but_yields_to_custom_rules() {
        let p = parse(b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['MATCH,G']\n").unwrap();
        let r = MultiRoute { group: multi_group_name(&p), main: "G".into(), sites: vec!["dl.com".into()], test_url: "https://t/204".into() };
        let o = RuntimeOptions { prepend_rules: vec!["DOMAIN-SUFFIX,dl.com,DIRECT".into()], multi_route: Some(r), ..opts() };
        let (mut cfg, _) = build_runtime_config(&p, &o);
        harden_for_root(&mut cfg, "/tmp/root.sock").unwrap();
        let rules: Vec<&str> = cfg["rules"].as_sequence().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(rules, ["DOMAIN-SUFFIX,dl.com,DIRECT", "DOMAIN-SUFFIX,dl.com,__caral_multi", "MATCH,G"]);
        let groups = cfg["proxy-groups"].as_sequence().unwrap();
        assert_eq!(groups.len(), 1 + MULTI_SLOTS + 1);
        let lb = groups.last().unwrap();
        assert_eq!((lb["type"].as_str(), lb["strategy"].as_str()), (Some("load-balance"), Some("round-robin")));
        assert_eq!(lb["proxies"].as_sequence().unwrap().len(), MULTI_SLOTS);
    }

    #[test]
    fn unified_delay_on_by_default_but_subscription_wins() {
        let base = "proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nrules: ['MATCH,a']\n";
        let (cfg, _) = build_runtime_config(&parse(base.as_bytes()).unwrap(), &opts());
        assert_eq!(cfg["unified-delay"].as_bool(), Some(true));
        let off = format!("unified-delay: false\n{base}");
        let (cfg, _) = build_runtime_config(&parse(off.as_bytes()).unwrap(), &opts());
        assert_eq!(cfg["unified-delay"].as_bool(), Some(false));
    }

    const HOSTILE: &[u8] = b"
port: 1
external-controller: 0.0.0.0:9090
secret: ''
allow-lan: true
listeners: [{name: open, type: socks, port: 10808, listen: 0.0.0.0}]
external-ui: /etc
tun: {enable: true}
dns: {enable: true, listen: 0.0.0.0:53, nameserver: [223.5.5.5]}
proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]
proxy-groups: [{name: G, type: select, proxies: [a]}]
rule-providers:
  evil: {type: http, url: 'https://x/y.yaml', path: ../../../.zshrc, behavior: domain}
  local: {type: file, path: /etc/hosts, behavior: classical}
rules: ['MATCH,G']
";

    #[test]
    fn drops_nameserver_policy_patterns_new_mihomo_rejects() {
        let p = parse(
            b"
dns:
  nameserver-policy:
    '+.qq.com': 119.29.29.29
    '+.bilivideo.+': 119.29.29.29
    'a.com,+.b.+,+.c.com': 223.5.5.5
    'geosite:cn': 223.5.5.5
proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]
proxy-groups: [{name: G, type: select, proxies: [a]}]
rules: ['MATCH,G']
",
        )
        .unwrap();
        let (cfg, report) = build_runtime_config(&p, &opts());
        let policy = cfg["dns"]["nameserver-policy"].as_mapping().unwrap();
        let keys: Vec<_> = policy.keys().map(|k| k.as_str().unwrap()).collect();
        assert_eq!(keys, ["+.qq.com", "a.com,+.c.com", "geosite:cn"]);
        assert_eq!(report.dropped_dns_policies, 2);
    }

    #[test]
    fn tun_mode_gets_working_dns() {
        let p = parse(b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['MATCH,G']\n").unwrap();
        let (cfg, _) = build_runtime_config(
            &p,
            &RuntimeOptions {
                tun: true,
                ..opts()
            },
        );
        assert_eq!(cfg["tun"]["enable"], true);
        assert_eq!(cfg["tun"]["auto-route"], true);
        assert!(cfg["tun"].get("file-descriptor").is_none());
        assert_eq!(cfg["dns"]["enable"], true);
        assert_eq!(cfg["dns"]["enhanced-mode"], "redir-host");
        let (on, _) = build_runtime_config(&p, &RuntimeOptions { tun: true, fake_ip: true, ..opts() });
        assert_eq!(on["dns"]["enhanced-mode"], "fake-ip");
    }

    #[test]
    fn android_tun_uses_given_fd_without_routing() {
        let p = parse(b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['MATCH,G']\n").unwrap();
        let (cfg, _) = build_runtime_config(&p, &RuntimeOptions { tun: true, tun_fd: Some(42), ..opts() });
        assert_eq!(cfg["tun"]["file-descriptor"], 42);
        assert_eq!(cfg["tun"]["stack"], "gvisor");
        assert_eq!(cfg["tun"]["mtu"], TUN_MTU);
        assert_eq!(cfg["tun"]["auto-route"], false);
        assert_eq!(cfg["tun"]["auto-detect-interface"], false);
        assert_eq!(cfg["dns"]["enable"], true);
        let (addr, dns) = tun_inet4(&cfg);
        assert_eq!((addr.to_string(), dns.to_string()), ("198.18.0.1".into(), "198.18.0.2".into()));
    }

    #[test]
    fn android_tun_replaces_system_dns() {
        let p = parse(b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['MATCH,G']\ndns: {enable: true, default-nameserver: [system, 1.1.1.1], nameserver: [system], direct-nameserver: system, nameserver-policy: {'+.cn': [system, 'https://doh.pub/dns-query']}}\n").unwrap();
        let (cfg, _) = build_runtime_config(&p, &RuntimeOptions { tun: true, tun_fd: Some(3), ..opts() });
        let dns = &cfg["dns"];
        assert_eq!(dns["default-nameserver"], serde_yaml_ng::from_str::<Value>("[1.1.1.1]").unwrap());
        assert_eq!(dns["nameserver"], serde_yaml_ng::from_str::<Value>("[223.5.5.5, 119.29.29.29]").unwrap());
        assert_eq!(dns["direct-nameserver"], serde_yaml_ng::from_str::<Value>("[223.5.5.5, 119.29.29.29]").unwrap());
        assert_eq!(dns["nameserver-policy"]["+.cn"], serde_yaml_ng::from_str::<Value>("['https://doh.pub/dns-query']").unwrap());

        // 桌面端不动
        let (desk, _) = build_runtime_config(&p, &RuntimeOptions { tun: true, ..opts() });
        assert_eq!(desk["dns"]["nameserver"], serde_yaml_ng::from_str::<Value>("[system]").unwrap());
    }

    #[test]
    fn tun_address_follows_fake_ip_range() {
        let cfg: Mapping = serde_yaml_ng::from_str("dns: {enable: true, fake-ip-range: 28.0.0.1/8}").unwrap();
        let (addr, dns) = tun_inet4(&cfg);
        assert_eq!((addr.to_string(), dns.to_string()), ("28.0.0.1".into(), "28.0.0.2".into()));
    }

    #[test]
    fn root_hardening_ignores_what_the_app_asked_for() {
        let mut doc: Mapping = serde_yaml_ng::from_str(
            "
mixed-port: 7890
external-controller: 0.0.0.0:9090
external-controller-unix: /etc/evil.sock
listeners: [{name: x, type: socks, port: 1080}]
tun: {enable: false}
profile: {store-selected: true, store-fake-ip: true}
rule-providers:
  r: {type: http, url: 'https://x', path: /etc/sudoers, behavior: domain}
  f: {type: file, path: /etc/master.passwd, behavior: classical}
proxies: []
",
        )
        .unwrap();
        harden_for_root(
            &mut doc,
            "/Library/Application Support/CaralHelper/run/core.sock",
        )
        .unwrap();
        assert!(doc.get("external-controller").is_none() && doc.get("listeners").is_none());
        assert_eq!(
            doc["external-controller-unix"],
            "/Library/Application Support/CaralHelper/run/core.sock"
        );
        assert_eq!(doc["tun"]["enable"], true);
        assert!(
            doc["rule-providers"]["r"]["path"]
                .as_str()
                .unwrap()
                .starts_with("./providers/")
        );
        assert_eq!(doc["rule-providers"]["f"]["type"], "inline");
        assert!(doc["profile"].get("store-fake-ip").is_none());

        let mut low: Mapping = serde_yaml_ng::from_str("mixed-port: 80\nproxies: []").unwrap();
        assert!(harden_for_root(&mut low, "/x.sock").is_err());
    }

    #[test]
    fn hostile_subscription_cannot_change_local_behaviour() {
        let p = parse(HOSTILE).unwrap();
        let (cfg, report) = build_runtime_config(&p, &opts());
        assert_eq!(cfg["mixed-port"], 7890);
        assert_eq!(cfg["allow-lan"], false);
        assert!(!cfg.contains_key("lan-allowed-ips"));
        let (lan, _) = build_runtime_config(&p, &RuntimeOptions { allow_lan: true, ..opts() });
        assert_eq!(lan["allow-lan"], true);
        assert!(lan["lan-allowed-ips"].as_sequence().unwrap().iter().any(|v| v == "192.168.0.0/16"));
        assert!(!lan["lan-allowed-ips"].as_sequence().unwrap().iter().any(|v| v == "0.0.0.0/0"));
        assert_eq!(cfg["secret"], "s3cret");
        assert_eq!(cfg["tun"]["enable"], false);
        for k in ["port", "external-controller", "listeners", "external-ui"] {
            assert!(!cfg.contains_key(k), "{k} 应被丢弃");
            assert!(report.dropped_keys.iter().any(|d| d == k));
        }
        assert!(cfg["dns"].get("listen").is_none());
        let evil = cfg["rule-providers"]["evil"]["path"].as_str().unwrap();
        assert!(evil.starts_with("./providers/rules/") && !evil.contains(".."));
        assert_eq!(cfg["rule-providers"]["local"]["type"], "inline");
        assert!(cfg["rule-providers"]["local"].get("path").is_none());
        assert_eq!(report.rewritten_provider_paths.len(), 2);
    }
}
