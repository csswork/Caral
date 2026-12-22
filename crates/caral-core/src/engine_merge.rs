//! 同时使用多个订阅。第一个是主订阅，提供规则、分组和 DNS；其余订阅只贡献节点，并入主订阅的分组。
//!
//! 不合并规则：每份规则都以兜底规则（MATCH）结尾，排在后面的永远轮不到；各家的分组名也不通用。
//! 合并只在读取时进行，各订阅保存的内容不变，可以各自更新、随时拆开。

use std::collections::{HashMap, HashSet};

use caral_profile::{Profile, custom, validate::BUILTIN};
use serde_yaml_ng::{Mapping, Value};

use super::{Engine, Inner, smart::is_info_entry};
use crate::error::{CoreError, Result};
use crate::region::region_of;

/// 分组里至少有这个比例（百分比）的主订阅节点时，视为「全部节点」分组。
const COVER_PERCENT: usize = 80;

fn name_of(v: &Value) -> Option<&str> {
    v["name"].as_str()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_sequence).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// 占用一个不重复的名称；冲突时加上订阅名，如「香港 01 [备用]」。
fn claim(taken: &mut HashSet<String>, name: &str, sub: &str) -> String {
    let mut out = name.to_owned();
    let mut n = 2;
    if taken.contains(&out) {
        out = format!("{name} [{sub}]");
    }
    while taken.contains(&out) {
        out = format!("{name} [{sub}] {n}");
        n += 1;
    }
    taken.insert(out.clone());
    out
}

/// 把 `extras`（订阅名, 内容）的节点并入 `base`。
pub(super) fn merge(mut base: Profile, extras: Vec<(String, Profile)>) -> Profile {
    let own: HashSet<String> = base.seq("proxies").iter().filter_map(name_of).filter(|n| !is_info_entry(n)).map(str::to_owned).collect();
    let own_providers: HashSet<String> = provider_names(&base);
    let mut taken: HashSet<String> = BUILTIN.iter().map(|s| (*s).to_owned()).collect();
    taken.extend(base.seq("proxies").iter().chain(base.seq("proxy-groups")).filter_map(name_of).map(str::to_owned));
    let mut taken_providers = own_providers.clone();

    let mut nodes: Vec<Value> = Vec::new();
    let mut providers = Mapping::new();
    for (sub, p) in &extras {
        // 同一份订阅里重名的只留第一个：内核不接受重名
        let mut seen = HashSet::new();
        let picked: Vec<&Value> = p.seq("proxies").iter().filter(|v| name_of(v).is_some_and(|n| !is_info_entry(n) && seen.insert(n))).collect();
        let renamed: HashMap<&str, String> = picked.iter().filter_map(|v| name_of(v)).map(|n| (n, claim(&mut taken, n, sub))).collect();
        for v in picked {
            let Value::Mapping(mut m) = v.clone() else { continue };
            let Some(new) = name_of(v).and_then(|n| renamed.get(n)) else { continue };
            m.insert("name".into(), new.as_str().into());
            if !remap_dialer(&mut m, &renamed) {
                continue;
            }
            nodes.push(Value::Mapping(m));
        }
        for (k, v) in p.doc.get("proxy-providers").and_then(Value::as_mapping).into_iter().flatten() {
            let (Some(k), Value::Mapping(mut m)) = (k.as_str(), v.clone()) else { continue };
            m.remove("proxy"); // 指定下载用的分组，那个分组没有并进来
            if let Some(Value::Mapping(o)) = m.get_mut("override")
                && !remap_dialer(o, &renamed)
            {
                continue;
            }
            providers.insert(claim(&mut taken_providers, k, sub).into(), Value::Mapping(m));
        }
    }

    let main = custom::main_group(&base);
    let node_names: Vec<String> = nodes.iter().filter_map(name_of).map(str::to_owned).collect();
    let provider_keys: Vec<String> = providers.keys().filter_map(Value::as_str).map(str::to_owned).collect();
    if let Some(Value::Sequence(groups)) = base.doc.get_mut("proxy-groups") {
        for g in groups.iter_mut().filter_map(Value::as_mapping_mut) {
            let is_main = g.get("name").and_then(Value::as_str) == main.as_deref();
            join_group(g, is_main, &own, &own_providers, &node_names, &provider_keys);
        }
    }
    extend_seq(&mut base.doc, "proxies", nodes);
    if !providers.is_empty() {
        match base.doc.get_mut("proxy-providers") {
            Some(Value::Mapping(m)) => m.extend(providers),
            _ => {
                base.doc.insert("proxy-providers".into(), Value::Mapping(providers));
            }
        }
    }
    base
}

