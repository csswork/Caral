//! 按应用分流：每个应用走哪条线路。
//!
//! 应用有几种来源：订阅自带的用途分组（「🎥 Netflix」）、分类库里的应用与类别、用户用域名自己建的、本机程序。
//! 用户的设置单独保存，优先于订阅规则，更新或更换订阅后仍然有效。
//!
//! 规则顺序：手写规则 → 单独指定的域名 → 整个程序 → 自己建的应用 → 应用（范围小的在前）→ 类别 → 订阅规则 → 其他所有流量。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use caral_profile::custom::{self, CustomKind, CustomRule, RuleIssue, Target};
use caral_profile::routing::RoutingPlan;
use caral_profile::{Profile, rule};
use serde::{Deserialize, Serialize};

use super::{Engine, Inner, Settings, smart};
use crate::appcatalog as catalog;
use crate::controller::Controller;
use crate::error::{CoreError, Result};
use crate::geosite::GeoIndex;
use crate::paths::random_hex;
use crate::region::{OTHER, Regions};

const APP_GROUP: &str = "__caral_app_";
const REGION_GROUP: &str = "__caral_region_";
const OTHER_GROUP: &str = "__caral_app_other";
/// 出现次数太少的应用不列入「新发现」
const MIN_SEEN: u32 = 3;
/// 多久没再出现就不再列出（秒）
const STALE: i64 = 14 * 86_400;

