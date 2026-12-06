//! 从旧名称 MyClash 迁移到 Caral：数据目录与钥匙串里的订阅链接。只在使用默认数据目录时执行。

use std::path::Path;

/// 旧的数据目录名（与新目录同级）。
pub const LEGACY_DIR_NAME: &str = "MyClash";
/// 旧的钥匙串服务名。
#[cfg(target_os = "macos")]
pub const LEGACY_KEYCHAIN_SERVICE: &str = "MyClash 订阅链接";

/// 旧版本的内核是否还在运行（还在用旧目录）。
fn legacy_core_running(old: &Path) -> bool {
    let Some(pid) = std::fs::read_to_string(old.join("run/core.pid"))
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
    else {
        return false;
    };
    // SAFETY: 信号 0 只检查进程是否存在，不会发送任何信号
    #[cfg(unix)]
    return unsafe { libc::kill(pid, 0) == 0 };
    // 旧名称 MyClash 只发布过 macOS 版，其他平台不会有旧内核
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// 新目录不存在、旧目录存在时，整体改名为新目录。旧版本仍在运行则跳过，下次启动再试。
/// 返回是否发生了迁移。
pub fn migrate_data_dir(new_root: &Path) -> bool {
    let Some(old) = new_root.parent().map(|p| p.join(LEGACY_DIR_NAME)) else {
        return false;
    };
    if new_root.exists() || !old.is_dir() || legacy_core_running(&old) {
        return false;
    }
    std::fs::rename(&old, new_root).is_ok()
}

/// 把旧服务名下的订阅链接搬到新服务名（新服务名下已有的不覆盖），成功后删除旧条目。
#[cfg(target_os = "macos")]
pub fn migrate_keychain(ids: &[String], store: &dyn crate::secrets::SecretStore) {
    use security_framework::passwords::{delete_generic_password, get_generic_password};
    for id in ids {
        let Ok(old) = get_generic_password(LEGACY_KEYCHAIN_SERVICE, id) else {
            continue;
        };
        let Ok(url) = String::from_utf8(old) else {
            continue;
        };
        let exists = store.get(id).ok().flatten().is_some();
        if exists || store.set(id, &url).is_ok() {
            let _ = delete_generic_password(LEGACY_KEYCHAIN_SERVICE, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_legacy_dir_once() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join(LEGACY_DIR_NAME);
        std::fs::create_dir_all(old.join("profiles")).unwrap();
        std::fs::write(old.join("settings.json"), "{}").unwrap();
        let new = base.path().join("Caral");

        assert!(migrate_data_dir(&new));
        assert!(new.join("settings.json").is_file() && !old.exists());
        // 已迁移过：不再动
        assert!(!migrate_data_dir(&new));
    }

    #[test]
    fn skips_while_old_app_running() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join(LEGACY_DIR_NAME);
        std::fs::create_dir_all(old.join("run")).unwrap();
        std::fs::write(old.join("run/core.pid"), std::process::id().to_string()).unwrap();
        assert!(!migrate_data_dir(&base.path().join("Caral")));
        assert!(old.exists());
    }
}
