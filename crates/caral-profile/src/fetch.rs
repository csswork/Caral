//! 下载订阅。很多机场按 User-Agent 决定返回 Clash YAML 还是 base64 链接列表，
//! 所以默认伪装成 Clash Verge / mihomo 的 UA，保证与 Clash Verge 拿到同样的内容。

use std::time::Duration;

use crate::error::{Error, Result};
use crate::parse::{Profile, parse};
use crate::userinfo::{UserInfo, parse_filename, parse_update_interval_hours, parse_userinfo};

/// 与 Clash Verge Rev 相同的 UA，机场据此返回 Clash Meta 格式。
pub const DEFAULT_USER_AGENT: &str = "clash-verge/v2.4.2";
/// 订阅体积上限，防止恶意服务器塞满内存（你本地最大的订阅约 1.5 MB）。
pub const MAX_BODY: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct FetchOptions {
    pub user_agent: String,
    pub timeout: Duration,
    /// 默认拒绝 http://，用户在界面上确认后才放开
    pub allow_http: bool,
    /// 通过本地代理下载（订阅地址被墙时使用），例如 `http://127.0.0.1:7890`
    pub via_proxy: Option<String>,
}

impl Default for FetchOptions {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.into(),
            timeout: Duration::from_secs(30),
            allow_http: false,
            via_proxy: None,
        }
    }
}

#[derive(Debug)]
pub struct Fetched {
    pub profile: Profile,
    pub userinfo: Option<UserInfo>,
    pub update_interval_hours: Option<u32>,
    pub suggested_name: Option<String>,
}

pub fn check_url(raw: &str, allow_http: bool) -> Result<url::Url> {
    let u = url::Url::parse(raw.trim()).map_err(|e| Error::BadUrl(e.to_string()))?;
    match u.scheme() {
        "https" => Ok(u),
        "http" if allow_http => Ok(u),
        "http" => Err(Error::InsecureUrl),
        s => Err(Error::BadUrl(format!("不支持的协议 {s}"))),
    }
}

/// 所有 HTTPS 客户端的起点。
///
/// 桌面平台用系统的证书校验（rustls-platform-verifier）。安卓上那套校验需要先通过 JNI 拿到
/// Context 并引入一个 Gradle 组件，这里改为直接读取系统证书目录，只信任系统内置的根证书
/// （不信任用户自己装的证书，与安卓 7.0 起应用的默认行为一致）。
pub fn client_builder() -> reqwest::ClientBuilder {
    let b = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    let b = b.tls_certs_only(android_roots());
    b
}

/// 安卓系统内置的根证书。安卓 14 起放在可随模块更新的 conscrypt 目录，旧版本在 /system 下。
#[cfg(target_os = "android")]
fn android_roots() -> Vec<reqwest::Certificate> {
    for dir in ["/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts"] {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let certs: Vec<_> = entries
            .flatten()
            .filter_map(|e| std::fs::read(e.path()).ok())
            .filter_map(|pem| reqwest::Certificate::from_pem(&pem).ok())
            .collect();
        if !certs.is_empty() {
            return certs;
        }
    }
    Vec::new()
}

pub async fn fetch(raw_url: &str, opts: &FetchOptions) -> Result<Fetched> {
    let url = check_url(raw_url, opts.allow_http)?;
    let mut builder = client_builder()
        .user_agent(&opts.user_agent)
        .timeout(opts.timeout)
        // 限制重定向，并禁止从 https 被降级到 http
        .redirect(reqwest::redirect::Policy::custom({
            let allow_http = opts.allow_http;
            move |a| {
                if a.previous().len() >= 5 {
                    a.error("重定向次数过多")
                } else if a.url().scheme() != "https" && !allow_http {
                    a.error("拒绝重定向到非 HTTPS 地址")
                } else {
                    a.follow()
                }
            }
        }));
    builder = match &opts.via_proxy {
        Some(p) => builder.proxy(reqwest::Proxy::all(p)?),
        None => builder.no_proxy(),
    };
    let client = builder.build()?;

    let mut resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        return Err(Error::Status(resp.status().as_u16()));
    }
    let header = |name: &str| {
        resp.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let userinfo = header("subscription-userinfo")
        .as_deref()
        .and_then(parse_userinfo);
    let update_interval_hours = header("profile-update-interval")
        .as_deref()
        .and_then(parse_update_interval_hours);
    let suggested_name = header("content-disposition")
        .as_deref()
        .and_then(parse_filename);

    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(Error::TooLarge(MAX_BODY));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Fetched {
        profile: parse(&body)?,
        userinfo,
        update_interval_hours,
        suggested_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_policy() {
        assert!(check_url("https://a.com/sub?token=x", false).is_ok());
        assert!(matches!(
            check_url("http://a.com/sub", false),
            Err(Error::InsecureUrl)
        ));
        assert!(check_url("http://a.com/sub", true).is_ok());
        assert!(matches!(
            check_url("file:///etc/passwd", true),
            Err(Error::BadUrl(_))
        ));
    }
}