fn provider_names(p: &Profile) -> HashSet<String> {
    p.doc.get("proxy-providers").and_then(Value::as_mapping).into_iter().flatten().filter_map(|(k, _)| k.as_str()).map(str::to_owned).collect()
}

/// 前置代理（dialer-proxy）改成合并后的名称；指向没有并进来的分组时返回 false，这个节点不能用。
fn remap_dialer(m: &mut Mapping, renamed: &HashMap<&str, String>) -> bool {
    let Some(d) = m.get("dialer-proxy").and_then(Value::as_str).filter(|d| !d.is_empty() && *d != "DIRECT") else { return true };
    let Some(new) = renamed.get(d) else { return false };
    m.insert("dialer-proxy".into(), new.as_str().into());
    true
}

fn extend_seq(m: &mut Mapping, key: &str, items: Vec<Value>) {
    if items.is_empty() {
        return;
    }
    match m.get_mut(key) {
        Some(Value::Sequence(s)) => s.extend(items),
        _ => {
            m.insert(key.into(), Value::Sequence(items));
        }
    }
}

/// 决定一个分组要加入哪些新节点：
/// - 主分组和「全部节点」分组（如自动选择）：全部加入
/// - 地区分组（名称和现有节点都是同一个地区）：只加入这个地区的节点
/// - 其余（如流媒体解锁专用、只引用其他分组的）：保持订阅原样
fn join_group(g: &mut Mapping, is_main: bool, own: &HashSet<String>, own_providers: &HashSet<String>, nodes: &[String], providers: &[String]) {
    if g.get("type").and_then(Value::as_str) == Some("relay") {
        return; // 链式代理，成员顺序就是线路
    }
    let on = |k: &str| g.get(k).and_then(Value::as_bool).unwrap_or(false);
    // 内核会自动把这些来源的全部节点放进来，不用再加
    let auto_nodes = on("include-all") || on("include-all-proxies");
    let auto_providers = on("include-all") || on("include-all-providers");
    let filtered = g.get("filter").is_some_and(|f| f.as_str().is_none_or(|s| !s.is_empty()));

    let members: Vec<String> = strings(g.get("proxies")).into_iter().filter(|m| own.contains(m)).collect();
    let uses: HashSet<String> = strings(g.get("use")).into_iter().collect();
    let uses_all = !own_providers.is_empty() && own_providers.iter().all(|p| uses.contains(p));
    let covers = !own.is_empty() && members.len() * 100 >= own.len() * COVER_PERCENT;

    let region = g.get("name").and_then(Value::as_str).and_then(region_of);
    let regional = region.is_some() && members.iter().all(|m| region_of(m) == region) && (!members.is_empty() || (uses_all && filtered));

    let all = is_main || (!regional && (covers || (uses_all && !filtered)));
    let new_nodes: Vec<Value> = match (auto_nodes, all, regional) {
        (true, ..) => vec![],
        (_, true, _) => nodes.iter().map(|n| n.as_str().into()).collect(),
        (_, _, true) => nodes.iter().filter(|n| region_of(n) == region).map(|n| n.as_str().into()).collect(),
        _ => vec![],
    };
    // 节点集里有哪些节点要下载后才知道：地区分组只有自带筛选条件时才能引用
    let new_uses: Vec<Value> = if !auto_providers && (all || (uses_all && filtered)) { providers.iter().map(|p| p.as_str().into()).collect() } else { vec![] };
    extend_seq(g, "proxies", new_nodes);
    extend_seq(g, "use", new_uses);
}

