//! 订阅存储：元数据在 profiles.json，原文在 profiles/<id>.yaml，链接在钥匙串。

use serde::{Deserialize, Serialize};

use caral_profile::userinfo::UserInfo;
use caral_profile::{Profile, parse};

use crate::error::{CoreError, Result};
use crate::paths::{Paths, random_hex, write_private};
use crate::secrets::SecretStore;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProfileMeta {
    pub id: String,
    pub name: String,
    pub nodes: u32,
    /// 最近一次成功更新的时间（Unix 秒）
    pub updated_at: i64,
    pub used_bytes: u64,
    /// 0 = 不限流量
    pub total_bytes: u64,
    pub expire_at: Option<i64>,
    pub update_interval_hours: u32,
    /// 是否有订阅链接（可在线更新）
    pub remote: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    profiles: Vec<ProfileMeta>,
    /// 主订阅：提供规则、分组和 DNS
    current: Option<String>,
    /// 与主订阅一起使用、只贡献节点的订阅
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    extras: Vec<String>,
}

/// 新增或更新订阅时的附加信息。
#[derive(Debug, Default, Clone)]
pub struct Incoming {
    pub name: String,
    pub url: Option<String>,
    pub userinfo: Option<UserInfo>,
    pub update_interval_hours: Option<u32>,
    pub updated_at: Option<i64>,
}

pub const DEFAULT_UPDATE_HOURS: u32 = 6;

pub struct Store {
    paths: Paths,
    secrets: Box<dyn SecretStore>,
    index: Index,
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Store {
    pub fn open(paths: Paths, secrets: Box<dyn SecretStore>) -> Result<Self> {
        let index = match std::fs::read(paths.profiles_index()) {
            Ok(b) => serde_json::from_slice(&b)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Index::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            paths,
            secrets,
            index,
        })
    }

    fn save(&self) -> Result<()> {
        write_private(
            &self.paths.profiles_index(),
            &serde_json::to_vec_pretty(&self.index)?,
        )?;
        Ok(())
    }

    pub fn list(&self) -> &[ProfileMeta] {
        &self.index.profiles
    }

    pub fn current_id(&self) -> Option<&str> {
        self.index.current.as_deref()
    }

    pub fn get(&self, id: &str) -> Option<&ProfileMeta> {
        self.index.profiles.iter().find(|p| p.id == id)
    }

    /// 正在使用的订阅，主订阅在最前。
    pub fn active_ids(&self) -> Vec<String> {
        self.index.current.iter().chain(&self.index.extras).cloned().collect()
    }

    /// 设置正在使用的订阅，第一个是主订阅；至少要有一个。
    pub fn set_active(&mut self, ids: &[String]) -> Result<()> {
        let mut list: Vec<String> = Vec::new();
        for id in ids {
            self.get(id).ok_or(CoreError::UnknownProfile)?;
            if !list.contains(id) {
                list.push(id.clone());
            }
        }
        if list.is_empty() {
            return Err(CoreError::NoProfile);
        }
        self.index.current = Some(list.remove(0));
        self.index.extras = list;
        self.save()
    }

    #[cfg(test)]
    pub fn set_current(&mut self, id: &str) -> Result<()> {
        self.set_active(&[id.to_owned()])
    }

    /// 把旧名称（MyClash）钥匙串条目里的订阅链接搬到当前服务名下。
    #[cfg(target_os = "macos")]
    pub fn migrate_legacy_secrets(&self) {
        let ids: Vec<String> = self
            .index
            .profiles
            .iter()
            .filter(|p| p.remote)
            .map(|p| p.id.clone())
            .collect();
        crate::legacy::migrate_keychain(&ids, self.secrets.as_ref());
    }

    pub fn url(&self, id: &str) -> Result<Option<String>> {
        self.secrets.get(id)
    }

    /// 解析并保存一个新订阅；第一个订阅自动成为当前订阅。
    pub fn add(&mut self, body: &[u8], incoming: Incoming) -> Result<ProfileMeta> {
        let profile = parse(body)?;
        let id = random_hex(6);
        let meta = self.write(&id, body, &profile, &incoming)?;
        if let Some(url) = &incoming.url {
            self.secrets.set(&id, url)?;
        }
        self.index.profiles.push(meta.clone());
        if self.index.current.is_none() {
            self.index.current = Some(id);
        }
        self.save()?;
        Ok(meta)
    }

