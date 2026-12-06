//! Caral 特权助手守护进程（由 launchd 以 root 启动）。
//!
//! 职责：按强制约束后的配置以 root 运行 mihomo（开启虚拟网卡）、停止它、
//! 把 App 的控制请求按白名单转发给内核，以及写入 /etc/hosts 中由 Caral 管理的一段。
//! 它不下载任何东西；除写 hosts 后刷新 DNS 缓存的两个固定系统命令外，不执行任何命令。
//!
//! 测试时可用参数覆盖路径并以普通用户运行：
//!   --socket <p> --api-socket <p> --root <dir> --mihomo <bin> --allowed-uid <uid> --no-tun --hosts <file>

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use caral_helper::{
    API_SOCKET, CONTROL_SOCKET, DATA_DIR, HELPER_MIHOMO, HOSTS_PATH, Request, Response, VERSION, api_allowed,
    merge_hosts, validate_hosts_block,
};
use serde_yaml_ng::Mapping;

/// 单个请求（含配置）的大小上限。
const MAX_REQUEST: u64 = 32 * 1024 * 1024;

struct Opts {
    socket: PathBuf,
    api_socket: PathBuf,
    root: PathBuf,
    mihomo: PathBuf,
    allowed_uid: u32,
    tun: bool,
    hosts: PathBuf,
}

impl Opts {
    fn run_dir(&self) -> PathBuf {
        self.root.join("run")
    }
    fn core_socket(&self) -> PathBuf {
        self.run_dir().join("core.sock")
    }
}

fn parse_opts() -> Opts {
    let mut o = Opts {
        socket: CONTROL_SOCKET.into(),
        api_socket: API_SOCKET.into(),
        root: DATA_DIR.into(),
        mihomo: HELPER_MIHOMO.into(),
        allowed_uid: u32::MAX,
        tun: true,
        hosts: HOSTS_PATH.into(),
    };
    let mut uid_arg = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--socket" => o.socket = args.next().expect("--socket").into(),
            "--api-socket" => o.api_socket = args.next().expect("--api-socket").into(),
            "--root" => o.root = args.next().expect("--root").into(),
            "--mihomo" => o.mihomo = args.next().expect("--mihomo").into(),
            "--allowed-uid" => uid_arg = args.next().and_then(|u| u.parse().ok()),
            "--no-tun" => o.tun = false,
            "--hosts" => o.hosts = args.next().expect("--hosts").into(),
            other => eprintln!("忽略未知参数 {other}"),
        }
    }
    // 安装时写入的"允许使用助手的用户"
    o.allowed_uid = uid_arg
        .or_else(|| {
            std::fs::read_to_string(o.root.join("allowed_uid"))
                .ok()?
                .trim()
                .parse()
                .ok()
        })
        .unwrap_or(u32::MAX);
    o
}

/// 连接方的 uid（内核提供，无法伪造）。
fn peer_uid(s: &UnixStream) -> Option<u32> {
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: fd 在调用期间有效，uid/gid 为本地变量
    let r = unsafe { libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) };
    (r == 0).then_some(uid)
}

fn authorized(s: &UnixStream, opts: &Opts) -> bool {
    peer_uid(s).is_some_and(|u| u == 0 || u == opts.allowed_uid)
}

fn listen(path: &Path) -> std::io::Result<UnixListener> {
    let _ = std::fs::remove_file(path);
    let l = UnixListener::bind(path)?;
    // 任何人都能连上，但每个连接都会校验 uid
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o666))?;
    Ok(l)
}

struct Core {
    child: Option<Child>,
}

impl Core {
    fn running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
    fn stop(&mut self, opts: &Opts) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = std::fs::remove_file(opts.core_socket());
    }
}

fn last_error(log: &str) -> String {
    log.lines()
        .rev()
        .find(|l| l.contains("level=error") || l.contains("level=fatal"))
        .and_then(|l| l.split("msg=").nth(1))
        .map(|m| m.trim().trim_matches('"').to_owned())
        .unwrap_or_else(|| "内核启动失败".into())
}

