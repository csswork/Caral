//! 订阅链接（含 token）与 AI 服务的 API Key 存放在系统钥匙串（Windows 为凭据管理器），不落盘明文。
//! 两者分属不同的钥匙串条目。macOS 上局域网同步的密钥例外，存在数据目录的私有文件里（见 [`FileStore`]）。

use crate::error::CoreError;
use crate::error::Result;

pub trait SecretStore: Send {
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn delete(&self, key: &str) -> Result<()>;
}

const SERVICE: &str = "Caral 订阅链接";
const AI_SERVICE: &str = "Caral AI 密钥";
const LAN_SERVICE: &str = "Caral 局域网同步";
/// macOS 上存放局域网同步密钥的文件（在数据目录里）。
pub const LAN_FILE: &str = "lan-secrets.json";

/// 系统钥匙串，参数为钥匙串条目的服务名。
#[cfg(target_os = "macos")]
pub struct Keychain(&'static str);

#[cfg(target_os = "macos")]
impl SecretStore for Keychain {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        security_framework::passwords::set_generic_password(self.0, key, value.as_bytes())
            .map_err(|e| CoreError::Secret(e.to_string()))
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        match security_framework::passwords::get_generic_password(self.0, key) {
            Ok(v) => Ok(String::from_utf8(v).ok()),
            Err(e) if e.code() == -25300 => Ok(None), // errSecItemNotFound
            Err(e) => Err(CoreError::Secret(e.to_string())),
        }
    }
    fn delete(&self, key: &str) -> Result<()> {
        match security_framework::passwords::delete_generic_password(self.0, key) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == -25300 => Ok(()),
            Err(e) => Err(CoreError::Secret(e.to_string())),
        }
    }
}

/// Windows 凭据管理器（控制面板 › 凭据管理器 › Windows 凭据），条目名为「服务名/键」。
/// 只有当前用户能读取，系统用 DPAPI 加密保存。
#[cfg(windows)]
pub struct CredManager(&'static str);

#[cfg(windows)]
mod wincred {
    use super::*;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
    use windows_sys::Win32::Security::Credentials::{
        CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW,
        CredDeleteW, CredFree, CredReadW, CredWriteW,
    };

    fn target(service: &str, key: &str) -> Vec<u16> {
        format!("{service}/{key}").encode_utf16().chain(Some(0)).collect()
    }

    fn os_err(code: u32) -> CoreError {
        CoreError::Secret(std::io::Error::from_raw_os_error(code as i32).to_string())
    }

    impl SecretStore for CredManager {
        fn set(&self, key: &str, value: &str) -> Result<()> {
            if value.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
                return Err(CoreError::Secret(format!(
                    "内容过长（{} 字节），凭据管理器单条最多 {CRED_MAX_CREDENTIAL_BLOB_SIZE} 字节",
                    value.len()
                )));
            }
            let mut name = target(self.0, key);
            let mut user: Vec<u16> = "Caral".encode_utf16().chain(Some(0)).collect();
            let mut blob = value.as_bytes().to_vec();
            // SAFETY：纯数据结构，全零合法；指针字段指向在调用期间有效的缓冲区
            let ok = unsafe {
                let mut c: CREDENTIALW = std::mem::zeroed();
                c.Type = CRED_TYPE_GENERIC;
                c.TargetName = name.as_mut_ptr();
                c.UserName = user.as_mut_ptr();
                c.CredentialBlobSize = blob.len() as u32;
                c.CredentialBlob = blob.as_mut_ptr();
                c.Persist = CRED_PERSIST_LOCAL_MACHINE;
                CredWriteW(&c, 0)
            };
            if ok == 0 {
                // SAFETY：读取本线程的错误码
                return Err(os_err(unsafe { GetLastError() }));
            }
            Ok(())
        }

        fn get(&self, key: &str) -> Result<Option<String>> {
            let name = target(self.0, key);
            let mut p: *mut CREDENTIALW = null_mut();
            // SAFETY：name 以 0 结尾；成功时 p 由系统分配，读完用 CredFree 释放
            unsafe {
                if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 {
                    let e = GetLastError();
                    return if e == ERROR_NOT_FOUND { Ok(None) } else { Err(os_err(e)) };
                }
                let c = &*p;
                let bytes = if c.CredentialBlob.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
                };
                CredFree(p.cast());
                Ok(String::from_utf8(bytes).ok())
            }
        }

        fn delete(&self, key: &str) -> Result<()> {
            let name = target(self.0, key);
            // SAFETY：name 以 0 结尾
            unsafe {
                if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) == 0 {
                    let e = GetLastError();
                    if e != ERROR_NOT_FOUND {
                        return Err(os_err(e));
                    }
                }
            }
            Ok(())
        }
    }
}

