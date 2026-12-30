use thiserror::Error;

/// 核心错误。界面按 [`CoreError::code`] 查本地化文案（中/英…），[`CoreError::detail`] 作为参数填入；
/// `Display` 输出中文，作为未翻译时的兜底。
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("{0}")]
    Profile(#[from] caral_profile::Error),
    #[error("文件读写失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("数据格式错误：{0}")]
    Json(#[from] serde_json::Error),
    #[error("配置生成失败：{0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("还没有订阅，请先添加一个订阅链接")]
    NoProfile,
    #[error("找不到这个订阅")]
    UnknownProfile,
    #[error("订阅存在问题：{0}")]
    InvalidProfile(String),
    #[error("找不到 mihomo 内核文件")]
    NoCore,
    #[error("端口 {0} 已被其他程序占用，请在设置里换一个端口")]
    PortInUse(u16),
    #[error("内核启动失败：{0}")]
    CoreStart(String),
    #[error("请先连接")]
    NotRunning,
    #[error("内核接口调用失败：{0}")]
    Controller(String),
    #[error("系统代理设置失败：{0}")]
    SysProxy(String),
    #[error("凭据存储出错：{0}")]
    Secret(String),
    #[error("虚拟网卡模式需要先安装特权助手")]
    HelperRequired,
    #[error("特权助手出错：{0}")]
    Helper(String),
    #[error("已取消")]
    Cancelled,
    #[error("当前系统暂不支持此功能")]
    Unsupported,
    #[error("广告名单下载失败，请检查网络后再试")]
    AdList(String),
    #[error("规则无效：{0}")]
    InvalidRule(caral_profile::custom::RuleIssue),
    #[error("AI 判断未开启")]
    AiDisabled,
    #[error("还没有填写 AI 服务的 API Key")]
    AiNoKey,
    #[error("AI 服务的接口地址需以 http:// 或 https:// 开头")]
    AiBadUrl,
    #[error("AI 服务请求失败：{0}")]
    Ai(String),
    #[error("局域网同步未开启")]
    LanDisabled,
    #[error("找不到这台设备，请确认它在同一网络并已开启局域网同步")]
    LanUnknownDevice,
    #[error("无法连接到对方设备")]
    LanOffline,
    #[error("配对码不正确或已失效，请在对方设备上重新生成")]
    LanBadCode,
    #[error("对方设备的身份与配对时不一致，已拒绝同步")]
    LanUntrusted,
    #[error("同步失败：{0}")]
    Lan(String),
    #[error("局域网互传未开启")]
    ShareOff,
    #[error("没有在线的已配对设备")]
    ShareNoDevice,
    #[error("没有可发送的内容")]
    ShareEmpty,
    #[error("内容太大")]
    ShareTooLarge,
    #[error("对方的 Caral 版本过旧，不支持互传，请先更新")]
    ShareOutdated,
    #[error("对方没有接受，请确认它仍与本机配对")]
    ShareRefused,
    #[error("对方关闭了互传")]
    SharePeerOff,
    #[error("对方没有打开「同步剪贴板」")]
    ShareClipOff,
    #[error("传输中断")]
    ShareInterrupted,
    #[error("原文件已移动、删除或正在变化")]
    ShareGone,
    #[error("「{0}」不是有效的排除项：可填域名（支持 *. 通配）、IP、网段或 <local>")]
    InvalidBypass(String),
    #[error("智能选路未启用")]
    SmartOff,
    #[error("测速只能在「智能」代理模式下进行")]
    SmartNeedsRule,
    #[error("正在测速，请稍候")]
    SmartBusy,
    #[error("这个分组里没有可以测速的节点")]
    SmartNoNodes,
    #[error("候选节点全部连接失败，请检查本机网络")]
    SmartAllFailed,
    #[error("测速地址无效：需以 https:// 开头并使用域名")]
    SmartBadUrl,
}

impl CoreError {
    /// 稳定的错误码，界面据此显示对应语言的文案。新增错误时只加不改。
    pub fn code(&self) -> &'static str {
        use caral_profile::Error as P;
        match self {
            CoreError::Profile(p) => match p {
                P::Empty | P::NoProxies => "sub_no_proxies",
                P::NotUtf8 | P::UnknownFormat | P::Yaml(_) => "sub_format",
                P::BadUrl(_) => "sub_bad_url",
                P::InsecureUrl => "sub_insecure",
                P::TooLarge(_) => "sub_too_large",
                P::Status(_) => "sub_status",
                #[allow(unreachable_patterns)]
                _ => "sub_download",
            },
            CoreError::Io(_) => "io",
            CoreError::Json(_) | CoreError::Yaml(_) => "data",
            CoreError::NoProfile => "no_profile",
            CoreError::UnknownProfile => "unknown_profile",
            CoreError::InvalidProfile(_) => "invalid_profile",
            CoreError::NoCore => "no_core",
            CoreError::PortInUse(_) => "port_in_use",
            CoreError::CoreStart(_) => "core_start",
            CoreError::NotRunning => "not_running",
            CoreError::Controller(_) => "controller",
            CoreError::SysProxy(_) => "sysproxy",
            CoreError::Secret(_) => "secret",
            CoreError::HelperRequired => "helper_required",
            CoreError::Helper(_) => "helper_failed",
            CoreError::Cancelled => "cancelled",
            CoreError::Unsupported => "unsupported",
            CoreError::AdList(_) => "ad_list",
            CoreError::InvalidRule(i) => i.code(),
            CoreError::AiDisabled => "ai_disabled",
            CoreError::AiNoKey => "ai_no_key",
            CoreError::AiBadUrl => "ai_bad_url",
            CoreError::Ai(_) => "ai_failed",
            CoreError::LanDisabled => "lan_disabled",
            CoreError::LanUnknownDevice => "lan_unknown_device",
            CoreError::LanOffline => "lan_offline",
            CoreError::LanBadCode => "lan_bad_code",
            CoreError::LanUntrusted => "lan_untrusted",
            CoreError::Lan(_) => "lan_failed",
            CoreError::ShareOff => "share_off",
            CoreError::ShareNoDevice => "share_no_device",
            CoreError::ShareEmpty => "share_empty",
            CoreError::ShareTooLarge => "share_too_large",
            CoreError::ShareOutdated => "share_outdated",
            CoreError::ShareRefused => "share_refused",
            CoreError::SharePeerOff => "share_peer_off",
            CoreError::ShareClipOff => "share_clip_off",
            CoreError::ShareInterrupted => "share_interrupted",
            CoreError::ShareGone => "share_gone",
            CoreError::InvalidBypass(_) => "bypass_invalid",
            CoreError::SmartOff => "smart_off",
            CoreError::SmartNeedsRule => "smart_needs_rule",
            CoreError::SmartBusy => "smart_busy",
            CoreError::SmartNoNodes => "smart_no_nodes",
            CoreError::SmartAllFailed => "smart_all_failed",
            CoreError::SmartBadUrl => "smart_bad_url",
        }
    }

    /// 文案里的可变部分（端口号、内核给出的原因等），没有则为空。
    pub fn detail(&self) -> String {
        use caral_profile::Error as P;
        match self {
            CoreError::Profile(P::Status(s)) => s.to_string(),
            CoreError::Profile(P::BadUrl(s)) => s.clone(),
            CoreError::Profile(P::Yaml(e)) => e.to_string(),
            CoreError::Profile(P::TooLarge(n)) => (n / 1024 / 1024).to_string(),
            CoreError::Profile(e) => e.to_string(),
            CoreError::Io(e) => e.to_string(),
            CoreError::Json(e) => e.to_string(),
            CoreError::Yaml(e) => e.to_string(),
            CoreError::PortInUse(p) => p.to_string(),
            CoreError::InvalidProfile(s)
            | CoreError::CoreStart(s)
            | CoreError::Controller(s)
            | CoreError::SysProxy(s)
            | CoreError::Secret(s)
            | CoreError::Helper(s)
            | CoreError::Ai(s)
            | CoreError::Lan(s)
            | CoreError::InvalidBypass(s) => s.clone(),
            _ => String::new(),
        }
    }
}

pub type Result<T> = std::result::Result<T, CoreError>;