    /// 用新下载的内容替换已有订阅，保留名称和链接。
    pub fn replace(
        &mut self,
        id: &str,
        body: &[u8],
        mut incoming: Incoming,
    ) -> Result<ProfileMeta> {
        let old = self.get(id).ok_or(CoreError::UnknownProfile)?.clone();
        let profile = parse(body)?;
        incoming.name = old.name.clone();
        incoming.update_interval_hours = incoming
            .update_interval_hours
            .or(Some(old.update_interval_hours));
        let mut meta = self.write(id, body, &profile, &incoming)?;
        meta.remote = old.remote;
        let slot = self.index.profiles.iter_mut().find(|p| p.id == id).unwrap();
        *slot = meta.clone();
        self.save()?;
        Ok(meta)
    }

    fn write(
        &self,
        id: &str,
        body: &[u8],
        profile: &Profile,
        incoming: &Incoming,
    ) -> Result<ProfileMeta> {
        write_private(&self.paths.profile_body(id), body)?;
        let info = incoming.userinfo.clone().unwrap_or_default();
        Ok(ProfileMeta {
            id: id.to_owned(),
            name: if incoming.name.trim().is_empty() {
                "未命名订阅".into()
            } else {
                incoming.name.trim().to_owned()
            },
            nodes: profile.summary().proxies as u32,
            updated_at: incoming.updated_at.unwrap_or_else(now),
            used_bytes: info.used(),
            total_bytes: info.total,
            expire_at: info.expire,
            update_interval_hours: incoming
                .update_interval_hours
                .unwrap_or(DEFAULT_UPDATE_HOURS),
            remote: incoming.url.is_some(),
        })
    }

    pub fn load(&self, id: &str) -> Result<Profile> {
        self.get(id).ok_or(CoreError::UnknownProfile)?;
        Ok(parse(&std::fs::read(self.paths.profile_body(id))?)?)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<()> {
        let p = self
            .index
            .profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(CoreError::UnknownProfile)?;
        p.name = name.trim().to_owned();
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        self.index.profiles.retain(|p| p.id != id);
        self.index.extras.retain(|x| x != id);
        if self.index.current.as_deref() == Some(id) {
            self.index.current = if self.index.extras.is_empty() {
                self.index.profiles.first().map(|p| p.id.clone())
            } else {
                Some(self.index.extras.remove(0))
            };
        }
        let _ = std::fs::remove_file(self.paths.profile_body(id));
        self.secrets.delete(id)?;
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::Memory;

    const SUB: &[u8] = b"proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['MATCH,G']\n";

    #[test]
    fn add_replace_remove_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        paths.ensure().unwrap();
        let mut s = Store::open(paths.clone(), Box::new(Memory::default())).unwrap();
        let m = s
            .add(
                SUB,
                Incoming {
                    name: "主力".into(),
                    url: Some("https://x/sub?token=t".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            (m.nodes, m.remote, s.current_id()),
            (1, true, Some(m.id.as_str()))
        );
        assert_eq!(
            s.url(&m.id).unwrap().as_deref(),
            Some("https://x/sub?token=t")
        );
        // 链接不能出现在磁盘上的索引里
        let index = std::fs::read_to_string(paths.profiles_index()).unwrap();
        assert!(!index.contains("token"));

        let reopened = Store::open(paths.clone(), Box::new(Memory::default())).unwrap();
        assert_eq!(reopened.list(), s.list());

        let r = s.replace(&m.id, SUB, Incoming::default()).unwrap();
        assert_eq!(r.name, "主力");
        s.remove(&m.id).unwrap();
        assert!(s.list().is_empty() && s.current_id().is_none());
        assert!(s.url(&m.id).unwrap().is_none());
    }

    #[test]
    fn rejects_invalid_body() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        paths.ensure().unwrap();
        let mut s = Store::open(paths, Box::new(Memory::default())).unwrap();
        assert!(s.add(b"<html>login</html>", Incoming::default()).is_err());
        assert!(s.list().is_empty());
    }
}
