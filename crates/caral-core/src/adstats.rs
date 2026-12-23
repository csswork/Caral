//! 广告拦截的统计：今天每个应用被拦了哪些域名。只留当天的，存在本机。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// 最多记多少个「应用 + 域名」。超出后只计总数，防止异常应用不断变换域名撑大内存
const MAX_ENTRIES: usize = 5000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hit {
    pub count: u32,
    /// 最近一次，Unix 秒
    pub last: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdStats {
    day: i32,
    total: u32,
    /// 应用（包名 / 程序名，空 = 不清楚）→ 域名 → 次数
    apps: HashMap<String, HashMap<String, Hit>>,
}

impl AdStats {
    pub fn add(&mut self, day: i32, app: &str, domain: String, at: i64) {
        if self.day != day {
            *self = Self { day, ..Self::default() };
        }
        self.total = self.total.saturating_add(1);
        let full = self.apps.values().map(HashMap::len).sum::<usize>() >= MAX_ENTRIES;
        if full && !self.apps.get(app).is_some_and(|m| m.contains_key(&domain)) {
            return;
        }
        let h = self.apps.entry(app.to_owned()).or_default().entry(domain).or_default();
        h.count = h.count.saturating_add(1);
        h.last = h.last.max(at);
    }

    /// 今天的总次数与明细；不是今天的视为没有。
    pub fn today(&self, day: i32) -> (u32, HashMap<String, HashMap<String, Hit>>) {
        if self.day == day { (self.total, self.apps.clone()) } else { Default::default() }
    }
}

/// 常见广告与统计平台：（域名后缀, 中文名, 英文名）。只用于显示，帮用户看懂域名是谁家的。
const PLATFORMS: &[(&str, &str, &str)] = &[
    ("pangolin-sdk-toutiao.com", "穿山甲", "Pangle"),
    ("pangolin-sdk-toutiao-b.com", "穿山甲", "Pangle"),
    ("pangolin.snssdk.com", "穿山甲", "Pangle"),
    ("pglstatp-toutiao.com", "穿山甲", "Pangle"),
    ("gdt.qq.com", "优量汇", "Tencent Ads"),
    ("e.qq.com", "优量汇", "Tencent Ads"),
    ("e.kuaishou.com", "快手联盟", "Kuaishou Ads"),
    ("adkwai.com", "快手联盟", "Kuaishou Ads"),
    ("mobads.baidu.com", "百度广告", "Baidu Ads"),
    ("pos.baidu.com", "百度广告", "Baidu Ads"),
    ("cpro.baidu.com", "百度广告", "Baidu Ads"),
    ("hm.baidu.com", "百度统计", "Baidu Analytics"),
    ("doubleclick.net", "Google 广告", "Google Ads"),
    ("googlesyndication.com", "Google 广告", "Google Ads"),
    ("googleadservices.com", "Google 广告", "Google Ads"),
    ("google-analytics.com", "Google 统计", "Google Analytics"),
    ("app-measurement.com", "Google 统计", "Google Analytics"),
    ("umeng.com", "友盟统计", "Umeng"),
    ("umengcloud.com", "友盟统计", "Umeng"),
    ("cnzz.com", "友盟统计", "Umeng"),
    ("tanx.com", "阿里妈妈", "Alimama"),
    ("ad.xiaomi.com", "小米广告", "Xiaomi Ads"),
    ("tracking.miui.com", "小米统计", "Xiaomi Analytics"),
    ("ads.heytapmobi.com", "OPPO 广告", "OPPO Ads"),
    ("adsfs.heytapimage.com", "OPPO 广告", "OPPO Ads"),
    ("adsdk.vivo.com.cn", "vivo 广告", "vivo Ads"),
    ("an.facebook.com", "Meta 广告", "Meta Ads"),
    ("unityads.unity3d.com", "Unity 广告", "Unity Ads"),
    ("applovin.com", "AppLovin", "AppLovin"),
    ("applvn.com", "AppLovin", "AppLovin"),
    ("supersonicads.com", "ironSource", "ironSource"),
    ("vungle.com", "Vungle", "Vungle"),
    ("mintegral.com", "Mintegral", "Mintegral"),
    ("rayjump.com", "Mintegral", "Mintegral"),
    ("inmobi.com", "InMobi", "InMobi"),
    ("chartboost.com", "Chartboost", "Chartboost"),
    ("sigmob.cn", "Sigmob", "Sigmob"),
    ("adjust.com", "Adjust", "Adjust"),
    ("appsflyer.com", "AppsFlyer", "AppsFlyer"),
    ("criteo.com", "Criteo", "Criteo"),
    ("talkingdata.com", "TalkingData", "TalkingData"),
];

/// 域名属于哪家广告平台；不认识时为空。
pub fn platform(domain: &str, zh: bool) -> &'static str {
    PLATFORMS.iter().find(|(s, ..)| under(domain, s)).map_or("", |(_, z, e)| if zh { z } else { e })
}

/// `domain` 是不是 `parent` 或它的子域名。
pub fn under(domain: &str, parent: &str) -> bool {
    domain.strip_suffix(parent).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_reset_every_day() {
        let mut s = AdStats::default();
        s.add(1, "a", "x.com".into(), 10);
        s.add(1, "a", "x.com".into(), 12);
        s.add(1, "", "y.com".into(), 11);
        let (total, apps) = s.today(1);
        assert_eq!((total, apps["a"]["x.com"]), (3, Hit { count: 2, last: 12 }));
        assert_eq!(s.today(2).0, 0);
        s.add(2, "a", "z.com".into(), 20);
        assert_eq!((s.today(2).0, s.today(2).1["a"].len()), (1, 1));
    }

    #[test]
    fn names_platforms_by_suffix() {
        assert_eq!(platform("mi.gdt.qq.com", true), "优量汇");
        assert_eq!(platform("notumeng.com", true), "");
        assert!(under("a.b.com", "b.com") && !under("ab.com", "b.com"));
    }
}
