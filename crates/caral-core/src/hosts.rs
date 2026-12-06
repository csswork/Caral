//! hosts 方案：多个方案可同时启用，按顺序合并后写入系统 hosts 中由 Caral 管理的一段。
//!
//! 每个方案保存为纯文本（和 hosts 文件同样的格式），界面的表格视图由 [`parse`] / [`render`] 双向转换：
//! 被 `#` 注释掉的「IP 主机名」行视为停用的条目，切换启用就是加上或去掉行首的 `#`。

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// 一个方案
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostsProfile {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub content: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HostsDoc {
    pub profiles: Vec<HostsProfile>,
    /// 已从 SwitchHosts 接管：写入时移除它在 hosts 里的那一段
    pub took_over_switchhosts: bool,
    /// 最近一次成功写入的管理段内容（用于判断是否需要重写）
    pub applied: Option<String>,
    /// 最近一次成功写入的时间（Unix 秒）
    pub applied_at: Option<i64>,
}

/// 表格视图里的一行
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostsRow {
    Entry { enabled: bool, ip: String, hosts: Vec<String>, comment: String },
    /// 注释或空行，原样保留
    Note(String),
}

/// 一行的问题
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineIssue {
    /// 从 1 开始
    pub line: u32,
    pub kind: IssueKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueKind {
    /// 第一列不是 IP
    BadIp,
    /// 只有 IP 没有主机名
    NoHost,
    /// 主机名含非法字符（hosts 不支持通配符）
    BadHost,
}

/// 同一个域名在启用的方案里指向不同地址
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub host: String,
    /// (方案名, IP)，按生效顺序；系统 hosts 记为空名
    pub targets: Vec<(String, String)>,
}

fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && h.len() <= 253
        && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && !h.starts_with('-')
        && !h.starts_with('.')
}

/// 解析一行「IP 主机名… [# 注释]」，不是条目时返回 None。
fn parse_entry(body: &str) -> Option<(String, Vec<String>, String)> {
    let (main, comment) = match body.split_once('#') {
        Some((m, c)) => (m, c.trim().to_owned()),
        None => (body, String::new()),
    };
    let mut parts = main.split_whitespace();
    let ip = parts.next()?;
    ip.parse::<IpAddr>().ok()?;
    let hosts: Vec<String> = parts.map(str::to_owned).collect();
    if hosts.is_empty() || !hosts.iter().all(|h| valid_host(h)) {
        return None;
    }
    Some((ip.to_owned(), hosts, comment))
}

/// 文本 → 表格行，同时给出格式问题。
pub fn parse(content: &str) -> (Vec<HostsRow>, Vec<LineIssue>) {
    let mut rows = Vec::new();
    let mut issues = Vec::new();
    for (i, line) in content.lines().enumerate() {
        let t = line.trim();
        if t.is_empty() {
            rows.push(HostsRow::Note(String::new()));
            continue;
        }
        if let Some(rest) = t.strip_prefix('#') {
            // 注释掉的条目视为停用
            match parse_entry(rest.trim()) {
                Some((ip, hosts, comment)) => rows.push(HostsRow::Entry { enabled: false, ip, hosts, comment }),
                None => rows.push(HostsRow::Note(line.to_owned())),
            }
            continue;
        }
        match parse_entry(t) {
            Some((ip, hosts, comment)) => rows.push(HostsRow::Entry { enabled: true, ip, hosts, comment }),
            None => {
                let main = t.split('#').next().unwrap_or("");
                let mut parts = main.split_whitespace();
                let kind = match (parts.next(), parts.next()) {
                    (Some(ip), _) if ip.parse::<IpAddr>().is_err() => IssueKind::BadIp,
                    (Some(_), None) => IssueKind::NoHost,
                    _ => IssueKind::BadHost,
                };
                issues.push(LineIssue { line: i as u32 + 1, kind });
                rows.push(HostsRow::Note(line.to_owned()));
            }
        }
    }
    (rows, issues)
}

/// 表格行 → 文本。
pub fn render(rows: &[HostsRow]) -> String {
    let mut out: Vec<String> = rows
        .iter()
        .map(|r| match r {
            HostsRow::Note(s) => s.clone(),
            HostsRow::Entry { enabled, ip, hosts, comment } => {
                let mut l = format!("{}{} {}", if *enabled { "" } else { "# " }, ip.trim(), hosts.join(" "));
                if !comment.trim().is_empty() {
                    l.push_str(" # ");
                    l.push_str(comment.trim());
                }
                l
            }
        })
        .collect();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    let mut s = out.join("\n");
    if !s.is_empty() {
        s.push('\n');
    }
    s
}

/// 启用中的条目：(主机名, IP)
fn active_entries(content: &str) -> Vec<(String, String)> {
    parse(content)
        .0
        .into_iter()
        .filter_map(|r| match r {
            HostsRow::Entry { enabled: true, ip, hosts, .. } => Some(hosts.into_iter().map(move |h| (h.to_lowercase(), ip.clone()))),
            _ => None,
        })
        .flatten()
        .collect()
}

