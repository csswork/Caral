//! hosts 方案与系统代理排除：保存方案、经特权助手写入系统 hosts、计算排除列表、系统代理守卫。

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Engine, Inner, Settings};
use crate::error::{CoreError, Result};
use crate::hosts::{self, Conflict, HostsProfile};
use crate::paths::write_private;
use crate::sysproxy;

pub(super) const HOSTS_FILE: &str = "hosts.json";
#[cfg(not(windows))]
fn etc_hosts() -> std::path::PathBuf {
    "/etc/hosts".into()
}
#[cfg(windows)]
fn etc_hosts() -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    std::path::PathBuf::from(root).join(r"System32\drivers\etc\hosts")
}

/// 守卫恢复系统代理与断开时关闭系统代理互斥
pub(super) static GUARD_LOCK: Mutex<()> = Mutex::new(());

/// 守卫线程读取的设置
#[derive(Default)]
pub(super) struct GuardState {
    on: AtomicBool,
    secs: AtomicU32,
    bypass: Mutex<Vec<String>>,
}

impl GuardState {
    pub(super) fn update(&self, s: &Settings, bypass: Vec<String>) {
        self.on.store(s.proxy_guard, Ordering::Relaxed);
        self.secs.store(s.proxy_guard_secs.clamp(5, 600), Ordering::Relaxed);
        *self.bypass.lock().unwrap_or_else(|e| e.into_inner()) = bypass;
    }
}

/// 给界面的 hosts 状态
#[derive(Debug, Clone, PartialEq)]
pub struct HostsState {
    pub profiles: Vec<HostsProfile>,
    /// 系统 hosts 中不归 Caral / SwitchHosts 管理的部分（只读）
    pub system: String,
    /// 最近一次成功写入系统 hosts 的时间
    pub applied_at: Option<i64>,
    /// 当前方案与系统 hosts 中的内容不一致（还没写入或写入失败）
    pub pending: bool,
    pub conflicts: Vec<Conflict>,
    /// 生效中的主机名数量
    pub active_hosts: u32,
    /// 本机装有 SwitchHosts 的数据
    pub switchhosts_available: bool,
    pub took_over_switchhosts: bool,
    /// hosts 中的域名是否加入系统代理排除并直连
    pub hosts_direct: bool,
}

/// 给界面的系统代理排除设置
#[derive(Debug, Clone, PartialEq)]
pub struct BypassInfo {
    pub defaults: Vec<String>,
    pub custom: Vec<String>,
    pub include_defaults: bool,
    pub hosts_direct: bool,
    /// 来自启用的 hosts 方案的域名
    pub hosts: Vec<String>,
    /// 实际写入系统的完整列表
    pub effective: Vec<String>,
    pub guard: bool,
    pub guard_secs: u32,
}

/// 校验并规范化一条排除项：域名（可带 `*.` 或 `*` 通配）、IP、网段，或 `<local>`（不含点的主机名）。
pub fn check_bypass(entry: &str) -> Result<String> {
    let e = entry.trim().trim_matches(|c| c == ',' || c == ';').trim();
    let bad = || CoreError::InvalidBypass(entry.trim().to_owned());
    if e.is_empty() {
        return Err(bad());
    }
    if e.eq_ignore_ascii_case("<local>") {
        return Ok("<local>".into());
    }
    if e.parse::<IpAddr>().is_ok() {
        return Ok(e.to_owned());
    }
    if let Some((ip, bits)) = e.split_once('/') {
        let ip: IpAddr = ip.parse().map_err(|_| bad())?;
        let bits: u8 = bits.parse().map_err(|_| bad())?;
        let max = if ip.is_ipv4() { 32 } else { 128 };
        return if bits <= max { Ok(format!("{ip}/{bits}")) } else { Err(bad()) };
    }
    let d = e.to_lowercase();
    let ok_chars = d.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'*'));
    if !ok_chars || d.len() > 253 || d.starts_with('.') || d.ends_with('.') || d.contains("..") {
        return Err(bad());
    }
    Ok(d)
}

