//! 局域网同步与引擎的衔接：本机数据的导出与应用、配对、同步会话、后台服务。
//!
//! 同步的内容：自定义规则（含顺序）、订阅（远程订阅传名称与链接，对方自行下载；没有链接的本地配置直接传内容）、当前订阅下的节点选择、
//! 代理模式、AI 设置；AI 的 API Key 只有双方都打开「同步 API Key」时才会传。
//! 不同步：端口、接管方式、连接记录、兜底域名统计。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, MutexGuard, Weak};
use std::time::{Duration, Instant};

use caral_profile::custom::{self, CustomRule};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{AI_KEY, Engine, ProxyMode};
use crate::ai;
use crate::error::{CoreError, Result};
use crate::paths::write_private;
use crate::sync::service::{Callbacks, Found, Service};
use crate::sync::state::{Entries, Items, SyncState};
use crate::sync::wire::{self, Channel, Keypair, WireError};

const LAN_CONFIG: &str = "lan.json";
const LAN_STATE: &str = "lan-state.bin";
const KEY_DEVICE: &str = "device-key";
const KEY_STATE: &str = "state-key";
/// 开启配对后持续多久
const PAIRING_SECS: u64 = 300;
/// 配对成功后再等一会儿就结束，让同时开启配对的其他设备也能连上
const PAIRING_LINGER_SECS: u64 = 60;
/// 配对期间，多久尝试一次附近还没配对的设备
const PAIRING_RETRY: Duration = Duration::from_millis(1500);
/// 本地配置（没有订阅链接）直接同步内容：单个超过这个大小的不同步
const MAX_LOCAL_PROFILE: usize = 2 << 20;
/// 所有本地配置内容合计的上限（一次同步的消息最多 8 MB）
const MAX_LOCAL_PROFILES_TOTAL: usize = 5 << 20;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
/// 后台检查本机数据是否有变化的间隔
const TICK_SECS: u64 = 20;
/// 没有变化时，多久与在线设备对一次账
const RESYNC_SECS: i64 = 600;
/// 对方发来的条目数上限
const MAX_ENTRIES: usize = 20_000;

