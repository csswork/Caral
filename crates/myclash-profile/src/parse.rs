use std::collections::BTreeMap;

use base64::Engine;
use serde_yaml_ng::{Mapping, Value};

use crate::error::{Error, Result};
use crate::uri;

/// 订阅原始格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    /// Clash / Clash Meta(mihomo) YAML 配置
    ClashYaml,
    /// base64 或明文的节点链接列表（ss://、vmess://、trojan://、vless:// …）
    UriList,
}

/// 解析后的订阅。`doc` 保留订阅中的全部字段，交给 [`crate::sanitize`] 按白名单取用。
#[derive(Debug, Clone)]
pub struct Profile {
    pub format: SourceFormat,
    pub doc: Mapping,
    /// 被跳过的内容说明（不含节点地址、密码等敏感信息）
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileSummary {
    pub proxies: usize,
    pub proxy_types: BTreeMap<String, usize>,
    pub groups: usize,
    pub rules: usize,
    pub proxy_providers: usize,
    pub rule_providers: usize,
}

/// URI 列表订阅生成的默认分组名。
pub const DEFAULT_GROUP: &str = "节点选择";

/// 把订阅响应体解析成 [`Profile`]。自动识别 Clash YAML / base64 链接列表 / 明文链接列表。
pub fn parse(body: &[u8]) -> Result<Profile> {
    let text = std::str::from_utf8(body).map_err(|_| Error::NotUtf8)?;
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err(Error::Empty);
    }

    if let Some(doc) = try_clash_yaml(text)? {
        let p = Profile {
            format: SourceFormat::ClashYaml,
            doc,
            warnings: Vec::new(),
        };
        if p.summary().proxies == 0 && p.summary().proxy_providers == 0 {
            return Err(Error::NoProxies);
        }
        return Ok(p);
    }

    let list = if text.contains("://") {
        text.to_owned()
    } else {
        decode_base64(text).ok_or(Error::UnknownFormat)?
    };
    parse_uri_list(&list)
}

fn try_clash_yaml(text: &str) -> Result<Option<Mapping>> {
    // 链接列表或 base64 也可能被 YAML 当作标量解析成功，所以只认带有 Clash 关键字段的映射。
    match serde_yaml_ng::from_str::<Value>(text) {
        Ok(Value::Mapping(m)) => {
            let is_clash = ["proxies", "proxy-providers", "proxy-groups"]
                .iter()
                .any(|k| m.contains_key(*k));
            Ok(is_clash.then_some(m))
        }
        Ok(_) => Ok(None),
        // 看起来像 YAML 映射却解析失败：报告真实错误，而不是含糊的"格式未知"
        Err(e) if text.lines().any(|l| l.starts_with("proxies:")) => Err(e.into()),
        Err(_) => Ok(None),
    }
}

fn decode_base64(text: &str) -> Option<String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let engines = [
        base64::engine::general_purpose::STANDARD,
        base64::engine::general_purpose::STANDARD_NO_PAD,
        base64::engine::general_purpose::URL_SAFE,
        base64::engine::general_purpose::URL_SAFE_NO_PAD,
    ];
    engines
        .iter()
        .find_map(|e| e.decode(compact.as_bytes()).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .filter(|s| s.contains("://"))
}

fn parse_uri_list(list: &str) -> Result<Profile> {
    let mut proxies = Vec::new();
    let mut names = Vec::<String>::new();
    let mut warnings = Vec::new();

    for (i, line) in list
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
    {
        match uri::parse_uri(line) {
            Ok(mut proxy) => {
                let name = unique_name(&mut names, proxy_name(&proxy).unwrap_or_default());
                proxy.insert("name".into(), name.into());
                proxies.push(Value::Mapping(proxy));
            }
            Err(reason) => {
                let scheme = line.split("://").next().unwrap_or("?");
                warnings.push(format!("第 {} 行（{scheme}）已跳过：{reason}", i + 1));
            }
        }
    }
    if proxies.is_empty() {
        return Err(Error::NoProxies);
    }

    let mut group = Mapping::new();
    group.insert("name".into(), DEFAULT_GROUP.into());
    group.insert("type".into(), "select".into());
    group.insert(
        "proxies".into(),
        Value::Sequence(names.into_iter().map(Value::from).collect()),
    );

    let mut doc = Mapping::new();
    doc.insert("proxies".into(), Value::Sequence(proxies));
    doc.insert(
        "proxy-groups".into(),
        Value::Sequence(vec![Value::Mapping(group)]),
    );
    doc.insert(
        "rules".into(),
        Value::Sequence(vec![format!("MATCH,{DEFAULT_GROUP}").into()]),
    );
    Ok(Profile {
        format: SourceFormat::UriList,
        doc,
        warnings,
    })
}

fn proxy_name(p: &Mapping) -> Option<String> {
    p.get("name")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

fn unique_name(names: &mut Vec<String>, base: String) -> String {
    let base = if base.is_empty() {
        format!("节点 {}", names.len() + 1)
    } else {
        base
    };
    let mut name = base.clone();
    let mut n = 2;
    while names.contains(&name) {
        name = format!("{base} {n}");
        n += 1;
    }
    names.push(name.clone());
    name
}

impl Profile {
    pub fn seq(&self, key: &str) -> &[Value] {
        self.doc
            .get(key)
            .and_then(Value::as_sequence)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn summary(&self) -> ProfileSummary {
        let mut s = ProfileSummary::default();
        for p in self.seq("proxies") {
            s.proxies += 1;
            let t = p
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            *s.proxy_types.entry(t).or_default() += 1;
        }
        s.groups = self.seq("proxy-groups").len();
        s.rules = self.seq("rules").len();
        let count = |k: &str| {
            self.doc
                .get(k)
                .and_then(Value::as_mapping)
                .map_or(0, Mapping::len)
        };
        s.proxy_providers = count("proxy-providers");
        s.rule_providers = count("rule-providers");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASH: &str = "
proxies:
  - {name: a, type: ss, server: 1.2.3.4, port: 8388, cipher: aes-128-gcm, password: x}
proxy-groups:
  - {name: G, type: select, proxies: [a, DIRECT]}
rules:
  - MATCH,G
";

    #[test]
    fn parses_clash_yaml() {
        let p = parse(CLASH.as_bytes()).unwrap();
        assert_eq!(p.format, SourceFormat::ClashYaml);
        let s = p.summary();
        assert_eq!((s.proxies, s.groups, s.rules), (1, 1, 1));
        assert_eq!(s.proxy_types["ss"], 1);
    }

    #[test]
    fn parses_base64_uri_list_and_dedups_names() {
        let list = "trojan://pw@example.com:443?sni=example.com#HK\ntrojan://pw@example.org:443#HK\nfoo://bar\n";
        let b64 = base64::engine::general_purpose::STANDARD.encode(list);
        let p = parse(b64.as_bytes()).unwrap();
        assert_eq!(p.format, SourceFormat::UriList);
        let names: Vec<_> = p
            .seq("proxies")
            .iter()
            .map(|x| x["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names, ["HK", "HK 2"]);
        assert_eq!(p.warnings.len(), 1);
        assert!(!p.warnings[0].contains("bar"), "警告里不能带原始链接内容");
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(parse(b"   "), Err(Error::Empty)));
        assert!(matches!(
            parse(b"<html>blocked</html>"),
            Err(Error::UnknownFormat)
        ));
    }
}
