//! 应用目录：常见应用与类别的显示名称、对应的分类库代码和本机程序名。
//! 分类库里有、这里没有列出的，名称由代码推出，仍可搜索和添加。

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::geosite::{Code, GeoIndex};

pub struct Known {
    pub code: &'static str,
    pub zh: &'static str,
    pub en: &'static str,
    /// 本机程序名（macOS 与 Windows），竖线分隔
    programs: &'static str,
}

impl Known {
    pub fn programs(&self) -> impl Iterator<Item = &'static str> {
        self.programs.split('|').filter(|s| !s.is_empty())
    }
}

const fn app(code: &'static str, name: &'static str, programs: &'static str) -> Known {
    Known { code, zh: name, en: name, programs }
}
const fn app2(code: &'static str, zh: &'static str, en: &'static str, programs: &'static str) -> Known {
    Known { code, zh, en, programs }
}

/// 类别：包含许多应用。单独设置过的应用优先于类别。
pub const CATEGORIES: &[Known] = &[
    app2("CATEGORY-AI-!CN", "AI 服务", "AI services", ""),
    app2("CATEGORY-DEV", "开发工具", "Developer tools", ""),
    app2("CATEGORY-ENTERTAINMENT", "影音娱乐", "Entertainment", ""),
    app2("CATEGORY-GAMES", "游戏", "Games", ""),
    app2("CATEGORY-SOCIAL-MEDIA-!CN", "社交网络", "Social networks", ""),
    app2("CATEGORY-COMMUNICATION", "通讯聊天", "Messaging", ""),
    app2("CATEGORY-MEDIA", "新闻媒体", "News", ""),
    app2("CATEGORY-SCHOLAR-!CN", "学术资源", "Academic", ""),
    app2("CATEGORY-CRYPTOCURRENCY", "加密货币", "Cryptocurrency", ""),
    app2("CATEGORY-FINANCE", "金融", "Finance", ""),
    app2("CATEGORY-ECOMMERCE", "购物", "Shopping", ""),
    app2("CATEGORY-ADS-ALL", "广告与跟踪", "Ads and trackers", ""),
    app2("CATEGORY-PORN", "成人内容", "Adult content", ""),
    app2("GEOLOCATION-CN", "国内网站", "Sites in China", ""),
];

