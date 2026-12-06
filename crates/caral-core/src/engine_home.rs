//! 首页用到的信息：网站连通测试、出口 IP 信息、本机局域网地址。
//! 已连接时请求经本地代理端口发出（与浏览器走同样的规则和线路），未连接时直连。

use std::time::{Duration, Instant};

use serde_json::Value;

use super::Engine;
use crate::error::{CoreError, Result};

/// 出口 IP 信息
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IpInfo {
    pub ip: String,
    pub country: String,
    /// 两位国家代码（大写），界面据此显示国旗
    pub country_code: String,
    pub region: String,
    pub city: String,
    /// 如 AS149513
    pub asn: String,
    pub org: String,
    pub isp: String,
    pub timezone: String,
    pub latitude: f64,
    pub longitude: f64,
    /// 数据来源（域名）
    pub source: String,
}

/// 依次尝试的查询服务
const IP_SOURCES: &[&str] = &["https://api.ip.sb/geoip", "https://ipwho.is/", "https://ipapi.co/json/"];

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// 把各家服务的返回统一成 [`IpInfo`]。
fn parse_ip_info(source: &str, v: &Value) -> Option<IpInfo> {
    if v["success"] == Value::Bool(false) || v["error"] == Value::Bool(true) {
        return None;
    }
    let ip = s(&v["ip"]);
    if ip.is_empty() {
        return None;
    }
    let conn = &v["connection"]; // ipwho.is
    let asn = [&v["asn"], &conn["asn"]].into_iter().map(s).find(|a| !a.is_empty()).unwrap_or_default();
    let asn = if asn.is_empty() || asn.starts_with("AS") { asn } else { format!("AS{asn}") };
    let pick = |keys: &[&Value]| keys.iter().map(|v| s(v)).find(|x| !x.is_empty()).unwrap_or_default();
    Some(IpInfo {
        ip,
        country: pick(&[&v["country"], &v["country_name"]]),
        country_code: pick(&[&v["country_code"]]).to_uppercase(),
        region: pick(&[&v["region"]]),
        city: pick(&[&v["city"]]),
        asn,
        org: pick(&[&v["asn_organization"], &v["organization"], &conn["org"], &v["org"]]),
        isp: pick(&[&v["isp"], &conn["isp"], &v["org"]]),
        timezone: pick(&[&v["timezone"]["id"], &v["timezone"]]),
        latitude: v["latitude"].as_f64().unwrap_or_default(),
        longitude: v["longitude"].as_f64().unwrap_or_default(),
        source: source.split('/').nth(2).unwrap_or(source).to_owned(),
    })
}

impl Engine {
    fn home_client(&self, timeout: Duration, follow_redirects: bool) -> Result<reqwest::Client> {
        let proxy = {
            let g = self.lock();
            g.running.as_ref().map(|_| format!("http://127.0.0.1:{}", g.settings.mixed_port))
        };
        // 构建客户端需要在异步运行时的上下文里（计时器等）
        let _rt = self.rt.enter();
        let mut b = caral_profile::fetch::client_builder()
            .timeout(timeout)
            .user_agent(concat!("Caral/", env!("CARGO_PKG_VERSION")));
        if !follow_redirects {
            b = b.redirect(reqwest::redirect::Policy::none());
        }
        b = match proxy {
            Some(p) => b.proxy(reqwest::Proxy::all(p).map_err(|e| CoreError::Controller(e.to_string()))?),
            None => b.no_proxy(),
        };
        b.build().map_err(|e| CoreError::Controller(e.to_string()))
    }

