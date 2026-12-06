//! mihomo RESTful 控制接口客户端，走 Unix socket / Windows 命名管道（不开 TCP 端口，其他网页和局域网设备无法访问）。
//! 请求量很小，这里手写最小的 HTTP/1.1 客户端，避免引入完整的 HTTP 栈。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::Value;

use crate::error::{CoreError, Result};

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Stream = crate::winpipe::PipeStream;

#[derive(Debug, Clone)]
pub struct Controller {
    pub socket: PathBuf,
    secret: String,
}

fn err(e: impl std::fmt::Display) -> CoreError {
    CoreError::Controller(e.to_string())
}

pub fn enc(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}

impl Controller {
    pub fn new(socket: PathBuf, secret: String) -> Self {
        Self { socket, secret }
    }

    #[cfg(unix)]
    fn connect(&self, timeout: Option<Duration>) -> Result<Stream> {
        let s = Stream::connect(&self.socket).map_err(err)?;
        s.set_read_timeout(timeout).map_err(err)?;
        s.set_write_timeout(Some(Duration::from_secs(5)))
            .map_err(err)?;
        Ok(s)
    }
    #[cfg(windows)]
    fn connect(&self, timeout: Option<Duration>) -> Result<Stream> {
        Stream::connect(&self.socket, timeout, Some(Duration::from_secs(5))).map_err(err)
    }

    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        timeout: Option<Duration>,
    ) -> Result<impl BufRead> {
        let mut s = self.connect(timeout)?;
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let req = format!(
            "{method} {path} HTTP/1.1\r\nHost: mihomo\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.secret,
            body.len()
        );
        s.write_all(req.as_bytes()).map_err(err)?;
        Ok(BufReader::new(s))
    }

    /// 读取状态行和响应头，返回 (状态码, 是否分块传输)。
    fn read_head(r: &mut impl BufRead) -> Result<(u16, bool)> {
        let mut line = String::new();
        r.read_line(&mut line).map_err(err)?;
        let status = line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| err("响应格式错误"))?;
        let mut chunked = false;
        loop {
            line.clear();
            if r.read_line(&mut line).map_err(err)? == 0 || line == "\r\n" {
                break;
            }
            let l = line.to_ascii_lowercase();
            if l.starts_with("transfer-encoding:") && l.contains("chunked") {
                chunked = true;
            }
        }
        Ok((status, chunked))
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        timeout: Duration,
    ) -> Result<Value> {
        let mut r = self.send(method, path, body, Some(timeout))?;
        let (status, chunked) = Self::read_head(&mut r)?;
        let mut buf = Vec::new();
        if chunked {
            Chunked {
                inner: r,
                left: 0,
                done: false,
            }
            .read_to_end(&mut buf)
            .map_err(err)?;
        } else {
            r.read_to_end(&mut buf).map_err(err)?;
        }
        let v: Value = if buf.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&buf).unwrap_or(Value::Null)
        };
        if !(200..300).contains(&status) {
            let msg = v
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("未知错误");
            return Err(err(format!("{status} {msg}")));
        }
        Ok(v)
    }

    const T: Duration = Duration::from_secs(10);

    pub fn version(&self) -> Result<String> {
        let v = self.request("GET", "/version", None, Duration::from_secs(2))?;
        Ok(v.get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned())
    }

    /// 内核里虚拟网卡是否真的在工作（启动失败时 mihomo 会把它记为未启用）。
    pub fn tun_enabled(&self) -> Result<bool> {
        let v = self.request("GET", "/configs", None, Duration::from_secs(2))?;
        Ok(v.pointer("/tun/enable").and_then(Value::as_bool).unwrap_or(false))
    }

    pub fn set_mode(&self, mode: &str) -> Result<()> {
        self.request(
            "PATCH",
            "/configs",
            Some(&serde_json::json!({ "mode": mode })),
            Self::T,
        )
        .map(drop)
    }

    /// 热重载配置文件（切换订阅时使用，不重启进程）。
    pub fn reload(&self, config_path: &std::path::Path) -> Result<()> {
        let body = serde_json::json!({ "path": config_path.to_string_lossy() });
        self.request(
            "PUT",
            "/configs?force=true",
            Some(&body),
            Duration::from_secs(30),
        )
        .map(drop)
    }

    pub fn proxies(&self) -> Result<Value> {
        self.request("GET", "/proxies", None, Self::T)
    }

    pub fn select(&self, group: &str, name: &str) -> Result<()> {
        let path = format!("/proxies/{}", enc(group));
        self.request(
            "PUT",
            &path,
            Some(&serde_json::json!({ "name": name })),
            Self::T,
        )
        .map(drop)
    }

    /// 并发测试整个分组的延迟，返回 节点名 → 毫秒（超时的节点不在结果里）。
    pub fn group_delay(
        &self,
        group: &str,
        url: &str,
        timeout_ms: u32,
    ) -> Result<HashMap<String, u32>> {
        let path = format!(
            "/group/{}/delay?url={}&timeout={timeout_ms}",
            enc(group),
            enc(url)
        );
        let v = self.request(
            "GET",
            &path,
            None,
            Duration::from_millis(u64::from(timeout_ms) + 15_000),
        )?;
        Ok(v.as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_u64()? as u32)))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// 测试单个节点的延迟。超时或不可达时 mihomo 返回错误状态码，这里返回 Ok(None)；
    /// 无论结果如何，mihomo 都会把这次结果记进节点历史，之后 /proxies 里能读到。
    pub fn proxy_delay(&self, name: &str, url: &str, timeout_ms: u32) -> Result<Option<u32>> {
        let path = format!(
            "/proxies/{}/delay?url={}&timeout={timeout_ms}",
            enc(name),
            enc(url)
        );
        match self.request(
            "GET",
            &path,
            None,
            Duration::from_millis(u64::from(timeout_ms) + 5_000),
        ) {
            Ok(v) => Ok(v["delay"].as_u64().map(|d| d as u32)),
            Err(CoreError::Controller(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// 当前生效的规则（按匹配顺序）。
    pub fn rules(&self) -> Result<Value> {
        self.request("GET", "/rules", None, Self::T)
    }

    /// 规则集（rule-providers）状态：条数、更新时间等。
    pub fn rule_providers(&self) -> Result<Value> {
        self.request("GET", "/providers/rules", None, Self::T)
    }

    /// 立即更新一个远程规则集。
    pub fn update_rule_provider(&self, name: &str) -> Result<()> {
        let path = format!("/providers/rules/{}", enc(name));
        self.request("PUT", &path, None, Duration::from_secs(60))
            .map(drop)
    }

    pub fn close_connections(&self) -> Result<()> {
        self.request("DELETE", "/connections", None, Self::T)
            .map(drop)
    }

    /// 订阅实时速率（mihomo 每秒推送一行 `{"up":…,"down":…}`），直到 `stop` 被置位或连接断开。
    pub fn stream_traffic(
        &self,
        stop: &Arc<AtomicBool>,
        mut on: impl FnMut(u64, u64),
    ) -> Result<()> {
        self.stream_json("/traffic", stop, |v| {
            on(
                v["up"].as_u64().unwrap_or(0),
                v["down"].as_u64().unwrap_or(0),
            );
        })
    }

    /// 订阅内核内存占用（mihomo 每秒推送一行 `{"inuse":…,"oslimit":…}`，单位字节）。
    pub fn stream_memory(&self, stop: &Arc<AtomicBool>, mut on: impl FnMut(u64)) -> Result<()> {
        self.stream_json("/memory", stop, |v| on(v["inuse"].as_u64().unwrap_or(0)))
    }

    /// 订阅 info 及以上级别的日志（每行 `{"type":"info","payload":"…"}`）：
    /// 每条连接的命中规则与线路、拨号失败的原因都在里面。
    pub fn stream_logs(
        &self,
        stop: &Arc<AtomicBool>,
        mut on: impl FnMut(&str),
    ) -> Result<()> {
        self.stream_json("/logs?level=info", stop, |v| {
            if let Some(p) = v["payload"].as_str() {
                on(p);
            }
        })
    }

    /// 读取一个按行推送 JSON 的流式接口，直到 `stop` 被置位或连接断开。
    fn stream_json(
        &self,
        path: &str,
        stop: &Arc<AtomicBool>,
        mut on: impl FnMut(&Value),
    ) -> Result<()> {
        let mut r = self.send("GET", path, None, Some(Duration::from_secs(3)))?;
        // 内核在第一条数据出现之前连响应头都不发（日志接口可能很久都没有内容）。
        // 若让读响应头超时就断开重连，重连间隙里的日志会丢——首次规则测试的结果就曾因此丢失。
        // 所以这里一边等一边检查 stop，保持订阅不断开
        loop {
            match r.fill_buf() {
                Ok([]) => return Ok(()),
                Ok(_) => break,
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                    if stop.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                }
                Err(e) => return Err(err(e)),
            }
        }
        let (status, chunked) = Self::read_head(&mut r)?;
        if status != 200 {
            return Err(err(format!("{path} {status}")));
        }
        let mut lines: Box<dyn BufRead> = if chunked {
            Box::new(BufReader::new(Chunked {
                inner: r,
                left: 0,
                done: false,
            }))
        } else {
            Box::new(r)
        };
        let mut line = String::new();
        while !stop.load(Ordering::Relaxed) {
            line.clear();
            match lines.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        on(&v);
                    }
                }
                // 读超时：检查一下 stop 再继续等
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => return Err(err(e)),
            }
        }
        Ok(())
    }

    /// 当前活动连接。
    pub fn connections(&self) -> Result<Value> {
        self.request("GET", "/connections", None, Self::T)
    }

    /// 断开一条连接。
    pub fn close_connection(&self, id: &str) -> Result<()> {
        let path = format!("/connections/{}", enc(id));
        self.request("DELETE", &path, None, Self::T).map(drop)
    }
}

