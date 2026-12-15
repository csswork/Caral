//! 记住每个网络里最快的节点：同一个节点在家里宽带、公司网络、手机流量下的快慢可能差很多。
//!
//! 网络由各平台给出的特征字符串（网关等，不含 Wi-Fi 名称）区分，只保存加盐后的哈希，看不出是哪个网络。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::paths::{random_hex, write_private};

const FILE: &str = "smart-networks.json";
const MAX_NETWORKS: usize = 30;
/// 这么久没再确认过的记录不再采用
const TTL: i64 = 30 * 86_400;

#[derive(Serialize, Deserialize, Default)]
struct Entry {
    node: String,
    at: i64,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Data {
    salt: String,
    /// 网络 → 订阅 ID → 分组 → 最快的节点
    networks: HashMap<String, HashMap<String, HashMap<String, Entry>>>,
}

pub struct NetMemory {
    path: PathBuf,
    data: Data,
    /// 当前网络；还不知道时为空
    current: String,
}

impl NetMemory {
    pub fn load(root: &Path) -> Self {
        let path = root.join(FILE);
        let mut data: Data = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if data.salt.is_empty() {
            data.salt = random_hex(16);
        }
        Self { path, data, current: String::new() }
    }

    /// 当前网络的哈希。
    pub fn current(&self) -> &str {
        &self.current
    }

    /// 设置当前网络（空表示没有网络）；返回是否变了。
    pub fn set_current(&mut self, id: &str) -> bool {
        let hash = if id.is_empty() {
            String::new()
        } else {
            Sha256::digest(format!("{}:{id}", self.data.salt)).iter().take(12).map(|b| format!("{b:02x}")).collect()
        };
        let changed = hash != self.current;
        self.current = hash;
        changed
    }

    /// 记下当前网络里这个分组最快的节点。
    pub fn remember(&mut self, profile: &str, group: &str, node: &str, now: i64) {
        if self.current.is_empty() {
            return;
        }
        let groups = self.data.networks.entry(self.current.clone()).or_default().entry(profile.to_owned()).or_default();
        let e = groups.entry(group.to_owned()).or_default();
        // 没有变化时一天最多写一次盘
        if e.node == node && now - e.at < 86_400 {
            return;
        }
        *e = Entry { node: node.to_owned(), at: now };
        while self.data.networks.len() > MAX_NETWORKS {
            let last = |n: &HashMap<String, HashMap<String, Entry>>| n.values().flat_map(HashMap::values).map(|e| e.at).max().unwrap_or(0);
            let Some(oldest) = self.data.networks.iter().min_by_key(|(_, n)| last(n)).map(|(k, _)| k.clone()) else { break };
            self.data.networks.remove(&oldest);
        }
        self.save();
    }

    /// 当前网络里这个分组上次最快的节点。
    pub fn recall(&self, profile: &str, group: &str, now: i64) -> Option<&str> {
        let e = self.data.networks.get(&self.current)?.get(profile)?.get(group)?;
        (now - e.at < TTL).then_some(e.node.as_str())
    }

    pub fn count(&self) -> usize {
        self.data.networks.len()
    }

    pub fn clear(&mut self) {
        self.data.networks.clear();
        self.save();
    }

    pub fn forget_profile(&mut self, profile: &str) {
        self.data.networks.values_mut().for_each(|n| drop(n.remove(profile)));
        self.data.networks.retain(|_, n| !n.is_empty());
        self.save();
    }

    fn save(&self) {
        if let Ok(b) = serde_json::to_vec(&self.data) {
            let _ = write_private(&self.path, &b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_per_network_without_storing_identity() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = NetMemory::load(dir.path());
        m.remember("p", "G", "x", 0);
        assert_eq!(m.count(), 0, "还不知道是哪个网络时不记");
        assert!(m.set_current("wifi|192.168.1.1"));
        assert!(!m.set_current("wifi|192.168.1.1"));
        m.remember("p", "G", "家里快", 1000);
        assert!(m.set_current("cell|46000"));
        assert_eq!(m.recall("p", "G", 1000), None);
        m.remember("p", "G", "流量快", 1000);

        let mut m = NetMemory::load(dir.path());
        m.set_current("wifi|192.168.1.1");
        assert_eq!(m.recall("p", "G", 2000), Some("家里快"));
        assert_eq!(m.recall("其他订阅", "G", 2000), None);
        assert_eq!(m.recall("p", "G", 1000 + TTL), None, "太久的不采用");
        assert!(!std::fs::read_to_string(dir.path().join(FILE)).unwrap().contains("192.168"));
        m.forget_profile("p");
        assert_eq!(m.count(), 0);
    }

    #[test]
    fn keeps_only_recent_networks() {
        let dir = tempfile::tempdir().unwrap();
        let mut m = NetMemory::load(dir.path());
        for i in 0..40 {
            m.set_current(&format!("n{i}"));
            m.remember("p", "G", "a", i);
        }
        assert_eq!(m.count(), MAX_NETWORKS);
        m.set_current("n0");
        assert_eq!(m.recall("p", "G", 50), None);
        m.set_current("n39");
        assert_eq!(m.recall("p", "G", 50), Some("a"));
    }
}