    /// 测试访问一个网站：返回收到响应所用的毫秒数。任何 HTTP 响应（包括跳转、404）都算连通。
    pub fn test_site(&self, url: &str) -> Result<u32> {
        let url = url.trim();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(CoreError::Controller("网址需以 http:// 或 https:// 开头".into()));
        }
        let client = self.home_client(Duration::from_secs(8), false)?;
        let start = Instant::now();
        self.rt
            .block_on(async { client.head(url).send().await })
            .map_err(|e| CoreError::Controller(e.without_url().to_string()))?;
        Ok(start.elapsed().as_millis().min(u128::from(u32::MAX)) as u32)
    }

    /// 网站图标：优先页面声明的 apple-touch-icon / icon，其次 /favicon.ico。缓存在数据目录 7 天。
    /// 返回图片原始字节（PNG / ICO / JPEG / GIF / WebP / SVG）。
    pub fn site_icon(&self, url: &str) -> Result<Vec<u8>> {
        let page = reqwest::Url::parse(url.trim()).map_err(|_| CoreError::Controller("网址无效".into()))?;
        let host = page.host_str().ok_or_else(|| CoreError::Controller("网址无效".into()))?.to_lowercase();
        let dir = self.lock().paths.root.join("site-icons");
        let cached = dir.join(icon_file(&host));
        if let Ok(meta) = std::fs::metadata(&cached)
            && meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d < ICON_TTL)
            && let Ok(b) = std::fs::read(&cached)
        {
            return Ok(b);
        }

        let client = self.home_client(Duration::from_secs(8), true)?;
        let bytes = self.rt.block_on(async {
            // 页面里声明的图标
            let mut candidates = Vec::new();
            if let Ok(resp) = client.get(page.clone()).header("Accept", "text/html").send().await {
                let base = resp.url().clone();
                if let Ok(body) = resp.bytes().await {
                    let html = String::from_utf8_lossy(&body[..body.len().min(MAX_HTML)]);
                    candidates.extend(icon_links(&html).into_iter().filter_map(|h| base.join(&h).ok()));
                }
            }
            if let Ok(fav) = page.join("/favicon.ico") {
                candidates.push(fav);
            }
            for u in candidates.into_iter().filter(|u| matches!(u.scheme(), "https" | "http")).take(6) {
                let Ok(resp) = client.get(u).send().await else { continue };
                if !resp.status().is_success() {
                    continue;
                }
                let Ok(b) = resp.bytes().await else { continue };
                if b.len() <= MAX_ICON && is_image(&b) {
                    return Some(b.to_vec());
                }
            }
            None
        });
        let bytes = bytes.ok_or_else(|| CoreError::Controller("没有找到网站图标".into()))?;
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&cached, &bytes);
        Ok(bytes)
    }

    /// 查询出口 IP 的归属信息（依次尝试几家公开服务）。
    pub fn ip_info(&self) -> Result<IpInfo> {
        let client = self.home_client(Duration::from_secs(8), true)?;
        let mut last = String::new();
        for src in IP_SOURCES {
            let r = self.rt.block_on(async {
                let resp = client.get(*src).send().await?.error_for_status()?;
                resp.bytes().await
            });
            match r {
                Ok(body) => {
                    if let Some(info) = serde_json::from_slice::<Value>(&body).ok().and_then(|v| parse_ip_info(src, &v)) {
                        return Ok(info);
                    }
                    last = format!("{src} 返回的数据无法识别");
                }
                Err(e) => last = e.without_url().to_string(),
            }
        }
        Err(CoreError::Controller(last))
    }
}

const ICON_TTL: Duration = Duration::from_secs(7 * 86_400);
const MAX_ICON: usize = 512 * 1024;
const MAX_HTML: usize = 2 * 1024 * 1024;

/// 缓存文件名：只保留安全字符
fn icon_file(host: &str) -> String {
    host.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect()
}

