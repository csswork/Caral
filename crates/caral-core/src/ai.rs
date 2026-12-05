//! AI 判断：让大模型判断一个域名属于什么服务、应该走代理 / 直连 / 拒绝，并给出原因与建议的规则。
//!
//! 隐私原则：
//! - 默认关闭，用户在设置里开启并填写自己的 API Key（存系统钥匙串）
//! - 只发送域名、端口、当前大致走向（代理 / 直连 / 拒绝）和命中的规则类型；不发送 IP、分组名、节点名、订阅信息
//! - 界面在每次发送前展示 [`Query::preview`] 的内容，确认后才发送
//! - 结果按域名缓存在本地，30 天内同一域名不重复发送
//!
//! 接口为 OpenAI 兼容的 chat/completions（DeepSeek、通义、本地 Ollama 等都支持）。

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use caral_profile::custom::{self, CustomKind};

/// 缓存有效期
const CACHE_TTL_SECS: i64 = 30 * 86_400;
/// 批量判断一次最多发送的域名数（控制单次请求的长度与费用）
pub const MAX_BATCH: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub enabled: bool,
    /// deepseek / custom
    pub provider: String,
    pub base_url: String,
    pub model: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "deepseek".into(),
            base_url: "https://api.deepseek.com".into(),
            model: "deepseek-chat".into(),
        }
    }
}

impl AiSettings {
    /// chat/completions 的完整地址：填基础地址（如 https://api.openai.com/v1）或完整地址都可以。
    pub fn endpoint(&self) -> String {
        let base = self.base_url.trim().trim_end_matches('/');
        if base.ends_with("/chat/completions") { base.to_owned() } else { format!("{base}/chat/completions") }
    }

    /// 地址里的主机名，用于界面提示「发送到 api.deepseek.com」。
    pub fn host(&self) -> String {
        let s = self.base_url.trim();
        let s = s.split_once("://").map_or(s, |(_, r)| r);
        s.split(['/', '?', '#']).next().unwrap_or(s).to_owned()
    }
}

/// 当前大致走向（不含分组名、节点名）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    Proxy,
    Direct,
    Reject,
    Unknown,
}

/// 一次判断要发送的全部数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Query {
    pub domain: String,
    pub port: u16,
    pub current_route: Route,
    /// 命中的规则类型，如 MATCH、GEOSITE、DOMAIN-SUFFIX；不知道时为空
    #[serde(skip_serializing_if = "String::is_empty")]
    pub matched_rule_type: String,
}