pub const APPS: &[Known] = &[
    app("OPENAI", "ChatGPT", "ChatGPT|ChatGPT.exe"),
    app("ANTHROPIC", "Claude", "Claude|Claude Helper|claude|claude.exe"),
    app("GOOGLE-GEMINI", "Gemini", ""),
    app("PERPLEXITY", "Perplexity", "Perplexity|Perplexity.exe"),
    app("XAI", "Grok", ""),
    app("CURSOR", "Cursor", "Cursor|Cursor Helper|Cursor.exe"),
    app("GITHUB-COPILOT", "GitHub Copilot", ""),
    app("HUGGINGFACE", "Hugging Face", ""),
    app("DEEPSEEK", "DeepSeek", ""),
    app("ELEVENLABS", "ElevenLabs", ""),
    app("GOOGLE", "Google", ""),
    app("GOOGLE-PLAY", "Google Play", ""),
    app("YOUTUBE", "YouTube", ""),
    app("APPLE", "Apple", ""),
    app("ICLOUD", "iCloud", ""),
    app("APPLE-TVPLUS", "Apple TV+", ""),
    app("APPLE-MUSIC", "Apple Music", ""),
    app("MICROSOFT", "Microsoft", ""),
    app("ONEDRIVE", "OneDrive", "OneDrive|OneDrive.exe"),
    app("BING", "Bing", ""),
    app("AMAZON", "Amazon", ""),
    app("AWS", "AWS", ""),
    app("CLOUDFLARE", "Cloudflare", ""),
    app("TELEGRAM", "Telegram", "Telegram|Telegram Desktop|Telegram.exe"),
    app("WHATSAPP", "WhatsApp", "WhatsApp|WhatsApp.exe"),
    app("SIGNAL", "Signal", "Signal|Signal Helper|Signal.exe"),
    app("LINE", "LINE", "LINE|LINE.exe"),
    app("DISCORD", "Discord", "Discord|Discord Helper|Discord.exe"),
    app("SLACK", "Slack", "Slack|Slack Helper|slack.exe"),
    app("ZOOM", "Zoom", "zoom.us|Zoom.exe"),
    app("MESSENGER", "Messenger", ""),
    app("FACEBOOK", "Facebook", ""),
    app("INSTAGRAM", "Instagram", ""),
    app("THREADS", "Threads", ""),
    app("TWITTER", "X", ""),
    app("REDDIT", "Reddit", ""),
    app("TIKTOK", "TikTok", ""),
    app("PINTEREST", "Pinterest", ""),
    app("LINKEDIN", "LinkedIn", ""),
    app("SNAP", "Snapchat", ""),
    app("TUMBLR", "Tumblr", ""),
    app("BLUESKY", "Bluesky", ""),
    app("QUORA", "Quora", ""),
    app("MEDIUM", "Medium", ""),
    app("PATREON", "Patreon", ""),
    app("NETFLIX", "Netflix", ""),
    app("DISNEY", "Disney+", ""),
    app("HBO", "HBO Max", ""),
    app("HULU", "Hulu", ""),
    app("PRIMEVIDEO", "Prime Video", ""),
    app("SPOTIFY", "Spotify", "Spotify|Spotify Helper|Spotify.exe"),
    app("TWITCH", "Twitch", ""),
    app("SOUNDCLOUD", "SoundCloud", ""),
    app("TIDAL", "TIDAL", "TIDAL|TIDAL.exe"),
    app("VIMEO", "Vimeo", ""),
    app("PLEX", "Plex", "Plex|Plex.exe"),
    app("DAZN", "DAZN", ""),
    app2("BAHAMUT", "巴哈姆特", "Bahamut", ""),
    app("NICONICO", "niconico", ""),
    app("PIXIV", "pixiv", ""),
    app("GITHUB", "GitHub", "GitHub Desktop|GitHubDesktop.exe"),
    app("GITLAB", "GitLab", ""),
    app("DOCKER", "Docker", "com.docker.backend|com.docker.backend.exe"),
    app("NPMJS", "npm", ""),
    app("PYTHON", "Python", ""),
    app("RUST", "Rust", ""),
    app("GOLANG", "Go", ""),
    app("HOMEBREW", "Homebrew", ""),
    app("JETBRAINS", "JetBrains", ""),
    app("STACKEXCHANGE", "Stack Overflow", ""),
    app("VERCEL", "Vercel", ""),
    app("NOTION", "Notion", "Notion|Notion Helper|Notion.exe"),
    app("FIGMA", "Figma", "Figma|Figma Helper|Figma.exe"),
    app("CANVA", "Canva", "Canva|Canva.exe"),
    app("ADOBE", "Adobe", ""),
    app("ATLASSIAN", "Atlassian", ""),
    app("DROPBOX", "Dropbox", "Dropbox|Dropbox.exe"),
    app("EVERNOTE", "Evernote", "Evernote|Evernote.exe"),
    app("PROTONMAIL", "Proton", ""),
    app2("WIKIMEDIA", "维基百科", "Wikipedia", ""),
    app("DUCKDUCKGO", "DuckDuckGo", ""),
    app("PAYPAL", "PayPal", ""),
    app("STRIPE", "Stripe", ""),
    app("WISE", "Wise", ""),
    app("BINANCE", "Binance", "Binance|Binance.exe"),
    app("OKX", "OKX", ""),
    app("STEAM", "Steam", "steam_osx|Steam Helper|steam.exe|steamwebhelper.exe"),
    app("EPICGAMES", "Epic Games", "EpicGamesLauncher|EpicGamesLauncher.exe"),
    app("PLAYSTATION", "PlayStation", ""),
    app("XBOX", "Xbox", ""),
    app("NINTENDO", "Nintendo", ""),
    app2("BLIZZARD", "暴雪", "Blizzard", "Battle.net|Battle.net.exe"),
    app("RIOT", "Riot Games", ""),
    app("EA", "EA", ""),
    app("ROBLOX", "Roblox", "RobloxPlayer|RobloxPlayerBeta.exe"),
    app2("BILIBILI", "哔哩哔哩", "Bilibili", "哔哩哔哩|bilibili|哔哩哔哩.exe"),
    app2("TENCENT", "腾讯", "Tencent", "WeChat|QQ|WeChat.exe|Weixin.exe|QQ.exe"),
    app2("ALIBABA", "阿里巴巴", "Alibaba", ""),
    app2("BAIDU", "百度", "Baidu", ""),
    app2("BYTEDANCE", "字节跳动", "ByteDance", ""),
    app2("DOUYIN", "抖音", "Douyin", "抖音|douyin.exe"),
    app2("NETEASE", "网易", "NetEase", "NeteaseMusic|cloudmusic.exe"),
    app2("JD", "京东", "JD.com", ""),
    app2("ZHIHU", "知乎", "Zhihu", ""),
    app2("XIAOHONGSHU", "小红书", "Xiaohongshu", ""),
    app2("SINA", "新浪微博", "Weibo", ""),
    app2("FEISHU", "飞书", "Feishu", "Lark|Feishu|Feishu.exe"),
    app2("IQIYI", "爱奇艺", "iQIYI", ""),
];

/// 订阅的分组名里常见、与目录名称不同的写法
const ALIASES: &[(&str, &str)] = &[("bilibili", "BILIBILI"), ("twitter", "TWITTER"), ("推特", "TWITTER"), ("油管", "YOUTUBE"), ("奈飞", "NETFLIX"), ("电报", "TELEGRAM"), ("苹果", "APPLE"), ("苹果服务", "APPLE"), ("微软", "MICROSOFT"), ("微软服务", "MICROSOFT"), ("谷歌", "GOOGLE"), ("谷歌服务", "GOOGLE"), ("openai", "OPENAI"), ("disney", "DISNEY"), ("动画疯", "BAHAMUT")];

