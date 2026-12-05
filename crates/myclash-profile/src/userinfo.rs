//! 订阅响应头解析：`subscription-userinfo`（流量/到期）、`profile-update-interval`、
//! `content-disposition`（订阅名称）。

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserInfo {
    pub upload: u64,
    pub download: u64,
    /// 0 表示不限流量
    pub total: u64,
    /// Unix 秒；None 表示长期有效
    pub expire: Option<i64>,
}

impl UserInfo {
    pub fn used(&self) -> u64 {
        self.upload.saturating_add(self.download)
    }
}

/// `upload=123; download=456; total=789; expire=1700000000`
pub fn parse_userinfo(header: &str) -> Option<UserInfo> {
    let mut info = UserInfo::default();
    let mut seen = false;
    for part in header.split(';') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        let v = v.trim();
        // 有的机场会返回小数，例如 total=1.073741824E11
        let num = v.parse::<u64>().ok().or_else(|| {
            v.parse::<f64>()
                .ok()
                .filter(|f| *f >= 0.0)
                .map(|f| f as u64)
        });
        match k.trim().to_ascii_lowercase().as_str() {
            "upload" => info.upload = num.unwrap_or(0),
            "download" => info.download = num.unwrap_or(0),
            "total" => info.total = num.unwrap_or(0),
            "expire" => info.expire = num.filter(|n| *n > 0).map(|n| n as i64),
            _ => continue,
        }
        seen = true;
    }
    seen.then_some(info)
}

/// `profile-update-interval` 单位为小时。
pub fn parse_update_interval_hours(header: &str) -> Option<u32> {
    header
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|h| *h > 0.0)
        .map(|h| h.ceil() as u32)
}

/// 从 `content-disposition` 取文件名作为订阅名，支持 RFC 5987 的 `filename*=UTF-8''…`。
pub fn parse_filename(header: &str) -> Option<String> {
    let mut plain = None;
    for part in header.split(';').map(str::trim) {
        if let Some(v) = part.strip_prefix("filename*=") {
            let v = v.split_once("''").map_or(v, |(_, rest)| rest);
            let s = percent_encoding::percent_decode_str(v)
                .decode_utf8()
                .ok()?
                .into_owned();
            return Some(strip_ext(&s));
        }
        if let Some(v) = part.strip_prefix("filename=") {
            plain = Some(strip_ext(v.trim_matches('"')));
        }
    }
    plain.filter(|s| !s.is_empty())
}

fn strip_ext(s: &str) -> String {
    s.strip_suffix(".yaml")
        .or_else(|| s.strip_suffix(".yml"))
        .unwrap_or(s)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn userinfo() {
        let i = parse_userinfo("upload=100; download=200; total=1.073741824E10; expire=1798416000")
            .unwrap();
        assert_eq!(i.used(), 300);
        assert_eq!(i.total, 10_737_418_240);
        assert_eq!(i.expire, Some(1_798_416_000));
        let unlimited = parse_userinfo("upload=0; download=0; total=0; expire=").unwrap();
        assert_eq!((unlimited.total, unlimited.expire), (0, None));
        assert!(parse_userinfo("garbage").is_none());
    }

    #[test]
    fn filename_and_interval() {
        assert_eq!(
            parse_filename("attachment; filename*=UTF-8''%E4%B8%BB%E5%8A%9B.yaml").as_deref(),
            Some("主力")
        );
        assert_eq!(
            parse_filename("attachment; filename=\"MyAirport\"").as_deref(),
            Some("MyAirport")
        );
        assert_eq!(parse_update_interval_hours("12"), Some(12));
        assert_eq!(parse_update_interval_hours("0"), None);
    }
}