/// 已配对的设备
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Peer {
    pub id: String,
    pub name: String,
    /// 对方的设备公钥（十六进制），以后只与持有对应私钥的设备同步
    pub public_key: String,
    pub paired_at: i64,
    #[serde(default)]
    pub last_sync: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct LanConfig {
    /// 互传总开关：发现、配对与监听
    enabled: bool,
    device_name: String,
    /// 同步配置（订阅、规则等），互传的子功能
    sync_config: bool,
    share_ai_key: bool,
    peers: Vec<Peer>,
}

impl Default for LanConfig {
    fn default() -> Self {
        LanConfig { enabled: false, device_name: String::new(), sync_config: true, share_ai_key: false, peers: vec![] }
    }
}

struct Nearby {
    name: String,
    addrs: Vec<SocketAddr>,
}

pub(super) struct Runtime {
    config: LanConfig,
    keys: Option<Keypair>,
    nearby: HashMap<String, Nearby>,
    /// 正在配对时为截止时间
    pairing: Option<Instant>,
    /// 每次开启配对加一，旧的配对线程据此退出
    pairing_round: u64,
    /// 正在尝试配对的设备
    joining: HashSet<String>,
    /// 对方关闭了「同步配置」：设备 ID → 得知的时间
    config_off: HashMap<String, Instant>,
    just_paired: Option<String>,
    service: Option<Service>,
    ticker_stop: Option<Arc<AtomicBool>>,
    generation: u64,
    syncing: HashSet<String>,
    /// 设备 ID → 最近一次失败的错误码与详情
    errors: HashMap<String, (String, String)>,
    discover: bool,
    config_path: PathBuf,
    state_path: PathBuf,
}

impl Runtime {
    pub(super) fn load(root: &std::path::Path) -> Runtime {
        let config_path = root.join(LAN_CONFIG);
        let config = std::fs::read(&config_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Runtime {
            config,
            keys: None,
            nearby: HashMap::new(),
            pairing: None,
            pairing_round: 0,
            joining: HashSet::new(),
            config_off: HashMap::new(),
            just_paired: None,
            service: None,
            ticker_stop: None,
            generation: 0,
            syncing: HashSet::new(),
            errors: HashMap::new(),
            discover: true,
            config_path,
            state_path: root.join(LAN_STATE),
        }
    }

    fn save_config(&self) -> Result<()> {
        write_private(&self.config_path, &serde_json::to_vec_pretty(&self.config)?)?;
        Ok(())
    }

    fn pairing_now(&self) -> bool {
        self.pairing.is_some_and(|t| t > Instant::now())
    }

    /// 刚得知对方关闭了「同步配置」：先不去打扰它，对方重新打开时会主动来同步
    fn config_paused(&self, id: &str) -> bool {
        self.config_off.get(id).is_some_and(|t| t.elapsed() < Duration::from_secs(RESYNC_SECS as u64))
    }

    fn peer(&self, id: &str) -> Option<&Peer> {
        self.config.peers.iter().find(|p| p.id == id)
    }
}

/// 给界面的同步状态
#[derive(Debug, Clone, PartialEq)]
pub struct LanInfo {
    pub enabled: bool,
    pub device_id: String,
    pub device_name: String,
    pub share_ai_key: bool,
    /// 同步配置（订阅、规则等）
    pub sync_config: bool,
    /// 正在配对：与附近同样开启了配对的设备自动连上
    pub pairing: bool,
    pub pairing_secs_left: u32,
    /// 刚刚配对成功的设备名
    pub just_paired: Option<String>,
    /// 远端改动应用到本机的次数，变化时界面需重新读取数据
    pub generation: u64,
    pub devices: Vec<LanDevice>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LanDevice {
    pub id: String,
    pub name: String,
    pub paired: bool,
    pub online: bool,
    pub syncing: bool,
    pub last_sync: Option<i64>,
    /// 对方关闭了「同步配置」
    pub config_off: bool,
    pub error_code: Option<String>,
    pub error_detail: String,
}

/// 握手后互相告知的名字与监听端口
#[derive(Serialize, Deserialize)]
struct Hello {
    name: String,
    port: u16,
}

#[derive(Serialize, Deserialize)]
struct JoinReply {
    accept: bool,
    name: String,
    port: u16,
}

#[derive(Serialize, Deserialize)]
struct SyncMsg {
    v: u32,
    port: u16,
    entries: Entries,
    /// 本方关闭了「同步配置」，entries 为空
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    off: bool,
}

/// 连到一台已配对设备所需的信息
pub(super) struct Route {
    pub addrs: Vec<SocketAddr>,
    /// 对方的设备公钥（十六进制）
    pub public_key: String,
    pub my_port: u16,
}

/// 本机当前数据及其范围
struct Local {
    items: Items,
    /// 当前订阅的键（节点选择只在当前订阅下同步）
    current_sub: Option<String>,
    /// 订阅键 → (本机订阅 ID, 名称)
    subs: HashMap<String, (String, String)>,
    share_ai_key: bool,
}

impl Local {
    fn in_scope(&self, key: &str) -> bool {
        if let Some(rest) = key.strip_prefix("sel:") {
            return self.current_sub.as_ref().is_some_and(|c| rest.starts_with(&format!("{c}:")));
        }
        key != "ai:key" || self.share_ai_key
    }
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

pub(super) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// 设备 ID：公钥摘要的前 8 字节。
pub fn device_id(public_key: &[u8]) -> String {
    hex(&Sha256::digest(public_key)[..8])
}

fn sub_key(url: &str) -> String {
    hex(&Sha256::digest(url.trim().as_bytes())[..8])
}

/// 本地配置按内容取键：两台设备导入同一份内容后键相同，不会来回产生副本；内容改了就是新键（旧的随之删除）
fn local_sub_key(body: &str) -> String {
    format!("file-{}", hex(&Sha256::digest(body.as_bytes())[..8]))
}

fn rule_key(r: &CustomRule) -> String {
    let kind = serde_json::to_value(r.kind).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    format!("rule:{kind}:{}", r.value.trim().to_lowercase())
}

/// 自定义规则及其顺序对应的条目
fn rule_items(rules: &[CustomRule]) -> Items {
    let mut items = Items::new();
    let mut order = Vec::new();
    for r in rules {
        let k = rule_key(r);
        if let Ok(v) = serde_json::to_value(r)
            && !items.contains_key(&k)
        {
            order.push(Value::String(k.clone()));
            items.insert(k, v);
        }
    }
    items.insert("rules:order".into(), Value::Array(order));
    items
}

fn is_rule_key(k: &str) -> bool {
    k.starts_with("rule:") || k == "rules:order"
}

pub(super) fn connect_any(addrs: &[SocketAddr]) -> Result<TcpStream> {
    for a in addrs {
        if let Ok(s) = TcpStream::connect_timeout(a, CONNECT_TIMEOUT) {
            let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
            let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
            return Ok(s);
        }
    }
    Err(CoreError::LanOffline)
}

pub(super) fn wire_err(e: WireError) -> CoreError {
    match e {
        WireError::Io(_) => CoreError::LanOffline,
        e => CoreError::Lan(e.to_string()),
    }
}

impl Engine {
    fn lan(&self) -> MutexGuard<'_, Runtime> {
        self.lan.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 设备密钥：首次使用时生成，私钥只存钥匙串。
    pub(super) fn lan_keys(&self) -> Result<Keypair> {
        if let Some(k) = self.lan().keys.clone() {
            return Ok(k);
        }
        let g = self.lock();
        let stored = g.lan_secrets.get(KEY_DEVICE)?.and_then(|s| {
            let (a, b) = s.split_once(':')?;
            Some(Keypair { private: unhex(a)?, public: unhex(b)? })
        });
        let keys = match stored {
            Some(k) if k.private.len() == 32 && k.public.len() == 32 => k,
            _ => {
                let k = Keypair::generate();
                g.lan_secrets.set(KEY_DEVICE, &format!("{}:{}", hex(&k.private), hex(&k.public)))?;
                k
            }
        };
        drop(g);
        self.lan().keys = Some(keys.clone());
        Ok(keys)
    }

    pub(super) fn lan_state_key(&self) -> Result<[u8; 32]> {
        let g = self.lock();
        if let Some(k) = g.lan_secrets.get(KEY_STATE)?.and_then(|s| unhex(&s)).and_then(|v| <[u8; 32]>::try_from(v).ok()) {
            return Ok(k);
        }
        let mut k = [0u8; 32];
        getrandom::fill(&mut k).map_err(|e| CoreError::Lan(e.to_string()))?;
        g.lan_secrets.set(KEY_STATE, &hex(&k))?;
        Ok(k)
    }

    pub(super) fn lan_running(&self) -> bool {
        self.lan().service.is_some()
    }

    /// 在线的已配对设备：(ID, 名字)
    pub(super) fn lan_online_peers(&self) -> Result<Vec<(String, String)>> {
        let l = self.lan();
        if l.service.is_none() {
            return Err(CoreError::LanDisabled);
        }
        Ok(l.config.peers.iter().filter_map(|p| l.nearby.get(&p.id).map(|n| (p.id.clone(), n.name.clone()))).collect())
    }

    pub(super) fn lan_route(&self, id: &str) -> Result<Route> {
        let l = self.lan();
        let my_port = l.service.as_ref().ok_or(CoreError::LanDisabled)?.port;
        let public_key = l.peer(id).ok_or(CoreError::LanUnknownDevice)?.public_key.clone();
        let addrs = l.nearby.get(id).map(|n| n.addrs.clone()).ok_or(CoreError::LanOffline)?;
        Ok(Route { addrs, public_key, my_port })
    }

    /// 对方主动连进来时记下它的地址：对方的 mDNS 广播可能还没收到。
    fn lan_learn_addr(&self, peer: &Peer, ip: Option<std::net::IpAddr>, port: u16) {
        let Some(ip) = ip.filter(|_| port != 0) else { return };
        let mut l = self.lan();
        let n = l.nearby.entry(peer.id.clone()).or_insert(Nearby { name: peer.name.clone(), addrs: vec![] });
        let a = SocketAddr::new(ip, port);
        if !n.addrs.contains(&a) {
            n.addrs.insert(0, a);
        }
    }

    /// 读取同步状态。解不开（密钥丢失或文件损坏）时从空状态开始，下次同步会从对方补齐。
    fn lan_load_state(&self) -> Result<SyncState> {
        let path = self.lan().state_path.clone();
        let key = self.lan_state_key()?;
        Ok(std::fs::read(path).ok().and_then(|b| SyncState::open(&b, &key)).unwrap_or_default())
    }

    fn lan_save_state(&self, s: &SyncState) -> Result<()> {
        let path = self.lan().state_path.clone();
        let key = self.lan_state_key()?;
        write_private(&path, &s.seal(&key))?;
        Ok(())
    }

    // ---------- 界面 ----------

    pub fn lan_info(&self) -> LanInfo {
        // 未开启时不生成设备密钥（不写钥匙串）
        let enabled = self.lan().config.enabled;
        let device_id = if enabled { self.lan_keys().map(|k| device_id(&k.public)).unwrap_or_default() } else { String::new() };
        let mut l = self.lan();
        if !l.pairing_now() {
            l.pairing = None;
        }
        let mut devices: Vec<LanDevice> = l
            .config
            .peers
            .iter()
            .map(|p| LanDevice {
                id: p.id.clone(),
                name: l.nearby.get(&p.id).map_or_else(|| p.name.clone(), |n| n.name.clone()),
                paired: true,
                online: l.nearby.contains_key(&p.id),
                syncing: l.syncing.contains(&p.id),
                last_sync: p.last_sync,
                config_off: l.config_off.contains_key(&p.id),
                error_code: l.errors.get(&p.id).map(|e| e.0.clone()),
                error_detail: l.errors.get(&p.id).map(|e| e.1.clone()).unwrap_or_default(),
            })
            .collect();
        let mut unpaired: Vec<LanDevice> = l
            .nearby
            .iter()
            .filter(|(id, _)| l.peer(id).is_none())
            .map(|(id, n)| LanDevice {
                id: id.clone(),
                name: n.name.clone(),
                paired: false,
                online: true,
                syncing: false,
                last_sync: None,
                config_off: false,
                error_code: l.errors.get(id).map(|e| e.0.clone()),
                error_detail: l.errors.get(id).map(|e| e.1.clone()).unwrap_or_default(),
            })
            .collect();
        unpaired.sort_by(|a, b| a.name.cmp(&b.name));
        devices.extend(unpaired);
        LanInfo {
            enabled: l.config.enabled,
            device_id,
            device_name: l.config.device_name.clone(),
            share_ai_key: l.config.share_ai_key,
            sync_config: l.config.sync_config,
            pairing: l.pairing.is_some(),
            pairing_secs_left: l.pairing.map_or(0, |t| t.saturating_duration_since(Instant::now()).as_secs() as u32),
            just_paired: l.just_paired.clone(),
            generation: l.generation,
            devices,
        }
    }

    /// 开启或关闭互传。`device_name` 是给其他设备看的名字。还没有配对过设备时，开启后直接进入配对。
    pub fn lan_set_enabled(self: &Arc<Self>, enabled: bool, device_name: &str) -> Result<LanInfo> {
        {
            let mut l = self.lan();
            l.config.enabled = enabled;
            if !device_name.trim().is_empty() {
                l.config.device_name = device_name.trim().to_owned();
            }
            l.save_config()?;
        }
        if enabled {
            let fresh = !self.lan_running() && self.lan().config.peers.is_empty();
            self.lan_start()?;
            if fresh {
                self.lan_begin_pairing()?;
            }
        } else {
            self.lan_stop();
        }
        Ok(self.lan_info())
    }

    /// App 启动时调用：上次开着就恢复。
    pub fn lan_resume(self: &Arc<Self>) {
        if self.lan().config.enabled {
            let _ = self.lan_start();
        }
    }

    fn lan_start(self: &Arc<Self>) -> Result<()> {
        if self.lan().service.is_some() {
            return Ok(());
        }
        let keys = self.lan_keys()?;
        let id = device_id(&keys.public);
        let (name, discover) = {
            let l = self.lan();
            (l.config.device_name.clone(), l.discover)
        };
        let (w1, w2, w3) = (Arc::downgrade(self), Arc::downgrade(self), Arc::downgrade(self));
        let svc = Service::start(
            &id,
            &name,
            discover,
            Callbacks {
                on_conn: Box::new(move |s| {
                    if let Some(e) = w1.upgrade() {
                        e.lan_accept(s);
                    }
                }),
                on_found: Box::new(move |f| {
                    if let Some(e) = w2.upgrade() {
                        e.lan_found(f);
                    }
                }),
                on_lost: Box::new(move |id| {
                    if let Some(e) = w3.upgrade() {
                        e.lan().nearby.remove(id);
                    }
                }),
            },
        )
        .map_err(|e| CoreError::Lan(e.to_string()))?;
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut l = self.lan();
            l.service = Some(svc);
            l.ticker_stop = Some(stop.clone());
        }
        Self::spawn_lan_ticker(Arc::downgrade(self), stop);
        self.share_load();
        Ok(())
    }

    pub(super) fn lan_stop(&self) {
        let mut l = self.lan();
        if let Some(s) = l.ticker_stop.take() {
            s.store(true, Ordering::Relaxed);
        }
        if let Some(svc) = l.service.take() {
            svc.stop();
        }
        l.nearby.clear();
        l.pairing = None;
    }

    pub fn lan_set_share_ai_key(&self, on: bool) -> Result<()> {
        let mut l = self.lan();
        l.config.share_ai_key = on;
        l.save_config()?;
        drop(l);
        if !on {
            // 关闭后不再保留从其他设备收到的 Key 副本
            let _g = self.lan_op.lock().unwrap_or_else(|e| e.into_inner());
            let mut st = self.lan_load_state()?;
            if st.entries.remove("ai:key").is_some() {
                st.baseline.remove("ai:key");
                self.lan_save_state(&st)?;
            }
        }
        Ok(())
    }

    /// 开启或关闭「同步配置」。打开后立即与在线设备同步一次。
    pub fn lan_set_sync_config(self: &Arc<Self>, on: bool) -> Result<()> {
        {
            let mut l = self.lan();
            l.config.sync_config = on;
            l.config_off.clear();
            l.save_config()?;
        }
        if on && self.lan_running() {
            let e = self.clone();
            std::thread::spawn(move || e.lan_sync(None));
        }
        Ok(())
    }

    /// 开启配对：几分钟内，与附近同样开启了配对的设备自动连上，不需要验证码。
    /// 双方都要开启才会互相接受，所以平时附近的陌生设备连不进来。
    pub fn lan_begin_pairing(self: &Arc<Self>) -> Result<()> {
        let round = {
            let mut l = self.lan();
            if l.service.is_none() {
                return Err(CoreError::LanDisabled);
            }
            l.pairing = Some(Instant::now() + Duration::from_secs(PAIRING_SECS));
            l.just_paired = None;
            l.pairing_round += 1;
            l.pairing_round
        };
        let w = Arc::downgrade(self);
        std::thread::Builder::new()
            .name("caral-lan-pair".into())
            .spawn(move || {
                while let Some(e) = w.upgrade() {
                    let ids: Vec<String> = {
                        let mut l = e.lan();
                        if l.pairing_round != round || !l.pairing_now() || l.service.is_none() {
                            return;
                        }
                        let ids: Vec<String> = l.nearby.keys().filter(|id| l.peer(id).is_none() && !l.joining.contains(*id)).cloned().collect();
                        l.joining.extend(ids.iter().cloned());
                        ids
                    };
                    // 每台设备各用一个线程：连不上的那台不会拖慢其他的
                    for id in ids {
                        let e = e.clone();
                        std::thread::spawn(move || {
                            let r = e.lan_join(&id);
                            e.lan().joining.remove(&id);
                            if matches!(r, Ok(true)) {
                                e.lan_first_sync(&id);
                            }
                        });
                    }
                    drop(e);
                    std::thread::sleep(PAIRING_RETRY);
                }
            })
            .map_err(|e| CoreError::Lan(e.to_string()))?;
        Ok(())
    }

    pub fn lan_cancel_pairing(&self) {
        self.lan().pairing = None;
    }

    /// 向一台附近的设备请求配对。对方没有开启配对时返回 false，稍后再试。
    fn lan_join(&self, id: &str) -> Result<bool> {
        let (addrs, name, port) = {
            let l = self.lan();
            let svc = l.service.as_ref().ok_or(CoreError::LanDisabled)?;
            let addrs = l.nearby.get(id).map(|n| n.addrs.clone()).ok_or(CoreError::LanUnknownDevice)?;
            (addrs, l.config.device_name.clone(), svc.port)
        };
        let keys = self.lan_keys()?;
        let stream = connect_any(&addrs)?;
        let ip = stream.peer_addr().ok().map(|a| a.ip());
        let mut ch = wire::pair_initiator(stream, &keys).map_err(wire_err)?;
        let pk = ch.remote_static();
        if device_id(&pk) != id {
            return Err(CoreError::LanUntrusted);
        }
        ch.send_json(&Hello { name, port }).map_err(wire_err)?;
        let reply: JoinReply = ch.recv_json().map_err(wire_err)?;
        // 等待期间用户可能已经停止配对
        let wanted = {
            let l = self.lan();
            l.pairing_now() || l.peer(id).is_some()
        };
        if !reply.accept || !wanted {
            return Ok(false);
        }
        self.lan_add_peer(id, &Hello { name: reply.name, port: reply.port }, &pk, ip)?;
        Ok(true)
    }

    /// 配对后的首次同步。双方可能同时配对成功：编号大的一方先等一下，对方已经同步过就不再重复。
    fn lan_first_sync(&self, id: &str) {
        let mine = self.lan_keys().map(|k| device_id(&k.public)).unwrap_or_default();
        if mine.as_str() > id {
            std::thread::sleep(Duration::from_secs(2));
            if self.lan().peer(id).is_none_or(|p| p.last_sync.is_some()) {
                return;
            }
        }
        let _ = self.lan_sync(Some(id));
    }

    fn lan_add_peer(&self, id: &str, hello: &Hello, pk: &[u8], ip: Option<std::net::IpAddr>) -> Result<()> {
        let mut l = self.lan();
        let name = hello.name.chars().take(60).collect::<String>();
        if let Some(t) = l.pairing {
            l.pairing = Some(t.min(Instant::now() + Duration::from_secs(PAIRING_LINGER_SECS)));
        }
        if l.peer(id).is_some() {
            return Ok(()); // 双方同时发起，另一条连接已经配好
        }
        l.just_paired = Some(name.clone());
        l.config.peers.push(Peer {
            id: id.to_owned(),
            name: if name.trim().is_empty() { id.to_owned() } else { name.clone() },
            public_key: hex(pk),
            paired_at: now_ms() / 1000,
            last_sync: None,
        });
        l.errors.remove(id);
        if let Some(ip) = ip
            && hello.port != 0
        {
            let n = l.nearby.entry(id.to_owned()).or_insert(Nearby { name: name.clone(), addrs: vec![] });
            let a = SocketAddr::new(ip, hello.port);
            if !n.addrs.contains(&a) {
                n.addrs.insert(0, a);
            }
        }
        l.save_config()
    }

    /// 取消配对：以后不再与它同步（对方仍保留本机，直到它也取消或同步被拒绝）。
    pub fn lan_unpair(&self, id: &str) -> Result<()> {
        let mut l = self.lan();
        l.config.peers.retain(|p| p.id != id);
        l.errors.remove(id);
        l.config_off.remove(id);
        l.pairing = None; // 否则正在配对时会马上又连上
        l.save_config()
    }

    /// 与一台（或全部在线的）已配对设备同步配置。「同步配置」关着时什么都不做。
    pub fn lan_sync(&self, id: Option<&str>) -> Result<()> {
        let peers: Vec<Peer> = {
            let l = self.lan();
            if l.service.is_none() {
                return Err(CoreError::LanDisabled);
            }
            if !l.config.sync_config {
                return Ok(());
            }
            match id {
                Some(id) => vec![l.peer(id).cloned().ok_or(CoreError::LanUnknownDevice)?],
                None => l.config.peers.iter().filter(|p| l.nearby.contains_key(&p.id)).cloned().collect(),
            }
        };
        let mut first_err = None;
        for p in peers {
            // 后台可能正在与它同步，但带的是之前的内容：等它结束再同步一次，刚做的改动才会送到
            let start = Instant::now();
            while self.lan().syncing.contains(&p.id) && start.elapsed() < Duration::from_secs(15) {
                std::thread::sleep(Duration::from_millis(50));
            }
            if let Err(e) = self.lan_sync_peer(&p) {
                first_err.get_or_insert(e);
            }
        }
        first_err.map_or(Ok(()), Err)
    }

    fn lan_sync_peer(&self, peer: &Peer) -> Result<()> {
        if !self.lan().syncing.insert(peer.id.clone()) {
            return Ok(()); // 已在同步
        }
        let r = (|| {
            let (addrs, port) = {
                let l = self.lan();
                let addrs = l.nearby.get(&peer.id).map(|n| n.addrs.clone()).ok_or(CoreError::LanOffline)?;
                (addrs, l.service.as_ref().map_or(0, |s| s.port))
            };
            let keys = self.lan_keys()?;
            // 先拿到本机的同步锁再连接，避免占着连接等待
            let _op = self.lan_op.lock().unwrap_or_else(|e| e.into_inner());
            let mut ch = wire::sync_initiator(connect_any(&addrs)?, &keys).map_err(wire_err)?;
            if hex(&ch.remote_static()) != peer.public_key {
                return Err(CoreError::LanUntrusted);
            }
            self.lan_session(&mut ch, &peer.id, true, port).map(|_| ())
        })();
        self.lan_finish(&peer.id, &r);
        r
    }

    fn lan_finish(&self, id: &str, r: &Result<()>) {
        let mut l = self.lan();
        l.syncing.remove(id);
        match r {
            Ok(()) => {
                l.errors.remove(id);
                if l.config_off.contains_key(id) {
                    return; // 对方没有参与同步
                }
                if let Some(p) = l.config.peers.iter_mut().find(|p| p.id == id) {
                    p.last_sync = Some(now_ms() / 1000);
                }
                let _ = l.save_config();
            }
            Err(e) => {
                l.errors.insert(id.to_owned(), (e.code().to_owned(), e.detail()));
            }
        }
    }

    /// 一次同步会话（调用方持有同步锁）：对账本机 → 交换条目 → 合并 → 应用 → 保存。返回对方告知的监听端口。
    fn lan_session<S: Read + Write>(&self, ch: &mut Channel<S>, peer: &str, initiator: bool, my_port: u16) -> Result<u16> {
        let mut st = self.lan_load_state()?;
        let local = self.lan_export();
        st.absorb_local(&local.items, |k| local.in_scope(k), now_ms());
        let share = |k: &str| k != "ai:key" || local.share_ai_key;
        let out = |st: &SyncState| SyncMsg { v: 1, port: my_port, entries: st.outgoing(share), off: false };

        let theirs: SyncMsg = if initiator {
            ch.send_json(&out(&st)).map_err(wire_err)?;
            ch.recv_json().map_err(wire_err)?
        } else {
            ch.recv_json().map_err(wire_err)?
        };
        if theirs.off {
            self.lan().config_off.insert(peer.to_owned(), Instant::now());
            return Ok(theirs.port);
        }
        self.lan().config_off.remove(peer);
        let mut remote = theirs.entries;
        if remote.len() > MAX_ENTRIES || remote.keys().any(|k| k.len() > 512) {
            return Err(CoreError::Lan("对方发送的数据过多".into()));
        }
        if !local.share_ai_key {
            remote.remove("ai:key");
        }
        st.merge(&remote);
        if !initiator {
            ch.send_json(&out(&st)).map_err(wire_err)?;
        }
        st.prune(now_ms());

        // 只把同步写入的内容记为「已知」。同步期间用户自己做的改动（订阅下载可能要好几秒）不在其中，下次对账时才会发现并发出去
        let (changed, applied) = self.lan_apply(&st, &local);
        st.set_baseline(&applied);
        self.lan_save_state(&st)?;
        if changed {
            self.lan().generation += 1;
        }
        Ok(theirs.port)
    }

    /// 有设备连进来：配对或同步。
    fn lan_accept(&self, mut s: TcpStream) {
        let peer_ip = s.peer_addr().ok().map(|a| a.ip());
        let Ok(mode) = wire::read_intro(&mut s) else { return };
        let Ok(keys) = self.lan_keys() else { return };
        let (my_name, my_port) = {
            let l = self.lan();
            (l.config.device_name.clone(), l.service.as_ref().map_or(0, |s| s.port))
        };
        if mode == wire::MODE_PAIR {
            let Ok(mut ch) = wire::pair_responder(s, &keys) else { return };
            let Ok(hello) = ch.recv_json::<Hello>() else { return };
            let pk = ch.remote_static();
            let id = device_id(&pk);
            // 本机没有开启配对时只接受已经配对过的设备（对方取消过配对，现在重新连上）
            let accept = {
                let l = self.lan();
                l.pairing_now() || l.peer(&id).is_some()
            };
            if accept && self.lan_add_peer(&id, &hello, &pk, peer_ip).is_err() {
                return;
            }
            let _ = ch.send_json(&JoinReply { accept, name: my_name, port: my_port });
            return;
        }

        let share = mode == wire::MODE_SHARE;
        let _ = s.set_nodelay(true);
        let Ok(mut ch) = (if share { wire::share_responder(s, &keys) } else { wire::sync_responder(s, &keys) }) else { return };
        let pk = hex(&ch.remote_static());
        let Some(peer) = self.lan().config.peers.iter().find(|p| p.public_key == pk).cloned() else {
            return; // 未配对的设备：直接断开
        };
        if share {
            if let Some(port) = self.share_accept(&mut ch, &peer.id, &peer.name) {
                self.lan_learn_addr(&peer, peer_ip, port);
            }
            return;
        }
        if !self.lan().config.sync_config {
            if ch.recv_json::<SyncMsg>().is_ok() {
                let _ = ch.send_json(&SyncMsg { v: 1, port: my_port, entries: Entries::new(), off: true });
            }
            return;
        }
        // 对方可能同时在向本机发起同步；等不到锁就放弃，稍后由定时任务重试
        let deadline = Instant::now() + Duration::from_secs(3);
        let op = loop {
            match self.lan_op.try_lock() {
                Ok(g) => break Some(g),
                Err(std::sync::TryLockError::Poisoned(p)) => break Some(p.into_inner()),
                Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => break None,
            }
        };
        let Some(_op) = op else { return };
        self.lan().syncing.insert(peer.id.clone());
        let r = self.lan_session(&mut ch, &peer.id, false, my_port);
        if let Ok(port) = &r {
            self.lan_learn_addr(&peer, peer_ip, *port);
        }
        self.lan_finish(&peer.id, &r.map(|_| ()));
    }

    fn lan_found(self: &Arc<Self>, f: Found) {
        let id = f.id.clone();
        let due = {
            let mut l = self.lan();
            l.nearby.insert(f.id, Nearby { name: f.name, addrs: f.addrs });
            l.config.sync_config && !l.config_paused(&id) && !l.syncing.contains(&id) && l.peer(&id).is_some_and(|p| p.last_sync.is_none_or(|t| now_ms() / 1000 - t > 30))
        };
        if due {
            // 已配对的设备上线：稍等片刻再同步（对方可能也刚启动）
            let w = Arc::downgrade(self);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(500 + u64::from(jitter() % 1500)));
                if let Some(e) = w.upgrade() {
                    let _ = e.lan_sync(Some(&id));
                }
            });
        }
    }

    fn spawn_lan_ticker(w: Weak<Engine>, stop: Arc<AtomicBool>) {
        std::thread::Builder::new()
            .name("caral-lan-tick".into())
            .spawn(move || {
                let mut slept = 0u64;
                let period = TICK_SECS * 1000 + u64::from(jitter() % 3000);
                loop {
                    std::thread::sleep(Duration::from_millis(250));
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    slept += 250;
                    if slept < period {
                        continue;
                    }
                    slept = 0;
                    let Some(e) = w.upgrade() else { return };
                    e.lan_tick();
                }
            })
            .expect("创建同步线程失败");
    }

    /// 定时：本机有改动，或与某台在线设备很久没对账了，就同步。
    fn lan_tick(&self) {
        if !self.lan().config.sync_config {
            return;
        }
        let changed = {
            let _op = self.lan_op.lock().unwrap_or_else(|e| e.into_inner());
            let Ok(mut st) = self.lan_load_state() else { return };
            let local = self.lan_export();
            let changed = st.absorb_local(&local.items, |k| local.in_scope(k), now_ms());
            if changed {
                let _ = self.lan_save_state(&st);
            }
            changed
        };
        let due: Vec<Peer> = {
            let l = self.lan();
            let now = now_ms() / 1000;
            l.config
                .peers
                .iter()
                .filter(|p| l.nearby.contains_key(&p.id) && !l.config_paused(&p.id))
                .filter(|p| changed || p.last_sync.is_none_or(|t| now - t > RESYNC_SECS))
                .cloned()
                .collect()
        };
        for p in due {
            let _ = self.lan_sync_peer(&p);
        }
    }

    // ---------- 本机数据 ----------

    fn lan_export(&self) -> Local {
        let share_ai_key = self.lan().config.share_ai_key;
        let g = self.lock();
        let s = &g.settings;
        let mut items = Items::new();

        items.extend(rule_items(&s.custom_rules));

        let active = g.store.active_ids();
        let mut current_sub = None;
        let mut subs = HashMap::new();
        let mut local_total = 0;
        for m in g.store.list() {
            let (key, value) = if m.remote {
                let Ok(Some(url)) = g.store.url(&m.id) else { continue };
                (sub_key(&url), json!({ "name": m.name, "url": url.trim() }))
            } else {
                // 没有链接的本地配置（如从配置文件导入的）：对方没法自己下载，直接传内容
                let Ok(body) = std::fs::read_to_string(g.paths.profile_body(&m.id)) else { continue };
                if body.len() > MAX_LOCAL_PROFILE || local_total + body.len() > MAX_LOCAL_PROFILES_TOTAL {
                    continue;
                }
                local_total += body.len();
                (local_sub_key(&body), json!({ "name": m.name, "body": body }))
            };
            // 几个订阅一起使用时，选中的节点可能来自对方没有启用的订阅，这时不同步节点选择
            if active.len() == 1 && active[0] == m.id {
                current_sub = Some(key.clone());
            }
            items.insert(format!("sub:{key}"), value);
            subs.insert(key, (m.id.clone(), m.name.clone()));
        }
        if let Some(c) = &current_sub {
            for (group, node) in &s.selections {
                items.insert(format!("sel:{c}:{group}"), json!(node));
            }
        }

        if let Ok(v) = serde_json::to_value(s.mode) {
            items.insert("set:mode".into(), v);
        }
        if let Ok(v) = serde_json::to_value(&s.ai) {
            items.insert("ai:settings".into(), v);
        }
        if share_ai_key
            && let Ok(Some(k)) = g.ai_secrets.get(AI_KEY)
            && !k.trim().is_empty()
        {
            items.insert("ai:key".into(), json!(k.trim()));
        }
        Local { items, current_sub, subs, share_ai_key }
    }

    /// 把合并后的结果应用到本机，返回是否有改动，以及应用后本机应有的条目。
    /// 单项失败（如订阅下载失败）不影响其他项，下次同步再试。
    fn lan_apply(&self, st: &SyncState, local: &Local) -> (bool, Items) {
        let mut changed = false;
        let mut applied = local.items.clone();

        // 自定义规则：按同步的顺序排列，顺序里没有的接在后面
        let order: Vec<String> = st.live("rules:order").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let live: BTreeMap<&str, CustomRule> = st
            .live_with_prefix("rule:")
            .filter_map(|(k, v)| serde_json::from_value(v.clone()).ok().map(|r| (k, r)))
            .collect();
        let mut used = HashSet::new();
        let mut rules: Vec<CustomRule> = order.iter().filter_map(|k| live.get(k.as_str()).filter(|_| used.insert(k.clone())).cloned()).collect();
        rules.extend(live.iter().filter(|(k, _)| !used.contains(**k)).map(|(_, r)| r.clone()));
        rules.retain(|r| custom::check(r).is_ok());
        let current = self.lock().settings.custom_rules.clone();
        // 读取之后用户又改过规则：这次不覆盖，下次对账时把用户的改动一起合并
        let untouched = rule_items(&current).iter().all(|(k, v)| local.items.get(k) == Some(v));
        if rules != current && untouched {
            let items = rule_items(&rules);
            if self.set_custom_rules(rules).is_ok() {
                applied.retain(|k, _| !is_rule_key(k));
                applied.extend(items);
                changed = true;
            }
        }

        if let Some(m) = st.live("set:mode").and_then(|v| serde_json::from_value::<ProxyMode>(v.clone()).ok())
            && m != self.lock().settings.mode
            && self.set_mode(m).is_ok()
        {
            applied.insert("set:mode".into(), json!(m));
            changed = true;
        }

        if let Some(a) = st.live("ai:settings").and_then(|v| serde_json::from_value::<ai::AiSettings>(v.clone()).ok()) {
            let key = if local.share_ai_key { st.live("ai:key").and_then(Value::as_str).map(str::to_owned) } else { None };
            let (cur, cur_key) = {
                let g = self.lock();
                (g.settings.ai.clone(), g.ai_secrets.get(AI_KEY).ok().flatten())
            };
            let key_changed = key.as_ref().is_some_and(|k| Some(k) != cur_key.as_ref());
            let settings = json!(a);
            if (a != cur || key_changed) && self.set_ai_config(a, key.clone().filter(|_| key_changed)).is_ok() {
                applied.insert("ai:settings".into(), settings);
                if let Some(k) = key.filter(|k| !k.trim().is_empty()) {
                    applied.insert("ai:key".into(), json!(k.trim()));
                }
                changed = true;
            }
        }

        // 订阅：新增的远程订阅按链接下载、本地配置直接保存内容，改名的同步名称；被删除的也删除（当前正在用的除外）
        for (k, v) in st.live_with_prefix("sub:") {
            let key = &k[4..];
            let Some(name) = v["name"].as_str() else { continue };
            match local.subs.get(key) {
                Some((id, n)) if n != name => {
                    if self.rename_subscription(id, name).is_ok() {
                        applied.insert(k.to_owned(), v.clone());
                        changed = true;
                    }
                }
                Some(_) => {}
                None => {
                    let added = if let Some(url) = v["url"].as_str() {
                        self.add_subscription(url, Some(name.to_owned())).is_ok()
                    } else if let Some(body) = v["body"].as_str() {
                        // 键必须与内容相符，否则本机导出时会得到另一个键，两边来回生成副本
                        body.len() <= MAX_LOCAL_PROFILE && local_sub_key(body) == key && self.lan_add_local_profile(body, name).is_ok()
                    } else {
                        false
                    };
                    if added {
                        applied.insert(k.to_owned(), v.clone());
                        changed = true;
                    }
                }
            }
        }
        let active = self.lock().store.active_ids();
        for (key, (id, _)) in &local.subs {
            if st.is_deleted(&format!("sub:{key}")) && !active.contains(id) && self.remove_subscription(id).is_ok() {
                applied.remove(&format!("sub:{key}"));
                changed = true;
            }
        }

        // 节点选择：只应用当前订阅的
        if let Some(c) = &local.current_sub {
            let prefix = format!("sel:{c}:");
            let wanted: Vec<(String, String)> = st
                .live_with_prefix(&prefix)
                .filter_map(|(k, v)| Some((k[prefix.len()..].to_owned(), v.as_str()?.to_owned())))
                .collect();
            for (group, node) in wanted {
                if self.lock().settings.selections.get(&group) != Some(&node) && self.select_keep_auto(&group, &node).is_ok() {
                    applied.insert(format!("{prefix}{group}"), json!(node));
                    changed = true;
                }
            }
        }
        (changed, applied)
    }

    /// 保存其他设备同步来的本地配置（内容原样保存，保证两边算出的键一致）
    fn lan_add_local_profile(&self, body: &str, name: &str) -> Result<()> {
        let incoming = crate::store::Incoming { name: name.to_owned(), ..Default::default() };
        self.lock().store.add(body.as_bytes(), incoming)?;
        Ok(())
    }

    // ---------- 测试 ----------

    /// 测试用：关闭 mDNS，改为手动告知对方地址。
    #[doc(hidden)]
    pub fn lan_set_discovery(&self, on: bool) {
        self.lan().discover = on;
    }

    #[doc(hidden)]
    pub fn lan_add_nearby(&self, id: &str, name: &str, addr: SocketAddr) {
        self.lan().nearby.insert(id.to_owned(), Nearby { name: name.to_owned(), addrs: vec![addr] });
    }

    #[doc(hidden)]
    pub fn lan_port(&self) -> u16 {
        self.lan().service.as_ref().map_or(0, |s| s.port)
    }
}

