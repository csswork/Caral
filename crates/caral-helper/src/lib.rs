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

pub const LABEL: &str = "dev.caral.helper";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const HELPER_BIN: &str = "/Library/PrivilegedHelperTools/dev.caral.helper";
pub const HELPER_MIHOMO: &str = "/Library/PrivilegedHelperTools/dev.caral.mihomo";
pub const PLIST: &str = "/Library/LaunchDaemons/dev.caral.helper.plist";
pub const DATA_DIR: &str = "/Library/Application Support/CaralHelper";
pub const CONTROL_SOCKET: &str = "/var/run/dev.caral.helper.sock";
pub const API_SOCKET: &str = "/var/run/dev.caral.api.sock";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Ping,
    /// 以 root 启动内核（开启虚拟网卡）。config 为 App 生成的运行配置，助手会再做一遍强制约束。
    Start {
        config: String,
    },
    Stop,
    /// 内核运行中替换配置（改规则、切订阅等），不重启内核、不重建虚拟网卡。
    /// 助手做与 Start 相同的强制约束并以 root 预检，通过后经内核私有 socket 热重载；
    /// 预检或重载失败时内核继续按原配置运行。
    Reload {
        config: String,
    },
    Status,
    /// 写入 /etc/hosts 中由 Caral 管理的一段（其余内容原样保留）。助手逐行校验格式，
    /// 写入后刷新系统 DNS 缓存。`remove_switchhosts`：同时移除 SwitchHosts 写入的那一段（接管后避免重复）。
    WriteHosts {
        content: String,
        #[serde(default)]
        remove_switchhosts: bool,
    },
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

// ---------- hosts ----------

pub const HOSTS_PATH: &str = "/etc/hosts";
pub const HOSTS_BEGIN: &str = "# --- CARAL HOSTS BEGIN (managed by Caral, do not edit) ---";
pub const HOSTS_END: &str = "# --- CARAL HOSTS END ---";
/// SwitchHosts 写入内容的起始标记，它的内容一直到文件末尾
pub const SWITCHHOSTS_MARK: &str = "# --- SWITCHHOSTS_CONTENT_START ---";
/// 管理段的大小上限
pub const MAX_HOSTS_BLOCK: usize = 4 * 1024 * 1024;

fn valid_hostname(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && !h.starts_with('-')
        && !h.starts_with('.')
}

/// hosts 的一行：空行、注释，或「IP 主机名… [# 注释]」。
pub fn hosts_line_ok(line: &str) -> bool {
    if line.chars().any(|c| c.is_control() && c != '\t') {
        return false;
    }
    let body = line.split('#').next().unwrap_or("").trim();
    if body.is_empty() {
        return true;
    }
    let mut parts = body.split_whitespace();
    let ip_ok = parts.next().is_some_and(|ip| ip.parse::<std::net::IpAddr>().is_ok());
    let names: Vec<&str> = parts.collect();
    ip_ok && !names.is_empty() && names.iter().all(|h| valid_hostname(h))
}

/// 校验管理段内容：大小受限、每行合法、不含管理段标记（防止伪造边界）。
pub fn validate_hosts_block(content: &str) -> Result<(), String> {
    if content.len() > MAX_HOSTS_BLOCK {
        return Err("hosts 内容过大".into());
    }
    for (i, line) in content.lines().enumerate() {
        if line.contains(HOSTS_BEGIN) || line.contains(HOSTS_END) || line.contains(SWITCHHOSTS_MARK) {
            return Err(format!("第 {} 行包含保留的标记", i + 1));
        }
        if !hosts_line_ok(line) {
            return Err(format!("第 {} 行格式不正确", i + 1));
        }
    }
    Ok(())
}

