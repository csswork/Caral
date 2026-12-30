//! 同步的数据模型：键 → 条目（时间戳 + 值或删除标记），按条目「后写者胜」合并。
//!
//! 本机数据不直接记修改时间，而是每次同步前把当前数据与上次记录的摘要（baseline）比对，
//! 有变化的条目打上新的时间戳，消失的条目记为删除。这样不需要在每个修改入口埋点。
//!
//! 状态文件含订阅链接等敏感内容，落盘前用钥匙串里的随机密钥加密（XChaCha20-Poly1305）。

use std::collections::BTreeMap;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// 删除标记保留的时间，超过后清理（届时离线更久的设备可能把已删除的条目带回来）
const TOMBSTONE_TTL_MS: i64 = 180 * 86_400_000;
const STATE_AAD: &[u8] = b"caral-sync-state-v1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// 修改时间（Unix 毫秒）
    pub ts: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub value: Value,
}

impl Entry {
    /// 时间相同时按内容决定，保证各设备合并结果一致。
    fn wins_over(&self, other: &Entry) -> bool {
        (self.ts, self.deleted, digest(&self.value)) > (other.ts, other.deleted, digest(&other.value))
    }
}

pub type Entries = BTreeMap<String, Entry>;
/// 本机当前数据：键 → 值
pub type Items = BTreeMap<String, Value>;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SyncState {
    pub entries: Entries,
    /// 上次对账时本机各条目的摘要
    #[serde(default)]
    pub baseline: BTreeMap<String, String>,
}

pub fn digest(v: &Value) -> String {
    let h = Sha256::digest(serde_json::to_vec(v).unwrap_or_default());
    h.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

impl SyncState {
    /// 把本机当前数据记入：变化的条目更新时间戳，上次还在、现在没了的记为删除。
    /// `in_scope`：本机负责的键（比如只有当前订阅的节点选择），范围外的键不会因为本机没有而被删除。
    /// 返回是否有变化。
    pub fn absorb_local(&mut self, local: &Items, in_scope: impl Fn(&str) -> bool, now: i64) -> bool {
        let mut changed = false;
        for (k, v) in local {
            let h = digest(v);
            if self.baseline.get(k) == Some(&h) {
                continue;
            }
            let prev = self.entries.get(k);
            if prev.is_some_and(|e| !e.deleted && e.value == *v) {
                continue; // 与已知值一致（例如刚从其他设备同步来）
            }
            let ts = prev.map_or(now, |e| now.max(e.ts + 1));
            self.entries.insert(k.clone(), Entry { ts, deleted: false, value: v.clone() });
            changed = true;
        }
        let gone: Vec<String> = self
            .baseline
            .keys()
            .filter(|k| !local.contains_key(*k) && in_scope(k))
            .cloned()
            .collect();
        for k in gone {
            if let Some(e) = self.entries.get_mut(&k)
                && !e.deleted
            {
                *e = Entry { ts: now.max(e.ts + 1), deleted: true, value: Value::Null };
                changed = true;
            }
        }
        self.set_baseline(local);
        changed
    }

    /// 应用到本机后，记下本机现在的样子。
    pub fn set_baseline(&mut self, local: &Items) {
        self.baseline = local.iter().map(|(k, v)| (k.clone(), digest(v))).collect();
    }

    /// 合并对方的条目，返回本方是否有变化。
    pub fn merge(&mut self, remote: &Entries) -> bool {
        let mut changed = false;
        for (k, e) in remote {
            if self.entries.get(k).is_none_or(|mine| e.wins_over(mine)) {
                self.entries.insert(k.clone(), e.clone());
                changed = true;
            }
        }
        changed
    }

    /// 清理过期的删除标记。
    pub fn prune(&mut self, now: i64) {
        self.entries.retain(|_, e| !e.deleted || now - e.ts < TOMBSTONE_TTL_MS);
    }

    /// 发送给对方的条目（可排除本机不愿共享的键）。
    pub fn outgoing(&self, share: impl Fn(&str) -> bool) -> Entries {
        self.entries.iter().filter(|(k, _)| share(k)).map(|(k, e)| (k.clone(), e.clone())).collect()
    }

    /// 某个键当前的有效值（未删除）。
    pub fn live(&self, key: &str) -> Option<&Value> {
        self.entries.get(key).filter(|e| !e.deleted).map(|e| &e.value)
    }

    pub fn is_deleted(&self, key: &str) -> bool {
        self.entries.get(key).is_some_and(|e| e.deleted)
    }

    pub fn live_with_prefix<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a Value)> + 'a {
        self.entries
            .range(prefix.to_owned()..)
            .take_while(move |(k, _)| k.starts_with(prefix))
            .filter(|(_, e)| !e.deleted)
            .map(|(k, e)| (k.as_str(), &e.value))
    }

    pub fn seal(&self, key: &[u8; 32]) -> Vec<u8> {
        seal_bytes(&serde_json::to_vec(self).unwrap_or_default(), key, STATE_AAD)
    }

    /// 解不开（密钥丢失、文件损坏或被改动）时返回 None。
    pub fn open(data: &[u8], key: &[u8; 32]) -> Option<SyncState> {
        serde_json::from_slice(&open_bytes(data, key, STATE_AAD)?).ok()
    }
}

