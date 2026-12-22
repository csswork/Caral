//! 按应用分流：把用户的设置写进运行配置。
//!
//! 每个设置过的应用有一个隐藏的手动分组，成员是主分组、直连、拒绝、各地区自动选择和全部节点；
//! 换去向只需要在运行中选择成员，不用重载。规则只负责把流量交给对应的分组。

use serde_yaml_ng::{Mapping, Value};

/// 要写进配置的内容。没有任何设置时不生成，配置与没有这个功能时一致。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutingPlan {
    /// 主分组
    pub main: String,
    /// 地区自动选择：（隐藏分组名, 节点）
    pub regions: Vec<(String, Vec<String>)>,
    /// 应用的隐藏分组：（分组名, 默认成员）
    pub groups: Vec<(String, String)>,
    /// 订阅自带的用途分组：补上可以选择的成员
    pub open: Vec<String>,
    pub nodes: Vec<String>,
    /// 排在自定义规则之后、订阅规则之前
    pub rules: Vec<String>,
    /// 兜底规则改为指向这个分组
    pub fallback: Option<String>,
    pub test_url: String,
}

fn list(items: impl IntoIterator<Item = String>) -> Value {
    Value::Sequence(items.into_iter().map(Value::from).collect())
}

pub(crate) fn apply(out: &mut Mapping, plan: &RoutingPlan) {
    let choices: Vec<String> =
        [plan.main.clone(), "DIRECT".into(), "REJECT".into()].into_iter().chain(plan.regions.iter().map(|(g, _)| g.clone())).collect();
    let has_providers = out.get("proxy-providers").and_then(Value::as_mapping).is_some_and(|m| !m.is_empty());

    let mut groups = match out.get("proxy-groups") {
        Some(Value::Sequence(s)) => s.clone(),
        _ => Vec::new(),
    };
    for g in groups.iter_mut().filter_map(Value::as_mapping_mut) {
        if !g.get("name").and_then(Value::as_str).is_some_and(|n| plan.open.iter().any(|o| o == n)) {
            continue;
        }
        // 新成员接在后面，原来的默认选项（第一项）不变
        let mut members: Vec<String> =
            g.get("proxies").and_then(Value::as_sequence).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        let known: std::collections::HashSet<String> = members.iter().cloned().collect();
        members.extend(choices.iter().chain(&plan.nodes).filter(|m| !known.contains(*m)).cloned());
        g.insert("proxies".into(), list(members));
        if has_providers {
            g.insert("include-all-providers".into(), true.into());
        }
    }
    for (name, nodes) in &plan.regions {
        let mut g = Mapping::new();
        g.insert("name".into(), name.as_str().into());
        g.insert("type".into(), "url-test".into());
        g.insert("hidden".into(), true.into());
        g.insert("url".into(), plan.test_url.as_str().into());
        g.insert("interval".into(), 300.into());
        g.insert("tolerance".into(), 50.into());
        g.insert("lazy".into(), true.into()); // 没有应用使用时不测速
        g.insert("proxies".into(), list(nodes.iter().cloned()));
        groups.push(Value::Mapping(g));
    }
    for (name, first) in &plan.groups {
        let mut g = Mapping::new();
        g.insert("name".into(), name.as_str().into());
        g.insert("type".into(), "select".into());
        g.insert("hidden".into(), true.into());
        // 默认成员放在最前：重载后、重新选择之前的一瞬间也走对线路。节点由 include-all 加入，不能重复列出
        let first = choices.contains(first).then(|| first.clone());
        let rest = choices.iter().filter(|c| Some(*c) != first.as_ref()).cloned();
        g.insert("proxies".into(), list(first.iter().cloned().chain(rest)));
        g.insert("include-all".into(), true.into());
        groups.push(Value::Mapping(g));
    }
    out.insert("proxy-groups".into(), Value::Sequence(groups));

    let mut rules: Vec<Value> = plan.rules.iter().map(|r| Value::from(r.as_str())).collect();
    if let Some(Value::Sequence(existing)) = out.get("rules") {
        rules.extend(existing.iter().cloned());
    }
    if let Some(target) = &plan.fallback {
        let is_match = |v: &Value| v.as_str().is_some_and(|r| r.trim_start().to_ascii_uppercase().starts_with("MATCH,"));
        rules.retain(|v| !is_match(v));
        rules.push(format!("MATCH,{target}").into());
    }
    out.insert("rules".into(), Value::Sequence(rules));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_groups_and_rules_without_changing_defaults() {
        let mut m: Mapping = serde_yaml_ng::from_str(
            "proxies: [{name: a}, {name: b}]\nproxy-groups: [{name: 主, type: select, proxies: [a, b]}, {name: 影视, type: select, proxies: [b, 主]}]\nrules: ['DOMAIN,x.com,影视', 'MATCH,主']",
        )
        .unwrap();
        let plan = RoutingPlan {
            main: "主".into(),
            regions: vec![("R".into(), vec!["a".into()])],
            groups: vec![("A".into(), "DIRECT".into()), ("O".into(), "b".into())],
            open: vec!["影视".into()],
            nodes: vec!["a".into(), "b".into()],
            rules: vec!["GEOSITE,GITHUB,A".into()],
            fallback: Some("O".into()),
            test_url: "https://t".into(),
        };
        apply(&mut m, &plan);
        let members = |name: &str| -> Vec<String> {
            let g = m["proxy-groups"].as_sequence().unwrap().iter().find(|g| g["name"].as_str() == Some(name)).unwrap();
            g["proxies"].as_sequence().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(members("影视"), ["b", "主", "DIRECT", "REJECT", "R", "a"]);
        assert_eq!(members("A"), ["DIRECT", "主", "REJECT", "R"]);
        assert_eq!(members("O"), ["主", "DIRECT", "REJECT", "R"], "节点由 include-all 加入");
        assert_eq!(members("主"), ["a", "b"]);
        let rules: Vec<&str> = m["rules"].as_sequence().unwrap().iter().filter_map(Value::as_str).collect();
        assert_eq!(rules, ["GEOSITE,GITHUB,A", "DOMAIN,x.com,影视", "MATCH,O"]);
    }
}
