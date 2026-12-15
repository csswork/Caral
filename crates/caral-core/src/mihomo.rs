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
        } else if cfg!(target_os = "android") {
            // 安卓只允许执行 APK 原生库目录里的文件，内核以 libmihomo.so 的名字打包进去
            "libmihomo.so"
        } else {
            "mihomo"
        }));
    }
    c.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(if cfg!(windows) {
        "../../vendor/mihomo/mihomo.exe"
    } else {
        "../../vendor/mihomo/mihomo"
    }));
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

/// 启动内核用的命令。Windows 上界面程序没有控制台，不加 CREATE_NO_WINDOW 会闪出一个黑窗口。
fn command(bin: &Path) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// 用 `mihomo -t` 预检配置，失败时返回内核给出的错误原因。
pub fn check(bin: &Path, paths: &Paths) -> Result<()> {
    let out = command(bin)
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
    #[allow(unused_mut)]
    let mut killed = false;
    #[cfg(windows)]
    if let Some(pid) = std::fs::read_to_string(paths.pidfile())
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&pid| pid > 4)
    {
        killed = win::kill_orphan_core(pid);
    }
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
    let Some(p) = proc_info(pid) else {
        return false;
    };
    let orphaned = p.ppid == 1;
    orphaned && p.cmd.contains("mihomo") && p.cmd.contains(&format!("-d {}", paths.run().display()))
}

#[cfg(unix)]
fn alive(pid: i32) -> bool {
    // 信号 0 只检查进程是否存在；已退出但未被回收（僵尸）的也算不存在
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    proc_info(pid).is_some_and(|p| p.state != 'Z')
}

/// 进程的父进程号、状态字母与命令行。
#[cfg(unix)]
struct ProcInfo {
    ppid: i32,
    state: char,
    cmd: String,
}

/// macOS：没有 /proc，用 ps 读取。
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
fn proc_info(pid: i32) -> Option<ProcInfo> {
    let out = Command::new("ps").args(["-p", &pid.to_string(), "-o", "ppid=,stat=,command="]).output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout);
    let mut it = line.trim().splitn(3, char::is_whitespace).filter(|s| !s.is_empty());
    let ppid = it.next()?.trim().parse().ok()?;
    let state = it.next()?.chars().next()?;
    let cmd = it.next().unwrap_or("").trim_start().to_owned();
    Some(ProcInfo { ppid, state, cmd })
}

/// Linux / 安卓：读 /proc（安卓的 toybox ps 参数与 macOS 不同，不能依赖）。
#[cfg(any(target_os = "linux", target_os = "android"))]
fn proc_info(pid: i32) -> Option<ProcInfo> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    parse_proc(&stat, &cmdline)
}

/// `/proc/<pid>/stat` 形如 `123 (mihomo) S 1 ...`；进程名可能含空格和括号，以最后一个 `)` 为界。
#[cfg(unix)]
#[cfg_attr(not(any(target_os = "linux", target_os = "android", test)), allow(dead_code))]
fn parse_proc(stat: &str, cmdline: &[u8]) -> Option<ProcInfo> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let mut f = rest.split_whitespace();
    let state = f.next()?.chars().next()?;
    let ppid = f.next()?.parse().ok()?;
    let cmd = cmdline
        .split(|&b| b == 0)
        .filter(|a| !a.is_empty())
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    Some(ProcInfo { ppid, state, cmd })
}