impl Engine {
    /// 正在使用的订阅内容：主订阅，并入其他一起使用的订阅的节点。
    /// 附加订阅的文件损坏时跳过它，不影响其余订阅。
    pub(super) fn active_profile(g: &Inner) -> Result<Profile> {
        let ids = g.store.active_ids();
        let (main, extras) = ids.split_first().ok_or(CoreError::NoProfile)?;
        let base = g.store.load(main)?;
        if extras.is_empty() {
            return Ok(base);
        }
        let extras = extras
            .iter()
            .filter_map(|id| match g.store.load(id) {
                Ok(p) => Some((g.store.get(id)?.name.clone(), p)),
                Err(e) => {
                    crate::applog::log(format!("跳过无法读取的附加订阅：{e}"));
                    None
                }
            })
            .collect();
        Ok(merge(base, extras))
    }

    /// 切换为只使用这一个订阅。
    pub fn use_profile(&self, id: &str) -> Result<()> {
        self.set_active_profiles(&[id.to_owned()])
    }

    /// 设置一起使用的订阅，第一个是主订阅（提供规则和分组）。已连接时立即生效；没能应用到内核时恢复原来的订阅。
    pub fn set_active_profiles(&self, ids: &[String]) -> Result<()> {
        let mut g = self.lock();
        let prev = g.store.active_ids();
        let old_settings = g.settings.clone();
        g.store.set_active(ids)?;
        let now = g.store.active_ids();
        if prev != now {
            if prev.first() != now.first() {
                // 不同订阅的分组名不通用：各主订阅分别记住自己的选择
                Self::switch_selections(&mut g.settings, prev.first().map(String::as_str), now.first().map(String::as_str));
            }
            Self::prune_selections(&mut g);
            Self::save_settings(&g)?;
        }
        let reconnect = match Self::reload_if_running(&mut g) {
            Ok(r) => r,
            Err(e) => {
                if !prev.is_empty() {
                    g.store.set_active(&prev)?;
                    g.settings = old_settings;
                    Self::save_settings(&g)?;
                }
                return Err(e);
            }
        };
        drop(g);
        if reconnect {
            self.connect()?;
        }
        Ok(())
    }