impl HostsDoc {
    pub fn enabled(&self) -> impl Iterator<Item = &HostsProfile> {
        self.profiles.iter().filter(|p| p.enabled)
    }

    /// 写入系统 hosts 的管理段：启用的方案按顺序合并，只保留有效条目，每个方案前加一行名称注释。
    pub fn block(&self) -> String {
        let mut out = String::new();
        for p in self.enabled() {
            let lines: Vec<String> = parse(&p.content)
                .0
                .into_iter()
                .filter_map(|r| match r {
                    HostsRow::Entry { enabled: true, ip, hosts, .. } => Some(format!("{ip} {}", hosts.join(" "))),
                    _ => None,
                })
                .collect();
            if lines.is_empty() {
                continue;
            }
            let name: String = p.name.chars().filter(|c| !c.is_control()).collect();
            out.push_str(&format!("# {name}\n"));
            for l in lines {
                out.push_str(&l);
                out.push('\n');
            }
        }
        out
    }

    /// 启用中的全部主机名（去重、排序），用于系统代理排除和内核直连。
    pub fn active_hosts(&self) -> Vec<String> {
        let set: BTreeSet<String> = self.enabled().flat_map(|p| active_entries(&p.content)).map(|(h, _)| h).collect();
        set.into_iter().collect()
    }

    /// 同一主机名在启用的方案（以及系统 hosts）里指向不同地址。系统按先出现的生效。
    /// IPv4 与 IPv6 分开判断（localhost 同时有 127.0.0.1 和 ::1 是正常的）。
    pub fn conflicts(&self, system: &str) -> Vec<Conflict> {
        let mut map: BTreeMap<(String, bool), Vec<(String, String)>> = BTreeMap::new();
        let sources = std::iter::once((String::new(), system.to_owned()))
            .chain(self.enabled().map(|p| (p.name.clone(), p.content.clone())));
        for (name, content) in sources {
            for (h, ip) in active_entries(&content) {
                let v6 = ip.contains(':');
                let v = map.entry((h, v6)).or_default();
                if !v.iter().any(|(n, i)| n == &name && i == &ip) {
                    v.push((name.clone(), ip));
                }
            }
        }
        map.into_iter()
            .filter(|(_, v)| v.iter().map(|(_, ip)| ip).collect::<BTreeSet<_>>().len() > 1)
            .map(|((host, _), targets)| Conflict { host, targets })
            .collect()
    }
}