/// 按文件头判断是否为常见图片格式（不信任服务器给的类型）。
fn is_image(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG")
        || b.starts_with(&[0, 0, 1, 0])
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || b.starts_with(b"GIF8")
        || (b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP")
        || {
            let head = String::from_utf8_lossy(&b[..b.len().min(512)]).to_lowercase();
            head.contains("<svg")
        }
}

/// 从 HTML 里找图标链接，按清晰度排序：apple-touch-icon → 标了大尺寸的 icon → 其他 icon。
fn icon_links(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<link") {
        let start = i + p;
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        let tag = &html[start..end];
        let tag_l = &lower[start..end];
        i = end;
        let rel = attr(tag_l, tag, "rel").unwrap_or_default().to_ascii_lowercase();
        let Some(href) = attr(tag_l, tag, "href").filter(|h| !h.is_empty() && !h.starts_with("data:")) else { continue };
        let size = attr(tag_l, tag, "sizes")
            .and_then(|s| s.split(['x', 'X']).next().and_then(|n| n.trim().parse::<u32>().ok()))
            .unwrap_or(0);
        let score = if rel.contains("apple-touch-icon") {
            1000 + size.max(180)
        } else if rel.split_whitespace().any(|r| r == "icon") {
            size.max(16)
        } else {
            continue;
        };
        found.push((score, href));
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().map(|(_, h)| h).collect()
}

/// 读取标签里的属性值（支持单双引号与无引号）。`lower` 是 `tag` 的小写版本，用来定位。
fn attr(lower: &str, tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(p) = lower[from..].find(name) {
        let at = from + p;
        from = at + name.len();
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = lower[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let v_start = lower.len() - rest.len() + 1;
        let v = tag[v_start..].trim_start();
        let off = tag.len() - v.len();
        let (val, _) = match v.chars().next()? {
            q @ ('"' | '\'') => {
                let inner = &tag[off + 1..];
                let e = inner.find(q)?;
                (inner[..e].to_owned(), ())
            }
            // 无引号：到空白为止；自闭合标签结尾的 / 不算在内
            _ => {
                let w = v.split(char::is_whitespace).next().unwrap_or("");
                let w = if w.len() > 1 && w.ends_with('/') && v.trim_end() == w { &w[..w.len() - 1] } else { w };
                (w.to_owned(), ())
            }
        };
        return Some(val.replace("&amp;", "&"));
    }
    None
}

/// 本机在局域网中的 IPv4 地址（供手机等设备填写代理），不含回环和虚拟网卡。
pub fn lan_addresses() -> Vec<String> {
    let Ok(ifs) = if_addrs::get_if_addrs() else { return vec![] };
    let mut out: Vec<String> = ifs
        .into_iter()
        .filter(|i| !i.is_loopback() && !i.name.starts_with("utun") && !i.name.starts_with("bridge"))
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(v4) if v4.is_private() => Some(v4.to_string()),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_ip_sb() {
        let v = json!({"ip":"1.2.3.4","country":"Japan","country_code":"JP","region":"Tokyo","city":"Tokyo","asn":149513,"asn_organization":"Vertex Connectivity LLC","organization":"Vertex","isp":"Vertex","timezone":"Asia/Tokyo","latitude":35.69,"longitude":139.69});
        let i = parse_ip_info("https://api.ip.sb/geoip", &v).unwrap();
        assert_eq!((i.asn.as_str(), i.country_code.as_str(), i.org.as_str(), i.source.as_str()), ("AS149513", "JP", "Vertex Connectivity LLC", "api.ip.sb"));
        assert_eq!(i.timezone, "Asia/Tokyo");
    }

    #[test]
    fn parses_ipwho_is_and_rejects_failures() {
        let v = json!({"ip":"5.6.7.8","success":true,"country":"Singapore","country_code":"sg","city":"Singapore","connection":{"asn":16509,"org":"Amazon","isp":"Amazon.com"},"timezone":{"id":"Asia/Singapore"}});
        let i = parse_ip_info("https://ipwho.is/", &v).unwrap();
        assert_eq!((i.asn.as_str(), i.country_code.as_str(), i.isp.as_str(), i.timezone.as_str()), ("AS16509", "SG", "Amazon.com", "Asia/Singapore"));
        assert!(parse_ip_info("https://ipwho.is/", &json!({"success": false, "message": "limit"})).is_none());
    }

    #[test]
    fn finds_icon_links_by_quality() {
        let html = r#"<head><link rel="icon" href="/favicon-16.png" sizes="16x16"><LINK REL='shortcut icon' href='/f.ico'>
            <link rel="apple-touch-icon" sizes="180x180" href="https://cdn.example/apple.png?a=1&amp;b=2"/>
            <link rel="icon" type="image/png" sizes="192x192" href=/big.png><link rel="stylesheet" href="/x.css"></head>"#;
        assert_eq!(icon_links(html), ["https://cdn.example/apple.png?a=1&b=2", "/big.png", "/favicon-16.png", "/f.ico"]);
    }

    #[test]
    fn recognizes_image_bytes_only() {
        assert!(is_image(b"\x89PNG\r\n\x1a\n...."));
        assert!(is_image(&[0, 0, 1, 0, 1, 0]));
        assert!(is_image(b"<?xml version='1.0'?><svg xmlns='http://www.w3.org/2000/svg'></svg>"));
        assert!(!is_image(b"<!doctype html><html>"));
        assert_eq!(icon_file("www.bilibili.com"), "www.bilibili.com");
        assert_eq!(icon_file("a/../b"), "a_.._b");
    }

    #[test]
    fn parses_ipapi_co() {
        let v = json!({"ip":"9.9.9.9","country_name":"United States","country_code":"US","region":"California","city":"Berkeley","asn":"AS19281","org":"QUAD9","timezone":"America/Los_Angeles"});
        let i = parse_ip_info("https://ipapi.co/json/", &v).unwrap();
        assert_eq!((i.country.as_str(), i.asn.as_str(), i.org.as_str()), ("United States", "AS19281", "QUAD9"));
    }
}

#[cfg(test)]
mod live {
    /// 手动运行：cargo test -p caral-core site_test_live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn site_test_live() {
        let dir = tempfile::tempdir().unwrap();
        let e = crate::Engine::new_ephemeral(dir.path().to_path_buf(), None).unwrap();
        for u in ["https://www.apple.com", "https://github.com", "https://www.bilibili.com", "https://www.baidu.com", "https://www.google.com", "https://www.youtube.com"] {
            println!("{u}: {:?} icon={:?}", e.test_site(u), e.site_icon(u).map(|b| (b.len(), b[..4].to_vec())));
        }
    }
}
