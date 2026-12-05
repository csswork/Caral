//! 节点分享链接 → Clash 节点映射。支持 ss / vmess / trojan / vless(含 reality) / hysteria2 / anytls。
//! 错误信息只描述原因，不回显链接内容（链接里有密码）。

use std::collections::HashMap;

use base64::Engine;
use serde_yaml_ng::{Mapping, Value};
use url::Url;

type R<T> = std::result::Result<T, &'static str>;

pub fn parse_uri(line: &str) -> R<Mapping> {
    let scheme = line
        .split("://")
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match scheme.as_str() {
        "ss" => ss(line),
        "vmess" => vmess(line),
        "trojan" => trojan(line),
        "vless" => vless(line),
        "hysteria2" | "hy2" => hysteria2(line),
        "anytls" => anytls(line),
        _ => Err("暂不支持的协议"),
    }
}

fn b64(s: &str) -> Option<String> {
    let s = s.trim();
    [
        base64::engine::general_purpose::URL_SAFE_NO_PAD,
        base64::engine::general_purpose::URL_SAFE,
        base64::engine::general_purpose::STANDARD_NO_PAD,
        base64::engine::general_purpose::STANDARD,
    ]
    .iter()
    .find_map(|e| e.decode(s).ok())
    .and_then(|b| String::from_utf8(b).ok())
}

fn pct(s: &str) -> String {
    percent_encoding::percent_decode_str(s)
        .decode_utf8_lossy()
        .into_owned()
}

fn m(pairs: &[(&str, Value)]) -> Mapping {
    pairs
        .iter()
        .map(|(k, v)| (Value::from(*k), v.clone()))
        .collect()
}

fn set(map: &mut Mapping, k: &str, v: impl Into<Value>) {
    map.insert(k.into(), v.into());
}

fn set_opt(map: &mut Mapping, k: &str, v: Option<&String>) {
    if let Some(v) = v.filter(|v| !v.is_empty()) {
        set(map, k, v.as_str());
    }
}

struct Parts {
    user: String,
    pass: Option<String>,
    server: String,
    port: u16,
    query: HashMap<String, String>,
    name: String,
}

fn parts(line: &str) -> R<Parts> {
    let u = Url::parse(line).map_err(|_| "链接格式错误")?;
    let server = u
        .host_str()
        .ok_or("缺少服务器地址")?
        .trim_matches(['[', ']'])
        .to_owned();
    Ok(Parts {
        user: pct(u.username()),
        pass: u.password().map(pct),
        server,
        port: u.port().ok_or("缺少端口")?,
        query: u
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect(),
        name: u.fragment().map(pct).unwrap_or_default(),
    })
}

fn truthy(q: &HashMap<String, String>, keys: &[&str]) -> bool {
    keys.iter().any(|k| {
        q.get(*k)
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    })
}

/// trojan / vless 共用的传输层参数（type=ws|grpc|h2|http、host、path、serviceName）。
fn apply_transport(map: &mut Mapping, q: &HashMap<String, String>) {
    let net = q.get("type").map(String::as_str).unwrap_or("tcp");
    match net {
        "ws" | "httpupgrade" => {
            set(map, "network", "ws");
            let mut o = Mapping::new();
            set_opt(&mut o, "path", q.get("path"));
            if let Some(h) = q.get("host").filter(|h| !h.is_empty()) {
                set(
                    &mut o,
                    "headers",
                    Value::Mapping(m(&[("Host", h.as_str().into())])),
                );
            }
            if net == "httpupgrade" {
                set(&mut o, "v2ray-http-upgrade", true);
            }
            set(map, "ws-opts", o);
        }
        "grpc" => {
            set(map, "network", "grpc");
            let mut o = Mapping::new();
            set_opt(&mut o, "grpc-service-name", q.get("serviceName"));
            set(map, "grpc-opts", o);
        }
        "h2" | "http" => {
            set(map, "network", if net == "h2" { "h2" } else { "http" });
            let mut o = Mapping::new();
            set_opt(&mut o, "path", q.get("path"));
            if let Some(h) = q.get("host") {
                set(&mut o, "host", Value::Sequence(vec![h.as_str().into()]));
            }
            set(map, if net == "h2" { "h2-opts" } else { "http-opts" }, o);
        }
        _ => {}
    }
}

