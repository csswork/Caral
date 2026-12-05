//! mihomo 内核进程：查找可执行文件、配置预检（-t）、启动、就绪等待、停止与崩溃残留清理。

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::controller::Controller;
use crate::error::{CoreError, Result};
use crate::paths::Paths;

/// geo 数据文件：GEOIP / GEOSITE 规则需要；缺失时 mihomo 会联网下载，国内常常失败，所以随包提供。
pub const GEO_FILES: &[&str] = &["Country.mmdb", "geoip.dat", "geosite.dat", "ASN.mmdb"];

fn usable(p: &Path) -> bool {
    // Clash Verge 安装包里可能有 0 字节的占位文件
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 1024 * 1024)
}

/// 查找内核：环境变量 MYCLASH_MIHOMO > 资源目录里的 mihomo > 开发目录 vendor/mihomo/mihomo。
pub fn find(resources: Option<&Path>) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("MYCLASH_MIHOMO") {
        c.push(p.into());
    }
    if let Some(r) = resources {
        c.push(r.join(if cfg!(windows) {
            "mihomo.exe"
        } else {
            "mihomo"
        }));
    }
    c.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/mihomo/mihomo"));
    c.into_iter().find(|p| usable(p))
}

/// 把 geo 数据放进工作目录（已存在则不动）。来源依次为资源目录、本机 Clash Verge 目录。
pub fn ensure_geo(run: &Path, resources: Option<&Path>) {
    let sources: Vec<PathBuf> = resources
        .map(Path::to_path_buf)
        .into_iter()
        .chain(crate::verge::default_dir())
        .collect();
    for f in GEO_FILES {
        let dst = run.join(f);
        if dst.exists() {
            continue;
        }
        if let Some(src) = sources.iter().map(|s| s.join(f)).find(|s| s.is_file()) {
            let _ = std::fs::copy(src, dst);
        }
    }
}

fn last_error(output: &str) -> String {
    output
        .lines()
        .rev()
        .find(|l| l.contains("level=error") || l.contains("level=fatal"))
        .and_then(|l| l.split("msg=").nth(1))
        .map(|m| m.trim().trim_matches('"').to_owned())
        .unwrap_or_else(|| "未知错误，详见内核日志".into())
}

/// 用 `mihomo -t` 预检配置，失败时返回内核给出的错误原因。
pub fn check(bin: &Path, paths: &Paths) -> Result<()> {
    let out = Command::new(bin)
        .arg("-t")
        .arg("-d")
        .arg(paths.run())
        .arg("-f")
        .arg(paths.config())
        .output()
        .map_err(|e| CoreError::CoreStart(e.to_string()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    if out.status.success() && text.contains("test is successful") {
        Ok(())
    } else {
        Err(CoreError::InvalidProfile(last_error(&text)))
    }
}

pub struct CoreProcess {
    child: Child,
    pub controller: Controller,
    pub started: Instant,
    pidfile: PathBuf,
}

/// 上次异常退出残留的内核进程会占着端口，启动前清理掉。
fn kill_stale(paths: &Paths) {
    #[cfg(unix)]
    if let Some(pid) = std::fs::read_to_string(paths.pidfile())
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
    {
        // 只杀确实是 mihomo 的进程，避免 pid 被系统复用后误杀
        let is_ours = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "comm="])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("mihomo"));
        if is_ours {
            let _ = Command::new("kill").arg(pid.to_string()).status();
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    let _ = std::fs::remove_file(paths.pidfile());
    let _ = std::fs::remove_file(paths.socket());
}

pub fn start(bin: &Path, paths: &Paths, secret: String) -> Result<CoreProcess> {
    kill_stale(paths);
    let log = std::fs::File::create(paths.core_log())?;
    let child = Command::new(bin)
        .arg("-d")
        .arg(paths.run())
        .arg("-f")
        .arg(paths.config())
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()
        .map_err(|e| CoreError::CoreStart(e.to_string()))?;
    std::fs::write(paths.pidfile(), child.id().to_string())?;

    let mut core = CoreProcess {
        child,
        controller: Controller::new(paths.socket(), secret),
        started: Instant::now(),
        pidfile: paths.pidfile(),
    };

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = core.child.try_wait()? {
            let log = std::fs::read_to_string(paths.core_log()).unwrap_or_default();
            return Err(CoreError::CoreStart(format!(
                "内核已退出（{status}）：{}",
                last_error(&log)
            )));
        }
        if core.controller.version().is_ok() {
            core.started = Instant::now();
            return Ok(core);
        }
        if Instant::now() > deadline {
            return Err(CoreError::CoreStart("等待内核就绪超时".into()));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

impl CoreProcess {
    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for CoreProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.pidfile);
        let _ = std::fs::remove_file(&self.controller.socket);
    }
}
