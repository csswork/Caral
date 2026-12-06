//! 订阅链接（含 token）与 AI 服务的 API Key 存放在系统钥匙串，不落盘明文。两者分属不同的钥匙串条目。

#[cfg(target_os = "macos")]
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
    #[cfg(not(target_os = "macos"))]
    return Box::new(Memory::default());
}

/// 局域网同步的设备密钥与本地状态加密密钥。
pub fn system_lan() -> Box<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    return Box::new(Keychain(LAN_SERVICE));
    #[cfg(not(target_os = "macos"))]
    return Box::new(Memory::default());
}

/// AI 服务的 API Key。
pub fn system_ai() -> Box<dyn SecretStore> {
    #[cfg(target_os = "macos")]
    return Box::new(Keychain(AI_SERVICE));
    #[cfg(not(target_os = "macos"))]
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