/// 在内存里缓存读到的凭据：同一条目在一次运行里只访问系统凭据库一次。
///
/// 局域网同步会定期导出本机数据，每次都要读所有订阅链接；界面每秒刷新状态时还会读设备密钥。
/// 不缓存时会反复访问钥匙串，而 App 签名变化（比如重新构建、更新）后每次访问都会弹出钥匙串授权框。
///
/// 读取失败（比如用户在授权框里点了「拒绝」）也缓存下来，本次运行不再询问，否则授权框关掉马上又弹出来；
/// 下次启动 App 时会重新询问。写入或删除成功后以新值为准。
pub struct Cached<S> {
    inner: S,
    cache: std::sync::Mutex<std::collections::HashMap<String, std::result::Result<Option<String>, String>>>,
}

impl<S: SecretStore> Cached<S> {
    pub fn new(inner: S) -> Self {
        Self { inner, cache: Default::default() }
    }
    #[allow(clippy::type_complexity)]
    fn cache(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, std::result::Result<Option<String>, String>>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<S: SecretStore> SecretStore for Cached<S> {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.inner.set(key, value)?;
        self.cache().insert(key.into(), Ok(Some(value.into())));
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        if let Some(v) = self.cache().get(key) {
            return v.clone().map_err(CoreError::Secret);
        }
        let v = self.inner.get(key);
        let stored = match &v {
            Ok(v) => Ok(v.clone()),
            Err(CoreError::Secret(e)) => Err(e.clone()),
            Err(e) => Err(e.to_string()),
        };
        self.cache().insert(key.into(), stored);
        v
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.inner.delete(key)?;
        self.cache().insert(key.into(), Ok(None));
        Ok(())
    }
}

impl SecretStore for Box<dyn SecretStore> {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        (**self).set(key, value)
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        (**self).get(key)
    }
    fn delete(&self, key: &str) -> Result<()> {
        (**self).delete(key)
    }
}

/// 给凭据存储加上内存缓存。
pub fn cached(inner: Box<dyn SecretStore>) -> Box<dyn SecretStore> {
    Box::new(Cached::new(inner))
}

/// 由宿主平台提供的凭据库（如安卓的 Keystore），按「服务名 + 键」存取。
/// 引擎把订阅链接、AI 密钥、局域网同步密钥分别放在不同的服务名下。
pub trait SecretBackend: Send + Sync {
    fn set(&self, service: &str, key: &str, value: &str) -> Result<()>;
    fn get(&self, service: &str, key: &str) -> Result<Option<String>>;
    fn delete(&self, service: &str, key: &str) -> Result<()>;
}

/// 把平台凭据库限定到一个服务名下。
pub struct Scoped {
    backend: std::sync::Arc<dyn SecretBackend>,
    service: &'static str,
}

impl SecretStore for Scoped {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.backend.set(self.service, key, value)
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        self.backend.get(self.service, key)
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.backend.delete(self.service, key)
    }
}

/// 订阅链接、AI 密钥、局域网同步密钥三个存储，都落在同一个平台凭据库里。
pub fn from_backend(
    backend: std::sync::Arc<dyn SecretBackend>,
) -> (Box<dyn SecretStore>, Box<dyn SecretStore>, Box<dyn SecretStore>) {
    let scoped = |service| Box::new(Scoped { backend: backend.clone(), service }) as Box<dyn SecretStore>;
    (scoped(SERVICE), scoped(AI_SERVICE), scoped(LAN_SERVICE))
}

/// 存在数据目录里一个只有当前用户可读写的文件（0600）里，内容是「键 → 值」的 JSON 对象。
///
/// macOS 上局域网同步的密钥放在这里：App 用自签名证书签名、没有 Team ID，
/// 钥匙串按每次构建的 cdhash 记授权，每次更新都会弹授权框；局域网同步启动就要读密钥，体验太差。
pub struct FileStore {
    path: std::path::PathBuf,
    lock: std::sync::Mutex<()>,
}