fn ss(line: &str) -> R<Mapping> {
    let body = &line["ss://".len()..];
    let (main, name) = body.split_once('#').map_or((body, ""), |(a, b)| (a, b));
    let name = pct(name);

    // 旧格式：ss://base64(method:password@host:port)
    let line = if !main.contains('@') {
        let decoded = b64(main.split(['/', '?']).next().unwrap_or(main)).ok_or("无法解码")?;
        format!("ss://{}#{}", decoded, name)
    } else {
        line.to_owned()
    };

    let p = parts(&line)?;
    // SIP002：userinfo 为 base64(method:password)；SS2022 则是明文 method:password
    let (cipher, password) = match &p.pass {
        Some(pw) => (p.user.clone(), pw.clone()),
        None => b64(&p.user)
            .and_then(|s| s.split_once(':').map(|(a, b)| (a.to_owned(), b.to_owned())))
            .ok_or("缺少加密方式或密码")?,
    };

    let mut map = m(&[
        ("name", name.into()),
        ("type", "ss".into()),
        ("server", p.server.into()),
        ("port", p.port.into()),
        ("cipher", cipher.into()),
        ("password", password.into()),
        ("udp", true.into()),
    ]);
    if let Some(plugin) = p.query.get("plugin") {
        let mut it = plugin.split(';');
        let kind = it.next().unwrap_or_default();
        let kv: HashMap<&str, &str> = it.map(|s| s.split_once('=').unwrap_or((s, ""))).collect();
        let mut o = Mapping::new();
        match kind {
            "obfs-local" | "simple-obfs" => {
                set(&mut map, "plugin", "obfs");
                set(&mut o, "mode", *kv.get("obfs").unwrap_or(&"http"));
                if let Some(h) = kv.get("obfs-host") {
                    set(&mut o, "host", *h);
                }
            }
            "v2ray-plugin" => {
                set(&mut map, "plugin", "v2ray-plugin");
                set(&mut o, "mode", "websocket");
                set(&mut o, "tls", kv.contains_key("tls"));
                for k in ["host", "path"] {
                    if let Some(v) = kv.get(k) {
                        set(&mut o, k, *v);
                    }
                }
            }
            _ => return Err("暂不支持的 ss 插件"),
        }
        set(&mut map, "plugin-opts", o);
    }
    Ok(map)
}

fn vmess(line: &str) -> R<Mapping> {
    let json = b64(&line["vmess://".len()..]).ok_or("无法解码")?;
    let v: serde_json::Value = serde_json::from_str(&json).map_err(|_| "不是 v2rayN 格式")?;
    let s = |k: &str| match &v[k] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    let port: u16 = s("port").parse().map_err(|_| "端口无效")?;
    let mut map = m(&[
        ("name", s("ps").into()),
        ("type", "vmess".into()),
        ("server", s("add").into()),
        ("port", port.into()),
        ("uuid", s("id").into()),
        ("alterId", s("aid").parse::<u32>().unwrap_or(0).into()),
        (
            "cipher",
            if s("scy").is_empty() {
                "auto".to_owned()
            } else {
                s("scy")
            }
            .into(),
        ),
        ("udp", true.into()),
    ]);
    if s("tls") == "tls" {
        set(&mut map, "tls", true);
        let sni = if s("sni").is_empty() {
            s("host")
        } else {
            s("sni")
        };
        set_opt(&mut map, "servername", Some(&sni));
        set_opt(&mut map, "client-fingerprint", Some(&s("fp")));
    }
    let q: HashMap<String, String> = [
        ("type".to_owned(), s("net")),
        ("host".to_owned(), s("host")),
        ("path".to_owned(), s("path")),
        ("serviceName".to_owned(), s("path")),
    ]
    .into_iter()
    .collect();
    apply_transport(&mut map, &q);
    Ok(map)
}

fn trojan(line: &str) -> R<Mapping> {
    let p = parts(line)?;
    let mut map = m(&[
        ("name", p.name.into()),
        ("type", "trojan".into()),
        ("server", p.server.into()),
        ("port", p.port.into()),
        ("password", p.user.into()),
        ("udp", true.into()),
    ]);
    set_opt(&mut map, "sni", p.query.get("sni").or(p.query.get("peer")));
    set_opt(&mut map, "client-fingerprint", p.query.get("fp"));
    if truthy(&p.query, &["allowInsecure", "insecure"]) {
        set(&mut map, "skip-cert-verify", true);
    }
    apply_transport(&mut map, &p.query);
    Ok(map)
}

fn vless(line: &str) -> R<Mapping> {
    let p = parts(line)?;
    let q = &p.query;
    let mut map = m(&[
        ("name", p.name.clone().into()),
        ("type", "vless".into()),
        ("server", p.server.clone().into()),
        ("port", p.port.into()),
        ("uuid", p.user.clone().into()),
        ("udp", true.into()),
    ]);
    set_opt(&mut map, "flow", q.get("flow"));
    match q.get("security").map(String::as_str) {
        Some("tls") | Some("reality") => {
            set(&mut map, "tls", true);
            set_opt(&mut map, "servername", q.get("sni"));
            set_opt(&mut map, "client-fingerprint", q.get("fp"));
            if q.get("security").is_some_and(|s| s == "reality") {
                let pbk = q
                    .get("pbk")
                    .filter(|s| !s.is_empty())
                    .ok_or("reality 缺少公钥")?;
                let mut o = m(&[("public-key", pbk.as_str().into())]);
                set_opt(&mut o, "short-id", q.get("sid"));
                set(&mut map, "reality-opts", o);
            }
        }
        _ => {}
    }
    if truthy(q, &["allowInsecure", "insecure"]) {
        set(&mut map, "skip-cert-verify", true);
    }
    apply_transport(&mut map, q);
    Ok(map)
}