/// 去向。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "to", content = "value", rename_all = "kebab-case")]
pub enum Route {
    /// 跟随主线路
    Main,
    /// 某个地区里自动选最快的
    Region(String),
    /// 固定一个节点
    Node(String),
    Direct,
    Reject,
    /// 订阅里的其他分组（如「自动选择」）；只来自订阅的默认设置
    Group(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppEntry {
    /// `sub:分组名`、`geo:分类代码`、`custom:编号`、`prog:程序名`
    pub id: String,
    pub route: Route,
    /// 该应用的程序发起的所有连接都算
    #[serde(default)]
    pub whole: bool,
    /// 自己建的应用：名称与域名、网段
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub entries: Vec<String>,
}

/// 单独指定去向的域名（含子域名）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainRoute {
    pub domain: String,
    pub route: Route,
    /// 从哪个应用里指定的；空表示未识别的域名
    #[serde(default)]
    pub app: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Routing {
    pub apps: Vec<AppEntry>,
    pub domains: Vec<DomainRoute>,
    /// 其他所有流量；None = 按订阅
    pub other: Option<Route>,
    /// 用户选择保持现状、不再列入「新发现」的应用
    pub dismissed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingApp {
    pub id: String,
    pub name: String,
    pub category: bool,
    /// 包含的域名条数；0 = 不清楚
    pub size: u32,
    pub from_subscription: bool,
    /// 用户设置过
    pub configured: bool,
    pub route: Route,
    /// 用户改过的订阅应用：订阅原来的去向
    pub default_route: Option<Route>,
    pub today: u32,
    pub last_seen: Option<i64>,
    pub exceptions: u32,
    pub whole: bool,
    /// 可以按整个程序识别时的程序名
    pub program: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenDomain {
    pub domain: String,
    pub count: u32,
    pub route: Option<Route>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownSource {
    /// 程序名；空 = 不清楚
    pub program: String,
    pub domains: Vec<SeenDomain>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutingView {
    pub apps: Vec<RoutingApp>,
    pub discovered: Vec<RoutingApp>,
    pub unknown: Vec<UnknownSource>,
    pub unknown_today: u32,
    /// 单独指定过、但不属于列表里任何应用的域名
    pub domains: Vec<SeenDomain>,
    pub other: Route,
    pub other_changed: bool,
    pub main_group: String,
    /// 可选的地区
    pub regions: Vec<RegionChoice>,
    /// 可选的节点（名称, 地区代码）
    pub nodes: Vec<(String, String)>,
}

/// 一个可选的地区，以及自动选中的节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionChoice {
    pub code: String,
    pub nodes: u32,
    /// 正在用的节点；没有应用使用这个地区、或还没测完时为 None
    pub current: Option<String>,
    /// 这个地区的节点全都连不上
    pub down: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogItem {
    pub id: String,
    pub name: String,
    pub category: bool,
    pub size: u32,
    pub configured: bool,
}

/// 订阅里的用途分组：被规则引用、又不在主分组里面的手动分组。
struct Purpose {
    group: String,
    /// 去掉前面的图标
    name: String,
    code: Option<&'static str>,
    /// 兜底规则指向它
    fallback: bool,
    /// 只有一种结果（如只含直连），不需要用户选择
    fixed: bool,
    first: String,
}

/// 订阅的分组结构。
struct Layout {
    main: String,
    purposes: Vec<Purpose>,
    /// 兜底规则的目标
    fallback: String,
    /// 分组 → 成员
    members: HashMap<String, Vec<String>>,
    nodes: Vec<String>,
    has_providers: bool,
}

impl Layout {
    fn read(p: &Profile) -> Option<Self> {
        let main = custom::main_group(p)?;
        let text = |v: &serde_yaml_ng::Value| v.as_str().map(str::to_owned);
        let mut members = HashMap::new();
        for g in p.seq("proxy-groups") {
            if let Some(n) = text(&g["name"]) {
                members.insert(n, g["proxies"].as_sequence().into_iter().flatten().filter_map(text).collect::<Vec<_>>());
            }
        }
        let nodes: Vec<String> = p.seq("proxies").iter().filter_map(|v| text(&v["name"])).filter(|n| !smart::is_info_entry(n)).collect();
        // 主分组里能选到的分组属于「线路」，不是用途
        let mut lines: HashSet<&str> = HashSet::from([main.as_str()]);
        let mut todo = vec![main.as_str()];
        while let Some(g) = todo.pop() {
            for m in members.get(g).into_iter().flatten().filter(|m| members.contains_key(*m)) {
                if lines.insert(m) {
                    todo.push(m);
                }
            }
        }
        let mut used: HashSet<&str> = HashSet::new();
        let mut fallback = "DIRECT".to_owned();
        for r in p.seq("rules").iter().filter_map(|r| r.as_str()).filter_map(rule::parse) {
            used.insert(r.target);
            if r.kind.eq_ignore_ascii_case("MATCH") {
                fallback = r.target.to_owned();
                break; // 后面的规则轮不到
            }
        }
        let mut out = Self { main: main.clone(), purposes: vec![], fallback, members: HashMap::new(), nodes, has_providers: false };
        out.has_providers = p.doc.get("proxy-providers").and_then(|v| v.as_mapping()).is_some_and(|m| !m.is_empty());
        let mut purposes = Vec::new();
        for g in p.seq("proxy-groups").iter().filter(|g| g["type"].as_str() == Some("select")) {
            let Some(group) = text(&g["name"]).filter(|n| used.contains(n.as_str()) && !lines.contains(n.as_str())) else { continue };
            let name = group.trim_start_matches(|c: char| !c.is_alphanumeric()).trim().to_owned();
            let name = if name.is_empty() { group.clone() } else { name };
            let first = members[&group].first().cloned().unwrap_or_default();
            purposes.push(Purpose { code: catalog::code_by_name(&name), fallback: out.fallback == group, fixed: false, name, group, first });
        }
        out.members = members;
        for p in &mut purposes {
            let dynamic = g_has_nodes(p.group.as_str(), &out, &out.members);
            let kinds: Vec<Route> = out.members[&p.group].iter().map(|m| out.route_of(m)).collect();
            p.fixed = !dynamic && kinds.iter().all(|k| *k == Route::Direct) || (kinds.len() == 1 && kinds[0] == Route::Reject);
        }
        out.purposes = purposes;
        Some(out)
    }

    /// 分组成员对应的去向。
    fn route_of(&self, member: &str) -> Route {
        match member {
            "" => Route::Group(String::new()), // 只有节点集，下载前不知道有什么
            m if m == self.main => Route::Main,
            "DIRECT" | "PASS" | "COMPATIBLE" => Route::Direct,
            m if m.starts_with("REJECT") => Route::Reject,
            m => match self.members.get(m) {
                Some(inner) if !inner.is_empty() && inner.iter().all(|x| x == "DIRECT") => Route::Direct,
                Some(inner) if inner.first().is_some_and(|x| x.starts_with("REJECT")) => Route::Reject,
                Some(_) => Route::Group(m.to_owned()),
                None => Route::Node(m.to_owned()),
            },
        }
    }

    fn purpose(&self, group: &str) -> Option<&Purpose> {
        self.purposes.iter().find(|p| p.group == group)
    }

    fn regions(&self, r: &Regions) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for n in &self.nodes {
            let code = r.code(n);
            if code != OTHER {
                out.entry(code).or_default().push(n.clone());
            }
        }
        out
    }

    /// 去向 → 分组成员。地区或节点已经不存在时退回主线路。
    fn member(&self, route: &Route, regions: &BTreeMap<String, Vec<String>>) -> String {
        match route {
            Route::Direct => "DIRECT".into(),
            Route::Reject => "REJECT".into(),
            Route::Region(c) if regions.contains_key(c) => format!("{REGION_GROUP}{c}"),
            Route::Node(n) if self.has_providers || self.nodes.contains(n) => n.clone(),
            Route::Group(g) if self.members.contains_key(g) => g.clone(),
            _ => self.main.clone(),
        }
    }

    /// 一个设置在当前订阅下实际对应什么。订阅里没有这个分组时，能认出是哪个应用的改按分类库识别。
    fn resolve<'a>(&self, e: &'a AppEntry) -> Option<Kind<'a>> {
        let (kind, rest) = e.id.split_once(':')?;
        match kind {
            "sub" => match self.purpose(rest) {
                Some(p) => Some(Kind::Sub(rest, p.code)),
                None => catalog::code_by_name(rest.trim_start_matches(|c: char| !c.is_alphanumeric()).trim()).map(Kind::Geo),
            },
            "geo" => Some(Kind::Geo(rest)),
            "custom" => Some(Kind::Custom),
            "prog" => Some(Kind::Program(rest)),
            _ => None,
        }
    }
}

fn g_has_nodes(group: &str, l: &Layout, members: &HashMap<String, Vec<String>>) -> bool {
    l.has_providers || members.get(group).is_some_and(Vec::is_empty)
}

enum Kind<'a> {
    Sub(&'a str, Option<&'static str>),
    Geo(&'a str),
    Custom,
    Program(&'a str),
}

impl AppEntry {
    /// 运行配置里对应的分组。
    fn group(&self, k: &Kind) -> String {
        match k {
            Kind::Sub(g, _) => (*g).to_owned(),
            _ => format!("{APP_GROUP}{}", self.id.replace(',', "_")),
        }
    }
}

fn programs(e: &AppEntry, k: &Kind) -> Vec<String> {
    match k {
        Kind::Program(p) => vec![(*p).to_owned()],
        Kind::Sub(_, Some(c)) | Kind::Geo(c) if e.whole => catalog::known(c).into_iter().flat_map(|k| k.programs()).map(str::to_owned).collect(),
        _ => vec![],
    }
}

/// 是网段（或单个 IP）还是域名。
fn matcher(entry: &str, target: &str) -> String {
    match custom::normalize(CustomKind::IpCidr, entry) {
        Ok(n) if n.contains(':') => format!("IP-CIDR6,{n},{target},no-resolve"),
        Ok(n) => format!("IP-CIDR,{n},{target},no-resolve"),
        Err(_) => format!("DOMAIN-SUFFIX,{entry},{target}"),
    }
}

fn normalize_entry(raw: &str) -> Result<String> {
    custom::normalize(CustomKind::IpCidr, raw).or_else(|_| custom::normalize(CustomKind::DomainSuffix, raw)).map_err(CoreError::InvalidRule)
}

fn region_codes(r: &Routing) -> impl Iterator<Item = &str> {
    let routes = r.apps.iter().map(|e| &e.route).chain(r.domains.iter().map(|d| &d.route)).chain(&r.other);
    routes.filter_map(|r| if let Route::Region(c) = r { Some(c.as_str()) } else { None })
}

/// 是否有应用选了「某个地区自动」。
pub(super) fn uses_region(s: &Settings) -> bool {
    region_codes(&s.routing).next().is_some()
}

/// 是不是地区自动选择用的隐藏分组。
pub(super) fn is_region_group(name: &str) -> bool {
    name.starts_with(REGION_GROUP)
}

/// 把设置变成要写进配置的内容。
fn plan(s: &Settings, l: &Layout, regions: &Regions, geo: Option<&GeoIndex>) -> Option<RoutingPlan> {
    let r = &s.routing;
    if r.apps.is_empty() && r.domains.is_empty() && r.other.is_none() {
        return None;
    }
    let regions = l.regions(regions);
    let mut out = RoutingPlan {
        main: l.main.clone(),
        regions: regions.iter().map(|(c, n)| (format!("{REGION_GROUP}{c}"), n.clone())).collect(),
        nodes: l.nodes.clone(),
        ..Default::default()
    };
    for d in &r.domains {
        out.rules.push(format!("DOMAIN-SUFFIX,{},{}", d.domain, l.member(&d.route, &regions)));
    }
    // （顺序, 规则）：程序、自己建的、应用（范围小的在前）、类别
    let mut rules: Vec<((u8, u32), String)> = Vec::new();
    let mut seen = HashSet::new();
    for e in &r.apps {
        let Some(k) = l.resolve(e) else { continue };
        let group = e.group(&k);
        if !seen.insert(group.clone()) {
            continue;
        }
        match &k {
            Kind::Sub(g, _) => out.open.push((*g).to_owned()),
            _ => out.groups.push((group.clone(), l.member(&e.route, &regions))),
        }
        rules.extend(programs(e, &k).into_iter().map(|p| ((0, 0), format!("PROCESS-NAME,{p},{group}"))));
        rules.extend(e.entries.iter().map(|x| ((1, 0), matcher(x, &group))));
        // 分类库里没有的代码会让整份配置加载失败
        if let Kind::Sub(_, Some(c)) | Kind::Geo(c) = k
            && let Some(code) = geo.and_then(|g| g.get(c))
        {
            let order = (if catalog::is_category(c) { 3 } else { 2 }, code.size);
            rules.push((order, format!("GEOSITE,{c},{group}")));
            rules.extend(catalog::networks(c).iter().map(|n| (order, matcher(n, &group))));
        }
    }
    rules.sort_by_key(|(o, _)| *o); // 稳定排序
    out.rules.extend(rules.into_iter().map(|(_, r)| r));
    if let Some(route) = &r.other {
        if l.purpose(&l.fallback).is_some() {
            if !out.open.contains(&l.fallback) {
                out.open.push(l.fallback.clone());
            }
        } else {
            out.groups.push((OTHER_GROUP.into(), l.member(route, &regions)));
            out.fallback = Some(OTHER_GROUP.into());
        }
    }
    Some(out)
}

impl Engine {
    /// 分类库索引，首次使用时载入。
    pub(super) fn geo_index(g: &Inner) -> Option<Arc<GeoIndex>> {
        let mut slot = g.geo.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            crate::mihomo::ensure_geo(&g.paths.run(), g.resources.as_deref());
            *slot = GeoIndex::load(&g.paths.run().join("geosite.dat")).map(Arc::new);
        }
        slot.clone()
    }

    pub(super) fn routing_plan(g: &Inner, p: &Profile) -> Option<RoutingPlan> {
        if g.settings.routing == Routing::default() {
            return None;
        }
        let regions = g.auto.regions(g.store.current_id().unwrap_or_default());
        plan(&g.settings, &Layout::read(p)?, &regions, Self::geo_index(g).as_deref())
    }

    /// 界面上不在「线路」页展示的分组：用途分组。
    pub(super) fn purpose_groups(p: &Profile) -> HashSet<String> {
        Layout::read(p).map(|l| l.purposes.into_iter().map(|p| p.group).collect()).unwrap_or_default()
    }

    /// 各设置应当选中的分组成员：（分组, 成员）。
    fn routing_choices(g: &Inner, l: &Layout) -> Vec<(String, String)> {
        let regions = l.regions(&g.auto.regions(g.store.current_id().unwrap_or_default()));
        let r = &g.settings.routing;
        let mut out: Vec<(String, String)> = Vec::new();
        for e in &r.apps {
            if let Some(k) = l.resolve(e) {
                out.push((e.group(&k), l.member(&e.route, &regions)));
            }
        }
        if let Some(route) = &r.other {
            let group = if l.purpose(&l.fallback).is_some() { l.fallback.clone() } else { OTHER_GROUP.into() };
            out.push((group, l.member(route, &regions)));
        }
        out
    }

    /// 内核启动或重载后，把各应用的分组指到用户设置的去向。
    pub(super) fn apply_routing(g: &Inner, ctl: &Controller) {
        if g.settings.routing == Routing::default() {
            return;
        }
        let Some(l) = Self::active_profile(g).ok().and_then(|p| Layout::read(&p)) else { return };
        for (group, member) in Self::routing_choices(g, &l) {
            let _ = ctl.select(&group, &member);
        }
    }

    /// 有应用正在使用的地区分组，由后台自动挑选节点。
    pub(super) fn routed_regions(g: &Inner, p: &Profile) -> HashSet<String> {
        if !uses_region(&g.settings) {
            return HashSet::new();
        }
        let Some(l) = Layout::read(p) else { return HashSet::new() };
        let regions = l.regions(&g.auto.regions(g.store.current_id().unwrap_or_default()));
        region_codes(&g.settings.routing).filter(|c| regions.contains_key(*c)).map(|c| format!("{REGION_GROUP}{c}")).collect()
    }

    /// 由用户设置去向的订阅分组 → 选中的成员。自动选路不改动它们。
    pub(super) fn routed_groups(g: &Inner, p: &Profile) -> Vec<(String, String)> {
        if g.settings.routing == Routing::default() {
            return vec![];
        }
        let Some(l) = Layout::read(p) else { return vec![] };
        Self::routing_choices(g, &l).into_iter().filter(|(n, _)| l.members.contains_key(n)).collect()
    }

    pub fn routing(&self, lang: &str) -> Result<RoutingView> {
        let zh = lang.starts_with("zh");
        let g = self.lock();
        let l = Layout::read(&Self::active_profile(&g)?).ok_or(CoreError::SmartNoNodes)?;
        let geo = Self::geo_index(&g);
        let regions = g.auto.regions(g.store.current_id().unwrap_or_default());
        let by_region = l.regions(&regions);
        let r = g.settings.routing.clone();
        let selections = g.settings.selections.clone();
        let picked = g.auto.region_nodes();
        drop(g);
        let (seen, usage) = {
            let c = self.conns.lock().unwrap_or_else(|e| e.into_inner());
            (c.fallback_domains(usize::MAX), c.usage_today())
        };
        let exceptions = |id: &str| r.domains.iter().filter(|d| d.app == id).count() as u32;
        let default_of = |p: &Purpose| l.route_of(selections.get(&p.group).unwrap_or(&p.first));
        let used = |group: &str| usage.get(group).copied().unwrap_or(0);

        // 没有命中规则的域名，按应用归拢
        struct Seen {
            total: u32,
            today: u32,
            last: i64,
        }
        let mut owners: BTreeMap<&str, Seen> = BTreeMap::new();
        let mut unknown: BTreeMap<String, Vec<SeenDomain>> = BTreeMap::new();
        let mut unknown_today = 0;
        // 类别里的域名已经有去向了，记录要等下次访问才会移走
        let categories: Vec<&str> = r.apps.iter().filter_map(|e| e.id.strip_prefix("geo:")).filter(|c| catalog::is_category(c)).collect();
        let programs: HashSet<&str> = r.apps.iter().filter_map(|e| e.id.strip_prefix("prog:")).collect();
        for d in &seen {
            if r.domains.iter().any(|x| d.domain == x.domain || d.domain.ends_with(&format!(".{}", x.domain))) {
                continue;
            }
            match geo.as_ref().and_then(|g| catalog::owner(g, &d.domain)) {
                Some(code) => {
                    let covered = !categories.is_empty() && geo.as_ref().is_some_and(|g| g.lookup(&d.domain).iter().any(|c| categories.contains(&c.name.as_str())));
                    if covered {
                        continue;
                    }
                    let s = owners.entry(code).or_insert(Seen { total: 0, today: 0, last: 0 });
                    s.total += d.count;
                    s.today += d.used_today();
                    s.last = s.last.max(d.last_seen);
                }
                None if programs.contains(d.process.as_str()) => {}
                None => {
                    unknown_today += d.used_today();
                    unknown.entry(d.process.clone()).or_default().push(SeenDomain { domain: d.domain.clone(), count: d.count, route: None });
                }
            }
        }

        let program_of = |code: Option<&str>| {
            let k = catalog::known(code?)?;
            // 安卓、iOS 上内核认不出是哪个程序发起的连接
            k.programs().next().filter(|_| !cfg!(any(target_os = "android", target_os = "ios"))).map(str::to_owned)
        };
        let size_of = |code: Option<&str>| code.and_then(|c| geo.as_ref()?.get(c)).map_or(0, |c| c.size);
        let mut apps: Vec<RoutingApp> = Vec::new();
        let mut covered: HashSet<String> = HashSet::new();
        for p in l.purposes.iter().filter(|p| !p.fixed && !p.fallback) {
            let id = format!("sub:{}", p.group);
            let entry = r.apps.iter().find(|e| e.id == id);
            let default = default_of(p);
            let s = p.code.and_then(|c| owners.get(c));
            covered.extend(p.code.map(str::to_owned));
            apps.push(RoutingApp {
                name: p.code.map_or_else(|| p.name.clone(), |c| catalog::display_name(c, zh)),
                category: false,
                size: size_of(p.code),
                from_subscription: true,
                configured: entry.is_some(),
                route: entry.map_or_else(|| default.clone(), |e| e.route.clone()),
                default_route: entry.filter(|e| e.route != default).map(|_| default),
                today: used(&p.group) + s.map_or(0, |s| s.today),
                last_seen: s.map(|s| s.last),
                exceptions: exceptions(&id),
                whole: entry.is_some_and(|e| e.whole),
                program: program_of(p.code),
                id,
            });
        }
        for e in &r.apps {
            let Some(k) = l.resolve(e) else { continue };
            let (code, name) = match &k {
                Kind::Sub(..) => continue,
                Kind::Geo(c) => (Some(*c), catalog::display_name(c, zh)),
                Kind::Custom => (None, e.name.clone()),
                Kind::Program(p) => (None, (*p).to_owned()),
            };
            covered.extend(code.map(str::to_owned));
            let s = code.and_then(|c| owners.get(c));
            apps.push(RoutingApp {
                name,
                category: code.is_some_and(catalog::is_category),
                size: if code.is_some() { size_of(code) } else { e.entries.len() as u32 },
                from_subscription: false,
                configured: true,
                route: e.route.clone(),
                default_route: None,
                today: used(&e.group(&k)) + s.map_or(0, |s| s.today),
                last_seen: s.map(|s| s.last),
                exceptions: exceptions(&e.id),
                whole: e.whole || matches!(k, Kind::Program(_)),
                program: program_of(code),
                id: e.id.clone(),
            });
        }

        let fallback = l.purpose(&l.fallback);
        let other = r.other.clone().unwrap_or_else(|| fallback.map_or_else(|| l.route_of(&l.fallback), default_of));
        let now = crate::store::now();
        let mut discovered: Vec<(u32, RoutingApp)> = owners
            .iter()
            .filter(|(c, s)| !covered.contains(**c) && s.total >= MIN_SEEN && now - s.last < STALE)
            .map(|(c, s)| (format!("geo:{c}"), c, s))
            .filter(|(id, ..)| !r.dismissed.contains(id))
            .map(|(id, c, s)| {
                let app = RoutingApp {
                    name: catalog::display_name(c, zh),
                    category: false,
                    size: size_of(Some(c)),
                    from_subscription: false,
                    configured: false,
                    route: other.clone(),
                    default_route: None,
                    today: s.today,
                    last_seen: Some(s.last),
                    exceptions: exceptions(&id),
                    whole: false,
                    program: program_of(Some(c)),
                    id,
                };
                (s.total, app)
            })
            .collect();
        discovered.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));

        let shown: HashSet<&str> = apps.iter().chain(discovered.iter().map(|(_, a)| a)).map(|a| a.id.as_str()).collect();
        let domains = r.domains.iter().filter(|d| !shown.contains(d.app.as_str())).map(|d| SeenDomain { domain: d.domain.clone(), count: 0, route: Some(d.route.clone()) }).collect();
        let mut unknown: Vec<UnknownSource> = unknown.into_iter().map(|(program, domains)| UnknownSource { program, domains }).collect();
        let total = |u: &UnknownSource| u.domains.iter().map(|d| u64::from(d.count)).sum::<u64>();
        unknown.sort_by_key(|u| std::cmp::Reverse(total(u)));
        Ok(RoutingView {
            unknown,
            unknown_today,
            domains,
            other,
            other_changed: r.other.is_some(),
            regions: by_region
                .iter()
                .map(|(c, n)| {
                    let state = picked.get(&format!("{REGION_GROUP}{c}"));
                    RegionChoice { code: c.clone(), nodes: n.len() as u32, current: state.cloned().flatten(), down: state == Some(&None) }
                })
                .collect(),
            nodes: l.nodes.iter().map(|n| (n.clone(), regions.code(n))).collect(),
            main_group: l.main,
            discovered: discovered.into_iter().map(|(_, a)| a).collect(),
            apps,
        })
    }

    /// 一个应用最近访问的域名（含单独指定过的），次数多的在前。
    pub fn routing_domains(&self, id: &str) -> Result<Vec<SeenDomain>> {
        let g = self.lock();
        let l = Layout::read(&Self::active_profile(&g)?).ok_or(CoreError::SmartNoNodes)?;
        let geo = Self::geo_index(&g);
        let r = g.settings.routing.clone();
        drop(g);
        let entry = r.apps.iter().find(|e| e.id == id).cloned().unwrap_or(AppEntry { id: id.to_owned(), route: Route::Main, whole: false, name: String::new(), entries: vec![] });
        let Some(kind) = l.resolve(&entry) else { return Ok(vec![]) };
        let group = entry.group(&kind);
        let code = match kind {
            Kind::Sub(_, c) => c,
            Kind::Geo(c) => Some(c),
            _ => None,
        };
        let mut counts: BTreeMap<String, u32> = BTreeMap::new();
        {
            let c = self.conns.lock().unwrap_or_else(|e| e.into_inner());
            for x in c.list().iter().filter(|x| x.chain.first() == Some(&group) && x.host.contains(|ch: char| ch.is_ascii_alphabetic()) && !x.host.contains(':')) {
                *counts.entry(x.host.to_lowercase()).or_default() += 1;
            }
            if let (Some(code), Some(geo)) = (code, &geo) {
                for d in c.fallback_domains(usize::MAX) {
                    let hit = if catalog::is_category(code) { geo.lookup(&d.domain).iter().any(|c| c.name == code) } else { catalog::owner(geo, &d.domain) == Some(code) };
                    if hit {
                        *counts.entry(d.domain).or_default() += d.count;
                    }
                }
            }
        }
        for d in r.domains.iter().filter(|d| d.app == id) {
            counts.entry(d.domain.clone()).or_default();
        }
        let mut out: Vec<SeenDomain> = counts
            .into_iter()
            .map(|(domain, count)| SeenDomain { route: r.domains.iter().find(|d| d.domain == domain).map(|d| d.route.clone()), domain, count })
            .collect();
        out.sort_by(|a, b| b.route.is_some().cmp(&a.route.is_some()).then(b.count.cmp(&a.count)));
        out.truncate(100);
        Ok(out)
    }

    /// 可以添加的应用与类别。
    pub fn routing_catalog(&self, query: &str, lang: &str) -> Vec<CatalogItem> {
        let zh = lang.starts_with("zh");
        let g = self.lock();
        let Some(geo) = Self::geo_index(&g) else { return vec![] };
        // 订阅自带的应用已经在列表里了
        let own: HashSet<&str> = Self::active_profile(&g).ok().and_then(|p| Layout::read(&p)).map(|l| l.purposes.iter().filter(|p| !p.fallback).filter_map(|p| p.code).collect()).unwrap_or_default();
        let items = catalog::search(&geo, query, 80);
        items
            .into_iter()
            .map(|c| {
                let id = format!("geo:{}", c.name);
                CatalogItem {
                    name: catalog::display_name(&c.name, zh),
                    category: catalog::is_category(&c.name),
                    size: c.size,
                    configured: own.contains(c.name.as_str()) || g.settings.routing.apps.iter().any(|e| e.id == id),
                    id,
                }
            })
            .collect()
    }

    /// 设置一个或多个应用的去向；`None` 恢复原样（订阅的应用回到订阅的设置，其他的移除）。
    pub fn set_app_route(&self, ids: &[String], route: Option<Route>) -> Result<()> {
        self.change_routing(|r| {
            for id in ids {
                match &route {
                    None => r.apps.retain(|e| e.id != *id),
                    Some(route) => match r.apps.iter_mut().find(|e| e.id == *id) {
                        Some(e) => e.route = route.clone(),
                        None => r.apps.push(AppEntry { id: id.clone(), route: route.clone(), whole: false, name: String::new(), entries: vec![] }),
                    },
                }
                r.dismissed.retain(|d| d != id);
            }
            Ok(())
        })
    }

    /// 该应用的程序发起的所有连接是否都算。`route` 为它现在的去向（还没设置过时用来新建）。
    pub fn set_app_whole(&self, id: &str, on: bool, route: Route) -> Result<()> {
        self.change_routing(|r| {
            match r.apps.iter_mut().find(|e| e.id == id) {
                Some(e) => e.whole = on,
                None => r.apps.push(AppEntry { id: id.to_owned(), route, whole: on, name: String::new(), entries: vec![] }),
            }
            Ok(())
        })
    }

    /// 单独指定一个域名的去向；`None` 恢复跟随。
    pub fn set_domain_route(&self, domain: &str, app: &str, route: Option<Route>) -> Result<()> {
        let domain = custom::normalize(CustomKind::DomainSuffix, domain).map_err(CoreError::InvalidRule)?;
        self.change_routing(|r| {
            r.domains.retain(|d| d.domain != domain);
            if let Some(route) = route {
                r.domains.push(DomainRoute { domain, route, app: app.to_owned() });
            }
            Ok(())
        })
    }

    pub fn set_other_route(&self, route: Option<Route>) -> Result<()> {
        self.change_routing(|r| {
            r.other = route;
            Ok(())
        })
    }

    /// 用域名或网段自己建一个应用，返回它的 ID。
    pub fn add_custom_app(&self, name: &str, entries: &[String]) -> Result<String> {
        let name = name.trim().to_owned();
        let mut list: Vec<String> = Vec::new();
        for e in entries.iter().filter(|e| !e.trim().is_empty()) {
            let n = normalize_entry(e)?;
            if !list.contains(&n) {
                list.push(n);
            }
        }
        if name.is_empty() || list.is_empty() {
            return Err(CoreError::InvalidRule(RuleIssue::Empty));
        }
        let id = format!("custom:{}", random_hex(4));
        let entry = AppEntry { id: id.clone(), route: Route::Main, whole: false, name, entries: list };
        self.change_routing(|r| {
            r.apps.push(entry);
            Ok(())
        })?;
        Ok(id)
    }

    /// 这些应用保持现状，不再列入「新发现」。
    pub fn dismiss_apps(&self, ids: &[String]) -> Result<()> {
        let mut g = self.lock();
        for id in ids {
            if !g.settings.routing.dismissed.contains(id) {
                g.settings.routing.dismissed.push(id.clone());
            }
        }
        Self::save_settings(&g)
    }

    /// 当前设置的快照，供撤销用。
    pub fn routing_snapshot(&self) -> String {
        serde_json::to_string(&self.lock().settings.routing).unwrap_or_default()
    }

    pub fn restore_routing(&self, snapshot: &str) -> Result<()> {
        let old: Routing = serde_json::from_str(snapshot)?;
        self.change_routing(|r| {
            *r = old;
            Ok(())
        })
    }

    /// 修改设置并立即生效。只换去向时直接在内核里选择，不重载；规则有变化时才重载。
    /// 没能应用时恢复原设置。受影响的应用的现有连接会断开，重连后走新线路。
    fn change_routing(&self, f: impl FnOnce(&mut Routing) -> Result<()>) -> Result<()> {
        let mut g = self.lock();
        let old = g.settings.routing.clone();
        let mut new = old.clone();
        f(&mut new)?;
        if new == old {
            return Ok(());
        }
        let layout = |g: &Inner| Self::active_profile(g).ok().and_then(|p| Layout::read(&p).map(|l| (p, l)));
        let current = layout(&g);
        let before = current.as_ref().map(|(p, l)| (Self::routing_plan(&g, p), Self::routing_choices(&g, l)));
        g.settings.routing = new;
        Self::save_settings(&g)?;
        let (Some((p, l)), Some((plan_before, chosen_before)), true) = (current, before, g.running.is_some()) else { return Ok(()) };
        let same_rules = |a: &Option<RoutingPlan>, b: &Option<RoutingPlan>| match (a, b) {
            // 默认成员只影响重载后的一瞬间，不算结构变化
            (Some(a), Some(b)) => {
                let names = |p: &RoutingPlan| p.groups.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
                names(a) == names(b) && RoutingPlan { groups: vec![], ..a.clone() } == RoutingPlan { groups: vec![], ..b.clone() }
            }
            (None, None) => true,
            _ => false,
        };
        let reload = !same_rules(&plan_before, &Self::routing_plan(&g, &p));
        let chosen = Self::routing_choices(&g, &l);
        // 去向变了的分组；恢复成订阅设置的分组要明确选回去，内核会记住上次的选择
        let mut changed: HashSet<String> = chosen.iter().filter(|c| !chosen_before.contains(c)).map(|(n, _)| n.clone()).collect();
        let mut restored: Vec<(String, String)> = Vec::new();
        for (group, _) in &chosen_before {
            if !chosen.iter().any(|(n, _)| n == group) {
                changed.insert(group.clone());
                if let Some(p) = l.purpose(group) {
                    restored.push((group.clone(), g.settings.selections.get(group).unwrap_or(&p.first).clone()));
                }
            }
        }
        for group in &changed {
            g.auto.release(group);
        }
        g.auto.invalidate();
        let mut reconnect = false;
        if reload {
            match Self::reload_if_running(&mut g) {
                Ok(r) => reconnect = r,
                Err(e) => {
                    g.settings.routing = old;
                    Self::save_settings(&g)?;
                    Self::sync_auto(&g, g.running.is_some());
                    return Err(e);
                }
            }
        }
        if !reconnect && let Some(r) = &g.running {
            let ctl = r.core.controller();
            if !reload {
                Self::apply_routing(&g, ctl);
            }
            for (group, member) in &restored {
                let _ = ctl.select(group, member);
            }
            self.drop_stale(&g, ctl, &old, &changed);
            Self::sync_auto(&g, true);
        }
        drop(g);
        if reconnect {
            self.connect()?;
        }
        Ok(())
    }

    /// 断开去向已经变化的连接：分组换了成员的，以及域名属于刚改动过的应用、还走在原来规则上的。
    fn drop_stale(&self, g: &Inner, ctl: &Controller, old: &Routing, changed: &HashSet<String>) {
        let r = &g.settings.routing;
        let codes: HashSet<&str> = r.apps.iter().filter(|e| !old.apps.contains(e)).filter_map(|e| e.id.strip_prefix("geo:").or_else(|| catalog::code_by_name(e.id.strip_prefix("sub:")?.trim_start_matches(|c: char| !c.is_alphanumeric()).trim()))).collect();
        let domains: Vec<&str> = r.domains.iter().chain(&old.domains).filter(|d| !(r.domains.contains(d) && old.domains.contains(d))).map(|d| d.domain.as_str()).collect();
        let geo = Self::geo_index(g);
        let live = self.conns.lock().unwrap_or_else(|e| e.into_inner()).live_use();
        for c in live {
            let host = c.host.to_lowercase();
            let hit = c.chain.first().is_some_and(|n| changed.contains(n))
                || domains.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
                || (!codes.is_empty() && geo.as_ref().is_some_and(|g| g.lookup(&host).iter().any(|c| codes.contains(c.name.as_str()))));
            if hit {
                let _ = ctl.close_connection(&c.id);
            }
        }
    }
}

/// 解析一段手写规则，每行一条：`内容, 去向` 或 `类型,内容,去向`。返回能识别的规则和看不懂的行。
pub fn parse_rule_lines(text: &str) -> (Vec<CustomRule>, Vec<String>) {
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        match parse_line(line.trim_start_matches("- ").trim_matches(['\'', '"'])) {
            Some(r) => ok.push(r),
            None => bad.push(line.to_owned()),
        }
    }
    (ok, bad)
}

