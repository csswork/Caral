//! 局域网服务：监听 TCP 端口接受连接，用 mDNS（Bonjour）广播本机并发现其他设备。
//! 只负责「找到谁、谁连进来」，连接上的协议由调用方处理。mDNS 不可用时（比如没有网络）仍可监听。

use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};

pub const SERVICE_TYPE: &str = "_caral._tcp.local.";
/// 同时处理的连接数上限
const MAX_CONNS: usize = 8;

/// 发现的设备
#[derive(Debug, Clone)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub addrs: Vec<SocketAddr>,
}

pub struct Callbacks {
    pub on_conn: Box<dyn Fn(TcpStream) + Send + Sync>,
    pub on_found: Box<dyn Fn(Found) + Send + Sync>,
    pub on_lost: Box<dyn Fn(&str) + Send + Sync>,
}

pub struct Service {
    stop: Arc<AtomicBool>,
    daemon: Option<ServiceDaemon>,
    pub port: u16,
}

impl Service {
    /// `discover`：是否启用 mDNS（测试时关掉，直接用地址连接）。
    pub fn start(id: &str, name: &str, discover: bool, cb: Callbacks) -> std::io::Result<Service> {
        let listener = TcpListener::bind(("0.0.0.0", 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let cb = Arc::new(cb);

        let (st, cbl) = (stop.clone(), cb.clone());
        let active = Arc::new(AtomicUsize::new(0));
        std::thread::Builder::new().name("caral-lan-listen".into()).spawn(move || {
            while !st.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((s, _)) => {
                        if active.load(Ordering::Relaxed) >= MAX_CONNS {
                            continue; // 直接丢弃，连接随之关闭
                        }
                        let _ = s.set_nonblocking(false);
                        let _ = s.set_read_timeout(Some(Duration::from_secs(20)));
                        let _ = s.set_write_timeout(Some(Duration::from_secs(20)));
                        let (cb, active) = (cbl.clone(), active.clone());
                        active.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            (cb.on_conn)(s);
                            active.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(150)),
                }
            }
        })?;

        let daemon = if discover { start_mdns(id, name, port, stop.clone(), cb) } else { None };
        Ok(Service { stop, daemon, port })
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(d) = self.daemon {
            let _ = d.shutdown();
        }
    }
}

fn start_mdns(id: &str, name: &str, port: u16, stop: Arc<AtomicBool>, cb: Arc<Callbacks>) -> Option<ServiceDaemon> {
    let daemon = ServiceDaemon::new().ok()?;
    // TXT 里只放设备 ID 和名字，身份以配对时交换的公钥为准，广播内容被伪造也只会导致连接失败
    let props = [("id", id), ("name", &truncate(name, 60)), ("v", "1")];
    let info = ServiceInfo::new(SERVICE_TYPE, id, &format!("caral-{id}.local."), "", port, &props[..])
        .ok()?
        .enable_addr_auto();
    daemon.register(info).ok()?;
    let rx = daemon.browse(SERVICE_TYPE).ok()?;
    let me = id.to_owned();
    std::thread::Builder::new()
        .name("caral-lan-mdns".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok(ev) = rx.recv_timeout(Duration::from_millis(500)) else { continue };
                match ev {
                    ServiceEvent::ServiceResolved(s) => {
                        let id = s.txt_properties.get_property_val_str("id").unwrap_or_default().to_owned();
                        if id.is_empty() || id == me || !valid_id(&id) {
                            continue;
                        }
                        let name = s.txt_properties.get_property_val_str("name").unwrap_or(&id).to_owned();
                        let mut addrs: Vec<SocketAddr> = s
                            .addresses
                            .iter()
                            .map(|a| a.to_ip_addr())
                            .filter(|ip| !ip.is_loopback())
                            .map(|ip| SocketAddr::new(ip, s.port))
                            .collect();
                        // IPv4 优先（IPv6 链路本地地址需要网卡序号，容易连不上）
                        addrs.sort_by_key(|a| matches!(a.ip(), IpAddr::V6(_)));
                        if !addrs.is_empty() {
                            (cb.on_found)(Found { id, name, addrs });
                        }
                    }
                    ServiceEvent::ServiceRemoved(_, fullname) => {
                        let id = fullname.split('.').next().unwrap_or_default();
                        (cb.on_lost)(id);
                    }
                    _ => {}
                }
            }
        })
        .ok()?;
    Some(daemon)
}

/// 设备 ID：公钥摘要的 16 位十六进制。
pub fn valid_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn truncate(s: &str, max: usize) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if out.len() + c.len_utf8() > max {
            break;
        }
        out.push(c);
    }
    out
}
