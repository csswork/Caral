//! 系统代理。macOS 通过 `networksetup` 设置每个已启用网络服务的 HTTP/HTTPS/SOCKS 代理；
//! Windows 通过 WinINet 设置当前用户的「局域网设置」代理（与系统设置 › 网络 › 代理是同一份），
//! 并通知已运行的程序立即生效。

use crate::error::{CoreError, Result};

/// 默认不走代理的地址：本机与局域网。
pub const DEFAULT_BYPASS: &[&str] = &[
    "127.0.0.1",
    "localhost",
    "*.local",
    "192.168.0.0/16",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "100.64.0.0/10",
    "169.254.0.0/16",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysProxyState {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::process::Command;

    fn run(args: &[&str]) -> Result<String> {
        let out = Command::new("/usr/sbin/networksetup")
            .args(args)
            .output()
            .map_err(|e| CoreError::SysProxy(e.to_string()))?;
        if !out.status.success() {
            return Err(CoreError::SysProxy(
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// 已启用的网络服务（Wi-Fi、以太网、USB 网卡……），带 `*` 的是被禁用的。
    pub fn services() -> Result<Vec<String>> {
        Ok(run(&["-listallnetworkservices"])?
            .lines()
            .skip(1)
            .filter(|l| !l.starts_with('*') && !l.trim().is_empty())
            .map(str::to_owned)
            .collect())
    }

    pub fn enable(host: &str, port: u16, bypass: &[&str]) -> Result<()> {
        let port = port.to_string();
        for s in services()? {
            run(&["-setwebproxy", &s, host, &port])?;
            run(&["-setsecurewebproxy", &s, host, &port])?;
            run(&["-setsocksfirewallproxy", &s, host, &port])?;
            let mut args = vec!["-setproxybypassdomains", s.as_str()];
            args.extend_from_slice(bypass);
            run(&args)?;
        }
        Ok(())
    }

    /// 只更新排除列表（代理本身不动）。
    pub fn set_bypass(bypass: &[&str]) -> Result<()> {
        for s in services()? {
            let mut args = vec!["-setproxybypassdomains", s.as_str()];
            args.extend_from_slice(bypass);
            run(&args)?;
        }
        Ok(())
    }

    pub fn disable() -> Result<()> {
        for s in services()? {
            run(&["-setwebproxystate", &s, "off"])?;
            run(&["-setsecurewebproxystate", &s, "off"])?;
            run(&["-setsocksfirewallproxystate", &s, "off"])?;
        }
        Ok(())
    }

    /// 读取当前生效的系统代理（`scutil --proxy`，只读）。
    pub fn state() -> Result<SysProxyState> {
        let out = Command::new("/usr/sbin/scutil")
            .arg("--proxy")
            .output()
            .map_err(|e| CoreError::SysProxy(e.to_string()))?;
        let text = String::from_utf8_lossy(&out.stdout);
        let get = |k: &str| {
            text.lines().find_map(|l| {
                let (key, v) = l.split_once(" : ")?;
                (key.trim() == k).then(|| v.trim().to_owned())
            })
        };
        Ok(SysProxyState {
            enabled: get("HTTPEnable").as_deref() == Some("1"),
            host: get("HTTPProxy").unwrap_or_default(),
            port: get("HTTPPort").and_then(|p| p.parse().ok()).unwrap_or(0),
        })
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::Networking::WinInet::{
        INTERNET_OPTION_PER_CONNECTION_OPTION, INTERNET_OPTION_REFRESH,
        INTERNET_OPTION_SETTINGS_CHANGED, INTERNET_PER_CONN, INTERNET_PER_CONN_FLAGS,
        INTERNET_PER_CONN_OPTION_LISTW, INTERNET_PER_CONN_OPTIONW, INTERNET_PER_CONN_PROXY_BYPASS,
        INTERNET_PER_CONN_PROXY_SERVER, InternetQueryOptionW, InternetSetOptionW, PROXY_TYPE_DIRECT,
        PROXY_TYPE_PROXY,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn os_err() -> CoreError {
        CoreError::SysProxy(std::io::Error::last_os_error().to_string())
    }

    fn opt_dword(o: INTERNET_PER_CONN, v: u32) -> INTERNET_PER_CONN_OPTIONW {
        // SAFETY：纯数据结构，全零合法
        let mut x: INTERNET_PER_CONN_OPTIONW = unsafe { std::mem::zeroed() };
        x.dwOption = o;
        x.Value.dwValue = v;
        x
    }

    fn opt_str(o: INTERNET_PER_CONN, v: &mut [u16]) -> INTERNET_PER_CONN_OPTIONW {
        // SAFETY：同上
        let mut x: INTERNET_PER_CONN_OPTIONW = unsafe { std::mem::zeroed() };
        x.dwOption = o;
        x.Value.pszValue = v.as_mut_ptr();
        x
    }

    /// 写入「局域网设置」（pszConnection 为空），然后通知所有程序重新读取代理设置。
    fn set(opts: &mut [INTERNET_PER_CONN_OPTIONW]) -> Result<()> {
        // SAFETY：纯数据结构，全零合法
        let mut list: INTERNET_PER_CONN_OPTION_LISTW = unsafe { std::mem::zeroed() };
        list.dwSize = size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32;
        list.pszConnection = null_mut();
        list.dwOptionCount = opts.len() as u32;
        list.pOptions = opts.as_mut_ptr();
        // SAFETY：list 与其指向的选项、字符串在调用期间有效
        unsafe {
            if InternetSetOptionW(
                null(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                (&raw const list).cast::<c_void>(),
                list.dwSize,
            ) == 0
            {
                return Err(os_err());
            }
            InternetSetOptionW(null(), INTERNET_OPTION_SETTINGS_CHANGED, null(), 0);
            InternetSetOptionW(null(), INTERNET_OPTION_REFRESH, null(), 0);
        }
        Ok(())
    }

    /// 读取当前的代理标志与代理服务器。
    fn query() -> Result<(u32, String)> {
        let mut opts = [opt_dword(INTERNET_PER_CONN_FLAGS, 0), opt_dword(INTERNET_PER_CONN_PROXY_SERVER, 0)];
        // SAFETY：纯数据结构，全零合法
        let mut list: INTERNET_PER_CONN_OPTION_LISTW = unsafe { std::mem::zeroed() };
        list.dwSize = size_of::<INTERNET_PER_CONN_OPTION_LISTW>() as u32;
        list.dwOptionCount = opts.len() as u32;
        list.pOptions = opts.as_mut_ptr();
        let mut size = list.dwSize;
        // SAFETY：list 在调用期间有效；系统分配的字符串用 GlobalFree 释放
        unsafe {
            if InternetQueryOptionW(
                null(),
                INTERNET_OPTION_PER_CONNECTION_OPTION,
                (&raw mut list).cast::<c_void>(),
                &mut size,
            ) == 0
            {
                return Err(os_err());
            }
            let flags = opts[0].Value.dwValue;
            let p = opts[1].Value.pszValue;
            let server = if p.is_null() {
                String::new()
            } else {
                let len = (0..).take_while(|&i| *p.add(i) != 0).count();
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                GlobalFree(p.cast());
                s
            };
            Ok((flags, server))
        }
    }

    pub fn enable(host: &str, port: u16, bypass: &[&str]) -> Result<()> {
        let (flags, _) = query().unwrap_or((PROXY_TYPE_DIRECT, String::new()));
        let mut server = wide(&format!("{host}:{port}"));
        let mut bypass = wide(&super::wininet_bypass(bypass));
        let mut opts = [
            // 保留用户原有的「自动检测设置」「使用设置脚本」
            opt_dword(INTERNET_PER_CONN_FLAGS, flags | PROXY_TYPE_DIRECT | PROXY_TYPE_PROXY),
            opt_str(INTERNET_PER_CONN_PROXY_SERVER, &mut server),
            opt_str(INTERNET_PER_CONN_PROXY_BYPASS, &mut bypass),
        ];
        set(&mut opts)
    }

    /// 只更新排除列表（代理本身不动）。
    pub fn set_bypass(bypass: &[&str]) -> Result<()> {
        let mut bypass = wide(&super::wininet_bypass(bypass));
        set(&mut [opt_str(INTERNET_PER_CONN_PROXY_BYPASS, &mut bypass)])
    }

    pub fn disable() -> Result<()> {
        let (flags, _) = query()?;
        set(&mut [opt_dword(INTERNET_PER_CONN_FLAGS, (flags & !PROXY_TYPE_PROXY) | PROXY_TYPE_DIRECT)])
    }

    pub fn state() -> Result<SysProxyState> {
        let (flags, server) = query()?;
        let (host, port) = super::parse_server(&server);
        Ok(SysProxyState { enabled: flags & PROXY_TYPE_PROXY != 0, host, port })
    }
}

/// 把排除列表转成 WinINet 的写法：分号分隔；不认识 CIDR，按网段展开成通配符
/// （`192.168.0.0/16` → `192.168.*`，`172.16.0.0/12` → `172.16.*;…;172.31.*`）；
/// 末尾加 `<local>`（不含点的主机名直连）。
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn wininet_bypass(entries: &[&str]) -> String {
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        let e = e.trim();
        if e.is_empty() {
            continue;
        }
        match cidr_wildcards(e) {
            Some(list) => out.extend(list),
            None => out.push(e.to_owned()),
        }
    }
    out.push("<local>".into());
    out.dedup();
    out.join(";")
}

/// IPv4 网段展开成通配符；不是 IPv4 网段时返回 None（原样保留）。
fn cidr_wildcards(e: &str) -> Option<Vec<String>> {
    let (ip, prefix) = e.split_once('/')?;
    let ip: std::net::Ipv4Addr = ip.parse().ok()?;
    let prefix: u32 = prefix.parse().ok().filter(|p| *p <= 32)?;
    let o = ip.octets();
    let full = (prefix / 8) as usize;
    let rem = prefix % 8;
    let head = |n: usize| o[..n].iter().map(u8::to_string).collect::<Vec<_>>();
    if prefix == 32 {
        return Some(vec![ip.to_string()]);
    }
    if prefix == 0 {
        return Some(vec!["*".into()]);
    }
    if rem == 0 {
        let mut parts = head(full);
        parts.push("*".into());
        return Some(vec![parts.join(".")]);
    }
    // 下一个八位组按前缀里剩下的位展开
    let span = 1u32 << (8 - rem);
    let base = u32::from(o[full]) & !(span - 1);
    Some(
        (base..base + span)
            .map(|v| {
                let mut parts = head(full);
                parts.push(v.to_string());
                if full < 3 {
                    parts.push("*".into());
                }
                parts.join(".")
            })
            .collect(),
    )
}

/// 解析 WinINet 的代理服务器设置：`127.0.0.1:7890`，或按协议分开写的
/// `http=127.0.0.1:7890;https=…`（取 http 那一项）。
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn parse_server(s: &str) -> (String, u16) {
    let item = s
        .split(';')
        .map(str::trim)
        .find(|p| !p.contains('=') || p.starts_with("http="))
        .unwrap_or("");
    let item = item.strip_prefix("http=").unwrap_or(item);
    let item = item.strip_prefix("http://").unwrap_or(item);
    match item.rsplit_once(':') {
        Some((h, p)) => (h.to_owned(), p.parse().unwrap_or(0)),
        None => (item.to_owned(), 0),
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::*;
    pub fn set_bypass(_: &[&str]) -> Result<()> {
        Err(CoreError::Unsupported)
    }
    pub fn enable(_: &str, _: u16, _: &[&str]) -> Result<()> {
        Err(CoreError::Unsupported)
    }
    pub fn disable() -> Result<()> {
        Err(CoreError::Unsupported)
    }
    pub fn state() -> Result<SysProxyState> {
        Err(CoreError::Unsupported)
    }
}

pub use imp::{disable, enable, set_bypass, state};

/// 当前系统代理是否指向我们的端口。
pub fn points_to(port: u16) -> bool {
    state().is_ok_and(|s| {
        s.enabled && s.port == port && (s.host == "127.0.0.1" || s.host == "localhost")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wininet_bypass_expands_cidr() {
        let s = wininet_bypass(DEFAULT_BYPASS);
        let parts: Vec<&str> = s.split(';').collect();
        assert_eq!(&parts[..3], ["127.0.0.1", "localhost", "*.local"]);
        assert!(parts.contains(&"192.168.*") && parts.contains(&"10.*") && parts.contains(&"169.254.*"));
        // 172.16.0.0/12 → 172.16.* … 172.31.*
        let p172: Vec<&&str> = parts.iter().filter(|p| p.starts_with("172.")).collect();
        assert_eq!(p172.len(), 16);
        assert_eq!((*p172[0], *p172[15]), ("172.16.*", "172.31.*"));
        // 100.64.0.0/10 → 100.64.* … 100.127.*
        assert_eq!(parts.iter().filter(|p| p.starts_with("100.")).count(), 64);
        assert_eq!(parts.last(), Some(&"<local>"));
    }

    #[test]
    fn cidr_edge_cases() {
        assert_eq!(cidr_wildcards("1.2.3.4/32").unwrap(), ["1.2.3.4"]);
        assert_eq!(cidr_wildcards("1.2.3.0/24").unwrap(), ["1.2.3.*"]);
        assert_eq!(cidr_wildcards("1.2.3.0/30").unwrap(), ["1.2.3.0", "1.2.3.1", "1.2.3.2", "1.2.3.3"]);
        assert!(cidr_wildcards("fd00::/8").is_none());
        assert!(cidr_wildcards("example.com").is_none());
    }

    #[test]
    fn parse_wininet_server() {
        assert_eq!(parse_server("127.0.0.1:7890"), ("127.0.0.1".into(), 7890));
        assert_eq!(parse_server("ftp=x:1;http=127.0.0.1:7897;https=127.0.0.1:7897"), ("127.0.0.1".into(), 7897));
        assert_eq!(parse_server(""), (String::new(), 0));
    }
}