/// 用新的管理段替换现有文件中的管理段；其余行原样保留。内容为空时移除管理段。
pub fn merge_hosts(current: &str, block: &str, remove_switchhosts: bool) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut in_block = false;
    for line in current.lines() {
        if line.trim() == HOSTS_BEGIN {
            in_block = true;
            continue;
        }
        if in_block {
            if line.trim() == HOSTS_END {
                in_block = false;
            }
            continue;
        }
        if remove_switchhosts && line.trim() == SWITCHHOSTS_MARK {
            break; // SwitchHosts 的内容一直到文件末尾
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let mut s = out.join("\n");
    let block = block.trim_end();
    if !block.is_empty() {
        s.push_str("\n\n");
        s.push_str(HOSTS_BEGIN);
        s.push('\n');
        s.push_str(block);
        s.push('\n');
        s.push_str(HOSTS_END);
    }
    s.push('\n');
    s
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
        ("GET", ["version"]) | ("GET", ["proxies"]) | ("GET", ["traffic"]) | ("GET", ["memory"]) => true,
        // 只读：规则、规则集状态、连接列表、警告日志（用于连接记录里的失败原因）
        ("GET", ["rules"]) | ("GET", ["providers", "rules"]) | ("GET", ["connections"]) | ("GET", ["logs"]) => true,
        // 断开全部或单条连接
        ("DELETE", ["connections"]) => true,
        ("DELETE", ["connections", id]) => !id.is_empty(),
        // 更新订阅里已声明的规则集（来源与保存路径由配置决定，生成配置时已限制在数据目录内）
        ("PUT", ["providers", "rules", name]) => !name.is_empty() && body.iter().all(u8::is_ascii_whitespace),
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
        assert!(api_allowed("GET", "/rules", b""));
        assert!(api_allowed("GET", "/providers/rules", b""));
        assert!(api_allowed("PUT", "/providers/rules/cn", b""));
        assert!(!api_allowed("PUT", "/providers/rules/cn", br#"{"url":"http://evil"}"#));
        assert!(!api_allowed("PUT", "/providers/proxies/x", b""));
        assert!(api_allowed("GET", "/connections", b""));
        assert!(api_allowed("DELETE", "/connections/abc-123", b""));
        assert!(api_allowed("GET", "/logs?level=warning", b""));
        assert!(!api_allowed("DELETE", "/connections/", b""));
    }

    #[test]
    fn protocol_roundtrip() {
        let j = serde_json::to_string(&Request::Start {
            config: "a: 1".into(),
        })
        .unwrap();
        assert_eq!(j, r#"{"op":"start","config":"a: 1"}"#);
        let j = serde_json::to_string(&Request::Reload {
            config: "a: 1".into(),
        })
        .unwrap();
        assert_eq!(j, r#"{"op":"reload","config":"a: 1"}"#);
        let r: Response = serde_json::from_str(r#"{"ok":true,"version":"0.1.0"}"#).unwrap();
        assert_eq!(r.version.as_deref(), Some("0.1.0"));
    }

    #[test]
    fn hosts_lines_are_validated() {
        for ok in ["", "   ", "# 注释", "127.0.0.1 a.test b.test", "::1 localhost # x", "10.0.0.1\tdev.local"] {
            assert!(hosts_line_ok(ok), "{ok:?}");
        }
        for bad in ["a.test 1.2.3.4", "1.2.3.4", "1.2.3.4 bad/host", "1.2.3.4 -x.com", "1.2.3.4 a.com\u{0}"] {
            assert!(!hosts_line_ok(bad), "{bad:?}");
        }
        assert!(validate_hosts_block(&format!("1.2.3.4 a.com\n{HOSTS_END}\n6.6.6.6 evil.com")).is_err());
        assert!(validate_hosts_block("1.2.3.4 a.com\n# x\n").is_ok());
    }

    #[test]
    fn hosts_block_replaces_only_its_own_section() {
        let sys = "##\n127.0.0.1 localhost\n::1 localhost\n";
        let once = merge_hosts(sys, "1.2.3.4 a.test", false);
        assert!(once.starts_with("##\n127.0.0.1 localhost\n::1 localhost\n\n"));
        assert!(once.contains(&format!("{HOSTS_BEGIN}\n1.2.3.4 a.test\n{HOSTS_END}\n")));
        let twice = merge_hosts(&once, "5.6.7.8 b.test", false);
        assert!(!twice.contains("a.test") && twice.contains("b.test"));
        assert_eq!(merge_hosts(&twice, "", false), "##\n127.0.0.1 localhost\n::1 localhost\n");
        // 系统行写在管理段之后也保留
        let after = format!("{once}10.0.0.1 keep.me\n");
        assert!(merge_hosts(&after, "", false).contains("keep.me"));
        // 接管 SwitchHosts：移除它那一段
        let sh = format!("{sys} \n{SWITCHHOSTS_MARK}\n9.9.9.9 old.test\n");
        let merged = merge_hosts(&sh, "1.1.1.1 new.test", true);
        assert!(!merged.contains("old.test") && !merged.contains("SWITCHHOSTS") && merged.contains("new.test"));
        assert!(merge_hosts(&sh, "1.1.1.1 new.test", false).contains("old.test"));
    }
}