impl Query {
    /// 发送给模型的数据，界面在发送前原样展示给用户。
    pub fn preview(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Suggestion {
    Proxy,
    Direct,
    Reject,
    /// 维持现状
    Keep,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    /// 服务名，如「GitHub」「百度」
    pub service: String,
    /// 类别，如「开发工具」「搜索」「广告追踪」
    pub category: String,
    /// cn（中国大陆服务）/ global（境外服务）/ mixed / unknown
    pub region: String,
    pub suggestion: Suggestion,
    /// 0–1
    pub confidence: f32,
    pub reason: String,
    /// 建议添加的规则（已校验）；建议为「维持现状」时可能为空
    pub rule_kind: Option<CustomKind>,
    pub rule_value: String,
}

/// 一条判断的字段说明（单个与批量共用）。
const VERDICT_FIELDS: &str = r#"{"service": string, "category": string, "region": "cn" | "global" | "mixed" | "unknown", "suggestion": "proxy" | "direct" | "reject" | "keep", "confidence": number between 0 and 1, "reason": string, "rule": {"type": "domain-suffix" | "domain", "value": string}}"#;

/// 发给模型的固定说明。
fn system_prompt(lang: &str) -> String {
    let answer_lang = if lang.starts_with("zh") { "简体中文" } else { "English" };
    format!(
        r#"You help users of a rule-based proxy client (Clash / mihomo) decide how traffic to a domain should be routed.
Typical user situation: in mainland China; mainland Chinese services should connect DIRECT (faster); services that are blocked or slow from mainland China should go through the PROXY; ads and trackers may be REJECTed.
You receive one JSON object: the domain, the port, how it is currently routed (proxy / direct / reject / unknown), and the type of rule that matched (MATCH means no specific rule matched and the fallback policy was used).
Reply with ONLY a JSON object, no markdown, with exactly these fields:
{VERDICT_FIELDS}
{GUIDE}
Write "service", "category" and "reason" in {answer_lang}."#
    )
}

/// 批量判断的说明：输入为 {"domains": [...]}，输出为 {"results": [...]}，每项多一个 domain 字段。
fn batch_system_prompt(lang: &str) -> String {
    let answer_lang = if lang.starts_with("zh") { "简体中文" } else { "English" };
    format!(
        r#"You help users of a rule-based proxy client (Clash / mihomo) decide how traffic to domains should be routed.
Typical user situation: in mainland China; mainland Chinese services should connect DIRECT (faster); services that are blocked or slow from mainland China should go through the PROXY; ads and trackers may be REJECTed.
You receive {{"domains": [...]}}; each item has the domain, the port, how it is currently routed (proxy / direct / reject / unknown), and the type of rule that matched (MATCH means no specific rule matched and the fallback policy was used).
Reply with ONLY a JSON object, no markdown: {{"results": [...]}} with one item per input domain, in the same order. Each item has a "domain" field (copied exactly from the input) plus exactly these fields:
{VERDICT_FIELDS}
{GUIDE}
Write "service", "category" and "reason" in {answer_lang}."#
    )
}

/// 各字段的写法要求（单个与批量共用）。
const GUIDE: &str = r#"- "service": the product or company behind the domain (e.g. "GitHub", "Baidu"); "unknown" if you are not sure.
- "suggestion": "keep" if the current route is already right.
- "rule": prefer "domain-suffix" with the registrable domain (e.g. "githubusercontent.com" for "raw.githubusercontent.com") so related subdomains are covered; use "domain" only when the suffix would be too broad (e.g. shared cloud or CDN domains).
- "reason": one or two short sentences.
- Be honest about uncertainty: lower "confidence" for domains you do not recognize."#;

/// 组装 chat/completions 请求体。
pub fn request_body(settings: &AiSettings, q: &Query, lang: &str, json_mode: bool) -> Value {
    let mut body = json!({
        "model": settings.model,
        "temperature": 0.1,
        "max_tokens": 400,
        "messages": [
            { "role": "system", "content": system_prompt(lang) },
            { "role": "user", "content": serde_json::to_string(q).unwrap_or_default() },
        ],
    });
    if json_mode {
        body["response_format"] = json!({ "type": "json_object" });
    }
    body
}

/// 批量判断的请求体。
pub fn batch_request_body(settings: &AiSettings, qs: &[Query], lang: &str, json_mode: bool) -> Value {
    let mut body = json!({
        "model": settings.model,
        "temperature": 0.1,
        "max_tokens": (200 + 160 * qs.len()).min(6000),
        "messages": [
            { "role": "system", "content": batch_system_prompt(lang) },
            { "role": "user", "content": json!({ "domains": qs }).to_string() },
        ],
    });
    if json_mode {
        body["response_format"] = json!({ "type": "json_object" });
    }
    body
}

/// 批量判断要发送的数据，界面在发送前原样展示。
pub fn batch_preview(qs: &[Query]) -> String {
    serde_json::to_string_pretty(&json!({ "domains": qs })).unwrap_or_default()
}

/// 解析 chat/completions 的响应，并校验模型给出的内容。
pub fn parse_response(resp: &Value, q: &Query) -> Option<Verdict> {
    let content = resp["choices"][0]["message"]["content"].as_str()?;
    parse_verdict(content, q)
}

/// 解析批量判断的响应：只认输入里有的域名（模型多给、改写的一律忽略），每项按单个判断的规则校验。
pub fn parse_batch_response(resp: &Value, qs: &[Query]) -> Vec<(String, Verdict)> {
    let Some(content) = resp["choices"][0]["message"]["content"].as_str() else { return Vec::new() };
    let Some(v) = extract_json(content) else { return Vec::new() };
    let items = v["results"].as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in &items {
        let Some(domain) = item["domain"].as_str().map(str::to_lowercase) else { continue };
        let Some(q) = qs.iter().find(|q| q.domain.eq_ignore_ascii_case(&domain)) else { continue };
        if out.iter().any(|(d, _)| d == &q.domain) {
            continue;
        }
        if let Some(verdict) = verdict_from_value(item, q) {
            out.push((q.domain.clone(), verdict));
        }
    }
    out
}

/// 取出文本里的 JSON 对象（容忍外面包了 ```json 代码块）。
fn extract_json(content: &str) -> Option<Value> {
    let start = content.find('{')?;
    let end = content.rfind('}')?;
    serde_json::from_str(content.get(start..=end)?).ok()
}

/// 解析模型输出的 JSON（容忍外面包了 ```json 代码块），字段缺失时给保守的默认值。
pub fn parse_verdict(content: &str, q: &Query) -> Option<Verdict> {
    verdict_from_value(&extract_json(content)?, q)
}

fn verdict_from_value(v: &Value, q: &Query) -> Option<Verdict> {
    let text = |k: &str, d: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(d).to_owned();
    let suggestion = match v["suggestion"].as_str()? {
        "proxy" => Suggestion::Proxy,
        "direct" => Suggestion::Direct,
        "reject" => Suggestion::Reject,
        "keep" => Suggestion::Keep,
        _ => return None,
    };
    let region = match v["region"].as_str() {
        Some(r @ ("cn" | "global" | "mixed")) => r.to_owned(),
        _ => "unknown".to_owned(),
    };
    // 模型建议的规则要过一遍自定义规则的校验；不合格就退回到原域名的「域名后缀」
    let kind = match v["rule"]["type"].as_str() {
        Some("domain") => CustomKind::Domain,
        _ => CustomKind::DomainSuffix,
    };
    let (rule_kind, rule_value) = match v["rule"]["value"].as_str().map(|s| custom::normalize(kind, s)) {
        // 建议的规则必须能覆盖到被判断的域名，避免模型给出无关的域名
        Some(Ok(val)) if covers(kind, &val, &q.domain) => (Some(kind), val),
        _ => match custom::normalize(CustomKind::DomainSuffix, q.domain.trim_start_matches("www.")) {
            Ok(val) => (Some(CustomKind::DomainSuffix), val),
            Err(_) => (None, String::new()),
        },
    };
    Some(Verdict {
        service: text("service", "unknown"),
        category: text("category", ""),
        region,
        suggestion,
        confidence: v["confidence"].as_f64().map_or(0.5, |c| c.clamp(0.0, 1.0)) as f32,
        reason: text("reason", ""),
        rule_kind,
        rule_value,
    })
}

/// 规则是否会命中这个域名。
fn covers(kind: CustomKind, value: &str, domain: &str) -> bool {
    let d = domain.to_lowercase();
    match kind {
        CustomKind::Domain => d == value,
        CustomKind::DomainSuffix => d == value || d.ends_with(&format!(".{value}")),
        _ => false,
    }
}

/// 判断结果的本地缓存（按域名 + 回答语言）。
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Cache {
    entries: HashMap<String, (i64, Verdict)>,
}

impl Cache {
    fn key(domain: &str, lang: &str) -> String {
        format!("{}|{}", domain.to_lowercase(), if lang.starts_with("zh") { "zh" } else { "en" })
    }

    pub fn get(&self, domain: &str, lang: &str) -> Option<Verdict> {
        let (at, v) = self.entries.get(&Self::key(domain, lang))?;
        (now() - at < CACHE_TTL_SECS).then(|| v.clone())
    }

    pub fn put(&mut self, domain: &str, lang: &str, v: Verdict) {
        let t = now();
        self.entries.retain(|_, (at, _)| t - *at < CACHE_TTL_SECS);
        self.entries.insert(Self::key(domain, lang), (t, v));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(domain: &str) -> Query {
        Query { domain: domain.into(), port: 443, current_route: Route::Proxy, matched_rule_type: "MATCH".into() }
    }

    #[test]
    fn endpoint_and_host() {
        let mut s = AiSettings::default();
        assert_eq!(s.endpoint(), "https://api.deepseek.com/chat/completions");
        assert_eq!(s.host(), "api.deepseek.com");
        s.base_url = "https://api.example.com/v1/".into();
        assert_eq!(s.endpoint(), "https://api.example.com/v1/chat/completions");
        s.base_url = "http://127.0.0.1:11434/v1/chat/completions".into();
        assert_eq!(s.endpoint(), "http://127.0.0.1:11434/v1/chat/completions");
        assert_eq!(s.host(), "127.0.0.1:11434");
    }

    #[test]
    fn preview_contains_only_query_fields() {
        let p = q("raw.githubusercontent.com").preview();
        let v: Value = serde_json::from_str(&p).unwrap();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 4);
        assert_eq!(v["current_route"], "proxy");
        let body = request_body(&AiSettings::default(), &q("a.com"), "zh-Hans", true);
        assert_eq!(body["response_format"]["type"], "json_object");
        assert!(body["messages"][0]["content"].as_str().unwrap().contains("简体中文"));
    }

    #[test]
    fn parses_and_validates_verdicts() {
        let raw = r#"```json
{"service":"GitHub","category":"开发工具","region":"global","suggestion":"proxy","confidence":0.92,"reason":"境外服务，直连较慢。","rule":{"type":"domain-suffix","value":"githubusercontent.com"}}
```"#;
        let v = parse_verdict(raw, &q("raw.githubusercontent.com")).unwrap();
        assert_eq!((v.service.as_str(), v.region.as_str(), v.suggestion), ("GitHub", "global", Suggestion::Proxy));
        assert_eq!((v.rule_kind, v.rule_value.as_str()), (Some(CustomKind::DomainSuffix), "githubusercontent.com"));

        // 规则与被判断的域名无关 → 退回原域名
        let v = parse_verdict(r#"{"suggestion":"direct","rule":{"type":"domain-suffix","value":"evil.com"}}"#, &q("www.baidu.com")).unwrap();
        assert_eq!(v.rule_value, "baidu.com");
        assert_eq!(v.region, "unknown");
        assert!((v.confidence - 0.5).abs() < f32::EPSILON);

        // 置信度越界被截断；建议不在范围内视为无效
        let v = parse_verdict(r#"{"suggestion":"keep","confidence":7}"#, &q("a.com")).unwrap();
        assert!((v.confidence - 1.0).abs() < f32::EPSILON);
        assert!(parse_verdict(r#"{"suggestion":"maybe"}"#, &q("a.com")).is_none());
        assert!(parse_verdict("not json", &q("a.com")).is_none());
    }

    #[test]
    fn parses_batch_results_only_for_requested_domains() {
        let qs = vec![q("a.example.com"), q("www.baidu.com")];
        let content = r#"{"results":[
            {"domain":"A.example.com","service":"Example","suggestion":"proxy","confidence":0.8,"rule":{"type":"domain-suffix","value":"example.com"}},
            {"domain":"evil.com","suggestion":"direct"},
            {"domain":"a.example.com","suggestion":"reject"},
            {"domain":"www.baidu.com","service":"百度","suggestion":"direct","region":"cn","rule":{"type":"domain-suffix","value":"baidu.com"}}
        ]}"#;
        let resp = json!({ "choices": [{ "message": { "content": content } }] });
        let out = parse_batch_response(&resp, &qs);
        assert_eq!(out.len(), 2, "只保留请求里的域名，重复项取第一条");
        assert_eq!((out[0].0.as_str(), out[0].1.suggestion, out[0].1.rule_value.as_str()), ("a.example.com", Suggestion::Proxy, "example.com"));
        assert_eq!((out[1].1.region.as_str(), out[1].1.rule_value.as_str()), ("cn", "baidu.com"));

        let body = batch_request_body(&AiSettings::default(), &qs, "en", true);
        let user: Value = serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(user["domains"].as_array().unwrap().len(), 2);
        assert!(body["messages"][0]["content"].as_str().unwrap().contains("\"results\""));
        assert!(batch_preview(&qs).contains("www.baidu.com"));
    }

    #[test]
    fn cache_respects_language_and_expiry() {
        let mut c = Cache::default();
        let v = parse_verdict(r#"{"suggestion":"keep"}"#, &q("a.com")).unwrap();
        c.put("A.com", "zh-Hans", v.clone());
        assert!(c.get("a.com", "zh-Hans").is_some());
        assert!(c.get("a.com", "en").is_none());
        c.entries.get_mut("a.com|zh").unwrap().0 -= CACHE_TTL_SECS;
        assert!(c.get("a.com", "zh-Hans").is_none());
    }
}