impl FileStore {
    pub fn new(path: std::path::PathBuf) -> Self {
        Self { path, lock: Default::default() }
    }
    fn read_all(&self) -> Result<std::collections::BTreeMap<String, String>> {
        match std::fs::read(&self.path) {
            Ok(b) => serde_json::from_slice(&b)
                .map_err(|e| CoreError::Secret(format!("{} 已损坏：{e}", self.path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
            Err(e) => Err(CoreError::Secret(e.to_string())),
        }
    }
    fn write_all(&self, m: &std::collections::BTreeMap<String, String>) -> Result<()> {
        let b = serde_json::to_vec_pretty(m).map_err(|e| CoreError::Secret(e.to_string()))?;
        crate::paths::write_private(&self.path, &b).map_err(|e| CoreError::Secret(e.to_string()))
    }
}

impl SecretStore for FileStore {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = self.read_all()?;
        m.insert(key.into(), value.into());
        self.write_all(&m)
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        Ok(self.read_all()?.remove(key))
    }
    fn delete(&self, key: &str) -> Result<()> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = self.read_all()?;
        if m.remove(key).is_some() {
            self.write_all(&m)?;
        }
        Ok(())
    }
}

/// 换存储位置时用：先读新位置；新位置没有的条目再到旧位置找一次，找到就搬到新位置，之后不再访问旧位置。
/// 旧位置读取失败（比如钥匙串授权框里点了「拒绝」）时报错而不是当作没有，免得生成新密钥覆盖掉原来的。
pub struct Migrating<N, O> {
    new: N,
    old: O,
}

impl<N: SecretStore, O: SecretStore> Migrating<N, O> {
    pub fn new(new: N, old: O) -> Self {
        Self { new, old }
    }
}

impl<N: SecretStore, O: SecretStore> SecretStore for Migrating<N, O> {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.new.set(key, value)
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        if let Some(v) = self.new.get(key)? {
            return Ok(Some(v));
        }
        let v = self.old.get(key)?;
        if let Some(v) = &v {
            self.new.set(key, v)?;
        }
        Ok(v)
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.new.delete(key)?;
        // 旧位置里的也删掉，否则下次读取又会被搬回来
        self.old.delete(key)
    }
}

/// 测试及暂未接入系统凭据库的平台使用。
#[derive(Default)]
pub struct Memory(std::sync::Mutex<std::collections::HashMap<String, String>>);

impl SecretStore for Memory {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

pub fn system() -> Box<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    return Box::new(Keychain(SERVICE));
    #[cfg(windows)]
    return Box::new(CredManager(SERVICE));
    #[cfg(not(any(target_os = "macos", windows)))]
    return Box::new(Memory::default());
}

/// 局域网同步的设备密钥与本地状态加密密钥。`root` 为数据目录。
///
/// macOS 上存在数据目录的 [`LAN_FILE`] 里（见 [`FileStore`]），旧版存在钥匙串里的会在第一次读取时搬过来。
pub fn system_lan(root: &std::path::Path) -> Box<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    return Box::new(Migrating::new(FileStore::new(root.join(LAN_FILE)), Keychain(LAN_SERVICE)));
    #[cfg(not(target_os = "macos"))]
    let _ = root;
    #[cfg(windows)]
    return Box::new(CredManager(LAN_SERVICE));
    #[cfg(not(any(target_os = "macos", windows)))]
    return Box::new(Memory::default());
}

