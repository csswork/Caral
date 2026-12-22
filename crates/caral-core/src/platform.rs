//! 当前平台支持哪些功能。界面按这里决定显示哪些入口，不再各自写死判断。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformFeatures {
    /// 设置系统代理（macOS、Windows）
    pub system_proxy: bool,
    /// 由特权助手运行的虚拟网卡（macOS）
    pub helper: bool,
    /// 由 App 建好虚拟网卡、把描述符交给内核（安卓 VpnService）
    pub tun_fd: bool,
    /// 写入系统 hosts 文件（macOS，经特权助手）
    pub system_hosts: bool,
    /// 从 Clash Verge 导入订阅
    pub verge_import: bool,
    /// 从 SwitchHosts 导入 hosts 方案
    pub switchhosts_import: bool,
    /// 局域网同步
    pub lan_sync: bool,
}

impl PlatformFeatures {
    pub const fn current() -> Self {
        let macos = cfg!(target_os = "macos");
        let android = cfg!(target_os = "android");
        let ios = cfg!(target_os = "ios");
        let windows = cfg!(windows);
        Self {
            system_proxy: macos || windows,
            helper: macos,
            tun_fd: android,
            system_hosts: macos,
            verge_import: !android && !ios,
            switchhosts_import: !android && !ios,
            lan_sync: true,
        }
    }
}