/// 用本机密钥加密要落盘的内容；`aad` 标明用途，不同用途的文件不能互换。
pub fn seal_bytes(plain: &[u8], key: &[u8; 32], aad: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; 24];
    getrandom::fill(&mut nonce).expect("系统随机数不可用");
    let cipher = XChaCha20Poly1305::new(key.into());
    let mut out = nonce.to_vec();
    out.extend(cipher.encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad }).expect("加密失败"));
    out
}

pub fn open_bytes(data: &[u8], key: &[u8; 32], aad: &[u8]) -> Option<Vec<u8>> {
    let (nonce, body) = data.split_at_checked(24)?;
    XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn items(v: &[(&str, Value)]) -> Items {
        v.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()
    }

    #[test]
    fn local_edits_and_deletions_get_timestamps() {
        let mut s = SyncState::default();
        assert!(s.absorb_local(&items(&[("a", json!(1)), ("b", json!(2))]), |_| true, 100));
        assert!(!s.absorb_local(&items(&[("a", json!(1)), ("b", json!(2))]), |_| true, 200), "没变化就不更新");
        assert!(s.absorb_local(&items(&[("a", json!(5))]), |_| true, 300));
        assert_eq!(s.entries["a"], Entry { ts: 300, deleted: false, value: json!(5) });
        assert!(s.entries["b"].deleted && s.entries["b"].ts == 300);
    }

    #[test]
    fn out_of_scope_keys_are_not_deleted() {
        let mut s = SyncState::default();
        s.absorb_local(&items(&[("sel:x:g", json!("n"))]), |_| true, 100);
        assert!(!s.absorb_local(&Items::new(), |k| !k.starts_with("sel:x:"), 200));
        assert!(!s.entries["sel:x:g"].deleted);
    }

    #[test]
    fn two_devices_converge_with_last_writer_wins() {
        let (mut a, mut b) = (SyncState::default(), SyncState::default());
        a.absorb_local(&items(&[("k", json!("a")), ("only-a", json!(1))]), |_| true, 100);
        b.absorb_local(&items(&[("k", json!("b")), ("only-b", json!(2))]), |_| true, 200);
        // b 先收到 a，再把合并结果发回 a
        b.merge(&a.entries);
        a.merge(&b.entries);
        assert_eq!(a.entries, b.entries);
        assert_eq!(a.live("k"), Some(&json!("b")));
        assert!(a.live("only-a").is_some() && a.live("only-b").is_some());

        // 删除传播
        a.set_baseline(&items(&[("k", json!("b")), ("only-a", json!(1)), ("only-b", json!(2))]));
        a.absorb_local(&items(&[("k", json!("b")), ("only-b", json!(2))]), |_| true, 300);
        b.merge(&a.entries);
        assert!(b.is_deleted("only-a"));
    }

    #[test]
    fn same_timestamp_resolves_identically_on_both_sides() {
        let e1 = Entry { ts: 5, deleted: false, value: json!("x") };
        let e2 = Entry { ts: 5, deleted: false, value: json!("y") };
        let (mut a, mut b) = (SyncState::default(), SyncState::default());
        a.entries.insert("k".into(), e1.clone());
        b.entries.insert("k".into(), e2.clone());
        let (ea, eb) = (a.entries.clone(), b.entries.clone());
        a.merge(&eb);
        b.merge(&ea);
        assert_eq!(a.entries, b.entries);
    }

    #[test]
    fn applied_remote_value_is_not_seen_as_local_edit() {
        let mut a = SyncState::default();
        a.merge(&[("k".to_owned(), Entry { ts: 500, deleted: false, value: json!("remote") })].into());
        // 应用后本机变成了 remote，对账时不应把时间戳刷新成现在
        assert!(!a.absorb_local(&items(&[("k", json!("remote"))]), |_| true, 900));
        assert_eq!(a.entries["k"].ts, 500);
    }

    #[test]
    fn sealed_state_round_trips_and_detects_tampering() {
        let mut s = SyncState::default();
        s.absorb_local(&items(&[("sub:1", json!({"url": "https://secret.example/token"}))]), |_| true, 1);
        let key = [7u8; 32];
        let mut sealed = s.seal(&key);
        assert!(!String::from_utf8_lossy(&sealed).contains("secret.example"));
        assert_eq!(SyncState::open(&sealed, &key).unwrap().entries, s.entries);
        assert!(SyncState::open(&sealed, &[8u8; 32]).is_none());
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(SyncState::open(&sealed, &key).is_none());
    }

    #[test]
    fn old_tombstones_are_pruned() {
        let mut s = SyncState::default();
        s.entries.insert("x".into(), Entry { ts: 0, deleted: true, value: Value::Null });
        s.entries.insert("y".into(), Entry { ts: 0, deleted: false, value: json!(1) });
        s.prune(TOMBSTONE_TTL_MS + 1);
        assert!(!s.entries.contains_key("x") && s.entries.contains_key("y"));
    }
}