fn jitter() -> u32 {
    let mut b = [0u8; 4];
    let _ = getrandom::fill(&mut b);
    u32::from_le_bytes(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_ids_are_valid_for_discovery() {
        let k = Keypair::generate();
        assert!(crate::sync::service::valid_id(&device_id(&k.public)));
        assert_eq!(unhex(&hex(&k.public)).unwrap(), k.public);
    }

    fn engine(dir: &std::path::Path, name: &str) -> Arc<Engine> {
        let e = Arc::new(Engine::new_ephemeral(dir.to_path_buf(), None).unwrap());
        e.lan_set_discovery(false);
        e.lan_set_enabled(true, name).unwrap();
        e
    }

    fn rule(value: &str, target: custom::Target) -> CustomRule {
        CustomRule { kind: caral_profile::custom::CustomKind::DomainSuffix, value: value.into(), target, enabled: true }
    }

    fn introduce(a: &Engine, b: &Engine) {
        let ia = a.lan_info();
        b.lan_add_nearby(&ia.device_id, &ia.device_name, SocketAddr::from(([127, 0, 0, 1], a.lan_port())));
    }

    fn wait_for(what: &str, ok: impl Fn() -> bool) {
        let start = Instant::now();
        while !ok() {
            assert!(start.elapsed() < Duration::from_secs(15), "等不到：{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn paired(e: &Engine) -> Vec<String> {
        let mut v: Vec<String> = e.lan_info().devices.into_iter().filter(|d| d.paired).map(|d| d.name).collect();
        v.sort();
        v
    }

    /// 两边都开启配对，等到配对和首次同步完成
    fn pair(a: &Arc<Engine>, b: &Arc<Engine>) {
        introduce(a, b);
        a.lan_begin_pairing().unwrap();
        b.lan_begin_pairing().unwrap();
        let ida = a.lan_info().device_id;
        wait_for("配对和首次同步", || b.lan_info().devices.iter().any(|d| d.id == ida && d.paired && d.last_sync.is_some() && !d.syncing));
        wait_for("对方也完成", || a.lan_info().devices.iter().all(|d| !d.syncing));
        a.lan_cancel_pairing();
        b.lan_cancel_pairing();
    }

    #[test]
    fn devices_pair_only_while_both_are_pairing() {
        let dirs: Vec<_> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
        let (a, b, c) = (engine(dirs[0].path(), "Mac"), engine(dirs[1].path(), "PC"), engine(dirs[2].path(), "手机"));
        assert!(a.lan_info().pairing, "第一次开启就直接进入配对");
        for e in [&a, &b, &c] {
            e.lan_cancel_pairing();
        }
        introduce(&a, &b);
        introduce(&a, &c);
        introduce(&b, &c);

        // 只有一边开启：连不上，对方不受影响
        b.lan_begin_pairing().unwrap();
        std::thread::sleep(Duration::from_secs(2));
        assert!(paired(&a).is_empty() && paired(&b).is_empty());

        // 另外两台也开启：三台自动两两连上
        a.lan_begin_pairing().unwrap();
        c.lan_begin_pairing().unwrap();
        wait_for("三台互相配对", || [&a, &b, &c].iter().all(|e| paired(e).len() == 2));
        assert_eq!(paired(&a), ["PC", "手机"]);
        assert!(a.lan_info().just_paired.is_some());
        assert!(a.lan_info().pairing_secs_left <= PAIRING_LINGER_SECS as u32, "配上之后很快结束配对");

        // 取消配对会同时结束配对状态，不会马上又连上；对方仍认得本机，重新开启配对即可恢复
        let ida = a.lan_info().device_id;
        b.lan_unpair(&ida).unwrap();
        assert!(!b.lan_info().pairing);
        a.lan_cancel_pairing();
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(paired(&b), ["手机"]);
        b.lan_begin_pairing().unwrap();
        wait_for("重新配对", || paired(&b).len() == 2);
    }

    #[test]
    fn config_sync_can_be_switched_off_on_either_side() {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (a, b) = (engine(da.path(), "A"), engine(db.path(), "B"));
        pair(&a, &b);
        let ida = a.lan_info().device_id;
        a.lan_set_sync_config(false).unwrap();
        b.set_custom_rules(vec![rule("example.com", custom::Target::Direct)]).unwrap();
        let before = b.lan_info().devices[0].last_sync;
        b.lan_sync(None).unwrap();
        assert!(a.custom_rules().rules.is_empty(), "A 关闭后不接收");
        let d = b.lan_info().devices.into_iter().find(|d| d.id == ida).unwrap();
        assert!(d.config_off && d.error_code.is_none() && d.last_sync == before);
        // 互传的其他子功能不受影响
        b.share_send_text("hi", None).unwrap();
        assert_eq!(a.share_wait(Duration::from_secs(10)).unwrap()[0].text, "hi");
        // 重新打开后自动补上
        a.lan_set_sync_config(true).unwrap();
        wait_for("重新打开后同步", || a.custom_rules().rules.len() == 1);
        wait_for("B 得知 A 已打开", || !b.lan_info().devices[0].config_off);
    }

    #[test]
    fn pair_and_sync_both_ways() {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (a, b) = (engine(da.path(), "Mac A"), engine(db.path(), "Mac B"));
        let id_a = a.lan_info().device_id;
        // A 上先有规则，配对成功后立即同步到 B
        a.set_custom_rules(vec![rule("example.com", custom::Target::Direct)]).unwrap();
        pair(&a, &b);
        assert_eq!(a.lan_info().just_paired.as_deref(), Some("Mac B"));
        assert!(a.lan_info().devices.iter().any(|d| d.paired && d.name == "Mac B"));
        assert_eq!(b.custom_rules().rules, vec![rule("example.com", custom::Target::Direct)]);
        assert!(b.lan_info().generation > 0);

        // B 改动后同步回 A：新增、修改、调整顺序、切换模式
        b.set_custom_rules(vec![rule("new.org", custom::Target::Reject), rule("example.com", custom::Target::Proxy)]).unwrap();
        b.set_mode(ProxyMode::Global).unwrap();
        b.lan_sync(None).unwrap();
        wait_for("A 应用 B 的改动", || a.settings().mode == ProxyMode::Global);
        assert_eq!(a.custom_rules().rules, vec![rule("new.org", custom::Target::Reject), rule("example.com", custom::Target::Proxy)]);

        // A 删除一条，再由 A 发起同步，删除传到 B
        a.set_custom_rules(vec![rule("example.com", custom::Target::Proxy)]).unwrap();
        a.lan_sync(None).unwrap();
        assert_eq!(b.custom_rules().rules, vec![rule("example.com", custom::Target::Proxy)]);

        // 状态文件加密保存，看不到明文
        let raw = std::fs::read(da.path().join(LAN_STATE)).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("example.com"));

        // AI Key：只有本机打开共享时才发送和接收
        a.set_ai_config(ai::AiSettings { enabled: true, ..Default::default() }, Some("sk-a".into())).unwrap();
        a.lan_sync(None).unwrap();
        assert!(b.ai_config().settings.enabled);
        assert!(!b.ai_config().has_key);
        a.lan_set_share_ai_key(true).unwrap();
        a.lan_sync(None).unwrap();
        assert!(!b.ai_config().has_key, "B 没打开共享，不接收");
        b.lan_set_share_ai_key(true).unwrap();
        b.lan_sync(None).unwrap();
        assert!(b.ai_config().has_key);

        // 取消配对后不再同步；未配对的设备连进来会被拒绝
        b.lan_unpair(&id_a).unwrap();
        assert!(matches!(b.lan_sync(Some(&id_a)), Err(CoreError::LanUnknownDevice)));
        let stranger = Keypair::generate();
        let s = TcpStream::connect(("127.0.0.1", a.lan_port())).unwrap();
        let mut ch = wire::sync_initiator(s, &stranger).unwrap();
        let _ = ch.send_json(&SyncMsg { v: 1, port: 0, entries: Entries::new(), off: false });
        assert!(ch.recv().is_err());

        a.lan_set_enabled(false, "").unwrap();
        assert_eq!(a.lan_port(), 0);
    }

    /// 同步写入之后、记下基线之前，用户又删了一条规则：不能当成「已同步」，否则删掉的规则下次又回来
    #[test]
    fn edits_made_during_a_sync_are_not_lost() {
        let dir = tempfile::tempdir().unwrap();
        let a = engine(dir.path(), "A");
        let (x, y, z) = (rule("x.com", custom::Target::Direct), rule("y.com", custom::Target::Direct), rule("z.com", custom::Target::Direct));
        a.set_custom_rules(vec![x.clone()]).unwrap();
        let mut st = SyncState::default();
        let local = a.lan_export();
        st.absorb_local(&local.items, |_| true, 100);
        let remote: Entries = rule_items(&[x.clone(), y.clone()]).into_iter().map(|(k, value)| (k, crate::sync::state::Entry { ts: 200, deleted: false, value })).collect();
        st.merge(&remote);
        let (changed, applied) = a.lan_apply(&st, &local);
        assert!(changed);
        a.set_custom_rules(vec![y.clone()]).unwrap(); // 用户这时删掉了 x
        st.set_baseline(&applied);
        assert!(st.absorb_local(&a.lan_export().items, |_| true, 300));
        assert!(st.is_deleted(&rule_key(&x)) && !st.is_deleted(&rule_key(&y)));

        // 读取之后、写入之前用户改了规则：不覆盖用户的改动
        let local = a.lan_export();
        a.set_custom_rules(vec![y.clone(), z.clone()]).unwrap();
        st.merge(&[(rule_key(&y), crate::sync::state::Entry { ts: 400, deleted: true, value: Value::Null })].into());
        let (_, applied) = a.lan_apply(&st, &local);
        assert_eq!(a.custom_rules().rules, vec![y, z.clone()]);
        st.set_baseline(&applied);
        assert!(st.absorb_local(&a.lan_export().items, |_| true, 500));
        assert!(st.live(&rule_key(&z)).is_some());
    }

    #[test]
    fn local_profiles_sync_by_content() {
        const BODY: &str = "proxies: [{name: a, type: ss, server: s, port: 1, cipher: aes-128-gcm, password: p}]\nproxy-groups: [{name: G, type: select, proxies: [a]}]\nrules: ['MATCH,G']\n";
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (a, b) = (engine(da.path(), "Mac"), engine(db.path(), "PC"));
        // A 上有一个没有订阅链接的本地配置（比如从配置文件导入的），而且不是当前订阅
        a.lan_add_local_profile(BODY, "vps-tokyo").unwrap();
        a.lan_add_local_profile(&BODY.replace("server: s", "server: t"), "备用").unwrap();
        a.use_profile(&a.profiles()[0].id).unwrap();

        pair(&a, &b);
        let names = |e: &Engine| {
            let mut v: Vec<String> = e.profiles().into_iter().map(|p| p.name).collect();
            v.sort();
            v
        };
        assert_eq!(names(&b), ["vps-tokyo", "备用"], "非当前的本地配置也要同步");
        assert!(b.profiles().iter().all(|p| !p.remote));

        // 再同步几次：两边按内容得到同一个键，不会来回生成副本
        b.lan_sync(None).unwrap();
        a.lan_sync(None).unwrap();
        assert_eq!((a.profiles().len(), b.profiles().len()), (2, 2));

        // 改名与删除都会同步
        let backup = b.profiles().into_iter().find(|p| p.name == "备用").unwrap();
        b.rename_subscription(&backup.id, "备用 2").unwrap();
        b.lan_sync(None).unwrap();
        assert_eq!(names(&a), ["vps-tokyo", "备用 2"]);
        // 正在使用的订阅不会被同步删除，所以先让 B 用另一个
        b.use_profile(&b.profiles().into_iter().find(|p| p.name == "vps-tokyo").unwrap().id).unwrap();
        b.lan_sync(None).unwrap();
        let backup_a = a.profiles().into_iter().find(|p| p.name == "备用 2").unwrap();
        a.remove_subscription(&backup_a.id).unwrap();
        a.lan_sync(None).unwrap();
        assert_eq!(names(&b), ["vps-tokyo"]);
    }

    /// 真实 mDNS：同一台机器上的两个实例互相发现、配对并同步。需要本地网络权限，默认不运行：
    /// cargo test -p caral-core lan_discovery -- --ignored --nocapture
    #[test]
    #[ignore]
    fn lan_discovery_over_mdns() {
        let (da, db) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let a = Arc::new(Engine::new_ephemeral(da.path().to_path_buf(), None).unwrap());
        let b = Arc::new(Engine::new_ephemeral(db.path().to_path_buf(), None).unwrap());
        a.lan_set_enabled(true, "发现测试 A").unwrap();
        b.lan_set_enabled(true, "发现测试 B").unwrap();
        a.lan_cancel_pairing();
        b.lan_cancel_pairing();
        let id_a = a.lan_info().device_id;
        let deadline = Instant::now() + Duration::from_secs(20);
        while !b.lan_info().devices.iter().any(|d| d.id == id_a) {
            assert!(Instant::now() < deadline, "20 秒内没有发现对方");
            std::thread::sleep(Duration::from_millis(200));
        }
        let found = b.lan_info().devices.into_iter().find(|d| d.id == id_a).unwrap();
        println!("B 发现了 A：{} ({})", found.name, found.id);
        a.set_custom_rules(vec![rule("mdns.example", custom::Target::Direct)]).unwrap();
        a.lan_begin_pairing().unwrap();
        b.lan_begin_pairing().unwrap();
        wait_for("配对并同步", || !b.custom_rules().rules.is_empty());
        assert_eq!(b.custom_rules().rules, vec![rule("mdns.example", custom::Target::Direct)]);
        println!("配对并同步成功");
    }
}
