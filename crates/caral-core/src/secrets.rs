//! 订阅链接（含 token）与 AI 服务的 API Key 存放在系统钥匙串（Windows 为凭据管理器），不落盘明文。
//! 两者分属不同的钥匙串条目。

#[cfg(any(target_os = "macos", windows))]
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
/// 局域网同步会定期导出本机数据，每次都要读所有订阅链接；不缓存时会反复访问钥匙串，
/// 而 App 签名变化（比如重新构建）后每次访问都会弹出钥匙串授权框。
pub struct Cached<S> {
    inner: S,
    cache: std::sync::Mutex<std::collections::HashMap<String, Option<String>>>,
}

impl<S: SecretStore> Cached<S> {
    pub fn new(inner: S) -> Self {
        Self { inner, cache: Default::default() }
    }
    fn cache(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, Option<String>>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl<S: SecretStore> SecretStore for Cached<S> {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.inner.set(key, value)?;
        self.cache().insert(key.into(), Some(value.into()));
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        if let Some(v) = self.cache().get(key) {
            return Ok(v.clone());
        }
        // 读取失败（比如用户在授权框里点了拒绝）不缓存，下次还会再试
        let v = self.inner.get(key)?;
        self.cache().insert(key.into(), v.clone());
        Ok(v)
    }
    fn delete(&self, key: &str) -> Result<()> {
        self.inner.delete(key)?;
        self.cache().insert(key.into(), None);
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

/// 局域网同步的设备密钥与本地状态加密密钥。
pub fn system_lan() -> Box<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    return Box::new(Keychain(LAN_SERVICE));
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
