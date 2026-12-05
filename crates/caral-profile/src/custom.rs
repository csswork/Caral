//! 用户自定义规则：独立于订阅保存，生成运行配置时插在订阅规则之前（优先级最高），订阅更新不会覆盖。
//!
//! 目标用「代理 / 直连 / 拒绝 / 指定分组」表达，而不是直接写分组名：不同订阅的分组名各不相同，
//! 「代理」在生成配置时才解析为当前订阅的主分组，换订阅后规则依然有效。

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

use crate::parse::Profile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CustomKind {
    /// 域名及其所有子域名
    DomainSuffix,
    /// 完整域名
    Domain,
    /// 域名包含关键词
    DomainKeyword,
    /// IPv4 或 IPv6 网段（渲染时自动区分 IP-CIDR / IP-CIDR6）
    IpCidr,
    /// 进程名（仅虚拟网卡模式下可靠）
    ProcessName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "type", content = "name")]
pub enum Target {
    /// 当前订阅的主分组
    Proxy,
    Direct,
    Reject,
    /// 指定分组；当前订阅没有时退回主分组
    Group(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomRule {
    pub kind: CustomKind,
    pub value: String,
    pub target: Target,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// 校验失败的原因（界面按原因显示对应语言的提示）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RuleIssue {
    #[error("内容为空")]
    Empty,
    #[error("不是有效的域名")]
    BadDomain,
    #[error("不是有效的 IP 或网段")]
    BadCidr,
    #[error("包含不允许的字符（逗号、空格或换行）")]
    BadChars,
    #[error("内容过长")]
    TooLong,
    #[error("分组名为空或包含逗号")]
    BadGroup,
}

impl RuleIssue {
    pub fn code(self) -> &'static str {
        match self {
            RuleIssue::Empty => "rule_empty",
            RuleIssue::BadDomain => "rule_bad_domain",
            RuleIssue::BadCidr => "rule_bad_cidr",
            RuleIssue::BadChars => "rule_bad_chars",
            RuleIssue::TooLong => "rule_too_long",
            RuleIssue::BadGroup => "rule_bad_group",
        }
    }
}

/// 校验并规范化用户输入，返回实际保存的内容：
/// - 域名：去掉协议、路径、端口和前导「*.」「.」，转小写；粘贴完整网址也能用
/// - 网段：单个 IP 自动补 /32 或 /128
pub fn normalize(kind: CustomKind, raw: &str) -> Result<String, RuleIssue> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(RuleIssue::Empty);
    }
    if s.len() > 255 {
        return Err(RuleIssue::TooLong);
    }
    match kind {
        CustomKind::Domain | CustomKind::DomainSuffix => normalize_domain(s),
        CustomKind::DomainKeyword => {
            if s.contains([',', ' ', '\t', '\n', '\r']) {
                return Err(RuleIssue::BadChars);
            }
            Ok(s.to_lowercase())
        }
        CustomKind::IpCidr => normalize_cidr(s),
        CustomKind::ProcessName => {
            if s.contains([',', '\n', '\r']) {
                return Err(RuleIssue::BadChars);
            }
            Ok(s.to_owned())
        }
    }
}

fn normalize_domain(s: &str) -> Result<String, RuleIssue> {
    let mut d = s.to_lowercase();
    if let Some(i) = d.find("://") {
        d = d[i + 3..].to_owned();
    }
    // 去掉路径、查询、端口和账号部分
    if let Some(i) = d.find(['/', '?', '#']) {
        d.truncate(i);
    }
    if let Some(i) = d.rfind('@') {
        d = d[i + 1..].to_owned();
    }
    if let Some(i) = d.find(':') {
        d.truncate(i);
    }
    let d = d.trim_start_matches("*.").trim_start_matches('.').trim_end_matches('.');
    if d.is_empty() || d.len() > 253 {
        return Err(RuleIssue::BadDomain);
    }
    let ok = d.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    });
    if ok { Ok(d.to_owned()) } else { Err(RuleIssue::BadDomain) }
}

