//! 「分流」页的接口：每个应用走哪条线路。

use caral_core as core;

use crate::{CaralEngine, CustomRuleItem, R, custom_out};

/// 去向。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum AppRoute {
    /// 跟随主线路
    Main,
    /// 某个地区里自动选最快的（国家代码）
    Region { code: String },
    /// 固定一个节点
    Node { name: String },
    Direct,
    Reject,
    /// 订阅里的其他分组；只来自订阅的默认设置，不能主动选择
    Group { name: String },
}

fn route_in(r: AppRoute) -> core::Route {
    match r {
        AppRoute::Main => core::Route::Main,
        AppRoute::Region { code } => core::Route::Region(code),
        AppRoute::Node { name } => core::Route::Node(name),
        AppRoute::Direct => core::Route::Direct,
        AppRoute::Reject => core::Route::Reject,
        AppRoute::Group { name } => core::Route::Group(name),
    }
}

fn route_out(r: core::Route) -> AppRoute {
    match r {
        core::Route::Main => AppRoute::Main,
        core::Route::Region(code) => AppRoute::Region { code },
        core::Route::Node(name) => AppRoute::Node { name },
        core::Route::Direct => AppRoute::Direct,
        core::Route::Reject => AppRoute::Reject,
        core::Route::Group(name) => AppRoute::Group { name },
    }
}

