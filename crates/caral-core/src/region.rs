//! 从节点名推断地区：优先名称里的旗帜 emoji，其次国家 / 城市关键词，最后独立的两字母代码。
//! 规则与 macOS 界面的 `Flags.swift` 保持一致。
//!
//! 名称写的不一定准，全部测速后查到的出口 IP 所在地区（见 `nodegeo`）优先，见 [`Regions`]。

use std::collections::HashMap;

/// 关键词按顺序匹配，较长或易混的放前面（如「印度尼西亚」在「印度」之前）。
const KEYWORDS: &[(&str, &[&str])] = &[
    ("HK", &["香港", "Hong Kong", "HongKong"]),
    ("MO", &["澳门", "澳門", "Macau", "Macao"]),
    ("TW", &["台湾", "台灣", "台北", "新北", "Taiwan", "Taipei"]),
    ("JP", &["日本", "东京", "東京", "大阪", "Japan", "Tokyo", "Osaka"]),
    ("KR", &["韩国", "韓國", "首尔", "首爾", "春川", "Korea", "Seoul"]),
    ("SG", &["新加坡", "狮城", "獅城", "Singapore"]),
    ("ID", &["印度尼西亚", "印尼", "雅加达", "Indonesia", "Jakarta"]),
    ("IN", &["印度", "孟买", "India", "Mumbai"]),
    ("US", &["美国", "美國", "洛杉矶", "硅谷", "圣何塞", "纽约", "西雅图", "达拉斯", "芝加哥", "凤凰城", "United States", "America", "Los Angeles", "San Jose", "Seattle", "New York"]),
    ("CA", &["加拿大", "多伦多", "温哥华", "蒙特利尔", "Canada", "Toronto", "Vancouver"]),
    ("GB", &["英国", "英國", "伦敦", "United Kingdom", "Britain", "London"]),
    ("DE", &["德国", "德國", "法兰克福", "Germany", "Frankfurt"]),
    ("FR", &["法国", "法國", "巴黎", "France", "Paris"]),
    ("NL", &["荷兰", "荷蘭", "阿姆斯特丹", "Netherlands", "Amsterdam"]),
    ("RU", &["俄罗斯", "俄羅斯", "莫斯科", "Russia", "Moscow"]),
    ("TR", &["土耳其", "伊斯坦布尔", "Turkey", "Türkiye", "Istanbul"]),
    ("AU", &["澳大利亚", "澳洲", "悉尼", "墨尔本", "Australia", "Sydney"]),
    ("NZ", &["新西兰", "New Zealand"]),
    ("MY", &["马来西亚", "馬來西亞", "吉隆坡", "Malaysia"]),
    ("TH", &["泰国", "泰國", "曼谷", "Thailand", "Bangkok"]),
    ("VN", &["越南", "Vietnam"]),
    ("PH", &["菲律宾", "Philippines", "Manila"]),
    ("KH", &["柬埔寨", "Cambodia"]),
    ("AR", &["阿根廷", "Argentina"]),
    ("BR", &["巴西", "Brazil"]),
    ("CL", &["智利", "Chile"]),
    ("MX", &["墨西哥", "Mexico"]),
    ("IT", &["意大利", "米兰", "Italy", "Milan"]),
    ("ES", &["西班牙", "马德里", "Spain", "Madrid"]),
    ("CH", &["瑞士", "苏黎世", "Switzerland", "Zurich"]),
    ("SE", &["瑞典", "Sweden"]),
    ("FI", &["芬兰", "Finland"]),
    ("NO", &["挪威", "Norway"]),
    ("DK", &["丹麦", "Denmark"]),
    ("IE", &["爱尔兰", "Ireland"]),
    ("PL", &["波兰", "Poland"]),
    ("UA", &["乌克兰", "Ukraine"]),
    ("AT", &["奥地利", "Austria"]),
    ("BE", &["比利时", "Belgium"]),
    ("PT", &["葡萄牙", "Portugal"]),
    ("AE", &["阿联酋", "迪拜", "Dubai", "Emirates"]),
    ("IL", &["以色列", "Israel"]),
    ("ZA", &["南非", "South Africa"]),
    ("EG", &["埃及", "Egypt"]),
    ("NG", &["尼日利亚", "Nigeria"]),
    ("KZ", &["哈萨克", "Kazakhstan"]),
    ("PK", &["巴基斯坦", "Pakistan"]),
    ("MN", &["蒙古", "Mongolia"]),
    ("IS", &["冰岛", "Iceland"]),
];

/// 独立出现的两字母代码（如「HK 01」「US-LA」），只认大写，避免误伤普通单词。
const CODES: &[&str] = &[
    "HK", "MO", "TW", "JP", "KR", "SG", "US", "UK", "GB", "DE", "FR", "CA", "AU", "IN", "RU", "NL", "TR", "MY", "TH", "VN", "PH", "ID", "AR", "BR",
];

/// 返回两位国家 / 地区代码；识别不出时为 None。
pub fn region_of(name: &str) -> Option<String> {
    if let Some(c) = flag(name) {
        return Some(c);
    }
    let lower = name.to_lowercase();
    if let Some((code, _)) = KEYWORDS.iter().find(|(_, words)| words.iter().any(|w| lower.contains(&w.to_lowercase()))) {
        return Some((*code).to_owned());
    }
    name.split(|c: char| !c.is_ascii_alphabetic())
        .find(|t| CODES.contains(t))
        .map(|t| if t == "UK" { "GB" } else { t }.to_owned())
}

/// 识别不出地区的节点归入的类别。
pub const OTHER: &str = "other";

/// 节点所属地区：查到过出口 IP 所在地的用实测结果，其余按名称推断。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Regions(HashMap<String, String>);

impl Regions {
    /// `measured`：节点名 → 出口 IP 所在的国家代码。
    pub fn new(measured: HashMap<String, String>) -> Self {
        Self(measured)
    }

    pub fn of(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned().or_else(|| region_of(name))
    }

    /// 所属的地区代码；识别不出时为 [`OTHER`]。
    pub fn code(&self, name: &str) -> String {
        self.of(name).unwrap_or_else(|| OTHER.to_owned())
    }
}

/// 名称里的第一个旗帜 emoji（两个连续的区域指示符）→ 国家代码。
fn flag(name: &str) -> Option<String> {
    let letter = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c).then(|| (b'A' + (c as u32 - 0x1F1E6) as u8) as char);
    let chars: Vec<char> = name.chars().collect();
    chars.windows(2).find_map(|w| Some([letter(w[0])?, letter(w[1])?].iter().collect()))
}

#[cfg(test)]
mod tests {
    use super::{Regions, region_of};

    #[test]
    fn recognizes_flags_keywords_and_codes() {
        for (name, want) in [
            ("🇭🇰 香港 01", Some("HK")),
            ("🇯🇵 Premium", Some("JP")),
            ("印度尼西亚 02", Some("ID")),
            ("印度 孟买", Some("IN")),
            ("Los Angeles | BGP", Some("US")),
            ("US-LA 3", Some("US")),
            ("UK 01", Some("GB")),
            ("status ok", None),
            ("高速专线 5", None),
        ] {
            assert_eq!(region_of(name).as_deref(), want, "{name}");
        }
    }

    #[test]
    fn measured_region_wins_over_name() {
        let r = Regions::new([("香港 01".to_owned(), "JP".to_owned())].into());
        assert_eq!(r.code("香港 01"), "JP");
        assert_eq!(r.code("香港 02"), "HK");
        assert_eq!(r.code("高速专线 5"), "other");
    }
}