fn normalize_cidr(s: &str) -> Result<String, RuleIssue> {
    let (ip, prefix) = match s.split_once('/') {
        Some((ip, p)) => (ip, Some(p.parse::<u8>().map_err(|_| RuleIssue::BadCidr)?)),
        None => (s, None),
    };
    if let Ok(v4) = ip.parse::<Ipv4Addr>() {
        let p = prefix.unwrap_or(32);
        return if p <= 32 { Ok(format!("{v4}/{p}")) } else { Err(RuleIssue::BadCidr) };
    }
    if let Ok(v6) = ip.trim_matches(['[', ']']).parse::<Ipv6Addr>() {
        let p = prefix.unwrap_or(128);
        return if p <= 128 { Ok(format!("{v6}/{p}")) } else { Err(RuleIssue::BadCidr) };
    }
    Err(RuleIssue::BadCidr)
}

/// 校验一条规则（内容与目标），返回规范化后的规则。
pub fn check(rule: &CustomRule) -> Result<CustomRule, RuleIssue> {
    if let Target::Group(g) = &rule.target
        && (g.trim().is_empty() || g.contains([',', '\n', '\r']))
    {
        return Err(RuleIssue::BadGroup);
    }
    Ok(CustomRule {
        value: normalize(rule.kind, &rule.value)?,
        ..rule.clone()
    })
}

/// 订阅的主分组：第一个手动选择（select）分组；没有则用第一个分组。
pub fn main_group(profile: &Profile) -> Option<String> {
    let groups = profile.seq("proxy-groups");
    let name = |v: &Value| v["name"].as_str().map(str::to_owned);
    groups
        .iter()
        .find(|g| g["type"].as_str() == Some("select"))
        .and_then(name)
        .or_else(|| groups.first().and_then(name))
}

/// 渲染结果。`fallback` 为当前订阅里找不到、已改用主分组的分组名，供界面提示。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rendered {
    pub lines: Vec<String>,
    pub fallback: Vec<String>,
}

