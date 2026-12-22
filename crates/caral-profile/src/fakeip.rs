//! 虚拟网卡模式下的域名解析方式：FakeIP（返回假 IP，连接时还原域名）或真实 IP（redir-host）。
//! 由用户的开关决定，覆盖订阅里的写法；其余 DNS 设置（服务器、分流等）保留订阅的。

use serde_yaml_ng::{Mapping, Value};

/// 需要真实 IP 才能正常工作的常见域名：局域网设备、系统联网检测、时间同步、STUN。
pub(crate) const DEFAULT_FILTER: &[&str] = &[
    "*.lan",
    "*.local",
    "+.msftconnecttest.com",
    "+.msftncsi.com",
    "time.*.com",
    "+.ntp.org",
    "+.stun.*.*",
];

/// 按开关改写 `dns`。调用前 `dns` 必须已经存在并启用。`exclude` 是用户指定的使用真实 IP 的域名（含子域名）。
pub(crate) fn apply(out: &mut Mapping, enabled: bool, exclude: &[String]) {
    let Some(Value::Mapping(dns)) = out.get_mut("dns") else { return };
    if enabled {
        dns.insert("enhanced-mode".into(), "fake-ip".into());
        exclude_domains(dns, exclude);
    } else {
        dns.insert("enhanced-mode".into(), "redir-host".into());
        ensure_sniffer(out);
    }
}

/// 把用户的排除域名并入 `fake-ip-filter`。这个名单有三种模式，含义各不相同：
/// blacklist（默认）列出用真实 IP 的域名；whitelist 相反，列出用假 IP 的域名；rule 是自上而下匹配的规则。
fn exclude_domains(dns: &mut Mapping, exclude: &[String]) {
    let mode = dns.get("fake-ip-filter-mode").and_then(Value::as_str).unwrap_or("blacklist").to_ascii_lowercase();
    let current = match dns.get("fake-ip-filter") {
        Some(Value::Sequence(s)) => Some(s.clone()),
        _ => None,
    };
    let real_ip = || exclude.iter().map(|d| Value::from(format!("DOMAIN-SUFFIX,{d},real-ip")));
    let filter: Vec<Value> = match mode.as_str() {
        "whitelist" | "rule" if exclude.is_empty() => return,
        "rule" => real_ip().chain(current.unwrap_or_default()).collect(),
        // 白名单没法表达「其中某个域名除外」，换成等价的规则写法，把排除放在最前面
        "whitelist" => {
            dns.insert("fake-ip-filter-mode".into(), "rule".into());
            let listed = current.unwrap_or_default();
            real_ip()
                .chain(listed.iter().filter_map(Value::as_str).flat_map(whitelist_rules).map(Value::from))
                .chain([Value::from("MATCH,real-ip")])
                .collect()
        }
        _ => current
            .unwrap_or_else(|| DEFAULT_FILTER.iter().map(|s| Value::from(*s)).collect())
            .into_iter()
            .chain(exclude.iter().map(|d| Value::from(format!("+.{d}"))))
            .collect(),
    };
    dns.insert("fake-ip-filter".into(), Value::Sequence(filter));
}

/// 白名单里的一项换成规则。`geosite:a,b`、`rule-set:a,b` 可以一次引用多个。
fn whitelist_rules(entry: &str) -> Vec<String> {
    let entry = entry.trim();
    if let Some((prefix, names)) = entry.split_once(':') {
        let kind = match prefix.to_ascii_lowercase().as_str() {
            "geosite" => "GEOSITE",
            "rule-set" => "RULE-SET",
            _ => return vec![],
        };
        return names.split(',').map(|n| format!("{kind},{},fake-ip", n.trim())).collect();
    }
    if let Some(d) = entry.strip_prefix("+.").filter(|d| !d.contains('*')) {
        return vec![format!("DOMAIN-SUFFIX,{d},fake-ip")];
    }
    if !entry.contains(['*', '+']) && !entry.starts_with('.') {
        return vec![format!("DOMAIN,{entry},fake-ip")];
    }
    // 通配写法：`+.` 匹配自身与任意层子域名，开头的 `.` 只匹配子域名，`*` 匹配恰好一段
    let (head, rest) = if let Some(r) = entry.strip_prefix("+.") {
        (r"(.+\.)?", r)
    } else if let Some(r) = entry.strip_prefix('.') {
        (r".+\.", r)
    } else {
        ("", entry)
    };
    let body: Vec<String> = rest.split('.').map(|l| if l == "*" { "[^.]+".into() } else { l.to_owned() }).collect();
    vec![format!("DOMAIN-REGEX,^{head}{}$,fake-ip", body.join(r"\."))]
}

