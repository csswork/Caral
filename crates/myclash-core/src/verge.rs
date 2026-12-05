//! 从本机 Clash Verge (Rev) 读取已有订阅，供一键迁移。只读，不修改 Clash Verge 的任何文件。

use std::path::{Path, PathBuf};

use serde_yaml_ng::Value;

use myclash_profile::userinfo::UserInfo;

#[derive(Debug, Clone)]
pub struct VergeProfile {
    pub uid: String,
    pub name: String,
    pub url: Option<String>,
    pub file: PathBuf,
    pub updated_at: Option<i64>,
    pub userinfo: Option<UserInfo>,
    pub update_interval_hours: Option<u32>,
}

pub fn default_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let d = std::env::var_os("HOME").map(|h| {
        PathBuf::from(h)
            .join("Library/Application Support/io.github.clash-verge-rev.clash-verge-rev")
    });
    #[cfg(windows)]
    let d = std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("io.github.clash-verge-rev.clash-verge-rev"));
    #[cfg(not(any(target_os = "macos", windows)))]
    let d = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".local/share/io.github.clash-verge-rev.clash-verge-rev"));
    d.filter(|d| d.join("profiles.yaml").is_file())
}

/// 列出 Clash Verge 中的远程/本地订阅（跳过 merge、script 等增强项）。
pub fn list(dir: &Path) -> Vec<VergeProfile> {
    let Ok(text) = std::fs::read_to_string(dir.join("profiles.yaml")) else {
        return vec![];
    };
    let Ok(doc) = serde_yaml_ng::from_str::<Value>(&text) else {
        return vec![];
    };
    let items = doc
        .get("items")
        .and_then(Value::as_sequence)
        .cloned()
        .unwrap_or_default();
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let n = |v: Option<&Value>, k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_u64);

    items
        .iter()
        .filter(|it| matches!(s(it, "type").as_deref(), Some("remote") | Some("local")))
        .filter_map(|it| {
            let file = dir.join("profiles").join(s(it, "file")?);
            if !file.is_file() {
                return None;
            }
            let extra = it.get("extra");
            let userinfo = extra.map(|_| UserInfo {
                upload: n(extra, "upload").unwrap_or(0),
                download: n(extra, "download").unwrap_or(0),
                total: n(extra, "total").unwrap_or(0),
                expire: n(extra, "expire").filter(|e| *e > 0).map(|e| e as i64),
            });
            Some(VergeProfile {
                uid: s(it, "uid").unwrap_or_default(),
                name: s(it, "name").unwrap_or_else(|| "Clash Verge 订阅".into()),
                url: s(it, "url").filter(|u| u.starts_with("http")),
                file,
                updated_at: it.get("updated").and_then(Value::as_i64),
                userinfo,
                // Clash Verge 的 update_interval 单位是分钟
                update_interval_hours: n(it.get("option"), "update_interval")
                    .map(|m| (m / 60).max(1) as u32),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_remote_items_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("profiles")).unwrap();
        std::fs::write(dir.path().join("profiles/R1.yaml"), "proxies: []").unwrap();
        std::fs::write(
            dir.path().join("profiles.yaml"),
            "current: R1\nitems:\n- {uid: Merge, type: merge, file: Merge.yaml}\n- uid: R1\n  type: remote\n  name: 主力\n  file: R1.yaml\n  url: https://a/sub\n  updated: 1700000000\n  extra: {upload: 1, download: 2, total: 100, expire: 0}\n  option: {update_interval: 360}\n- {uid: R2, type: remote, name: gone, file: missing.yaml, url: 'https://b'}\n",
        )
        .unwrap();
        let l = list(dir.path());
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].name, "主力");
        assert_eq!(l[0].update_interval_hours, Some(6));
        assert_eq!(l[0].userinfo.as_ref().unwrap().used(), 3);
        assert_eq!(l[0].userinfo.as_ref().unwrap().expire, None);
    }
}
