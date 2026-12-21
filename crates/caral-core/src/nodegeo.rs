//! 节点出口 IP 实际所在的地区。
//!
//! 节点名写的地区不一定准（中转、标错、IP 实际属于别的国家）。「全部测速」后在后台经每个能连上的节点
//! 查一次出口 IP 的所在地，记在这里；节点分组、找最快节点的地区范围、自动优选都优先用实测结果，
//! 没查过的仍按名称推断（见 [`crate::region::Regions`]）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::write_private;
use crate::region::Regions;

const FILE: &str = "node-regions.json";
/// 这么久内查过的节点，再次全部测速时不重复查询
pub const FRESH: i64 = 86_400;
/// 这么久没再确认过的记录不再采用（节点的出口可能已经换了）
const TTL: i64 = 90 * 86_400;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    /// 两位国家代码（大写）
    code: String,
    ip: String,
    at: i64,
}

pub struct NodeRegions {
    path: PathBuf,
    /// 订阅 ID → 节点名 → 查询结果
    data: HashMap<String, HashMap<String, Entry>>,
}

impl NodeRegions {
    pub fn load(root: &Path, now: i64) -> Self {
        let path = root.join(FILE);
        let mut data: HashMap<String, HashMap<String, Entry>> =
            std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for nodes in data.values_mut() {
            nodes.retain(|_, e| now - e.at < TTL);
        }
        data.retain(|_, nodes| !nodes.is_empty());
        Self { path, data }
    }

    /// 这个订阅里各节点所属的地区。
    pub fn regions(&self, profile: &str) -> Regions {
        let measured = self.data.get(profile).into_iter().flatten().map(|(n, e)| (n.clone(), e.code.clone())).collect();
        Regions::new(measured)
    }

    /// 最近查过，不必再查。
    pub fn is_fresh(&self, profile: &str, node: &str, now: i64) -> bool {
        self.data.get(profile).and_then(|m| m.get(node)).is_some_and(|e| now - e.at < FRESH)
    }

    /// 记下查询结果；返回地区是否与之前不同（含第一次查到）。
    pub fn record(&mut self, profile: &str, node: &str, code: &str, ip: &str, now: i64) -> bool {
        let entry = Entry { code: code.to_owned(), ip: ip.to_owned(), at: now };
        let old = self.data.entry(profile.to_owned()).or_default().insert(node.to_owned(), entry);
        old.is_none_or(|e| e.code != code)
    }

    /// 去掉订阅里已经没有的节点。
    pub fn retain_nodes(&mut self, profile: &str, keep: impl Fn(&str) -> bool) {
        if let Some(m) = self.data.get_mut(profile) {
            m.retain(|n, _| keep(n));
        }
    }

    pub fn forget_profile(&mut self, id: &str) {
        if self.data.remove(id).is_some() {
            self.save();
        }
    }

    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec(&self.data) {
            let _ = write_private(&self.path, &b);
        }
    }
}

/// 从 Cloudflare 的 `/cdn-cgi/trace` 返回里取（国家代码, 出口 IP）。
/// 认不出国家时（`XX`，或 Tor 出口的 `T1`）为 None。
pub fn parse_trace(body: &str) -> Option<(String, String)> {
    let field = |k: &str| body.lines().find_map(|l| l.trim().strip_prefix(k)).map(str::trim);
    let code = field("loc=")?.to_ascii_uppercase();
    let valid = code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase()) && !matches!(code.as_str(), "XX" | "T1");
    valid.then(|| (code, field("ip=").unwrap_or_default().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cloudflare_trace() {
        let body = "fl=12f\nh=one.one.one.one\nip=203.0.113.7\nts=1.2\ncolo=NRT\nloc=jp\ntls=TLSv1.3\n";
        assert_eq!(parse_trace(body), Some(("JP".into(), "203.0.113.7".into())));
        assert_eq!(parse_trace("ip=1.2.3.4\nloc=XX\n"), None);
        assert_eq!(parse_trace("ip=1.2.3.4\nloc=T1\n"), None);
        assert_eq!(parse_trace("<html>blocked</html>"), None);
    }

    #[test]
    fn records_expire_and_stay_per_profile() {
        let dir = std::env::temp_dir().join(format!("caral-nodegeo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut r = NodeRegions::load(&dir, 1_000);
        assert!(r.record("p1", "香港 01", "JP", "1.2.3.4", 1_000));
        assert!(!r.record("p1", "香港 01", "JP", "1.2.3.4", 1_100));
        assert!(r.record("p1", "香港 01", "US", "1.2.3.5", 1_200));
        assert!(r.is_fresh("p1", "香港 01", 1_200 + FRESH - 1));
        assert!(!r.is_fresh("p2", "香港 01", 1_200));
        assert_eq!(r.regions("p1").code("香港 01"), "US");
        assert_eq!(r.regions("p2").code("香港 01"), "HK");
        r.save();
        assert_eq!(NodeRegions::load(&dir, 1_300).regions("p1").code("香港 01"), "US");
        assert_eq!(NodeRegions::load(&dir, 1_200 + TTL).regions("p1").code("香港 01"), "HK");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
