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
        let mut b = reqwest::Client::builder()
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
        for u in ["https://www.apple.com", "https://github.com"] {
            println!("{u}: {:?}", e.test_site(u));
        }
    }
}
