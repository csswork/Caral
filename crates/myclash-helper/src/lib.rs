//! App 与特权助手之间的协议、固定路径和客户端。
//!
//! 助手有两个 Unix socket，都会校验连接方的 uid（只允许安装助手的那个用户和 root）：
//! - 控制 socket：一行 JSON 请求 → 一行 JSON 响应（启动 / 停止 / 状态 / 版本）
//! - 接口 socket：转发 mihomo 控制接口，但只放行白名单内的请求（见 [`api_allowed`]）

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const LABEL: &str = "dev.myclash.helper";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const HELPER_BIN: &str = "/Library/PrivilegedHelperTools/dev.myclash.helper";
pub const HELPER_MIHOMO: &str = "/Library/PrivilegedHelperTools/dev.myclash.mihomo";
pub const PLIST: &str = "/Library/LaunchDaemons/dev.myclash.helper.plist";
pub const DATA_DIR: &str = "/Library/Application Support/MyClashHelper";
pub const CONTROL_SOCKET: &str = "/var/run/dev.myclash.helper.sock";
pub const API_SOCKET: &str = "/var/run/dev.myclash.api.sock";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Ping,
    /// 以 root 启动内核（开启虚拟网卡）。config 为 App 生成的运行配置，助手会再做一遍强制约束。
    Start {
        config: String,
    },
    Stop,
    Status,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok() -> Self {
        Self {
            ok: true,
            ..Self::default()
        }
    }
    pub fn err(e: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(e.into()),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct Client {
    pub socket: PathBuf,
}

impl Default for Client {
    fn default() -> Self {
        Self {
            socket: CONTROL_SOCKET.into(),
        }
    }
}

impl Client {
    pub fn new(socket: impl AsRef<Path>) -> Self {
        Self {
            socket: socket.as_ref().to_path_buf(),
        }
    }

    pub fn call(&self, req: &Request, timeout: Duration) -> std::io::Result<Response> {
        let mut s = UnixStream::connect(&self.socket)?;
        s.set_read_timeout(Some(timeout))?;
        s.set_write_timeout(Some(Duration::from_secs(10)))?;
        let mut line = serde_json::to_string(req)?;
        line.push('\n');
        s.write_all(line.as_bytes())?;
        let mut resp = String::new();
        BufReader::new(s).read_line(&mut resp)?;
        serde_json::from_str(&resp)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// 接口白名单：只放行 App 实际用到、且不能改变内核行为边界的请求。
/// 明确拒绝：重载配置（PUT /configs）、升级内核/面板/geo（/upgrade）、重启（/restart）、
/// 修改除 mode 以外的配置、调试接口等——这些都可能被用来以 root 身份读写任意文件。
pub fn api_allowed(method: &str, path: &str, body: &[u8]) -> bool {
    let p = path.split('?').next().unwrap_or("");
    let seg: Vec<&str> = p.trim_start_matches('/').split('/').collect();
    match (method, seg.as_slice()) {
        ("GET", ["version"]) | ("GET", ["proxies"]) | ("GET", ["traffic"]) => true,
        ("DELETE", ["connections"]) => true,
        ("PUT", ["proxies", name]) => {
            !name.is_empty() && body_is(body, |o| o.len() == 1 && o["name"].is_string())
        }
        ("GET", ["proxies", name, "delay"]) | ("GET", ["group", name, "delay"]) => !name.is_empty(),
        ("PATCH", ["configs"]) => body_is(body, |o| {
            o.len() == 1
                && matches!(
                    o.get("mode").and_then(|m| m.as_str()),
                    Some("rule" | "global" | "direct")
                )
        }),
        _ => false,
    }
}

fn body_is(
    body: &[u8],
    check: impl Fn(&serde_json::Map<String, serde_json::Value>) -> bool,
) -> bool {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.as_object().map(&check))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist() {
        assert!(api_allowed("GET", "/version", b""));
        assert!(api_allowed(
            "GET",
            "/group/%F0%9F%9A%80/delay?url=x&timeout=5000",
            b""
        ));
        assert!(api_allowed("PUT", "/proxies/G", br#"{"name":"HK"}"#));
        assert!(api_allowed("PATCH", "/configs", br#"{"mode":"global"}"#));

        assert!(!api_allowed(
            "PUT",
            "/configs?force=true",
            br#"{"path":"/tmp/evil.yaml"}"#
        ));
        assert!(!api_allowed(
            "PATCH",
            "/configs",
            br#"{"mode":"rule","tun":{"enable":false}}"#
        ));
        assert!(!api_allowed("PATCH", "/configs", br#"{"mode":"evil"}"#));
        assert!(!api_allowed("POST", "/upgrade", b""));
        assert!(!api_allowed("POST", "/restart", b""));
        assert!(!api_allowed("PUT", "/proxies/G", br#"{"name":"HK","x":1}"#));
        assert!(!api_allowed("GET", "/debug/pprof", b""));
    }

    #[test]
    fn protocol_roundtrip() {
        let j = serde_json::to_string(&Request::Start {
            config: "a: 1".into(),
        })
        .unwrap();
        assert_eq!(j, r#"{"op":"start","config":"a: 1"}"#);
        let r: Response = serde_json::from_str(r#"{"ok":true,"version":"0.1.0"}"#).unwrap();
        assert_eq!(r.version.as_deref(), Some("0.1.0"));
    }
}