fn parse_line(line: &str) -> Option<CustomRule> {
    let f: Vec<&str> = line.split([',', '，', '\t']).map(str::trim).filter(|x| !x.is_empty() && !x.eq_ignore_ascii_case("no-resolve")).collect();
    let (kind, value, target) = match f[..] {
        [v, t] => {
            let kind = if custom::normalize(CustomKind::IpCidr, v).is_ok() { CustomKind::IpCidr } else { CustomKind::DomainSuffix };
            (kind, v, t)
        }
        [k, v, t] => {
            let kind = match k.to_ascii_uppercase().as_str() {
                "DOMAIN" => CustomKind::Domain,
                "DOMAIN-SUFFIX" => CustomKind::DomainSuffix,
                "DOMAIN-KEYWORD" => CustomKind::DomainKeyword,
                "IP-CIDR" | "IP-CIDR6" => CustomKind::IpCidr,
                "PROCESS-NAME" => CustomKind::ProcessName,
                _ => return None,
            };
            (kind, v, t)
        }
        _ => return None,
    };
    let target = match target.to_lowercase().as_str() {
        "直连" | "direct" => Target::Direct,
        "拒绝" | "拦截" | "reject" | "block" => Target::Reject,
        "代理" | "主线路" | "proxy" | "main" => Target::Proxy,
        _ => return None,
    };
    custom::check(&CustomRule { kind, value: value.to_owned(), target, enabled: true }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geosite::tests::build;
    use crate::store::Incoming;
    use caral_profile::parse;

    const SUB: &str = "
proxies:
  - {name: 香港 01, type: ss, server: a, port: 1, cipher: aes-128-gcm, password: p}
  - {name: 日本 01, type: ss, server: a, port: 2, cipher: aes-128-gcm, password: p}
proxy-groups:
  - {name: 🔰 手动选择, type: select, proxies: [香港线路, 香港 01, 日本 01]}
  - {name: 香港线路, type: select, proxies: [香港 01]}
  - {name: 🎥 Netflix, type: select, proxies: [🔰 手动选择, 香港 01, 日本 01]}
  - {name: 🎯 Direct, type: select, proxies: [DIRECT]}
  - {name: 🛑 Block, type: select, proxies: [REJECT, 🎯 Direct]}
  - {name: 🐟 漏网之鱼, type: select, proxies: [🔰 手动选择, 🎯 Direct]}
rules: ['DOMAIN,hk.com,香港线路', 'DOMAIN,nflx.com,🎥 Netflix', 'DOMAIN,a.cn,🎯 Direct', 'DOMAIN,ad.com,🛑 Block', 'MATCH,🐟 漏网之鱼']
";

    fn geo() -> Vec<u8> {
        build(&[
            ("GOOGLE", &[(2, "google.com"), (2, "youtube.com"), (2, "gstatic.com")]),
            ("YOUTUBE", &[(2, "youtube.com")]),
            ("NETFLIX", &[(2, "netflix.com")]),
            ("ANTHROPIC", &[(2, "claude.ai")]),
            ("CATEGORY-AI-!CN", &[(2, "claude.ai"), (2, "openai.com")]),
        ])
    }

    fn engine(dir: &std::path::Path) -> Engine {
        let e = Engine::new_ephemeral(dir.to_path_buf(), None).unwrap();
        {
            let mut g = e.lock();
            std::fs::write(g.paths.run().join("geosite.dat"), geo()).unwrap();
            let id = g.store.add(SUB.as_bytes(), Incoming { name: "t".into(), ..Default::default() }).unwrap().id;
            g.store.set_current(&id).unwrap();
        }
        e
    }

    fn see(e: &Engine, host: &str, process: &str, times: usize) {
        static PORT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(10_000);
        let mut c = e.conns.lock().unwrap();
        for _ in 0..times {
            let port = PORT.fetch_add(1, std::sync::atomic::Ordering::Relaxed); // 来源相同的会被当成同一条连接
            c.apply_log(&format!("[TCP] 127.0.0.1:{port}({process}) --> {host}:443 match Match using 🐟 漏网之鱼[香港 01]"));
        }
    }

    #[test]
    fn subscription_groups_become_apps() {
        let l = Layout::read(&parse(SUB.as_bytes()).unwrap()).unwrap();
        let names: Vec<_> = l.purposes.iter().map(|p| (p.name.as_str(), p.fixed, p.fallback)).collect();
        assert_eq!(names, [("Netflix", false, false), ("Direct", true, false), ("Block", false, false), ("漏网之鱼", false, true)]);
        assert_eq!(l.route_of("🎯 Direct"), Route::Direct);
        assert_eq!(l.route_of("香港线路"), Route::Group("香港线路".into()));

        let dir = tempfile::tempdir().unwrap();
        let e = engine(dir.path());
        let v = e.routing("zh-Hans").unwrap();
        let apps: Vec<_> = v.apps.iter().map(|a| (a.name.as_str(), a.route.clone(), a.configured)).collect();
        assert_eq!(apps, [("Netflix", Route::Main, false), ("Block", Route::Reject, false)]);
        assert_eq!(v.other, Route::Main);
        let purpose: Vec<_> = e.groups().unwrap().into_iter().map(|g| g.purpose).collect();
        assert_eq!(purpose, [false, false, true, true, true, true]);
    }

    #[test]
    fn unmatched_domains_are_grouped_by_app() {
        let dir = tempfile::tempdir().unwrap();
        let e = engine(dir.path());
        see(&e, "claude.ai", "Claude", 5);
        see(&e, "www.youtube.com", "Chrome", 4);
        see(&e, "www.netflix.com", "Chrome", 3);
        see(&e, "x.example.org", "Chrome", 2);
        let v = e.routing("en").unwrap();
        let found: Vec<_> = v.discovered.iter().map(|a| (a.name.as_str(), a.today)).collect();
        assert_eq!(found, [("Claude", 5), ("YouTube", 4)], "Netflix 已有对应的分组");
        assert_eq!(v.apps[0].today, 3);
        assert_eq!((v.unknown.len(), v.unknown[0].program.as_str(), v.unknown_today), (1, "Chrome", 2));

        e.dismiss_apps(&["geo:YOUTUBE".into()]).unwrap();
        e.set_app_route(&["geo:CATEGORY-AI-!CN".into()], Some(Route::Region("JP".into()))).unwrap();
        assert!(e.routing("en").unwrap().discovered.is_empty(), "类别里的应用不再单独列出");
    }

    #[test]
    fn plan_orders_rules_from_specific_to_broad() {
        let dir = tempfile::tempdir().unwrap();
        let e = engine(dir.path());
        let ids = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        e.set_app_route(&ids(&["geo:CATEGORY-AI-!CN", "geo:GOOGLE", "geo:YOUTUBE", "geo:NOPE", "sub:🎥 Netflix"]), Some(Route::Region("JP".into()))).unwrap();
        e.set_app_route(&ids(&["geo:ANTHROPIC"]), Some(Route::Node("香港 01".into()))).unwrap();
        e.set_app_whole("geo:ANTHROPIC", true, Route::Main).unwrap();
        e.add_custom_app("内网", &["https://a.corp/x".into(), "10.8.0.0/16".into()]).unwrap();
        e.set_domain_route("img.google.com", "geo:GOOGLE", Some(Route::Direct)).unwrap();
        let g = e.lock();
        let p = Engine::active_profile(&g).unwrap();
        let plan = Engine::routing_plan(&g, &p).unwrap();
        let kinds: Vec<String> = plan.rules.iter().map(|r| r.split(',').take(2).collect::<Vec<_>>().join(",")).collect();
        let at = |r: &str| kinds.iter().position(|k| k == r).unwrap_or_else(|| panic!("缺少 {r}：{kinds:?}"));
        let order = [at("DOMAIN-SUFFIX,img.google.com"), at("PROCESS-NAME,Claude"), at("DOMAIN-SUFFIX,a.corp"), at("GEOSITE,YOUTUBE"), at("GEOSITE,GOOGLE"), at("GEOSITE,CATEGORY-AI-!CN")];
        assert!(order.is_sorted(), "{kinds:?}");
        assert!(at("GEOSITE,NETFLIX") < at("GEOSITE,CATEGORY-AI-!CN"));
        assert!(!kinds.iter().any(|k| k.contains("NOPE")), "分类库里没有的代码不能写进配置");
        assert_eq!(plan.open, ["🎥 Netflix"]);
        let l = Layout::read(&p).unwrap();
        let chosen = Engine::routing_choices(&g, &l);
        assert!(chosen.contains(&("🎥 Netflix".into(), "__caral_region_JP".into())));
        assert!(chosen.contains(&("__caral_app_geo:ANTHROPIC".into(), "香港 01".into())));
    }

    #[test]
    fn changes_can_be_undone_and_restored() {
        let dir = tempfile::tempdir().unwrap();
        let e = engine(dir.path());
        let id = "sub:🎥 Netflix".to_owned();
        let before = e.routing_snapshot();
        e.set_app_route(std::slice::from_ref(&id), Some(Route::Direct)).unwrap();
        let a = e.routing("zh").unwrap().apps[0].clone();
        assert_eq!((a.route, a.default_route), (Route::Direct, Some(Route::Main)));
        e.restore_routing(&before).unwrap();
        assert_eq!(e.settings().routing, Routing::default());
        e.set_app_route(std::slice::from_ref(&id), Some(Route::Direct)).unwrap();
        e.set_app_route(&[id], None).unwrap();
        assert_eq!(e.routing("zh").unwrap().apps[0].route, Route::Main);
        assert!(Engine::routing_plan(&e.lock(), &parse(SUB.as_bytes()).unwrap()).is_none(), "没有设置时不改动配置");
    }

    /// 用真实的分类库和真实内核：完整的分流配置能启动，换去向、添加、撤销都能应用。
    #[test]
    fn real_core_accepts_every_kind_of_setting() {
        let dat = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/geo/geosite.dat");
        if crate::mihomo::find(None).is_none() || !dat.is_file() {
            eprintln!("缺少 vendor/mihomo 或 vendor/geo，跳过");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let e = engine(dir.path());
        std::fs::copy(dat, e.lock().paths.run().join("geosite.dat")).unwrap();
        e.update_settings(17843, false, crate::Take::PortOnly, false).unwrap();
        let ids = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        // 目录里的每一个应用和类别都要能被内核接受
        let all: Vec<String> = catalog::APPS.iter().chain(catalog::CATEGORIES).map(|k| format!("geo:{}", k.code)).collect();
        e.set_app_route(&all, Some(Route::Region("JP".into()))).unwrap();
        e.set_app_whole("geo:TELEGRAM", true, Route::Main).unwrap();
        e.set_app_route(&ids(&["prog:Google Chrome", "sub:🎥 Netflix"]), Some(Route::Node("日本 01".into()))).unwrap();
        e.set_domain_route("img.google.com", "geo:GOOGLE", Some(Route::Region("HK".into()))).unwrap();
        e.connect().unwrap();
        let before = e.routing_snapshot();
        let now = |group: &str| e.lock().running.as_ref().unwrap().core.controller().proxies().unwrap()["proxies"][group]["now"].as_str().unwrap_or_default().to_owned();
        assert_eq!(now("🎥 Netflix"), "日本 01");
        assert_eq!(now("__caral_app_geo:OPENAI"), "__caral_region_JP");
        e.set_app_route(&ids(&["geo:OPENAI"]), Some(Route::Direct)).unwrap();
        assert_eq!(now("__caral_app_geo:OPENAI"), "DIRECT");
        e.add_custom_app("内网", &["a.corp".into(), "10.8.0.0/16".into()]).unwrap();
        e.set_other_route(Some(Route::Direct)).unwrap();
        assert_eq!(now("🐟 漏网之鱼"), "DIRECT");
        e.restore_routing(&before).unwrap();
        assert_eq!((now("🐟 漏网之鱼"), now("__caral_app_geo:OPENAI")), ("🔰 手动选择".into(), "__caral_region_JP".into()));
        e.set_app_route(&ids(&["sub:🎥 Netflix"]), None).unwrap();
        assert_eq!(now("🎥 Netflix"), "🔰 手动选择", "恢复订阅的设置");
        e.disconnect().unwrap();
    }

    #[test]
    fn parses_pasted_rules() {
        let (ok, bad) = parse_rule_lines("# 注释\nexample.com, 直连\n- 'DOMAIN-KEYWORD,ads,REJECT'\n10.8.0.0/16，direct\n乱写\nGEOIP,CN,DIRECT\n");
        assert_eq!(ok.len(), 3);
        assert_eq!((ok[2].kind, ok[2].value.as_str()), (CustomKind::IpCidr, "10.8.0.0/16"));
        assert_eq!(bad, ["乱写", "GEOIP,CN,DIRECT"]);
    }
}