/// 系统 hosts 中不属于 Caral 和 SwitchHosts 管理段的部分（只读展示、冲突检测用）。
pub fn system_part(etc_hosts: &str) -> String {
    #[cfg(target_os = "macos")]
    use caral_helper::{HOSTS_BEGIN, HOSTS_END, SWITCHHOSTS_MARK};
    #[cfg(not(target_os = "macos"))]
    const HOSTS_BEGIN: &str = "# --- CARAL HOSTS BEGIN (managed by Caral, do not edit) ---";
    #[cfg(not(target_os = "macos"))]
    const HOSTS_END: &str = "# --- CARAL HOSTS END ---";
    #[cfg(not(target_os = "macos"))]
    const SWITCHHOSTS_MARK: &str = "# --- SWITCHHOSTS_CONTENT_START ---";
    let mut out = Vec::new();
    let mut skip = false;
    for line in etc_hosts.lines() {
        let t = line.trim();
        if t == HOSTS_BEGIN {
            skip = true;
            continue;
        }
        if skip {
            skip = t != HOSTS_END;
            continue;
        }
        if t == SWITCHHOSTS_MARK {
            break;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out.join("\n")
}

/// SwitchHosts（v4）的数据目录。
pub fn switchhosts_dir() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    let d = home.map(std::path::PathBuf::from)?.join(".SwitchHosts").join("data");
    d.join("list/tree.json").is_file().then_some(d)
}

/// 读取 SwitchHosts 的本地方案（含文件夹里的；远程方案只取已下载的内容）。
pub fn import_switchhosts(dir: &Path) -> Vec<HostsProfile> {
    let read = |p: &Path| std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let Some(tree) = read(&dir.join("list/tree.json")) else { return vec![] };
    // 内容：collection/hosts/data/*.json 里 {id, content}
    let mut contents = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(dir.join("collection/hosts/data")) {
        for e in rd.flatten() {
            if let Some(v) = read(&e.path())
                && let (Some(id), Some(c)) = (v["id"].as_str(), v["content"].as_str())
            {
                contents.insert(id.to_owned(), c.to_owned());
            }
        }
    }
    let mut out = Vec::new();
    fn walk(nodes: &serde_json::Value, contents: &BTreeMap<String, String>, out: &mut Vec<HostsProfile>) {
        for n in nodes.as_array().into_iter().flatten() {
            if n["type"].as_str() == Some("folder") || n["children"].as_array().is_some_and(|c| !c.is_empty()) {
                walk(&n["children"], contents, out);
                continue;
            }
            let Some(id) = n["id"].as_str() else { continue };
            let content = contents.get(id).cloned().unwrap_or_default();
            out.push(HostsProfile {
                id: crate::paths::random_hex(8),
                name: n["title"].as_str().unwrap_or("SwitchHosts").chars().take(60).collect(),
                enabled: n["on"].as_bool().unwrap_or(false),
                content,
            });
        }
    }
    walk(&tree, &contents, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str, enabled: bool, content: &str) -> HostsProfile {
        HostsProfile { id: name.into(), name: name.into(), enabled, content: content.into() }
    }

    #[test]
    fn parse_render_round_trip_keeps_notes_and_disabled_entries() {
        let text = "# 开发环境\n10.0.0.2 dev.test api.dev.test # 新接口\n# 10.0.0.3 old.test\n\nbad line here\n";
        let (rows, issues) = parse(text);
        assert_eq!(rows[1], HostsRow::Entry { enabled: true, ip: "10.0.0.2".into(), hosts: vec!["dev.test".into(), "api.dev.test".into()], comment: "新接口".into() });
        assert_eq!(rows[2], HostsRow::Entry { enabled: false, ip: "10.0.0.3".into(), hosts: vec!["old.test".into()], comment: String::new() });
        assert_eq!(issues, vec![LineIssue { line: 5, kind: IssueKind::BadIp }]);
        assert_eq!(render(&rows), text);
    }

    #[test]
    fn issues_are_specific() {
        let (_, i) = parse("1.2.3.4\n1.2.3.4 *.wild.test\n::1 ok.test\n");
        assert_eq!(i.iter().map(|x| (x.line, x.kind)).collect::<Vec<_>>(), [(1, IssueKind::NoHost), (2, IssueKind::BadHost)]);
    }

    #[test]
    fn block_merges_enabled_profiles_and_drops_noise() {
        let doc = HostsDoc {
            profiles: vec![
                profile("dev", true, "# x\n10.0.0.2 dev.test\n# 10.0.0.9 off.test\n"),
                profile("off", false, "1.1.1.1 never.test\n"),
                profile("empty", true, "# 只有注释\n"),
                profile("qa", true, "10.0.1.2 qa.test\n"),
            ],
            ..Default::default()
        };
        assert_eq!(doc.block(), "# dev\n10.0.0.2 dev.test\n# qa\n10.0.1.2 qa.test\n");
        assert_eq!(doc.active_hosts(), vec!["dev.test".to_owned(), "qa.test".to_owned()]);
        #[cfg(target_os = "macos")]
        assert!(caral_helper::validate_hosts_block(&doc.block()).is_ok());
    }

    #[test]
    fn conflicts_include_system_hosts() {
        let doc = HostsDoc {
            profiles: vec![profile("dev", true, "10.0.0.2 api.test\n"), profile("qa", true, "10.0.1.2 api.test\n10.0.0.5 same.test\n"), profile("b", true, "10.0.0.5 same.test\n")],
            ..Default::default()
        };
        let c = doc.conflicts("127.0.0.1 localhost\n::1 localhost\n10.9.9.9 api.test\n");
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].host, "api.test");
        assert_eq!(c[0].targets[0], (String::new(), "10.9.9.9".into()));
        assert_eq!(c[0].targets.len(), 3);
    }

    #[test]
    fn system_part_strips_managed_sections() {
        let etc = "127.0.0.1 localhost\n\n# --- CARAL HOSTS BEGIN (managed by Caral, do not edit) ---\n1.2.3.4 a.test\n# --- CARAL HOSTS END ---\n# --- SWITCHHOSTS_CONTENT_START ---\n5.5.5.5 b.test\n";
        assert_eq!(system_part(etc), "127.0.0.1 localhost");
    }

    #[test]
    fn imports_switchhosts_layout() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("list")).unwrap();
        std::fs::create_dir_all(d.path().join("collection/hosts/data")).unwrap();
        std::fs::write(d.path().join("list/tree.json"), r#"[{"id":"a","title":"dev","on":true},{"id":"f","title":"dir","type":"folder","children":[{"id":"b","title":"qa","on":false}]}]"#).unwrap();
        std::fs::write(d.path().join("collection/hosts/data/1.json"), r#"{"id":"a","content":"10.0.0.2 dev.test\n","_id":"1"}"#).unwrap();
        std::fs::write(d.path().join("collection/hosts/data/2.json"), r#"{"id":"b","content":"10.0.1.2 qa.test\n","_id":"2"}"#).unwrap();
        let p = import_switchhosts(d.path());
        assert_eq!(p.iter().map(|x| (x.name.as_str(), x.enabled, x.content.as_str())).collect::<Vec<_>>(), [("dev", true, "10.0.0.2 dev.test\n"), ("qa", false, "10.0.1.2 qa.test\n")]);
    }
}
