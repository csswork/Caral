use std::path::{Path, PathBuf};

/// MyClash 的数据目录布局：
/// ```text
/// <root>/settings.json     用户设置
/// <root>/profiles.json     订阅元数据（不含订阅链接，链接在钥匙串）
/// <root>/profiles/<id>.yaml 订阅原文（权限 0600）
/// <root>/run/              mihomo 工作目录：config.yaml、geo 数据、缓存、控制 socket
/// ```
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn default_root() -> PathBuf {
        #[cfg(target_os = "macos")]
        let base =
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
        #[cfg(windows)]
        let base = std::env::var_os("APPDATA").map(PathBuf::from);
        #[cfg(not(any(target_os = "macos", windows)))]
        let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"));
        base.unwrap_or_else(std::env::temp_dir).join("MyClash")
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn profiles_index(&self) -> PathBuf {
        self.root.join("profiles.json")
    }
    pub fn profiles(&self) -> PathBuf {
        self.root.join("profiles")
    }
    pub fn profile_body(&self, id: &str) -> PathBuf {
        self.profiles().join(format!("{id}.yaml"))
    }
    pub fn run(&self) -> PathBuf {
        self.root.join("run")
    }
    pub fn config(&self) -> PathBuf {
        self.run().join("config.yaml")
    }
    pub fn socket(&self) -> PathBuf {
        self.run().join("core.sock")
    }
    pub fn pidfile(&self) -> PathBuf {
        self.run().join("core.pid")
    }
    pub fn core_log(&self) -> PathBuf {
        self.run().join("core.log")
    }

    /// 创建目录；Unix 上只有当前用户可访问（0700），保护订阅内容和控制 socket。
    pub fn ensure(&self) -> std::io::Result<()> {
        for d in [self.root.clone(), self.profiles(), self.run()] {
            std::fs::create_dir_all(&d)?;
            restrict_dir(&d)?;
        }
        Ok(())
    }
}

#[cfg(unix)]
fn restrict_dir(p: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700))
}
#[cfg(not(unix))]
fn restrict_dir(_: &Path) -> std::io::Result<()> {
    Ok(())
}

/// 写入只有当前用户可读的文件（先写临时文件再改名，避免写一半崩溃导致损坏）。
pub fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        #[cfg(unix)]
        let mut f = {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&tmp)?
        };
        #[cfg(not(unix))]
        let mut f = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut f, data)?;
        f.sync_all()?;
    }
    std::fs::rename(tmp, path)
}

/// 生成随机十六进制串（订阅 ID、控制接口密钥）。
pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    #[cfg(unix)]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut buf))
            .expect("读取 /dev/urandom 失败");
    }
    #[cfg(not(unix))]
    {
        // Windows 版在 M2 换成 BCryptGenRandom
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        for (i, b) in buf.iter_mut().enumerate() {
            *b = (seed >> ((i % 16) * 8)) as u8 ^ (i as u8).wrapping_mul(151);
        }
    }
    buf.iter().map(|b| format!("{b:02x}")).collect()
}