fn hysteria2(line: &str) -> R<Mapping> {
    let p = parts(&line.replacen("hy2://", "hysteria2://", 1))?;
    let password = match p.pass {
        Some(pw) => format!("{}:{}", p.user, pw),
        None => p.user,
    };
    let mut map = m(&[
        ("name", p.name.into()),
        ("type", "hysteria2".into()),
        ("server", p.server.into()),
        ("port", p.port.into()),
        ("password", password.into()),
    ]);
    set_opt(&mut map, "sni", p.query.get("sni"));
    set_opt(&mut map, "obfs", p.query.get("obfs"));
    set_opt(&mut map, "obfs-password", p.query.get("obfs-password"));
    if truthy(&p.query, &["insecure"]) {
        set(&mut map, "skip-cert-verify", true);
    }
    Ok(map)
}

fn anytls(line: &str) -> R<Mapping> {
    let p = parts(line)?;
    let mut map = m(&[
        ("name", p.name.into()),
        ("type", "anytls".into()),
        ("server", p.server.into()),
        ("port", p.port.into()),
        ("password", p.user.into()),
        ("udp", true.into()),
    ]);
    set_opt(&mut map, "sni", p.query.get("sni"));
    set_opt(&mut map, "client-fingerprint", p.query.get("fp"));
    if truthy(&p.query, &["insecure", "allowInsecure"]) {
        set(&mut map, "skip-cert-verify", true);
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(m: &'a Mapping, path: &[&str]) -> &'a Value {
        let mut v = m.get(path[0]).unwrap();
        for k in &path[1..] {
            v = v.get(*k).unwrap();
        }
        v
    }

    #[test]
    fn ss_sip002_and_legacy() {
        let userinfo = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode("aes-256-gcm:p@ss");
        let a = parse_uri(&format!("ss://{userinfo}@1.2.3.4:8388#%E9%A6%99%E6%B8%AF")).unwrap();
        assert_eq!(a["cipher"], "aes-256-gcm");
        assert_eq!(a["password"], "p@ss");
        assert_eq!(a["name"], "香港");

        let legacy = base64::engine::general_purpose::STANDARD.encode("rc4-md5:pw@example.com:443");
        let b = parse_uri(&format!("ss://{legacy}#old")).unwrap();
        assert_eq!(
            (b["cipher"].as_str(), b["port"].as_u64()),
            (Some("rc4-md5"), Some(443))
        );
    }

    #[test]
    fn ss_obfs_plugin() {
        let ui =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode("chacha20-ietf-poly1305:x");
        let a = parse_uri(&format!(
            "ss://{ui}@h.com:80/?plugin=obfs-local%3Bobfs%3Dhttp%3Bobfs-host%3Dcdn.com#n"
        ))
        .unwrap();
        assert_eq!(a["plugin"], "obfs");
        assert_eq!(get(&a, &["plugin-opts", "host"]), "cdn.com");
    }

    #[test]
    fn vless_reality_vision() {
        let a = parse_uri("vless://uuid-1@[2001:db8::1]:443?security=reality&sni=www.apple.com&fp=chrome&pbk=PUBKEY&sid=ab&flow=xtls-rprx-vision&type=tcp#JP").unwrap();
        assert_eq!(a["server"], "2001:db8::1");
        assert_eq!(a["flow"], "xtls-rprx-vision");
        assert_eq!(a["client-fingerprint"], "chrome");
        assert_eq!(get(&a, &["reality-opts", "public-key"]), "PUBKEY");
        assert_eq!(get(&a, &["reality-opts", "short-id"]), "ab");
        assert!(parse_uri("vless://u@h:443?security=reality#x").is_err());
    }

    #[test]
    fn vmess_ws_tls() {
        let json = r#"{"v":"2","ps":"US","add":"v.com","port":"443","id":"uuid","aid":0,"net":"ws","host":"cdn.v.com","path":"/ws","tls":"tls"}"#;
        let a = parse_uri(&format!(
            "vmess://{}",
            base64::engine::general_purpose::STANDARD.encode(json)
        ))
        .unwrap();
        assert_eq!(a["network"], "ws");
        assert_eq!(a["servername"], "cdn.v.com");
        assert_eq!(get(&a, &["ws-opts", "headers", "Host"]), "cdn.v.com");
    }

    #[test]
    fn trojan_hy2_anytls() {
        let t = parse_uri(
            "trojan://pw@t.com:443?sni=t.com&allowInsecure=1&type=grpc&serviceName=svc#T",
        )
        .unwrap();
        assert_eq!(t["skip-cert-verify"], true);
        assert_eq!(get(&t, &["grpc-opts", "grpc-service-name"]), "svc");
        let h =
            parse_uri("hy2://pw@h.com:8443?sni=h.com&obfs=salamander&obfs-password=o#H").unwrap();
        assert_eq!(h["type"], "hysteria2");
        let a = parse_uri("anytls://pw@a.com:443?sni=a.com#A").unwrap();
        assert_eq!(a["type"], "anytls");
    }

    #[test]
    fn errors_do_not_echo_secrets() {
        let e = parse_uri("ssr://c2VjcmV0").unwrap_err();
        assert!(!e.contains("c2VjcmV0"));
    }
}