/// HTTP/1.1 分块传输解码。
struct Chunked<R: BufRead> {
    inner: R,
    left: usize,
    done: bool,
}

impl<R: BufRead> Read for Chunked<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.done {
            return Ok(0);
        }
        if self.left == 0 {
            let mut size = String::new();
            // 跳过上一块末尾的 \r\n
            while size.trim().is_empty() {
                size.clear();
                if self.inner.read_line(&mut size)? == 0 {
                    self.done = true;
                    return Ok(0);
                }
            }
            let hex = size.trim().split(';').next().unwrap_or("0");
            self.left = usize::from_str_radix(hex, 16).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "分块长度错误")
            })?;
            if self.left == 0 {
                self.done = true;
                return Ok(0);
            }
        }
        let want = buf.len().min(self.left);
        let n = self.inner.read(&mut buf[..want])?;
        self.left -= n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_chunked() {
        let raw = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let mut out = String::new();
        Chunked {
            inner: &raw[..],
            left: 0,
            done: false,
        }
        .read_to_string(&mut out)
        .unwrap();
        assert_eq!(out, "hello world");
    }

    #[test]
    fn encodes_group_names() {
        assert_eq!(
            enc("🚀 节点选择"),
            "%F0%9F%9A%80%20%E8%8A%82%E7%82%B9%E9%80%89%E6%8B%A9"
        );
    }
}
