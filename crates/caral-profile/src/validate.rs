//! 引用完整性校验：分组引用的节点/分组/提供者、规则指向的策略、规则集是否存在。
//! 这些错误在 mihomo 里会导致整个配置加载失败，所以提前给出可读的中文提示。

use std::collections::HashSet;

use serde_yaml_ng::{Mapping, Value};

use crate::parse::Profile;
use crate::rule;

/// mihomo 内置策略。
pub const BUILTIN: &[&str] = &[
    "DIRECT",
    "REJECT",
    "REJECT-DROP",
    "PASS",
    "COMPATIBLE",
    "GLOBAL",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Issue {
    DuplicateName(String),
    UnknownMember { group: String, member: String },
    UnknownProvider { group: String, provider: String },
    UnknownRuleTarget { rule_index: usize, target: String },
    UnknownRuleSet { rule_index: usize, name: String },
    MalformedRule { rule_index: usize },
    EmptyGroup(String),
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Issue::DuplicateName(n) => write!(f, "名称重复：{n}"),
            Issue::UnknownMember { group, member } => {
                write!(f, "分组「{group}」引用了不存在的「{member}」")
            }
            Issue::UnknownProvider { group, provider } => {
                write!(f, "分组「{group}」引用了不存在的节点提供者「{provider}」")
            }
            Issue::UnknownRuleTarget { rule_index, target } => write!(
                f,
                "第 {} 条规则指向不存在的策略「{target}」",
                rule_index + 1
            ),
            Issue::UnknownRuleSet { rule_index, name } => write!(
                f,
                "第 {} 条规则引用了不存在的规则集「{name}」",
                rule_index + 1
            ),
            Issue::MalformedRule { rule_index } => {
                write!(f, "第 {} 条规则格式错误", rule_index + 1)
            }
            Issue::EmptyGroup(g) => write!(f, "分组「{g}」没有任何节点"),
        }
    }
}

fn names(seq: &[Value]) -> Vec<&str> {
    seq.iter()
        .filter_map(|v| v.get("name").and_then(Value::as_str))
        .collect()
}

fn keys(doc: &Mapping, k: &str) -> HashSet<String> {
    doc.get(k)
        .and_then(Value::as_mapping)
        .map(|m| {
            m.keys()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn str_list(v: Option<&Value>) -> Vec<&str> {
    v.and_then(Value::as_sequence)
        .map(|s| s.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

pub fn validate(p: &Profile) -> Vec<Issue> {
    let mut issues = Vec::new();
    let proxies = names(p.seq("proxies"));
    let groups = names(p.seq("proxy-groups"));

    let mut known: HashSet<&str> = BUILTIN.iter().copied().collect();
    for n in proxies.iter().chain(&groups) {
        if !known.insert(n) && !BUILTIN.contains(n) {
            issues.push(Issue::DuplicateName((*n).to_owned()));
        }
    }

    let proxy_providers = keys(&p.doc, "proxy-providers");
    for g in p.seq("proxy-groups") {
        let gname = g
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_owned();
        let members = str_list(g.get("proxies"));
        let uses = str_list(g.get("use"));
        let include_all = [
            "include-all",
            "include-all-proxies",
            "include-all-providers",
        ]
        .iter()
        .any(|k| g.get(*k).and_then(Value::as_bool).unwrap_or(false));
        for m in &members {
            if !known.contains(m) {
                issues.push(Issue::UnknownMember {
                    group: gname.clone(),
                    member: (*m).to_owned(),
                });
            }
        }
        for u in &uses {
            if !proxy_providers.contains(*u) {
                issues.push(Issue::UnknownProvider {
                    group: gname.clone(),
                    provider: (*u).to_owned(),
                });
            }
        }
        if members.is_empty() && uses.is_empty() && !include_all {
            issues.push(Issue::EmptyGroup(gname));
        }
    }

    let rule_sets = keys(&p.doc, "rule-providers");
    let sub_rules = keys(&p.doc, "sub-rules");
    for (i, r) in p.seq("rules").iter().enumerate() {
        let Some(parsed) = r.as_str().and_then(rule::parse) else {
            issues.push(Issue::MalformedRule { rule_index: i });
            continue;
        };
        let upper = parsed.kind.to_ascii_uppercase();
        if upper == "SUB-RULE" {
            if !sub_rules.contains(parsed.target) {
                issues.push(Issue::UnknownRuleTarget {
                    rule_index: i,
                    target: parsed.target.to_owned(),
                });
            }
            continue;
        }
        if upper == "RULE-SET" {
            let name = r
                .as_str()
                .unwrap()
                .split(',')
                .nth(1)
                .unwrap_or_default()
                .trim();
            if !rule_sets.contains(name) {
                issues.push(Issue::UnknownRuleSet {
                    rule_index: i,
                    name: name.to_owned(),
                });
            }
        }
        if !known.contains(parsed.target) {
            issues.push(Issue::UnknownRuleTarget {
                rule_index: i,
                target: parsed.target.to_owned(),
            });
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn finds_broken_references() {
        let p = parse(
            b"
proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]
proxy-groups:
  - {name: G, type: select, proxies: [a, ghost], use: [nope]}
  - {name: Empty, type: select}
rules: ['MATCH,G', 'DOMAIN,x.com,Missing', 'RULE-SET,ads,REJECT', 'IP-CIDR,1.1.1.1/32,DIRECT,no-resolve']
",
        )
        .unwrap();
        let issues = validate(&p);
        assert!(issues.contains(&Issue::UnknownMember {
            group: "G".into(),
            member: "ghost".into()
        }));
        assert!(issues.contains(&Issue::UnknownProvider {
            group: "G".into(),
            provider: "nope".into()
        }));
        assert!(issues.contains(&Issue::EmptyGroup("Empty".into())));
        assert!(issues.contains(&Issue::UnknownRuleTarget {
            rule_index: 1,
            target: "Missing".into()
        }));
        assert!(issues.contains(&Issue::UnknownRuleSet {
            rule_index: 2,
            name: "ads".into()
        }));
        assert_eq!(issues.len(), 5);
    }
}