/// AI 服务的 API Key。
pub fn system_ai() -> Box<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    return Box::new(Keychain(AI_SERVICE));
    #[cfg(windows)]
    return Box::new(CredManager(AI_SERVICE));
    #[cfg(not(any(target_os = "macos", windows)))]
    return Box::new(Memory::default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Fake(Mutex<HashMap<(String, String), String>>);
    impl SecretBackend for Fake {
        fn set(&self, service: &str, key: &str, value: &str) -> Result<()> {
            self.0.lock().unwrap().insert((service.into(), key.into()), value.into());
            Ok(())
        }
        fn get(&self, service: &str, key: &str) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().get(&(service.into(), key.into())).cloned())
        }
        fn delete(&self, service: &str, key: &str) -> Result<()> {
            self.0.lock().unwrap().remove(&(service.into(), key.into()));
            Ok(())
        }
    }

    /// 记录访问次数的存储。
    #[derive(Default)]
    struct Counting {
        inner: Memory,
        gets: std::sync::atomic::AtomicUsize,
    }
    impl SecretStore for Counting {
        fn set(&self, key: &str, value: &str) -> Result<()> {
            self.inner.set(key, value)
        }
        fn get(&self, key: &str) -> Result<Option<String>> {
            self.gets.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.inner.get(key)
        }
        fn delete(&self, key: &str) -> Result<()> {
            self.inner.delete(key)
        }
    }

    #[test]
    fn cache_reads_each_entry_once() {
        let c = Cached::new(Counting::default());
        c.inner.inner.set("a", "1").unwrap(); // 启动前已存在于系统凭据库
        for _ in 0..5 {
            assert_eq!(c.get("a").unwrap().as_deref(), Some("1"));
            assert_eq!(c.get("missing").unwrap(), None);
        }
        assert_eq!(c.inner.gets.load(std::sync::atomic::Ordering::Relaxed), 2);
        c.set("a", "2").unwrap();
        assert_eq!(c.get("a").unwrap().as_deref(), Some("2"));
        c.delete("a").unwrap();
        assert_eq!(c.get("a").unwrap(), None);
        assert_eq!(c.inner.gets.load(std::sync::atomic::Ordering::Relaxed), 2);
    }

    /// 每次读取都失败（相当于用户在钥匙串授权框里点了「拒绝」）的存储。
    #[derive(Default)]
    struct Denying {
        gets: std::sync::atomic::AtomicUsize,
    }
    impl SecretStore for Denying {
        fn set(&self, _: &str, _: &str) -> Result<()> {
            Ok(())
        }
        fn get(&self, _: &str) -> Result<Option<String>> {
            self.gets.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Err(CoreError::Secret("denied".into()))
        }
        fn delete(&self, _: &str) -> Result<()> {
            Ok(())
        }
    }

    #[test]
    fn denied_read_is_not_retried_in_the_same_run() {
        let c = Cached::new(Denying::default());
        for _ in 0..5 {
            assert!(c.get("device-key").is_err());
        }
        assert_eq!(c.inner.gets.load(std::sync::atomic::Ordering::Relaxed), 1);
        // 用户主动重新写入后以新值为准
        c.set("device-key", "v").unwrap();
        assert_eq!(c.get("device-key").unwrap().as_deref(), Some("v"));
    }

    #[test]
    fn file_store_is_private_and_persistent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(LAN_FILE);
        let f = FileStore::new(path.clone());
        assert_eq!(f.get("a").unwrap(), None);
        f.set("a", "1").unwrap();
        f.set("b", "2").unwrap();
        f.delete("b").unwrap();
        let f = FileStore::new(path.clone());
        assert_eq!(f.get("a").unwrap().as_deref(), Some("1"));
        assert_eq!(f.get("b").unwrap(), None);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // 文件损坏时报错，不当作空（否则会生成新的设备密钥覆盖掉）
        std::fs::write(&path, b"{oops").unwrap();
        assert!(f.get("a").is_err());
    }

    #[test]
    fn migrating_moves_old_entries_once() {
        let old = Counting::default();
        old.inner.set("device-key", "k").unwrap();
        let m = Migrating::new(Memory::default(), old);
        for _ in 0..3 {
            assert_eq!(m.get("device-key").unwrap().as_deref(), Some("k"));
        }
        assert_eq!(m.old.gets.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(m.new.get("device-key").unwrap().as_deref(), Some("k"));
        // 新旧都没有：返回空，之后写入只进新位置
        assert_eq!(m.get("state-key").unwrap(), None);
        m.set("state-key", "s").unwrap();
        assert_eq!(m.old.inner.get("state-key").unwrap(), None);
        // 删除时新旧都删，不会被搬回来
        m.delete("device-key").unwrap();
        assert_eq!(m.get("device-key").unwrap(), None);
    }

    #[test]
    fn migrating_does_not_hide_old_read_errors() {
        let m = Migrating::new(Memory::default(), Denying::default());
        assert!(m.get("device-key").is_err());
        assert_eq!(m.new.get("device-key").unwrap(), None);
    }

    #[test]
    fn backend_stores_are_kept_apart_by_service() {
        let fake = Arc::new(Fake::default());
        let (subs, ai, lan) = from_backend(fake.clone());
        subs.set("k", "订阅").unwrap();
        ai.set("k", "AI").unwrap();
        assert_eq!(subs.get("k").unwrap().as_deref(), Some("订阅"));
        assert_eq!(ai.get("k").unwrap().as_deref(), Some("AI"));
        assert_eq!(lan.get("k").unwrap(), None);
        ai.delete("k").unwrap();
        assert_eq!(ai.get("k").unwrap(), None);
        assert_eq!(subs.get("k").unwrap().as_deref(), Some("订阅"));
        assert_eq!(fake.0.lock().unwrap().len(), 1);
    }
}