/// 把启用的自定义规则渲染成 mihomo 规则行。无效的规则（理论上保存时已拦下）和无处可去的「代理」规则会被跳过。
pub fn render(rules: &[CustomRule], profile: &Profile) -> Rendered {
    let main = main_group(profile);
    let has_target = |name: &str| {
        profile.seq("proxy-groups").iter().chain(profile.seq("proxies")).any(|v| v["name"].as_str() == Some(name))
    };
    let mut out = Rendered::default();
    for r in rules.iter().filter(|r| r.enabled) {
        let Ok(r) = check(r) else { continue };
        let target = match &r.target {
            Target::Direct => "DIRECT".to_owned(),
            Target::Reject => "REJECT".to_owned(),
            Target::Proxy => match &main {
                Some(m) => m.clone(),
                None => continue,
            },
            Target::Group(g) if has_target(g) => g.clone(),
            Target::Group(g) => {
                if !out.fallback.contains(g) {
                    out.fallback.push(g.clone());
                }
                match &main {
                    Some(m) => m.clone(),
                    None => continue,
                }
            }
        };
        let line = match r.kind {
            CustomKind::DomainSuffix => format!("DOMAIN-SUFFIX,{},{target}", r.value),
            CustomKind::Domain => format!("DOMAIN,{},{target}", r.value),
            CustomKind::DomainKeyword => format!("DOMAIN-KEYWORD,{},{target}", r.value),
            CustomKind::IpCidr if r.value.contains(':') => format!("IP-CIDR6,{},{target},no-resolve", r.value),
            CustomKind::IpCidr => format!("IP-CIDR,{},{target},no-resolve", r.value),
            CustomKind::ProcessName => format!("PROCESS-NAME,{},{target}", r.value),
        };
        out.lines.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn profile() -> Profile {
        parse(
            b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\n\
              proxy-groups: [{name: Auto, type: url-test, proxies: [a]}, {name: \xF0\x9F\x9A\x80 Select, type: select, proxies: [a]}, {name: JP, type: select, proxies: [a]}]\n\
              rules: ['MATCH,Auto']\n",
        )
        .unwrap()
    }

    fn rule(kind: CustomKind, value: &str, target: Target) -> CustomRule {
        CustomRule { kind, value: value.into(), target, enabled: true }
    }

    #[test]
    fn normalizes_domains_from_urls() {
        use CustomKind::DomainSuffix as S;
        assert_eq!(normalize(S, "https://User@WWW.GitHub.com:443/foo?x=1").unwrap(), "www.github.com");
        assert_eq!(normalize(S, "*.example.com").unwrap(), "example.com");
        assert_eq!(normalize(S, ".example.com.").unwrap(), "example.com");
        assert_eq!(normalize(S, "  "), Err(RuleIssue::Empty));
        assert_eq!(normalize(S, "bad domain.com"), Err(RuleIssue::BadDomain));
        assert_eq!(normalize(S, "a,b.com"), Err(RuleIssue::BadDomain));
        assert_eq!(normalize(S, "-bad.com"), Err(RuleIssue::BadDomain));
    }

    #[test]
    fn normalizes_cidrs() {
        use CustomKind::IpCidr as C;
        assert_eq!(normalize(C, "1.2.3.4").unwrap(), "1.2.3.4/32");
        assert_eq!(normalize(C, "10.0.0.0/8").unwrap(), "10.0.0.0/8");
        assert_eq!(normalize(C, "2001:db8::1").unwrap(), "2001:db8::1/128");
        assert_eq!(normalize(C, "[2001:db8::]/32").unwrap(), "2001:db8::/32");
        assert_eq!(normalize(C, "10.0.0.0/33"), Err(RuleIssue::BadCidr));
        assert_eq!(normalize(C, "github.com"), Err(RuleIssue::BadCidr));
    }

    #[test]
    fn rejects_separators_in_keywords_and_groups() {
        assert_eq!(normalize(CustomKind::DomainKeyword, "a,b"), Err(RuleIssue::BadChars));
        assert_eq!(check(&rule(CustomKind::Domain, "a.com", Target::Group("x,y".into()))), Err(RuleIssue::BadGroup));
    }

    #[test]
    fn main_group_is_first_selector() {
        assert_eq!(main_group(&profile()).as_deref(), Some("🚀 Select"));
    }

    #[test]
    fn renders_targets_and_falls_back() {
        let rules = vec![
            rule(CustomKind::DomainSuffix, "github.com", Target::Proxy),
            rule(CustomKind::Domain, "a.cn", Target::Direct),
            rule(CustomKind::DomainKeyword, "ads", Target::Reject),
            rule(CustomKind::IpCidr, "10.0.0.0/8", Target::Group("JP".into())),
            rule(CustomKind::IpCidr, "2001:db8::/32", Target::Group("Gone".into())),
            CustomRule { enabled: false, ..rule(CustomKind::Domain, "off.com", Target::Direct) },
        ];
        let r = render(&rules, &profile());
        assert_eq!(
            r.lines,
            vec![
                "DOMAIN-SUFFIX,github.com,🚀 Select",
                "DOMAIN,a.cn,DIRECT",
                "DOMAIN-KEYWORD,ads,REJECT",
                "IP-CIDR,10.0.0.0/8,JP,no-resolve",
                "IP-CIDR6,2001:db8::/32,🚀 Select,no-resolve",
            ]
        );
        assert_eq!(r.fallback, vec!["Gone"]);
    }

    #[test]
    fn serializes_compactly() {
        let r = rule(CustomKind::DomainSuffix, "github.com", Target::Group("JP".into()));
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, r#"{"kind":"domain-suffix","value":"github.com","target":{"type":"group","name":"JP"},"enabled":true}"#);
        let back: CustomRule = serde_json::from_str(r#"{"kind":"domain","value":"a.com","target":{"type":"direct"}}"#).unwrap();
        assert!(back.enabled);
    }
}
