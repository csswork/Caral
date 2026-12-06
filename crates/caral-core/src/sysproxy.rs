//! 系统代理。macOS 通过 `networksetup` 设置每个已启用网络服务的 HTTP/HTTPS/SOCKS 代理；
//! Windows（WinINet）在 M2 实现。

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

#[cfg(not(target_os = "macos"))]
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