impl Engine {
    /// 实际写入系统的排除列表：默认项 + 自定义 + hosts 域名，去重保序。
    pub(super) fn effective_bypass(g: &Inner) -> Vec<String> {
        let s = &g.settings;
        let mut out: Vec<String> = Vec::new();
        let defaults = s.bypass_defaults.then_some(sysproxy::DEFAULT_BYPASS).into_iter().flatten().map(|x| (*x).to_owned());
        let hosts = if s.hosts_direct { g.hosts.active_hosts() } else { vec![] };
        for e in defaults.chain(s.proxy_bypass.iter().cloned()).chain(hosts) {
            if !out.contains(&e) {
                out.push(e);
            }
        }
        out
    }

    /// hosts 中的域名在内核里直连的规则。
    pub(super) fn hosts_rules(g: &Inner) -> Vec<String> {
        if !g.settings.hosts_direct {
            return vec![];
        }
        g.hosts.active_hosts().into_iter().map(|h| format!("DOMAIN,{h},DIRECT")).collect()
    }

    fn save_hosts(g: &Inner) -> Result<()> {
        write_private(&g.paths.root.join(HOSTS_FILE), &serde_json::to_vec_pretty(&g.hosts)?)?;
        Ok(())
    }

    // ---------- hosts ----------

    pub fn hosts_state(&self) -> HostsState {
        let etc = std::fs::read_to_string(etc_hosts()).unwrap_or_default();
        let system = hosts::system_part(&etc);
        let g = self.lock();
        let block = g.hosts.block();
        HostsState {
            profiles: g.hosts.profiles.clone(),
            conflicts: g.hosts.conflicts(&system),
            system,
            applied_at: g.hosts.applied_at,
            pending: g.hosts.applied.as_deref().unwrap_or("") != block,
            active_hosts: g.hosts.active_hosts().len() as u32,
            switchhosts_available: hosts::switchhosts_dir().is_some(),
            took_over_switchhosts: g.hosts.took_over_switchhosts,
            hosts_direct: g.settings.hosts_direct,
        }
    }

    /// 新建（`id` 为 None）或保存一个方案，然后写入系统。返回方案 ID。写入失败时方案仍会保存。
    pub fn hosts_save(&self, id: Option<String>, name: &str, content: &str) -> Result<String> {
        let name = name.trim().chars().filter(|c| !c.is_control()).take(60).collect::<String>();
        let name = if name.is_empty() { "hosts".to_owned() } else { name };
        let id = {
            let mut g = self.lock();
            let id = match id.and_then(|id| g.hosts.profiles.iter_mut().find(|p| p.id == id)) {
                Some(p) => {
                    p.name = name;
                    p.content = content.to_owned();
                    p.id.clone()
                }
                None => {
                    let id = crate::paths::random_hex(8);
                    g.hosts.profiles.push(HostsProfile { id: id.clone(), name, enabled: false, content: content.to_owned() });
                    id
                }
            };
            Self::save_hosts(&g)?;
            id
        };
        self.hosts_apply()?;
        Ok(id)
    }