/// 等内核里的虚拟网卡开始工作。网卡启动失败时内核进程并不退出（只记一条错误日志），
/// 不检查的话界面会显示「已连接」，实际上所有流量都进了一个没人处理的网卡。
/// 成功以控制接口里 `tun.enable` 为准（不受日志级别影响）；失败看错误日志，好把原因告诉用户。
pub fn wait_tun(paths: &Paths, ctl: &Controller, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        if ctl.tun_enabled().unwrap_or(false) {
            return Ok(());
        }
        let log = std::fs::read_to_string(paths.core_log()).unwrap_or_default();
        if let Some(line) = log.lines().find(|l| l.contains("Start TUN listening error")) {
            let msg = line.split("msg=").nth(1).unwrap_or(line).trim().trim_matches('"');
            return Err(CoreError::CoreStart(msg.to_owned()));
        }
        if Instant::now() > deadline {
            return Err(CoreError::CoreStart("等待虚拟网卡就绪超时".into()));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// `inherit_fd`：安卓 VpnService 建立的虚拟网卡。去掉它的 CLOEXEC 标志，让内核进程继承同一个编号，
/// 配置里的 `tun.file-descriptor` 指向它。调用方在内核启动后关闭自己那份。
pub fn start(bin: &Path, paths: &Paths, secret: String, inherit_fd: Option<i32>) -> Result<CoreProcess> {
    let _ = kill_stale(paths);
    #[cfg(unix)]
    if let Some(fd) = inherit_fd {
        // SAFETY：只修改一个由调用方持有、仍然打开的描述符的标志位
        if unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } != 0 {
            return Err(CoreError::CoreStart(format!(
                "无法把虚拟网卡交给内核：{}",
                std::io::Error::last_os_error()
            )));
        }
    }
    #[cfg(not(unix))]
    let _ = inherit_fd;
    // 保留上一次的内核日志（core.log.1），内核异常退出后重连也不会把现场覆盖掉
    let _ = std::fs::rename(paths.core_log(), paths.core_log().with_extension("log.1"));
    let log = std::fs::File::create(paths.core_log())?;
    let child = command(bin)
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
    // Windows 没有「父进程退出时结束子进程」的信号：把内核放进 App 持有的 Job 对象，
    // App 崩溃或被强制结束时系统关闭 Job 句柄，内核随之结束，不会残留占着端口
    #[cfg(windows)]
    win::bind_to_app(&child);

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
        match self.child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                crate::applog::log(format!("内核进程已退出：{status}"));
                false
            }
            Err(e) => {
                crate::applog::log(format!("无法查询内核进程状态：{e}"));
                false
            }
        }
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

/// Windows：Job 对象与残留内核清理。
#[cfg(windows)]
mod win {
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null;
    use std::sync::OnceLock;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
    };

    struct Job(HANDLE);
    // SAFETY：Job 句柄只用于 AssignProcessToJobObject，可在线程间共享
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    /// 整个 App 进程共用一个 Job，句柄故意不关闭：App 退出时由系统关闭并结束其中所有进程。
    fn job() -> Option<HANDLE> {
        static JOB: OnceLock<Option<Job>> = OnceLock::new();
        JOB.get_or_init(|| {
            // SAFETY：创建匿名 Job 并设置限制，结构体全零后只设置一个标志位
            unsafe {
                let h = CreateJobObjectW(null(), null());
                if h.is_null() {
                    return None;
                }
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                ) == 0
                {
                    CloseHandle(h);
                    return None;
                }
                Some(Job(h))
            }
        })
        .as_ref()
        .map(|j| j.0)
    }

    pub fn bind_to_app(child: &std::process::Child) {
        if let Some(j) = job() {
            // SAFETY：子进程句柄由 Child 持有，此时仍然有效
            unsafe { AssignProcessToJobObject(j, child.as_raw_handle() as HANDLE) };
        }
    }

    /// 返回 (可执行文件名, 父进程是否还在)；进程不存在时返回 None。
    fn process_entry(pid: u32) -> Option<(String, bool)> {
        // SAFETY：快照句柄用完即关；PROCESSENTRY32W 按要求设置 dwSize
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut found = None;
            let mut entries = Vec::new();
            let mut ok = Process32FirstW(snap, &mut e) != 0;
            while ok {
                entries.push(e.th32ProcessID);
                if e.th32ProcessID == pid {
                    let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                    found = Some((String::from_utf16_lossy(&e.szExeFile[..len]), e.th32ParentProcessID));
                }
                ok = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
            let (name, ppid) = found?;
            Some((name, entries.contains(&ppid)))
        }
    }

    /// 结束上次留下的内核：必须确实是 mihomo，且启动它的 App 已经不在了
    /// （同一数据目录开了两个 App 时不动另一个的内核）。
    pub fn kill_orphan_core(pid: u32) -> bool {
        let Some((name, parent_alive)) = process_entry(pid) else {
            return false;
        };
        if !name.to_ascii_lowercase().starts_with("mihomo") || parent_alive {
            return false;
        }
        // SAFETY：打开、结束、等待、关闭同一个进程句柄
        unsafe {
            let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                return false;
            }
            let ok = TerminateProcess(h, 1) != 0;
            WaitForSingleObject(h, Duration::from_secs(2).as_millis() as u32);
            CloseHandle(h);
            ok
        }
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
    fn parses_proc_stat_with_odd_process_names() {
        let p = parse_proc("4242 (mi (ho) mo) S 1 4242 4242 0 -1", b"/data/app/lib/libmihomo.so\0-d\0/data/run\0").unwrap();
        assert_eq!((p.ppid, p.state), (1, 'S'));
        assert_eq!(p.cmd, "/data/app/lib/libmihomo.so -d /data/run");
        assert_eq!(parse_proc("7 (x) Z 300", b"").unwrap().state, 'Z');
        assert!(parse_proc("garbage", b"").is_none());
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
