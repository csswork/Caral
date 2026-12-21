//! 全部测速后，在后台查各节点出口 IP 实际所在的地区，供节点按国家分组（结果见 `nodegeo`）。
//!
//! 查询流量靠配置里的查询通道走指定节点：一个隐藏的手动分组，加一条只匹配查询域名的规则（做法同测速通道）。
//! 依次把隐藏分组指向各节点，经本地代理端口访问 Cloudflare 的 trace 页，读出口 IP 与国家；结束时指回主分组。
//! 规则只在「智能分流」模式下生效，其他模式下不查询，节点仍按名称分组。

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use caral_profile::Profile;
use caral_profile::custom;
use caral_profile::sanitize::geo_group_name;

use super::{Engine, Inner, ProxyMode, SpeedRoute, delay_of, smart};
use crate::controller::Controller;
use crate::nodegeo::parse_trace;

/// 查询域名：Cloudflare 自己的站点，平时很少有人直接访问，经它的 trace 页能看到请求来自哪个国家
const GEO_HOST: &str = "one.one.one.one";
const GEO_URL: &str = "https://one.one.one.one/cdn-cgi/trace";
const TIMEOUT: Duration = Duration::from_secs(5);
/// 每查到几个地区有变化的节点，让界面刷新一次分组
const BATCH: usize = 5;

/// 查询期间占用状态，结束（含出错）时复位，并把隐藏分组指回主分组。
struct GeoRun<'a> {
    busy: &'a AtomicBool,
    ctl: &'a Controller,
    route: &'a SpeedRoute,
}

impl Drop for GeoRun<'_> {
    fn drop(&mut self) {
        let _ = self.ctl.select(&self.route.group, &self.route.main);
        self.busy.store(false, Ordering::SeqCst);
    }
}

impl Engine {
    /// 查询节点出口地区的通道；订阅没有分组时为 None。
    pub(super) fn geo_route(profile: &Profile) -> Option<SpeedRoute> {
        Some(SpeedRoute { group: geo_group_name(profile), main: custom::main_group(profile)?, host: GEO_HOST.into() })
    }

    /// 内核会记住隐藏分组上次的选择（如查询中途退出），连接与重载后指回主分组。
    pub(super) fn reset_geo_group(g: &Inner, ctl: &Controller) {
        if let Some(r) = g.store.current_id().and_then(|id| g.store.load(id).ok()).and_then(|p| Self::geo_route(&p)) {
            let _ = ctl.select(&r.group, &r.main);
        }
    }

    /// 全部测速之后：在后台查询这个分组里能连上、且最近没查过的节点的出口地区。
    /// 查到的结果陆续生效，界面随自动选路的状态计数刷新分组。
    pub(super) fn spawn_geo_lookup(g: &Inner, group: &str) {
        let Some(r) = &g.running else { return };
        if g.settings.mode != ProxyMode::Rule {
            return;
        }
        let Some(profile) = g.store.current_id().map(str::to_owned) else { return };
        let Some(route) = g.store.load(&profile).ok().and_then(|p| Self::geo_route(&p)) else { return };
        let ctl = r.core.controller().clone();
        let Ok(all) = ctl.proxies() else { return };
        let all = &all["proxies"];
        let now = smart::unix_now();
        let auto = g.auto.clone();
        {
            // 订阅里已经没有的节点不再记着
            let mut regions = auto.regions.lock().unwrap_or_else(|e| e.into_inner());
            regions.retain_nodes(&profile, |n| smart::is_real_node(all, n));
        }
        let members = all[group]["all"].as_array().into_iter().flatten().filter_map(|v| v.as_str());
        let nodes: Vec<String> = {
            let regions = auto.regions.lock().unwrap_or_else(|e| e.into_inner());
            members
                .filter(|n| smart::is_real_node(all, n))
                .filter(|n| all.get(*n).and_then(delay_of).is_some_and(|d| d > 0))
                .filter(|n| !regions.is_fresh(&profile, n, now))
                .map(str::to_owned)
                .collect()
        };
        if nodes.is_empty() || auto.geo_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let (port, stop) = (g.settings.mixed_port, r.stop.clone());
        let spawned = std::thread::Builder::new().name("caral-geo".into()).spawn({
            let auto = auto.clone();
            move || {
                let _run = GeoRun { busy: &auto.geo_busy, ctl: &ctl, route: &route };
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
                let mut changed = 0;
                for node in &nodes {
                    if stop.load(Ordering::Relaxed) || ctl.select(&route.group, node).is_err() {
                        break;
                    }
                    let Some((code, ip)) = lookup(&rt, port) else { continue };
                    let mut regions = auto.regions.lock().unwrap_or_else(|e| e.into_inner());
                    if regions.record(&profile, node, &code, &ip, smart::unix_now()) {
                        changed += 1;
                        if changed % BATCH == 0 {
                            drop(regions);
                            auto.touch();
                        }
                    }
                }
                auto.regions.lock().unwrap_or_else(|e| e.into_inner()).save();
                if changed % BATCH != 0 {
                    auto.touch();
                }
            }
        });
        if spawned.is_err() {
            auto.geo_busy.store(false, Ordering::SeqCst);
        }
    }
}

/// 经本地代理端口访问 trace 页，返回（国家代码, 出口 IP）。每次新建客户端，不复用上一个节点的连接。
fn lookup(rt: &tokio::runtime::Runtime, port: u16) -> Option<(String, String)> {
    let _rt = rt.enter();
    let client = caral_profile::fetch::client_builder()
        .proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{port}")).ok()?)
        .redirect(reqwest::redirect::Policy::none()) // 跳到别的域名就不走查询通道了
        .timeout(TIMEOUT)
        .user_agent(concat!("Caral/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let body = rt.block_on(async {
        let resp = client.get(GEO_URL).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.text().await.ok()
    })?;
    parse_trace(&body)
}

