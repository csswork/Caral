//! 拦截广告：名单解析，以及把拦截规则写进运行配置。
//!
//! 命中名单的连接交给一个隐藏的手动分组，平时指向 REJECT；暂停时指向 PASS，
//! 内核会跳过这条规则继续往下匹配，等于没有这个功能，不用重载。

use serde_yaml_ng::{Mapping, Value};

/// 拦截用的隐藏分组。连接记录据此认出被拦截的广告。
pub const ADS_GROUP: &str = "__caral_ads";
/// 名单为空时的占位域名：内核不接受空文件，而名单要一直列在配置里，下载好后才能直接更新、不用重启内核
const PLACEHOLDER: &str = "placeholder.invalid";

/// 不拦截的情况。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// 整个应用（包名 / 程序名）
    App(String),
    /// 域名（含子域名），对所有应用
    Domain(String),
    /// 域名（含子域名），只在这个应用里
    DomainIn(String, String),
}

impl Skip {
    fn condition(&self) -> String {
        match self {
            Skip::App(a) => format!("(PROCESS-NAME,{a})"),
            Skip::Domain(d) => format!("(DOMAIN-SUFFIX,{d})"),
            Skip::DomainIn(d, a) => format!("(AND,((DOMAIN-SUFFIX,{d}),(PROCESS-NAME,{a})))"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdsPlan {
    /// 分类库里的广告分类；库里没有时为 None（写进去会让整份配置加载失败）
    pub geosite: Option<String>,
    /// 名单：（规则集名称, 文件路径）
    pub lists: Vec<(String, String)>,
    pub skip: Vec<Skip>,
    /// 排在前几条分流规则之后（用户单独指定过去向的域名优先于拦截）
    pub after: usize,
}

/// 能不能安全地写进规则。应用名来自系统，域名已规范化，这里只防止破坏规则的写法。
pub fn is_safe_app(name: &str) -> bool {
    !name.is_empty() && name.len() <= 255 && !name.contains(|c: char| c.is_control() || matches!(c, ',' | '(' | ')'))
}

pub(crate) fn apply(out: &mut Mapping, plan: &AdsPlan) {
    let mut group = Mapping::new();
    group.insert("name".into(), ADS_GROUP.into());
    group.insert("type".into(), "select".into());
    group.insert("hidden".into(), true.into());
    group.insert("proxies".into(), Value::Sequence(vec!["REJECT".into(), "PASS".into()]));
    let mut groups = match out.get("proxy-groups") {
        Some(Value::Sequence(s)) => s.clone(),
        _ => Vec::new(),
    };
    groups.push(Value::Mapping(group));
    out.insert("proxy-groups".into(), Value::Sequence(groups));

    if !plan.lists.is_empty() {
        let mut providers = match out.get("rule-providers") {
            Some(Value::Mapping(m)) => m.clone(),
            _ => Mapping::new(),
        };
        for (name, path) in &plan.lists {
            let mut p = Mapping::new();
            p.insert("type".into(), "file".into());
            p.insert("behavior".into(), "domain".into());
            p.insert("format".into(), "text".into());
            p.insert("path".into(), path.as_str().into());
            providers.insert(name.as_str().into(), Value::Mapping(p));
        }
        out.insert("rule-providers".into(), Value::Mapping(providers));
    }

    let not: String = plan.skip.iter().map(|s| format!(",(NOT,({}))", s.condition())).collect();
    let conditions = plan.geosite.iter().map(|g| format!("GEOSITE,{g}")).chain(plan.lists.iter().map(|(n, _)| format!("RULE-SET,{n}")));
    let new: Vec<Value> = conditions
        .map(|c| if not.is_empty() { format!("{c},{ADS_GROUP}") } else { format!("AND,(({c}){not}),{ADS_GROUP}") })
        .map(Value::from)
        .collect();
    let mut rules = match out.get("rules") {
        Some(Value::Sequence(s)) => s.clone(),
        _ => Vec::new(),
    };
    let at = plan.after.min(rules.len());
    rules.splice(at..at, new);
    out.insert("rules".into(), Value::Sequence(rules));
}

/// 解析广告名单（Clash 的域名规则集）：`  - '+.example.com'` 或每行一个域名。
/// 名单来自网络，只接受普通域名；整个顶级域名（如 `+.com`）和其他写法一律忽略。
pub fn parse_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("- ").unwrap_or(l).trim().trim_matches(['\'', '"']);
            let (suffix, d) = match l.strip_prefix("+.").or_else(|| l.strip_prefix('.')) {
                Some(d) => (true, d),
                None => (false, l),
            };
            let ok = d.contains('.')
                && d.len() <= 253
                && !d.starts_with(['.', '-'])
                && !d.ends_with('.')
                && !d.contains("..")
                && d.contains(|c: char| c.is_ascii_alphabetic())
                && d.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
            ok.then(|| format!("{}{}", if suffix { "+." } else { "" }, d.to_ascii_lowercase()))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// 写给内核的名单文件内容。
pub fn render_list(domains: &[String]) -> String {
    if domains.is_empty() { format!("{PLACEHOLDER}\n") } else { domains.join("\n") + "\n" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_plain_domains() {
        let text = "#TITLE=x\npayload:\n  - '+.Ads.example.com'\n  - 'a.b.com'\n  - \"a.b.com\"\n  - '+.com'\n  - '*.x.com'\n  - '1.2.3.4'\n  - 'a.com,DIRECT'\n.c.com\n";
        assert_eq!(parse_list(text), ["+.ads.example.com", "+.c.com", "a.b.com"]);
        assert!(render_list(&[]).contains("invalid"));
    }

    fn rules(m: &Mapping) -> Vec<&str> {
        m["rules"].as_sequence().unwrap().iter().filter_map(Value::as_str).collect()
    }

    #[test]
    fn writes_rules_after_domain_exceptions() {
        let base: Mapping = serde_yaml_ng::from_str("rules: ['DOMAIN-SUFFIX,a.com,DIRECT', 'MATCH,DIRECT']").unwrap();
        let mut plan = AdsPlan { geosite: Some("ADS".into()), lists: vec![("L".into(), "./ads/l.txt".into())], skip: vec![], after: 1 };
        let mut m = base.clone();
        apply(&mut m, &plan);
        assert_eq!(rules(&m), ["DOMAIN-SUFFIX,a.com,DIRECT", "GEOSITE,ADS,__caral_ads", "RULE-SET,L,__caral_ads", "MATCH,DIRECT"]);
        assert_eq!(m["rule-providers"]["L"]["type"].as_str(), Some("file"));
        assert_eq!(m["proxy-groups"][0]["proxies"][1].as_str(), Some("PASS"));

        plan.skip = vec![Skip::App("app.x".into()), Skip::Domain("d.com".into()), Skip::DomainIn("e.com".into(), "app.y".into())];
        plan.lists.clear();
        plan.after = 9;
        let mut m = base;
        apply(&mut m, &plan);
        assert_eq!(
            rules(&m)[2],
            "AND,((GEOSITE,ADS),(NOT,((PROCESS-NAME,app.x))),(NOT,((DOMAIN-SUFFIX,d.com))),(NOT,((AND,((DOMAIN-SUFFIX,e.com),(PROCESS-NAME,app.y)))))),__caral_ads"
        );
        assert!(!is_safe_app("a),DIRECT") && is_safe_app("com.tencent.mm"));
    }
}
