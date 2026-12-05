use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("订阅内容为空")]
    Empty,
    #[error("订阅内容不是 UTF-8 文本")]
    NotUtf8,
    #[error("无法识别的订阅格式：既不是 Clash 配置，也不是节点链接列表")]
    UnknownFormat,
    #[error("订阅中没有可用节点")]
    NoProxies,
    #[error("YAML 解析失败：{0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("订阅地址无效：{0}")]
    BadUrl(String),
    #[error("为安全起见拒绝使用明文 HTTP 订阅地址")]
    InsecureUrl,
    #[error("订阅内容超过大小上限（{0} 字节）")]
    TooLarge(usize),
    #[cfg(feature = "fetch")]
    #[error("下载订阅失败：{0}")]
    Http(#[from] reqwest::Error),
    #[error("订阅服务器返回状态码 {0}")]
    Status(u16),
}

pub type Result<T> = std::result::Result<T, Error>;