/// 对 App 给的配置做强制约束，写入运行目录下的 `name`（权限 0600）并以 root 预检。
/// 返回写入的路径和配置里的控制接口密钥。
fn prepare(opts: &Opts, config: &str, name: &str) -> Result<(PathBuf, String), String> {
    let mut doc: Mapping =
        serde_yaml_ng::from_str(config).map_err(|e| format!("配置格式错误：{e}"))?;
    caral_profile::sanitize::harden_for_root(&mut doc, &opts.core_socket().to_string_lossy())?;
    if !opts.tun {
        doc.insert(
            "tun".into(),
            serde_yaml_ng::from_str("{enable: false}").unwrap(),
        );
    }
    let secret = doc
        .get("secret")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned();
    let yaml = serde_yaml_ng::to_string(&doc).map_err(|e| e.to_string())?;

    let run = opts.run_dir();
    std::fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let cfg = run.join(name);
    let _ = std::fs::remove_file(&cfg); // 不沿用已存在文件的权限
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&cfg)
        .and_then(|mut f| f.write_all(yaml.as_bytes()))
        .map_err(|e| e.to_string())?;

    let check = Command::new(&opts.mihomo)
        .args(["-t", "-d"])
        .arg(&run)
        .arg("-f")
        .arg(&cfg)
        .output()
        .map_err(|e| format!("无法运行内核：{e}"))?;
    let out = String::from_utf8_lossy(&check.stdout);
    if !out.contains("test is successful") {
        let _ = std::fs::remove_file(&cfg);
        return Err(last_error(&out));
    }
    Ok((cfg, secret))
}

