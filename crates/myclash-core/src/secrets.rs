//! 订阅链接（含 token）存放在系统钥匙串，不落盘明文。

use crate::error::{CoreError, Result};

pub trait SecretStore: Send {
    fn set(&self, key: &str, value: &str) -> Result<()>;
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn delete(&self, key: &str) -> Result<()>;
}

const SERVICE: &str = "MyClash 订阅链接";

#[cfg(target_os = "macos")]
pub struct Keychain;

#[cfg(target_os = "macos")]
impl SecretStore for Keychain {
    fn set(&self, key: &str, value: &str) -> Result<()> {
        security_framework::passwords::set_generic_password(SERVICE, key, value.as_bytes())
            .map_err(|e| CoreError::Secret(e.to_string()))
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        match security_framework::passwords::get_generic_password(SERVICE, key) {
            Ok(v) => Ok(String::from_utf8(v).ok()),
            Err(e) if e.code() == -25300 => Ok(None), // errSecItemNotFound
            Err(e) => Err(CoreError::Secret(e.to_string())),
        }
    }
    fn delete(&self, key: &str) -> Result<()> {
        match security_framework::passwords::delete_generic_password(SERVICE, key) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == -25300 => Ok(()),
            Err(e) => Err(CoreError::Secret(e.to_string())),
        }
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
    return Box::new(Keychain);
    #[cfg(not(target_os = "macos"))]
    return Box::new(Memory::default());
}