/// 一个应用或类别。
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RoutingAppInfo {
    pub id: String,
    pub name: String,
    pub category: bool,
    /// 包含的域名条数；0 = 不清楚
    pub size: u32,
    pub from_subscription: bool,
    /// 用户设置过
    pub configured: bool,
    pub route: AppRoute,
    /// 用户改过的订阅应用：订阅原来的去向
    pub default_route: Option<AppRoute>,
    /// 今天的连接次数
    pub today: u32,
    pub last_seen: Option<i64>,
    /// 单独指定过的域名个数
    pub exceptions: u32,
    pub whole: bool,
    /// 可以按整个程序识别时的程序名
    pub program: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SeenDomainInfo {
    pub domain: String,
    pub count: u32,
    /// 单独指定的去向；nil = 跟随
    pub route: Option<AppRoute>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UnknownSourceInfo {
    /// 程序名；空 = 不清楚
    pub program: String,
    pub domains: Vec<SeenDomainInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RouteRegion {
    pub code: String,
    pub nodes: u32,
    /// 自动选中、正在用的节点；没有应用使用这个地区、或还没测完时为 nil
    pub current: Option<String>,
    /// 这个地区的节点全都连不上
    pub down: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RouteNode {
    pub name: String,
    /// 国家代码，识别不出为 `other`
    pub region: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RoutingInfo {
    /// 订阅自带的与用户添加的
    pub apps: Vec<RoutingAppInfo>,
    /// 最近在用、还没单独设置的，常用的在前
    pub discovered: Vec<RoutingAppInfo>,
    /// 认不出属于哪个应用的域名，按来源程序归拢
    pub unknown: Vec<UnknownSourceInfo>,
    pub unknown_today: u32,
    /// 单独指定过、但不属于上面任何应用的域名
    pub domains: Vec<SeenDomainInfo>,
    /// 其他所有流量
    pub other: AppRoute,
    pub other_changed: bool,
    pub main_group: String,
    pub regions: Vec<RouteRegion>,
    pub nodes: Vec<RouteNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CatalogAppInfo {
    pub id: String,
    pub name: String,
    pub category: bool,
    pub size: u32,
    pub configured: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ParsedRules {
    pub rules: Vec<CustomRuleItem>,
    /// 看不懂的行
    pub invalid: Vec<String>,
}

fn app_out(a: core::RoutingApp) -> RoutingAppInfo {
    RoutingAppInfo {
        id: a.id,
        name: a.name,
        category: a.category,
        size: a.size,
        from_subscription: a.from_subscription,
        configured: a.configured,
        route: route_out(a.route),
        default_route: a.default_route.map(route_out),
        today: a.today,
        last_seen: a.last_seen,
        exceptions: a.exceptions,
        whole: a.whole,
        program: a.program,
    }
}

fn domain_out(d: core::SeenDomain) -> SeenDomainInfo {
    SeenDomainInfo { domain: d.domain, count: d.count, route: d.route.map(route_out) }
}

/// 解析粘贴的手写规则，每行一条：`内容, 去向` 或 `类型,内容,去向`（纯计算）。
#[uniffi::export]
pub fn parse_custom_rules(text: String) -> ParsedRules {
    let (rules, invalid) = core::parse_rule_lines(&text);
    ParsedRules { rules: rules.into_iter().map(custom_out).collect(), invalid }
}

#[uniffi::export]
impl CaralEngine {
    pub fn routing(&self, lang: String) -> R<RoutingInfo> {
        let v = self.engine.routing(&lang)?;
        Ok(RoutingInfo {
            apps: v.apps.into_iter().map(app_out).collect(),
            discovered: v.discovered.into_iter().map(app_out).collect(),
            unknown: v
                .unknown
                .into_iter()
                .map(|u| UnknownSourceInfo { program: u.program, domains: u.domains.into_iter().map(domain_out).collect() })
                .collect(),
            unknown_today: v.unknown_today,
            domains: v.domains.into_iter().map(domain_out).collect(),
            other: route_out(v.other),
            other_changed: v.other_changed,
            main_group: v.main_group,
            regions: v.regions.into_iter().map(|r| RouteRegion { code: r.code, nodes: r.nodes, current: r.current, down: r.down }).collect(),
            nodes: v.nodes.into_iter().map(|(name, region)| RouteNode { name, region }).collect(),
        })
    }

    /// 一个应用最近访问的域名，单独指定过的在前。
    pub fn routing_domains(&self, id: String) -> R<Vec<SeenDomainInfo>> {
        Ok(self.engine.routing_domains(&id)?.into_iter().map(domain_out).collect())
    }

    /// 可以添加的应用与类别。
    pub fn routing_catalog(&self, query: String, lang: String) -> Vec<CatalogAppInfo> {
        self.engine
            .routing_catalog(&query, &lang)
            .into_iter()
            .map(|c| CatalogAppInfo { id: c.id, name: c.name, category: c.category, size: c.size, configured: c.configured })
            .collect()
    }

    /// 设置去向；nil 恢复原样（订阅的应用回到订阅的设置，其他的移除）。
    pub fn set_app_route(&self, ids: Vec<String>, route: Option<AppRoute>) -> R<()> {
        Ok(self.engine.set_app_route(&ids, route.map(route_in))?)
    }

    pub fn set_app_whole(&self, id: String, on: bool, route: AppRoute) -> R<()> {
        Ok(self.engine.set_app_whole(&id, on, route_in(route))?)
    }

    /// 单独指定一个域名的去向；nil 恢复跟随。`app` 为从哪个应用里指定的。
    pub fn set_domain_route(&self, domain: String, app: String, route: Option<AppRoute>) -> R<()> {
        Ok(self.engine.set_domain_route(&domain, &app, route.map(route_in))?)
    }

    pub fn set_other_route(&self, route: Option<AppRoute>) -> R<()> {
        Ok(self.engine.set_other_route(route.map(route_in))?)
    }

    /// 用域名或网段自己建一个应用，返回它的 ID。
    pub fn add_custom_app(&self, name: String, entries: Vec<String>) -> R<String> {
        Ok(self.engine.add_custom_app(&name, &entries)?)
    }

    pub fn dismiss_apps(&self, ids: Vec<String>) -> R<()> {
        Ok(self.engine.dismiss_apps(&ids)?)
    }

    /// 当前分流设置的快照，供撤销用。
    pub fn routing_snapshot(&self) -> String {
        self.engine.routing_snapshot()
    }

    pub fn restore_routing(&self, snapshot: String) -> R<()> {
        Ok(self.engine.restore_routing(&snapshot)?)
    }
}