/// 运行中替换配置：约束并预检新配置，通过后换下 config.yaml，经内核私有 socket 热重载。
/// 任一步失败都不影响正在运行的内核。
fn reload(core: &mut Core, opts: &Opts, config: &str) -> Result<(), String> {
    if !core.running() {
        return Err("内核未运行".into());
    }
    let (next, secret) = prepare(opts, config, "config.next.yaml")?;
    let cfg = opts.run_dir().join("config.yaml");
    std::fs::rename(&next, &cfg).map_err(|e| e.to_string())?;

    let body = serde_json::json!({ "path": cfg.to_string_lossy() }).to_string();
    let mut s = UnixStream::connect(opts.core_socket()).map_err(|_| "内核未运行".to_owned())?;
    // 重载要重新解析规则、初始化规则集，规则多时可能需要几秒
    let _ = s.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
    write!(
        s,
        "PUT /configs?force=true HTTP/1.1\r\nHost: mihomo\r\nAuthorization: Bearer {secret}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .map_err(|e| e.to_string())?;
    let mut resp = String::new();
    let _ = s.read_to_string(&mut resp);
    let status: u16 = resp
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    if (200..300).contains(&status) {
        return Ok(());
    }
    let msg = resp
        .split("\r\n\r\n")
        .nth(1)
        .and_then(|b| serde_json::from_str::<serde_json::Value>(b.trim()).ok())
        .and_then(|v| v["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| format!("内核重载配置失败（{status}）"));
    Err(msg)
}

fn start(core: &mut Core, opts: &Opts, config: &str) -> Result<(), String> {
    let socket = opts.core_socket();
    let run = opts.run_dir();
    let (cfg, _) = prepare(opts, config, "config.yaml")?;
    core.stop(opts);

    let log = std::fs::File::create(run.join("core.log")).map_err(|e| e.to_string())?;
    let child = Command::new(&opts.mihomo)
        .arg("-d")
        .arg(&run)
        .arg("-f")
        .arg(&cfg)
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .spawn()
        .map_err(|e| format!("无法启动内核：{e}"))?;
    core.child = Some(child);

    let deadline = Instant::now() + Duration::from_secs(10);
    while UnixStream::connect(&socket).is_err() {
        if !core.running() {
            let log = std::fs::read_to_string(run.join("core.log")).unwrap_or_default();
            core.child = None;
            return Err(last_error(&log));
        }
        if Instant::now() > deadline {
            core.stop(opts);
            return Err("等待内核就绪超时".into());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    // 内核 socket 只有 root 能访问；App 只能经过白名单转发
    let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

fn handle_control(mut s: UnixStream, core: &Mutex<Core>, opts: &Opts) {
    if !authorized(&s, opts) {
        let _ = writeln!(
            s,
            "{}",
            serde_json::to_string(&Response::err("无权访问")).unwrap()
        );
        return;
    }
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let mut line = String::new();
    if BufReader::new((&s).take(MAX_REQUEST))
        .read_line(&mut line)
        .is_err()
    {
        return;
    }
    let resp = match serde_json::from_str::<Request>(&line) {
        Ok(Request::Ping) => Response {
            version: Some(VERSION.into()),
            ..Response::ok()
        },
        Ok(Request::Status) => {
            let running = core.lock().unwrap().running();
            Response {
                running: Some(running),
                version: Some(VERSION.into()),
                ..Response::ok()
            }
        }
        Ok(Request::Stop) => {
            core.lock().unwrap().stop(opts);
            Response::ok()
        }
        Ok(Request::Start { config }) => match start(&mut core.lock().unwrap(), opts, &config) {
            Ok(()) => Response::ok(),
            Err(e) => Response::err(e),
        },
        Ok(Request::Reload { config }) => match reload(&mut core.lock().unwrap(), opts, &config) {
            Ok(()) => Response::ok(),
            Err(e) => Response::err(e),
        },
        Ok(Request::WriteHosts { content, remove_switchhosts }) => match write_hosts(opts, &content, remove_switchhosts) {
            Ok(()) => Response::ok(),
            Err(e) => Response::err(e),
        },
        Err(_) => Response::err("无法识别的请求"),
    };
    let _ = writeln!(s, "{}", serde_json::to_string(&resp).unwrap());
}

/// 写入 hosts 的管理段：校验 → 合并 → 同目录临时文件 → 原子替换（权限 0644）→ 刷新 DNS 缓存。
fn write_hosts(opts: &Opts, block: &str, remove_switchhosts: bool) -> Result<(), String> {
    validate_hosts_block(block)?;
    let path = std::fs::canonicalize(&opts.hosts).unwrap_or_else(|_| opts.hosts.clone());
    let current = std::fs::read_to_string(&path).map_err(|e| format!("读取 hosts 失败：{e}"))?;
    let merged = merge_hosts(&current, block, remove_switchhosts);
    if merged == current {
        return Ok(());
    }
    let dir = path.parent().ok_or("hosts 路径无效")?;
    let tmp = dir.join(".hosts.caral.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true) // 不跟随已存在的文件或链接
            .mode(0o644)
            .open(&tmp)
            .map_err(|e| format!("写入 hosts 失败：{e}"))?;
        f.write_all(merged.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| format!("写入 hosts 失败：{e}"))?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| format!("写入 hosts 失败：{e}"))?;
    if opts.hosts == Path::new(HOSTS_PATH) {
        let _ = Command::new("/usr/bin/dscacheutil").arg("-flushcache").status();
        let _ = Command::new("/usr/bin/killall").args(["-HUP", "mDNSResponder"]).status();
    }
    Ok(())
}

/// 读一个 HTTP 请求（请求头 + Content-Length 指定的请求体），校验白名单后原样转发给内核，
/// 再把内核的响应（包括 /traffic 这样的流式响应）原样复制回去。
fn handle_api(client: UnixStream, opts: &Opts) {
    if !authorized(&client, opts) {
        return;
    }
    let _ = client.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(client.try_clone().expect("clone"));
    let mut head = Vec::new();
    let mut content_length = 0usize;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            content_length = v.trim().parse().unwrap_or(0);
        }
        head.extend_from_slice(line.as_bytes());
        if line == "\r\n" || head.len() > 64 * 1024 {
            break;
        }
    }
    if content_length > 1024 * 1024 {
        return;
    }
    let mut body = vec![0; content_length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let first = String::from_utf8_lossy(&head)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));

    let mut out = client;
    if !api_allowed(method, path, &body) {
        let msg = r#"{"message":"此操作在虚拟网卡模式下不被允许"}"#;
        let _ = write!(
            out,
            "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}",
            msg.len()
        );
        return;
    }
    let Ok(mut core) = UnixStream::connect(opts.core_socket()) else {
        let msg = r#"{"message":"内核未运行"}"#;
        let _ = write!(
            out,
            "HTTP/1.1 503 Service Unavailable\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}",
            msg.len()
        );
        return;
    };
    if core
        .write_all(&head)
        .and_then(|_| core.write_all(&body))
        .is_err()
    {
        return;
    }
    let _ = out.set_read_timeout(None);
    let _ = std::io::copy(&mut core, &mut out);
}

fn main() {
    let opts = Arc::new(parse_opts());
    let core = Arc::new(Mutex::new(Core { child: None }));
    let _ = std::fs::create_dir_all(opts.run_dir());

    let api = listen(&opts.api_socket).expect("无法创建接口 socket");
    {
        let opts = opts.clone();
        std::thread::spawn(move || {
            for s in api.incoming().flatten() {
                let opts = opts.clone();
                std::thread::spawn(move || handle_api(s, &opts));
            }
        });
    }

    let control = listen(&opts.socket).expect("无法创建控制 socket");
    for s in control.incoming().flatten() {
        handle_control(s, &core, &opts);
    }
}