/// 真实 IP 模式靠「IP → 域名」的对照还原域名，几个网站共用一个 IP（CDN，或被污染成同一个地址）时会认错。
/// 打开嗅探，从连接内容里读出真正的域名来纠正。订阅自己启用了嗅探时不动。
fn ensure_sniffer(out: &mut Mapping) {
    let mut sniffer = match out.get("sniffer") {
        Some(Value::Mapping(m)) => m.clone(),
        _ => Mapping::new(),
    };
    if sniffer.get("enable").and_then(Value::as_bool) == Some(true) {
        return;
    }
    sniffer.insert("enable".into(), true.into());
    let has = |k: &str| match sniffer.get(k) {
        Some(Value::Mapping(m)) => !m.is_empty(),
        Some(Value::Sequence(s)) => !s.is_empty(),
        _ => false,
    };
    if !has("sniff") && !has("sniffing") {
        let mut sniff = Mapping::new();
        for (proto, ports) in [("TLS", ["443", "8443"]), ("HTTP", ["80", "8080-8880"]), ("QUIC", ["443", "8443"])] {
            let mut m = Mapping::new();
            m.insert("ports".into(), Value::Sequence(ports.iter().map(|p| Value::from(*p)).collect()));
            sniff.insert(proto.into(), Value::Mapping(m));
        }
        sniffer.insert("sniff".into(), Value::Mapping(sniff));
    }
    out.insert("sniffer".into(), Value::Mapping(sniffer));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(yaml: &str, enabled: bool, exclude: &[&str]) -> Mapping {
        let mut m: Mapping = serde_yaml_ng::from_str(yaml).unwrap();
        let ex: Vec<String> = exclude.iter().map(|s| (*s).to_owned()).collect();
        apply(&mut m, enabled, &ex);
        m
    }

    fn filter(m: &Mapping) -> Vec<&str> {
        m["dns"]["fake-ip-filter"].as_sequence().unwrap().iter().filter_map(Value::as_str).collect()
    }

    #[test]
    fn off_uses_real_ip_with_sniffing() {
        let m = run("dns: {enable: true, enhanced-mode: fake-ip, nameserver: [1.1.1.1]}", false, &["a.com"]);
        assert_eq!(m["dns"]["enhanced-mode"], "redir-host");
        assert_eq!(m["dns"]["nameserver"][0], "1.1.1.1");
        assert_eq!(m["sniffer"]["enable"], true);
        assert!(m["sniffer"]["sniff"]["TLS"].is_mapping());
        // 订阅自己的嗅探设置不动；关着的只打开，其他内容保留
        let own = run("dns: {enable: true}\nsniffer: {enable: true, sniff: {TLS: {ports: [443]}}}", false, &[]);
        assert!(own["sniffer"]["sniff"].get("HTTP").is_none());
        let closed = run("dns: {enable: true}\nsniffer: {enable: false, skip-domain: [x.com]}", false, &[]);
        assert_eq!(closed["sniffer"]["enable"], true);
        assert_eq!(closed["sniffer"]["skip-domain"][0], "x.com");
    }

    #[test]
    fn on_overrides_subscription_and_appends_exclusions() {
        let m = run("dns: {enable: true, enhanced-mode: redir-host}", true, &["a.com"]);
        assert_eq!(m["dns"]["enhanced-mode"], "fake-ip");
        assert!(filter(&m).contains(&"*.lan"));
        assert_eq!(filter(&m).last(), Some(&"+.a.com"));
        assert!(!m.contains_key("sniffer"));
        let own = run("dns: {enable: true, fake-ip-filter: [x.com]}", true, &["a.com"]);
        assert_eq!(filter(&own), ["x.com", "+.a.com"]);
    }

    #[test]
    fn exclusions_keep_their_meaning_in_other_filter_modes() {
        let rule = run("dns: {enable: true, fake-ip-filter-mode: rule, fake-ip-filter: ['MATCH,fake-ip']}", true, &["a.com"]);
        assert_eq!(filter(&rule), ["DOMAIN-SUFFIX,a.com,real-ip", "MATCH,fake-ip"]);

        let white = "dns: {enable: true, fake-ip-filter-mode: whitelist, fake-ip-filter: ['geosite:gfw,google', 'rule-set:p', '+.b.com', c.com, '*.d.com']}";
        let m = run(white, true, &["a.com"]);
        assert_eq!(m["dns"]["fake-ip-filter-mode"], "rule");
        assert_eq!(
            filter(&m),
            [
                "DOMAIN-SUFFIX,a.com,real-ip",
                "GEOSITE,gfw,fake-ip",
                "GEOSITE,google,fake-ip",
                "RULE-SET,p,fake-ip",
                "DOMAIN-SUFFIX,b.com,fake-ip",
                "DOMAIN,c.com,fake-ip",
                r"DOMAIN-REGEX,^[^.]+\.d\.com$,fake-ip",
                "MATCH,real-ip",
            ]
        );
        // 没有排除项时保持订阅原样
        assert_eq!(run(white, true, &[])["dns"]["fake-ip-filter-mode"], "whitelist");
    }
}