    /// 停用附加订阅后，去掉指向已不存在的节点的选择，这些分组回到默认节点。
    /// 有节点集时节点名要下载后才知道，不清理。
    fn prune_selections(g: &mut Inner) {
        let Ok(p) = Self::active_profile(g) else { return };
        if !provider_names(&p).is_empty() {
            return;
        }
        let known: HashSet<&str> = BUILTIN.iter().copied().chain(p.seq("proxies").iter().chain(p.seq("proxy-groups")).filter_map(name_of)).collect();
        g.settings.selections.retain(|_, node| known.contains(node.as_str()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Incoming;
    use caral_profile::parse;
    use caral_profile::validate::validate;

    const BASE: &str = "
proxies:
  - {name: 香港 01, type: ss, server: a, port: 1, cipher: aes-128-gcm, password: p}
  - {name: 日本 01, type: ss, server: a, port: 2, cipher: aes-128-gcm, password: p}
  - {name: 剩余流量：10G, type: ss, server: a, port: 3, cipher: aes-128-gcm, password: p}
proxy-groups:
  - {name: 选择, type: select, proxies: [自动, 香港, DIRECT]}
  - {name: 自动, type: url-test, proxies: [香港 01, 日本 01]}
  - {name: 香港, type: select, proxies: [香港 01]}
  - {name: Netflix, type: select, proxies: [日本 01]}
  - {name: 全部, type: select, include-all: true}
rules: ['MATCH,选择']
";
    const EXTRA: &str = "
proxies:
  - {name: 香港 01, type: ss, server: b, port: 1, cipher: aes-128-gcm, password: p}
  - {name: 美国 01, type: ss, server: b, port: 2, cipher: aes-128-gcm, password: p, dialer-proxy: 香港 01}
  - {name: 链式, type: ss, server: b, port: 3, cipher: aes-128-gcm, password: p, dialer-proxy: 别家分组}
  - {name: 美国 01, type: ss, server: c, port: 9, cipher: aes-128-gcm, password: p}
  - {name: 套餐到期：2030, type: ss, server: b, port: 4, cipher: aes-128-gcm, password: p}
proxy-groups: [{name: 别家分组, type: select, proxies: [香港 01]}]
rules: ['DOMAIN,x.com,别家分组', 'MATCH,别家分组']
";

    fn members(p: &Profile, group: &str) -> Vec<String> {
        strings(p.seq("proxy-groups").iter().find(|g| name_of(g) == Some(group)).unwrap().get("proxies"))
    }

    #[test]
    fn extra_nodes_join_matching_groups_only() {
        let p = merge(parse(BASE.as_bytes()).unwrap(), vec![("备用".into(), parse(EXTRA.as_bytes()).unwrap())]);
        assert!(validate(&p).is_empty(), "{:?}", validate(&p));
        let (hk, us) = ("香港 01 [备用]", "美国 01");
        assert_eq!(members(&p, "选择"), ["自动", "香港", "DIRECT", hk, us]);
        assert_eq!(members(&p, "自动"), ["香港 01", "日本 01", hk, us]);
        assert_eq!(members(&p, "香港"), ["香港 01", hk]);
        assert_eq!(members(&p, "Netflix"), ["日本 01"]);
        assert!(members(&p, "全部").is_empty());
        assert_eq!(p.seq("rules").len(), 1, "规则只用主订阅的");
        let node = p.seq("proxies").iter().find(|v| name_of(v) == Some(us)).unwrap();
        assert_eq!(node["dialer-proxy"], hk, "前置代理跟着改名");
        assert!(!p.seq("proxies").iter().any(|v| matches!(name_of(v), Some("链式" | "套餐到期：2030"))));
    }

    #[test]
    fn providers_are_merged_without_clashing() {
        let base = "
proxy-providers: {p: {type: http, url: 'https://a'}}
proxy-groups:
  - {name: 选择, type: select, use: [p]}
  - {name: 香港, type: url-test, use: [p], filter: 香港}
rules: ['MATCH,选择']
";
        let extra = "proxy-providers: {p: {type: http, url: 'https://b', proxy: 别家}}\nproxy-groups: [{name: G, type: select, use: [p]}]\n";
        let p = merge(parse(base.as_bytes()).unwrap(), vec![("B".into(), parse(extra.as_bytes()).unwrap())]);
        assert!(validate(&p).is_empty());
        assert_eq!(p.doc["proxy-providers"]["p [B]"]["url"], "https://b");
        assert!(p.doc["proxy-providers"]["p [B]"].get("proxy").is_none());
        for g in p.seq("proxy-groups") {
            assert_eq!(strings(g.get("use")), ["p", "p [B]"]);
        }
    }

    #[test]
    fn active_set_switches_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        let (a, b) = {
            let mut g = e.lock();
            let mut add = |body: &str, name: &str| g.store.add(body.as_bytes(), Incoming { name: name.into(), ..Default::default() }).unwrap().id;
            (add(BASE, "主力"), add(EXTRA, "备用"))
        };
        let active = || e.status().active_profiles;
        assert_eq!(active(), [a.clone()]);
        e.set_active_profiles(&[a.clone(), b.clone(), b.clone()]).unwrap();
        assert_eq!(active(), [a.clone(), b.clone()]);
        e.select("选择", "美国 01").unwrap();
        e.select("香港", "香港 01").unwrap();
        // 停用附加订阅：指向它的选择清掉，其余保留
        e.use_profile(&a).unwrap();
        let sel = e.settings().selections;
        assert!(!sel.contains_key("选择"));
        assert_eq!(sel["香港"], "香港 01");
        // 删除主订阅：附加订阅接替
        e.set_active_profiles(&[a.clone(), b.clone()]).unwrap();
        e.remove_subscription(&a).unwrap();
        assert_eq!(active(), [b.clone()]);
        assert!(e.set_active_profiles(&[]).is_err());
        assert!(e.set_active_profiles(&["missing".into()]).is_err());
        assert_eq!(active(), [b]);
    }
}