/// Telegram 客户端直接连 IP，只靠域名认不全。来源：core.telegram.org/resources/cidr.txt
const TELEGRAM_NETS: &[&str] = &[
    "91.108.4.0/22", "91.108.8.0/22", "91.108.12.0/22", "91.108.16.0/22", "91.108.20.0/22", "91.108.56.0/22", "91.105.192.0/23",
    "149.154.160.0/20", "185.76.151.0/24", "2001:b28:f23c::/48", "2001:b28:f23d::/48", "2001:b28:f23f::/48", "2001:67c:4e8::/48", "2a0a:f280::/32",
];

/// 应用专用的 IP 段。
pub fn networks(code: &str) -> &'static [&'static str] {
    if code == "TELEGRAM" { TELEGRAM_NETS } else { &[] }
}

fn index() -> &'static HashMap<&'static str, (&'static Known, bool)> {
    static M: OnceLock<HashMap<&'static str, (&'static Known, bool)>> = OnceLock::new();
    M.get_or_init(|| APPS.iter().map(|k| (k.code, (k, false))).chain(CATEGORIES.iter().map(|k| (k.code, (k, true)))).collect())
}

pub fn known(code: &str) -> Option<&'static Known> {
    index().get(code).map(|(k, _)| *k)
}

pub fn is_category(code: &str) -> bool {
    code.starts_with("CATEGORY-") || code.starts_with("GEOLOCATION-")
}

/// 显示名称；目录里没有的由代码推出，如 `BOOKING` → `Booking`。
pub fn display_name(code: &str, zh: bool) -> String {
    if let Some(k) = known(code) {
        return if zh { k.zh } else { k.en }.to_owned();
    }
    let words = code.trim_start_matches("CATEGORY-").split('-').map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_string() + &c.as_str().to_lowercase()).unwrap_or_default()
    });
    words.collect::<Vec<_>>().join(" ")
}

/// 由名称找应用，用于把订阅里的「🎥 Netflix」这类分组对应到应用。
pub fn code_by_name(name: &str) -> Option<&'static str> {
    let n = name.trim().to_lowercase();
    ALIASES.iter().find(|(a, _)| *a == n).map(|(_, c)| *c).or_else(|| APPS.iter().find(|k| k.zh.to_lowercase() == n || k.en.to_lowercase() == n).map(|k| k.code))
}

/// 不代表具体应用的分类：类别、地域变体、广告等。
fn is_generic(code: &str) -> bool {
    is_category(code) || code.ends_with("-CN") || code.contains("!CN") || code.starts_with("WIN-") || code.starts_with("TLD-") || code.contains("ADS") || matches!(code, "CN" | "PRIVATE" | "GFW" | "GREATFIRE")
}

/// 域名属于哪个应用。目录里有的优先，取范围最小的（YouTube 而不是 Google）；
/// 其余取范围最大的，避免落到同一品牌的零碎分支上。
pub fn owner<'a>(geo: &'a GeoIndex, domain: &str) -> Option<&'a str> {
    let hits: Vec<&Code> = geo.lookup(domain).into_iter().filter(|c| !is_generic(&c.name)).collect();
    let listed = hits.iter().filter(|c| known(&c.name).is_some()).min_by_key(|c| c.size);
    listed.or_else(|| hits.iter().max_by_key(|c| c.size)).map(|c| c.name.as_str())
}

/// 搜索可以添加的应用与类别。没有关键词时列出目录里的，有关键词时也在整个分类库里找。
pub fn search<'a>(geo: &'a GeoIndex, query: &str, limit: usize) -> Vec<&'a Code> {
    let q = query.trim().to_lowercase();
    let matches = |k: &Known| q.is_empty() || k.zh.to_lowercase().contains(&q) || k.en.to_lowercase().contains(&q) || k.code.to_lowercase().contains(&q);
    let mut out: Vec<&Code> = CATEGORIES.iter().chain(APPS).filter(|k| matches(k)).filter_map(|k| geo.get(k.code)).collect();
    if !q.is_empty() {
        let key = q.replace(' ', "-").to_uppercase();
        let mut more: Vec<&Code> = geo.codes().iter().filter(|c| known(&c.name).is_none() && !is_generic(&c.name) && c.name.contains(&key)).collect();
        more.sort_by_key(|c| (!c.name.starts_with(&key), c.name.len()));
        out.extend(more);
    }
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_catalog_or_code() {
        assert_eq!(display_name("BILIBILI", true), "哔哩哔哩");
        assert_eq!(display_name("BILIBILI", false), "Bilibili");
        assert_eq!(display_name("STANDARD-BANK", true), "Standard Bank");
        assert_eq!(code_by_name("BiliBili"), Some("BILIBILI"));
        assert_eq!(code_by_name("Telegram"), Some("TELEGRAM"));
        assert_eq!(code_by_name("主流媒体"), None);
    }

    #[test]
    fn catalog_has_no_duplicate_codes() {
        assert_eq!(index().len(), APPS.len() + CATEGORIES.len());
    }
}
