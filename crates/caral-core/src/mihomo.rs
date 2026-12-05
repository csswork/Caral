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

/// 查找内核：环境变量 CARAL_MIHOMO > 资源目录里的 mihomo > 开发目录 vendor/mihomo/mihomo。
pub fn find(resources: Option<&Path>) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("CARAL_MIHOMO") {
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

/// App 被强制结束或崩溃时，内核进程会留下来继续占着端口。启动引擎和启动内核前都清理一次。
/// 返回是否结束了残留进程。
pub fn kill_stale(paths: &Paths) -> bool {
    let mut killed = false;
    #[cfg(unix)]
    if let Some(pid) = std::fs::read_to_string(paths.pidfile())
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .filter(|&pid| pid > 1)
        && is_our_core(pid, paths)
    {
        // 先礼后兵：正常结束，2 秒内没退出再强制结束
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let deadline = Instant::now() + Duration::from_secs(2);
        while alive(pid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        if alive(pid) {
            unsafe { libc::kill(pid, libc::SIGKILL) };
            std::thread::sleep(Duration::from_millis(100));
        }
        killed = true;
    }
    let _ = std::fs::remove_file(paths.pidfile());
    let _ = std::fs::remove_file(paths.socket());
    killed
}

/// 这个 pid 确实是本数据目录启动、且已无人管理的 mihomo。
/// pid 可能被系统复用，也可能是其他软件（如另一个客户端）的 mihomo；
/// 父进程还在（比如同一数据目录开了两个 App）时也不动它。
#[cfg(unix)]
fn is_our_core(pid: i32, paths: &Paths) -> bool {
    let Ok(out) = Command::new("ps").args(["-p", &pid.to_string(), "-o", "ppid=,command="]).output() else {
        return false;
    };
    let line = String::from_utf8_lossy(&out.stdout);
    let Some((ppid, cmd)) = line.trim().split_once(' ') else {
        return false;
    };
    let orphaned = ppid.trim() == "1";
    orphaned && cmd.contains("mihomo") && cmd.contains(&format!("-d {}", paths.run().display()))
}

#[cfg(unix)]
fn alive(pid: i32) -> bool {
    // 信号 0 只检查进程是否存在；已退出但未被回收（僵尸）的也算不存在
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "stat="])
        .output()
        .is_ok_and(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            !s.trim().is_empty() && !s.trim_start().starts_with('Z')
        })
}

pub fn start(bin: &Path, paths: &Paths, secret: String) -> Result<CoreProcess> {
    let _ = kill_stale(paths);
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// 用一个名为 mihomo 的脚本冒充内核。`detached` 为 true 时让它脱离父进程（模拟 App 被强制结束）。
    fn fake_core(dir: &Path, run: &Path, detached: bool) -> (i32, Option<Child>) {
        let bin = dir.join("mihomo");
        std::fs::write(&bin, "#!/bin/sh\nwhile :; do sleep 0.1; done\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        if detached {
            let out = Command::new("sh")
                .arg("-c")
                .arg(format!("'{}' -d '{}' -f x >/dev/null 2>&1 & echo $!", bin.display(), run.display()))
                .output()
                .unwrap();
            let pid: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
            // 等它被系统接管（父进程变为 1）
            let deadline = Instant::now() + Duration::from_secs(3);
            while Instant::now() < deadline {
                let o = Command::new("ps").args(["-p", &pid.to_string(), "-o", "ppid="]).output().unwrap();
                if String::from_utf8_lossy(&o.stdout).trim() == "1" {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            (pid, None)
        } else {
            let child = Command::new(&bin).arg("-d").arg(run).arg("-f").arg("x").spawn().unwrap();
            (child.id() as i32, Some(child))
        }
    }

    #[test]
    fn kills_only_orphaned_core_of_this_data_dir() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path().join("data"));
        paths.ensure().unwrap();
        let other = Paths::new(dir.path().join("other"));
        other.ensure().unwrap();

        // 其他数据目录的残留内核：不动
        let (foreign, _) = fake_core(dir.path(), &other.run(), true);
        std::fs::write(paths.pidfile(), foreign.to_string()).unwrap();
        assert!(!kill_stale(&paths));
        assert!(alive(foreign));
        unsafe { libc::kill(foreign, libc::SIGKILL) };

        // 父进程还在（同一数据目录开了两个 App）：不动
        let (pid, child) = fake_core(dir.path(), &paths.run(), false);
        std::fs::write(paths.pidfile(), pid.to_string()).unwrap();
        assert!(!kill_stale(&paths));
        assert!(alive(pid));
        let mut child = child.unwrap();
        let _ = child.kill();
        let _ = child.wait();

        // 本数据目录、已无人管理的残留内核：结束它，并清掉 pid 文件
        let (stale, _) = fake_core(dir.path(), &paths.run(), true);
        std::fs::write(paths.pidfile(), stale.to_string()).unwrap();
        assert!(kill_stale(&paths));
        assert!(!alive(stale));
        assert!(!paths.pidfile().exists());

        // 没有 pid 文件时什么也不做
        assert!(!kill_stale(&paths));
    }
}