    pub fn hosts_set_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        {
            let mut g = self.lock();
            let p = g.hosts.profiles.iter_mut().find(|p| p.id == id).ok_or(CoreError::UnknownProfile)?;
            p.enabled = enabled;
            Self::save_hosts(&g)?;
        }
        self.hosts_apply()
    }

    pub fn hosts_remove(&self, id: &str) -> Result<()> {
        {
            let mut g = self.lock();
            g.hosts.profiles.retain(|p| p.id != id);
            Self::save_hosts(&g)?;
        }
        self.hosts_apply()
    }

    /// 调整顺序（同一主机名出现在多个方案时，排在前面的生效）。
    pub fn hosts_move(&self, id: &str, to: usize) -> Result<()> {
        {
            let mut g = self.lock();
            let from = g.hosts.profiles.iter().position(|p| p.id == id).ok_or(CoreError::UnknownProfile)?;
            let p = g.hosts.profiles.remove(from);
            let to = to.min(g.hosts.profiles.len());
            g.hosts.profiles.insert(to, p);
            Self::save_hosts(&g)?;
        }
        self.hosts_apply()
    }

    /// 导入 SwitchHosts 的方案，并接管它在系统 hosts 里写的那一段。返回导入的数量。
    pub fn hosts_import_switchhosts(&self) -> Result<u32> {
        let dir = hosts::switchhosts_dir().ok_or(CoreError::Unsupported)?;
        let list = hosts::import_switchhosts(&dir);
        let n = {
            let mut g = self.lock();
            let mut n = 0;
            for p in list {
                let dup = g.hosts.profiles.iter().any(|x| x.name == p.name && x.content == p.content);
                if !dup {
                    g.hosts.profiles.push(p);
                    n += 1;
                }
            }
            g.hosts.took_over_switchhosts = true;
            Self::save_hosts(&g)?;
            n
        };
        self.hosts_apply()?;
        Ok(n)
    }

    /// 把启用的方案写入系统 hosts；内容有变时同步更新系统代理排除与内核直连规则。
    pub fn hosts_apply(&self) -> Result<()> {
        let (block, remove_sh, before) = {
            let g = self.lock();
            if g.no_system_writes {
                return Err(CoreError::Unsupported);
            }
            (g.hosts.block(), g.hosts.took_over_switchhosts, g.hosts.applied.clone())
        };
        #[cfg(target_os = "macos")]
        crate::helper::write_hosts(&block, remove_sh)?;
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (&block, remove_sh, &before);
            return Err(CoreError::Unsupported);
        }
        #[allow(unreachable_code)]
        {
            let mut g = self.lock();
            g.hosts.applied = Some(block.clone());
            g.hosts.applied_at = Some(crate::store::now());
            Self::save_hosts(&g)?;
        }
        if before.as_deref() != Some(block.as_str()) {
            self.refresh_routing()?;
        }
        Ok(())
    }

    /// 排除列表或 hosts 域名变化后：更新系统代理排除、守卫，并让内核里的直连规则生效。
    fn refresh_routing(&self) -> Result<()> {
        let mut g = self.lock();
        let Some(r) = &g.running else { return Ok(()) };
        let sysproxy_on = r.sysproxy;
        let bypass = Self::effective_bypass(&g);
        self.guard.update(&g.settings, bypass.clone());
        if sysproxy_on {
            let refs: Vec<&str> = bypass.iter().map(String::as_str).collect();
            sysproxy::set_bypass(&refs)?;
        }
        let reconnect = Self::reload_if_running(&mut g)?;
        drop(g);
        if reconnect {
            self.connect()?;
        }
        Ok(())
    }

    // ---------- 系统代理排除与守卫 ----------

    pub fn proxy_bypass(&self) -> BypassInfo {
        let g = self.lock();
        let s = &g.settings;
        BypassInfo {
            defaults: sysproxy::DEFAULT_BYPASS.iter().map(|x| (*x).to_owned()).collect(),
            custom: s.proxy_bypass.clone(),
            include_defaults: s.bypass_defaults,
            hosts_direct: s.hosts_direct,
            hosts: g.hosts.active_hosts(),
            effective: Self::effective_bypass(&g),
            guard: s.proxy_guard,
            guard_secs: s.proxy_guard_secs,
        }
    }

    /// 保存排除设置（自定义条目逐条校验、去重），已连接时立即生效。
    pub fn set_proxy_bypass(&self, custom: Vec<String>, include_defaults: bool, hosts_direct: bool) -> Result<BypassInfo> {
        let mut list: Vec<String> = Vec::new();
        for e in custom.iter().filter(|e| !e.trim().is_empty()) {
            let v = check_bypass(e)?;
            if !list.contains(&v) {
                list.push(v);
            }
        }
        {
            let mut g = self.lock();
            let s = &mut g.settings;
            s.proxy_bypass = list;
            s.bypass_defaults = include_defaults;
            s.hosts_direct = hosts_direct;
            Self::save_settings(&g)?;
        }
        self.refresh_routing()?;
        Ok(self.proxy_bypass())
    }

    pub fn set_proxy_guard(&self, on: bool, secs: u32) -> Result<BypassInfo> {
        let mut g = self.lock();
        g.settings.proxy_guard = on;
        g.settings.proxy_guard_secs = secs.clamp(5, 600);
        Self::save_settings(&g)?;
        let bypass = Self::effective_bypass(&g);
        self.guard.update(&g.settings, bypass);
        drop(g);
        Ok(self.proxy_bypass())
    }

    /// 系统代理守卫：按间隔检查系统代理是否仍指向本机端口，被改掉就恢复。
    pub(super) fn spawn_guard(&self, port: u16, stop: Arc<AtomicBool>) {
        let guard = self.guard.clone();
        std::thread::Builder::new()
            .name("caral-proxy-guard".into())
            .spawn(move || {
                let mut waited = 0u32;
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    waited += 1;
                    if waited < guard.secs.load(Ordering::Relaxed).max(5) {
                        continue;
                    }
                    waited = 0;
                    if !guard.on.load(Ordering::Relaxed) || sysproxy::points_to(port) {
                        continue;
                    }
                    let _l = GUARD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let bypass = guard.bypass.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let refs: Vec<&str> = bypass.iter().map(String::as_str).collect();
                    let _ = sysproxy::enable("127.0.0.1", port, &refs);
                }
            })
            .expect("创建系统代理守卫线程失败");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_entries_are_validated_and_normalized() {
        for (input, want) in [
            ("Example.COM", "example.com"),
            ("*.corp.example", "*.corp.example"),
            ("10.0.0.0/8", "10.0.0.0/8"),
            ("fe80::1", "fe80::1"),
            ("<LOCAL>", "<local>"),
            (" 192.168.1.10, ", "192.168.1.10"),
        ] {
            assert_eq!(check_bypass(input).unwrap(), want, "{input}");
        }
        for bad in ["", "a b", "http://x.com", "10.0.0.0/33", "..x", "x.com/path"] {
            assert!(check_bypass(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn effective_bypass_combines_defaults_custom_and_hosts() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        {
            let mut g = e.lock();
            g.hosts.profiles.push(HostsProfile { id: "a".into(), name: "dev".into(), enabled: true, content: "10.0.0.2 dev.test\n".into() });
        }
        let info = e.set_proxy_bypass(vec!["Corp.Example".into(), "corp.example".into(), "localhost".into()], true, true).unwrap();
        assert_eq!(info.custom, vec!["corp.example".to_owned(), "localhost".to_owned()]);
        assert!(info.effective.starts_with(&["127.0.0.1".to_owned(), "localhost".to_owned()]));
        assert_eq!(info.effective.iter().filter(|x| *x == "localhost").count(), 1, "去重");
        assert!(info.effective.contains(&"dev.test".to_owned()));
        assert_eq!(Engine::hosts_rules(&e.lock()), vec!["DOMAIN,dev.test,DIRECT".to_owned()]);

        let info = e.set_proxy_bypass(vec![], false, false).unwrap();
        assert!(info.effective.is_empty());
        assert!(Engine::hosts_rules(&e.lock()).is_empty());
        assert!(matches!(e.set_proxy_bypass(vec!["bad entry".into()], true, true), Err(CoreError::InvalidBypass(_))));
    }

    #[test]
    fn hosts_profiles_are_saved_even_if_writing_fails() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        // 测试环境没有安装特权助手，写入会失败，但方案已保存
        let id = match e.hosts_save(None, "dev", "10.0.0.2 dev.test\n") {
            Ok(id) => id,
            Err(_) => e.hosts_state().profiles[0].id.clone(),
        };
        let _ = e.hosts_set_enabled(&id, true);
        let st = e.hosts_state();
        assert_eq!(st.profiles.len(), 1);
        assert!(st.profiles[0].enabled);
        assert_eq!(st.active_hosts, 1);
        drop(e);
        let e = Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        assert_eq!(e.hosts_state().profiles[0].content, "10.0.0.2 dev.test\n");
    }
}
