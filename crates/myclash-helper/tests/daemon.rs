//! 以普通用户运行助手（--no-tun，临时目录），验证：uid 校验、启动/停止内核、接口白名单转发。
//! cargo test -p myclash-helper --features daemon
#![cfg(feature = "daemon")]

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use myclash_helper::{Client, Request};

struct Helper {
    child: Child,
    dir: tempfile::TempDir,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = Client::new(self.dir.path().join("ctl.sock"))
            .call(&Request::Stop, Duration::from_secs(5));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn mihomo() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/mihomo/mihomo");
    p.is_file().then_some(p)
}

fn spawn(allowed_uid: u32) -> Option<Helper> {
    let bin = mihomo()?;
    // 短路径：Unix socket 路径长度上限 104 字节
    let dir = tempfile::Builder::new()
        .prefix("mch")
        .tempdir_in("/tmp")
        .unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_myclash-helper"))
        .arg("--socket")
        .arg(dir.path().join("ctl.sock"))
        .arg("--api-socket")
        .arg(dir.path().join("api.sock"))
        .arg("--root")
        .arg(dir.path())
        .arg("--mihomo")
        .arg(bin)
        .args(["--allowed-uid", &allowed_uid.to_string(), "--no-tun"])
        .spawn()
        .unwrap();
    for _ in 0..50 {
        if dir.path().join("ctl.sock").exists() && dir.path().join("api.sock").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Some(Helper { child, dir })
}

fn http(sock: &Path, method: &str, path: &str, body: &str) -> (u16, String) {
    let mut s = UnixStream::connect(sock).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(s, "{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    let code = out
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    (code, out)
}

const CONFIG: &str = "mixed-port: 17893\nmode: rule\nsecret: ''\nexternal-controller: 0.0.0.0:19090\nproxies: []\nproxy-groups: [{name: G, type: select, proxies: [DIRECT]}]\nrules: ['MATCH,G']\n";

#[test]
fn rejects_other_users() {
    let uid = unsafe { libc::getuid() };
    let Some(h) = spawn(uid + 1) else { return };
    let r = Client::new(h.dir.path().join("ctl.sock"))
        .call(&Request::Ping, Duration::from_secs(5))
        .unwrap();
    assert!(!r.ok, "其他用户不应能使用助手");
}

#[test]
fn start_proxy_allowlist_stop() {
    let uid = unsafe { libc::getuid() };
    let Some(h) = spawn(uid) else {
        eprintln!("缺少 vendor/mihomo，跳过");
        return;
    };
    let ctl = Client::new(h.dir.path().join("ctl.sock"));
    let api = h.dir.path().join("api.sock");
    let t = Duration::from_secs(15);

    let ping = ctl.call(&Request::Ping, t).unwrap();
    assert!(ping.ok && ping.version.is_some());

    let r = ctl
        .call(
            &Request::Start {
                config: CONFIG.into(),
            },
            t,
        )
        .unwrap();
    assert!(r.ok, "启动失败：{:?}", r.error);
    assert_eq!(ctl.call(&Request::Status, t).unwrap().running, Some(true));

    // 配置里夹带的 external-controller 必须被助手去掉
    let written = std::fs::read_to_string(h.dir.path().join("run/config.yaml")).unwrap();
    assert!(!written.contains("0.0.0.0:19090"));

    let (code, body) = http(&api, "GET", "/version", "");
    assert_eq!(code, 200, "{body}");
    assert_eq!(
        http(&api, "PATCH", "/configs", r#"{"mode":"global"}"#).0,
        204
    );
    assert_eq!(
        http(
            &api,
            "PATCH",
            "/configs",
            r#"{"mode":"rule","allow-lan":true}"#
        )
        .0,
        403
    );
    assert_eq!(
        http(
            &api,
            "PUT",
            "/configs?force=true",
            r#"{"path":"/tmp/x.yaml"}"#
        )
        .0,
        403
    );
    assert_eq!(http(&api, "POST", "/upgrade", "").0, 403);

    assert!(ctl.call(&Request::Stop, t).unwrap().ok);
    assert_eq!(ctl.call(&Request::Status, t).unwrap().running, Some(false));
    assert_eq!(http(&api, "GET", "/version", "").0, 503);
}
