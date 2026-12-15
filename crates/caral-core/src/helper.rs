//! 虚拟网卡特权助手的安装、卸载与状态（macOS）。
//!
//! 安装通过系统自带的管理员授权对话框完成（用户自己输入密码，App 接触不到密码），只需一次。
//! 安装脚本以 base64 内联传给 osascript，不经过可被篡改的临时文件；复制后再校验 SHA-256，
//! 防止授权期间被替换。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use base64::Engine as _;
use caral_helper::{self as h, Client, Request};
use sha2::{Digest, Sha256};

use crate::error::{CoreError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelperState {
    NotInstalled,
    /// 已安装但版本与 App 不一致（或为其他用户安装），需要重新安装
    NeedsUpdate,
    Ready,
}

/// 助手正在运行、能正常应答，但版本与 App 不一致（App 更新后助手需要重新安装）。
/// 与 [`state`] 不同：助手暂时无应答（超时、连接失败）时返回 false，不当作需要更新。
pub fn version_mismatch() -> bool {
    matches!(
        Client::default().call(&Request::Ping, Duration::from_secs(3)),
        Ok(r) if r.ok && r.version.as_deref() != Some(h::VERSION)
    )
}

pub fn state() -> HelperState {
    match Client::default().call(&Request::Ping, Duration::from_secs(2)) {
        Ok(r) if r.ok && r.version.as_deref() == Some(h::VERSION) => HelperState::Ready,
        Ok(_) => HelperState::NeedsUpdate,
        Err(_) if Path::new(h::PLIST).exists() => HelperState::NeedsUpdate,
        Err(_) => HelperState::NotInstalled,
    }
}

/// 助手可执行文件：App 包内 Resources/caral-helper，开发时为 target/release/caral-helper。
fn helper_source(resources: Option<&Path>) -> Option<PathBuf> {
    resources
        .map(|r| r.join("caral-helper"))
        .into_iter()
        .chain(
            [PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/release/caral-helper")],
        )
        .find(|p| p.is_file())
}

fn sha256(p: &Path) -> Result<String> {
    let data = std::fs::read(p)?;
    Ok(Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// 单引号转义，用于拼接 shell 参数。
fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn run_as_admin(script: &str, prompt: &str) -> Result<()> {
    let b64 = base64::engine::general_purpose::STANDARD.encode(script);
    let prompt = prompt.replace(['"', '\\'], "");
    let apple = format!(
        "do shell script \"echo {b64} | /usr/bin/base64 -D | /bin/sh\" with administrator privileges with prompt \"{prompt}\""
    );
    let out = Command::new("/usr/bin/osascript")
        .args(["-e", &apple])
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if err.contains("-128") {
        return Err(CoreError::Cancelled);
    }
    Err(CoreError::Helper(err))
}

const PLIST_BODY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>dev.caral.helper</string>
  <key>ProgramArguments</key><array><string>/Library/PrivilegedHelperTools/dev.caral.helper</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardErrorPath</key><string>/Library/Application Support/CaralHelper/helper.log</string>
</dict>
</plist>
"#;

/// 安装或更新助手。`geo_dir` 中的 geo 数据会一并复制给助手使用。
pub fn install(
    resources: Option<&Path>,
    mihomo: &Path,
    geo_dir: &Path,
    prompt: &str,
) -> Result<()> {
    let helper =
        helper_source(resources).ok_or_else(|| CoreError::Helper("找不到助手程序".into()))?;
    let (sh, sm) = (sha256(&helper)?, sha256(mihomo)?);
    // SAFETY: getuid 无副作用
    let uid = unsafe { libc::getuid() };
    let script = format!(
        r#"set -e
H={hb}; M={hm}; D={data}; P={plist}
launchctl bootout system/{label} 2>/dev/null || true
mkdir -p /Library/PrivilegedHelperTools "$D/run"
cp {src_h} "$H"; cp {src_m} "$M"
chown root:wheel "$H" "$M"; chmod 755 "$H" "$M"
echo "{sh}  $H" | shasum -a 256 -c - >/dev/null || {{ rm -f "$H" "$M"; exit 1; }}
echo "{sm}  $M" | shasum -a 256 -c - >/dev/null || {{ rm -f "$H" "$M"; exit 1; }}
for f in Country.mmdb geoip.dat geosite.dat ASN.mmdb; do
  if [ -f {geo}/"$f" ]; then cp {geo}/"$f" "$D/run/$f"; fi
done
echo {uid} > "$D/allowed_uid"
chown -R root:wheel "$D"; chmod 755 "$D" "$D/run"
cat > "$P" <<'PLIST'
{PLIST_BODY}PLIST
chown root:wheel "$P"; chmod 644 "$P"
launchctl bootstrap system "$P"
"#,
        hb = q(h::HELPER_BIN),
        hm = q(h::HELPER_MIHOMO),
        data = q(h::DATA_DIR),
        plist = q(h::PLIST),
        label = h::LABEL,
        src_h = q(&helper.to_string_lossy()),
        src_m = q(&mihomo.to_string_lossy()),
        geo = q(&geo_dir.to_string_lossy()),
    );
    run_as_admin(&script, prompt)?;

    let deadline = Instant::now() + Duration::from_secs(8);
    while state() != HelperState::Ready {
        if Instant::now() > deadline {
            return Err(CoreError::Helper("助手已安装但没有响应".into()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

pub fn uninstall(prompt: &str) -> Result<()> {
    let script = format!(
        "launchctl bootout system/{} 2>/dev/null || true\nrm -f {} {} {}\nrm -rf {}\nrm -f {} {}\n",
        h::LABEL,
        q(h::PLIST),
        q(h::HELPER_BIN),
        q(h::HELPER_MIHOMO),
        q(h::DATA_DIR),
        q(h::CONTROL_SOCKET),
        q(h::API_SOCKET),
    );
    run_as_admin(&script, prompt)
}

/// 由助手以 root 运行的内核。
pub struct HelperCore {
    client: Client,
    pub controller: crate::controller::Controller,
    pub started: Instant,
    /// 连续查询内核状态失败（超时、连不上助手）的次数
    failures: u32,
}

/// 连续这么多次查不到状态才认定内核已不可用。状态每秒查一次，单次最多等 [`STATUS_TIMEOUT`]，
/// 助手偶尔忙于其他请求或系统短暂卡顿时不会误判为内核退出、把正常运行的内核停掉。
const MAX_STATUS_FAILURES: u32 = 10;
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

impl HelperCore {
    pub fn start(config_yaml: String, secret: String) -> Result<Self> {
        let client = Client::default();
        let r = client
            .call(
                &Request::Start {
                    config: config_yaml,
                },
                Duration::from_secs(30),
            )
            .map_err(|e| CoreError::Helper(e.to_string()))?;
        if !r.ok {
            return Err(CoreError::CoreStart(r.error.unwrap_or_default()));
        }
        let controller = crate::controller::Controller::new(h::API_SOCKET.into(), secret);
        let deadline = Instant::now() + Duration::from_secs(5);
        while controller.version().is_err() {
            if Instant::now() > deadline {
                let _ = client.call(&Request::Stop, Duration::from_secs(5));
                return Err(CoreError::CoreStart("等待内核就绪超时".into()));
            }
            std::thread::sleep(Duration::from_millis(80));
        }
        crate::applog::log("助手已启动虚拟网卡内核");
        Ok(Self {
            client,
            controller,
            started: Instant::now(),
            failures: 0,
        })
    }

    /// 运行中替换配置：助手约束并预检后热重载，不重启内核、不重建虚拟网卡。
    /// 失败时内核继续按原配置运行。
    pub fn reload(&self, config_yaml: String) -> Result<()> {
        let r = self
            .client
            .call(&Request::Reload { config: config_yaml }, Duration::from_secs(90))
            .map_err(|e| CoreError::Helper(e.to_string()))?;
        if r.ok {
            Ok(())
        } else {
            Err(CoreError::InvalidProfile(r.error.unwrap_or_default()))
        }
    }

    /// 内核是否仍在运行。只有助手明确回答「未运行」才返回 false；
    /// 查询本身失败时先当作仍在运行，连续失败 [`MAX_STATUS_FAILURES`] 次才放弃。
    pub fn is_alive(&mut self) -> bool {
        match self.client.call(&Request::Status, STATUS_TIMEOUT) {
            Ok(r) if r.running == Some(true) => {
                if self.failures > 0 {
                    crate::applog::log(format!("助手恢复应答（此前连续 {} 次查询失败）", self.failures));
                    self.failures = 0;
                }
                true
            }
            Ok(r) if r.running == Some(false) => {
                crate::applog::log("助手报告虚拟网卡内核已不在运行");
                false
            }
            other => {
                self.failures += 1;
                let why = match other {
                    Ok(r) => format!("应答异常：{}", r.error.unwrap_or_default()),
                    Err(e) => e.to_string(),
                };
                crate::applog::log(format!(
                    "查询内核状态失败（第 {}/{} 次）：{why}",
                    self.failures, MAX_STATUS_FAILURES
                ));
                self.failures < MAX_STATUS_FAILURES
            }
        }
    }
}

/// 经助手写入 /etc/hosts 中由 Caral 管理的一段。
pub fn write_hosts(content: &str, remove_switchhosts: bool) -> Result<()> {
    if state() != HelperState::Ready {
        return Err(CoreError::HelperRequired);
    }
    let r = Client::default()
        .call(
            &Request::WriteHosts { content: content.to_owned(), remove_switchhosts },
            Duration::from_secs(15),
        )
        .map_err(|e| CoreError::Helper(e.to_string()))?;
    if r.ok { Ok(()) } else { Err(CoreError::Helper(r.error.unwrap_or_default())) }
}

/// 让助手停止它正在运行的内核（上次 App 异常退出、留下虚拟网卡模式的内核时用）。
pub fn stop_core() {
    let client = Client::default();
    let running = client
        .call(&Request::Status, Duration::from_secs(2))
        .is_ok_and(|r| r.running == Some(true));
    if running {
        crate::applog::log("发现上次遗留的虚拟网卡内核，请助手停止");
        let _ = client.call(&Request::Stop, Duration::from_secs(10));
    }
}

impl Drop for HelperCore {
    fn drop(&mut self) {
        match self.client.call(&Request::Stop, Duration::from_secs(10)) {
            Ok(r) if r.ok => crate::applog::log("已请助手停止虚拟网卡内核"),
            Ok(r) => crate::applog::log(format!("请助手停止内核失败：{}", r.error.unwrap_or_default())),
            Err(e) => crate::applog::log(format!("请助手停止内核失败：{e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::q;

    #[test]
    fn shell_quoting() {
        assert_eq!(q("/Applications/My App.app"), "'/Applications/My App.app'");
        assert_eq!(q("a'b"), r"'a'\''b'");
    }
}
