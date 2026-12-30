//! 局域网互传：把文字、图片、文件和剪贴板直接发给已配对的设备。
//!
//! 建立在局域网同步之上：同样的发现、配对和设备密钥，另开一条加密连接传内容，不经过任何服务器。
//! 两个独立的开关：「收发文字和文件」（默认开）和「同步剪贴板」（自动，默认关，双方都打开才生效）。
//!
//! 一次传输：发起方报出内容清单 → 接收方同意或拒绝 → 依次传每个文件的内容 → 接收方确认收完。
//! 每一块都由 Noise 通道加密并校验，中途断开时接收方丢弃已收到的部分。
//!
//! 记录（含文字内容）用本机密钥加密后保存在 share.bin；图片和剪贴板文件放在数据目录的 share/ 下，
//! 主动发来的文件收完后移到界面指定的下载目录。

use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::Engine;
use super::lan::{connect_any, hex, now_ms, wire_err};
use crate::error::{CoreError, Result};
use crate::paths::{random_hex, write_private};
use crate::sync::files;
use crate::sync::state::{open_bytes, seal_bytes};
use crate::sync::wire::{self, Channel, WireError};

const SHARE_CONFIG: &str = "share.json";
const SHARE_HISTORY: &str = "share.bin";
const SHARE_DIR: &str = "share";
const HISTORY_AAD: &[u8] = b"caral-share-history-v1";

/// 单条文字的上限
const MAX_TEXT: usize = 2 << 20;
/// 自动同步的剪贴板图片、文件合计上限：复制一个大文件时不应该悄悄占满网络，要发请手动发送
const MAX_CLIP_BYTES: u64 = 100 << 20;
/// 记录的条数、文字总量与 share/ 目录占用的上限，超过后从最旧的开始清理
const MAX_ITEMS: usize = 100;
const MAX_HISTORY_TEXT: usize = 16 << 20;
const MAX_CACHE_BYTES: u64 = 1 << 30;
/// 界面列表里显示的文字长度，完整内容另外取
const PREVIEW_CHARS: usize = 600;
const CHUNK: usize = 256 << 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct ShareConfig {
    enabled: bool,
    clipboard: bool,
}

impl Default for ShareConfig {
    fn default() -> Self {
        ShareConfig { enabled: true, clipboard: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareKind {
    Text,
    /// 剪贴板里的图片（截图、网页图片等）；复制的图片文件算 [`ShareKind::Files`]
    Image,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareState {
    Active,
    Done,
    Failed,
}

/// 与一台设备之间的传输
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShareTransfer {
    pub device_id: String,
    pub device_name: String,
    pub state: ShareState,
    /// 已传输的字节数
    pub bytes: u64,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub error_detail: String,
}

/// 一条互传记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShareItem {
    pub id: String,
    pub kind: ShareKind,
    /// 由剪贴板同步产生（不是主动发送的）
    pub clipboard: bool,
    pub incoming: bool,
    /// 文字内容（给界面的列表里只有开头一段）
    pub text: String,
    /// 顶层的文件和文件夹
    pub paths: Vec<PathBuf>,
    pub names: Vec<String>,
    pub file_count: u32,
    pub size: u64,
    /// Unix 毫秒
    pub created_at: i64,
    /// 发出：每台目标设备一条；收到：只有发送方一条
    pub transfers: Vec<ShareTransfer>,
    /// 内容放在 share/<id>/ 下，随记录一起删除
    #[serde(default)]
    pub cached: bool,
}

impl ShareItem {
    fn active(&self) -> bool {
        self.transfers.iter().any(|t| t.state == ShareState::Active)
    }

    fn transfer(&mut self, device: &str) -> Option<&mut ShareTransfer> {
        self.transfers.iter_mut().find(|t| t.device_id == device)
    }
}

/// 给界面的互传状态
#[derive(Debug, Clone, PartialEq)]
pub struct ShareInfo {
    pub enabled: bool,
    pub clipboard: bool,
    /// 本机剪贴板没能送到的设备：对方没有打开「同步剪贴板」
    pub clip_off: Vec<String>,
    /// 新的在前
    pub items: Vec<ShareItem>,
}

pub(super) struct Runtime {
    dir: PathBuf,
    config_path: PathBuf,
    history_path: PathBuf,
    config: ShareConfig,
    /// 新的在前
    items: Vec<ShareItem>,
    /// 记录的加密密钥；取不到时记录只留在内存里
    key: Option<[u8; 32]>,
    loaded: bool,
    download_dir: Option<PathBuf>,
    /// 每次变化加一，界面据此决定要不要重新读取
    generation: u64,
    /// 已收完、界面还没取走的记录
    received: Vec<String>,
    /// 剪贴板的先后顺序：本机复制和收到的内容统一编号，慢慢传完的旧内容不会盖掉更新的
    clip_seq: u64,
    clip_applied: u64,
    /// 最近一次剪贴板内容的摘要，避免两台设备来回发送同一份内容
    last_clip: String,
    clip_off: BTreeSet<String>,
    closing: bool,
}

impl Runtime {
    pub(super) fn load(root: &Path) -> Runtime {
        let config_path = root.join(SHARE_CONFIG);
        let config = std::fs::read(&config_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Runtime {
            dir: root.join(SHARE_DIR),
            config_path,
            history_path: root.join(SHARE_HISTORY),
            config,
            items: vec![],
            key: None,
            loaded: false,
            download_dir: None,
            generation: 0,
            received: vec![],
            clip_seq: 0,
            clip_applied: 0,
            last_clip: String::new(),
            clip_off: BTreeSet::new(),
            closing: false,
        }
    }

    fn save_config(&self) -> Result<()> {
        write_private(&self.config_path, &serde_json::to_vec_pretty(&self.config)?)?;
        Ok(())
    }

    fn save(&mut self) {
        self.generation += 1;
        self.evict();
        if let Some(key) = &self.key
            && let Ok(plain) = serde_json::to_vec(&self.items)
            && let Err(e) = write_private(&self.history_path, &seal_bytes(&plain, key, HISTORY_AAD))
        {
            crate::applog::log(format!("互传记录保存失败：{e}"));
        }
    }

    fn evict(&mut self) {
        let (mut count, mut text, mut cache) = (0, 0, 0);
        let mut gone = vec![];
        self.items.retain(|i| {
            count += 1;
            text += i.text.len();
            cache += if i.cached { i.size } else { 0 };
            // 最新的一条总是保留：它可能正在剪贴板上等着粘贴
            let keep = count == 1 || i.active() || (count <= MAX_ITEMS && text <= MAX_HISTORY_TEXT && cache <= MAX_CACHE_BYTES);
            if !keep && i.cached {
                gone.push(i.id.clone());
            }
            keep
        });
        for id in gone {
            let _ = std::fs::remove_dir_all(self.dir.join(id));
        }
    }

    fn item(&mut self, id: &str) -> Option<&mut ShareItem> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    fn remove(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
        self.received.retain(|i| i != id);
        let _ = std::fs::remove_dir_all(self.dir.join(id));
    }

    fn next_clip(&mut self) -> u64 {
        self.clip_seq += 1;
        self.clip_seq
    }

    /// 如果这些文件都在某个还没用过的暂存目录里，返回那个目录的编号。
    fn staged(&self, paths: &[PathBuf]) -> Option<String> {
        let parent = paths.first()?.parent()?;
        let id = parent.strip_prefix(&self.dir).ok()?.to_str()?.to_owned();
        let fresh = !id.is_empty() && !id.contains(['/', '\\']) && self.items.iter().all(|i| i.id != id);
        (fresh && paths.iter().all(|p| p.parent() == Some(parent))).then_some(id)
    }
}

#[derive(Serialize, Deserialize)]
struct Offer {
    v: u32,
    port: u16,
    kind: ShareKind,
    clipboard: bool,
    text: String,
    files: Vec<OfferFile>,
}

#[derive(Serialize, Deserialize)]
struct OfferFile {
    path: String,
    size: u64,
}

#[derive(Serialize, Deserialize)]
struct Reply {
    accept: bool,
    #[serde(default)]
    reason: String,
}

#[derive(Serialize, Deserialize)]
struct Finished {
    ok: bool,
}

/// 要发送的内容
enum Content {
    Text(String),
    Files { paths: Vec<PathBuf>, image: bool },
}

fn clip_digest(kind: ShareKind, text: &str, files: &[(String, u64)]) -> String {
    let mut h = Sha256::new();
    h.update([kind as u8]);
    h.update(text.as_bytes());
    for (name, size) in files {
        h.update(name.as_bytes());
        h.update([0]);
        h.update(size.to_le_bytes());
    }
    hex(&h.finalize())
}

fn hung_up(e: &WireError) -> bool {
    matches!(e, WireError::Io(e) if matches!(e.kind(), ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe))
}

fn file_err(e: std::io::Error) -> CoreError {
    if e.kind() == ErrorKind::NotFound { CoreError::ShareGone } else { CoreError::Io(e) }
}

impl Engine {
    fn share(&self) -> MutexGuard<'_, Runtime> {
        self.share.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 首次用到时读取记录。放在局域网同步开启之后，没开的用户不会因此生成密钥。
    pub(super) fn share_load(&self) {
        if self.share().loaded {
            return;
        }
        let key = self.lan_state_key().ok();
        let mut s = self.share();
        if s.loaded {
            return;
        }
        s.loaded = true;
        s.key = key;
        if let Some(key) = key
            && let Some(plain) = std::fs::read(&s.history_path).ok().and_then(|b| open_bytes(&b, &key, HISTORY_AAD))
        {
            s.items = serde_json::from_slice(&plain).unwrap_or_default();
        }
        for t in s.items.iter_mut().flat_map(|i| &mut i.transfers).filter(|t| t.state == ShareState::Active) {
            t.state = ShareState::Failed; // 上次退出时还没传完
            t.error_code = Some(CoreError::ShareInterrupted.code().to_owned());
        }
        // 没有对应记录的目录：没收完的、暂存了没发送的
        let known: HashSet<&str> = s.items.iter().map(|i| i.id.as_str()).collect();
        for e in std::fs::read_dir(&s.dir).into_iter().flatten().flatten() {
            if !known.contains(e.file_name().to_string_lossy().as_ref()) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        s.generation += 1;
    }

    // ---------- 界面 ----------

    pub fn share_info(&self) -> ShareInfo {
        let s = self.share();
        let items = s
            .items
            .iter()
            .map(|i| ShareItem {
                text: i.text.chars().take(PREVIEW_CHARS).collect(),
                paths: i.paths.clone(),
                names: i.names.clone(),
                transfers: i.transfers.clone(),
                id: i.id.clone(),
                ..*i
            })
            .collect();
        ShareInfo { enabled: s.config.enabled, clipboard: s.config.clipboard, clip_off: s.clip_off.iter().cloned().collect(), items }
    }

    pub fn share_generation(&self) -> u64 {
        self.share().generation
    }

    pub fn share_set_enabled(&self, on: bool) -> Result<()> {
        let mut s = self.share();
        s.config.enabled = on;
        s.generation += 1;
        s.save_config()
    }

    pub fn share_set_clipboard(&self, on: bool) -> Result<()> {
        let mut s = self.share();
        s.config.clipboard = on;
        s.clip_off.clear();
        s.generation += 1;
        s.save_config()
    }

    /// 主动发来的文件收完后放到哪里；None 表示留在数据目录里（安卓由界面另存到下载目录）。
    pub fn share_set_download_dir(&self, dir: Option<PathBuf>) {
        self.share().download_dir = dir;
    }

    /// 新建一个暂存目录：界面把剪贴板图片、只能以数据流读取的文件写进去，再用返回目录里的路径发送。
    pub fn share_stage(&self) -> Result<PathBuf> {
        self.share_load();
        let dir = self.share().dir.join(random_hex(8));
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// 某条记录的完整文字。
    pub fn share_text(&self, id: &str) -> String {
        self.share().item(id).map(|i| i.text.clone()).unwrap_or_default()
    }

    /// 另存为：文字和单个文件写到 `dest`；`into_dir` 时把全部文件、文件夹复制到目录 `dest` 里（重名加序号）。
    pub fn share_save(&self, id: &str, dest: &Path, into_dir: bool) -> Result<()> {
        let item = self.share().item(id).cloned().ok_or(CoreError::ShareGone)?;
        if item.kind == ShareKind::Text {
            let text = if cfg!(windows) { item.text.replace('\n', "\r\n") } else { item.text };
            return Ok(std::fs::write(dest, text)?);
        }
        for p in &item.paths {
            if into_dir { files::copy_into(p, dest) } else { files::save_as(p, dest) }.map_err(file_err)?;
        }
        Ok(())
    }

    /// 删除一条记录；还在传输的会随之取消。已放进下载目录的文件不删除。
    pub fn share_remove(&self, id: &str) {
        let mut s = self.share();
        s.remove(id);
        s.save();
    }

    /// 清空记录（正在传输的除外）。
    pub fn share_clear(&self) {
        let mut s = self.share();
        let ids: Vec<String> = s.items.iter().filter(|i| !i.active()).map(|i| i.id.clone()).collect();
        for id in ids {
            s.remove(&id);
        }
        s.save();
    }

    /// 主动发送文字。`target` 为 None 时发给所有在线的已配对设备。
    pub fn share_send_text(self: &Arc<Self>, text: &str, target: Option<&str>) -> Result<()> {
        self.share_send(&Content::Text(text.to_owned()), target, false)
    }

    /// 主动发送文件或文件夹；`image` 表示这是一张图片内容（而不是图片文件）。
    pub fn share_send_files(self: &Arc<Self>, paths: Vec<PathBuf>, image: bool, target: Option<&str>) -> Result<()> {
        self.share_send(&Content::Files { paths, image }, target, false)
    }

    /// 把一条已有的记录（发出的或收到的）再发一次。
    pub fn share_resend(self: &Arc<Self>, id: &str, target: Option<&str>) -> Result<()> {
        let item = self.share().item(id).cloned().ok_or(CoreError::ShareEmpty)?;
        let targets = self.share_targets(target, false)?;
        {
            // 发给原来那台设备：沿用这条记录，不另起一条
            let mut s = self.share();
            let it = s.item(id).ok_or(CoreError::ShareEmpty)?;
            if !it.incoming && targets.iter().all(|(d, _)| it.transfers.iter().any(|t| t.device_id == *d && t.state != ShareState::Active)) {
                for (d, _) in &targets {
                    if let Some(t) = it.transfer(d) {
                        *t = ShareTransfer { state: ShareState::Active, bytes: 0, error_code: None, error_detail: String::new(), ..t.clone() };
                    }
                }
                s.save();
                drop(s);
                self.share_start(id, targets);
                return Ok(());
            }
        }
        let content = match item.kind {
            ShareKind::Text => Content::Text(item.text),
            // 缓存里的内容会随原记录一起清理，另存一份
            _ if item.cached => {
                let dir = self.share_stage()?;
                let mut paths = vec![];
                for p in &item.paths {
                    let name = p.file_name().ok_or(CoreError::ShareGone)?;
                    files::copy_all(p, &dir.join(name)).map_err(file_err)?;
                    paths.push(dir.join(name));
                }
                Content::Files { paths, image: item.kind == ShareKind::Image }
            }
            _ => Content::Files { paths: item.paths, image: item.kind == ShareKind::Image },
        };
        self.share_send(&content, target, false)
    }

    /// 本机剪贴板有了新文字。没开同步、没有在线设备、与刚同步的内容相同时什么都不做，返回是否发出。
    pub fn share_clip_text(self: &Arc<Self>, text: &str) -> Result<bool> {
        self.share_clip(Content::Text(text.to_owned()))
    }

    /// 本机剪贴板有了新的图片或文件。
    pub fn share_clip_files(self: &Arc<Self>, paths: Vec<PathBuf>, image: bool) -> Result<bool> {
        self.share_clip(Content::Files { paths, image })
    }

    fn share_clip(self: &Arc<Self>, c: Content) -> Result<bool> {
        let on = {
            let mut s = self.share();
            let n = s.next_clip();
            s.clip_applied = n; // 本机刚复制的比正在接收的新
            s.config.clipboard
        };
        let sent = if on { self.share_send(&c, None, true) } else { Err(CoreError::ShareOff) };
        // 没有发出去的图片不留在暂存目录里
        if sent.is_err()
            && let Content::Files { paths, .. } = &c
        {
            let s = self.share();
            if let Some(id) = s.staged(paths) {
                let _ = std::fs::remove_dir_all(s.dir.join(id));
            }
        }
        match sent {
            Ok(()) => Ok(true),
            Err(CoreError::LanDisabled | CoreError::ShareOff | CoreError::ShareNoDevice | CoreError::ShareEmpty | CoreError::ShareTooLarge) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// 目标设备：(ID, 名字)
    fn share_targets(&self, target: Option<&str>, clipboard: bool) -> Result<Vec<(String, String)>> {
        if !clipboard && !self.share().config.enabled {
            return Err(CoreError::ShareOff);
        }
        let online = self.lan_online_peers()?;
        let list: Vec<_> = online.into_iter().filter(|(id, _)| target.is_none_or(|t| t == id)).collect();
        if list.is_empty() { Err(CoreError::ShareNoDevice) } else { Ok(list) }
    }

    fn share_send(self: &Arc<Self>, c: &Content, target: Option<&str>, clipboard: bool) -> Result<()> {
        self.share_load();
        let targets = self.share_targets(target, clipboard)?;
        let mut item = ShareItem {
            id: random_hex(8),
            kind: ShareKind::Text,
            clipboard,
            incoming: false,
            text: String::new(),
            paths: vec![],
            names: vec![],
            file_count: 0,
            size: 0,
            created_at: now_ms(),
            transfers: targets
                .iter()
                .map(|(id, name)| ShareTransfer {
                    device_id: id.clone(),
                    device_name: name.clone(),
                    state: ShareState::Active,
                    bytes: 0,
                    error_code: None,
                    error_detail: String::new(),
                })
                .collect(),
            cached: false,
        };
        let digest = match c {
            Content::Text(t) => {
                // 换行统一成 \n：Windows 的剪贴板是 \r\n，原样发会让两边以为内容不同
                let t = t.replace("\r\n", "\n");
                if t.is_empty() {
                    return Err(CoreError::ShareEmpty);
                }
                if t.len() > MAX_TEXT {
                    return Err(CoreError::ShareTooLarge);
                }
                item.size = t.len() as u64;
                item.text = t;
                clip_digest(ShareKind::Text, &item.text, &[])
            }
            Content::Files { paths, image } => {
                let list = files::collect(paths).map_err(file_err)?;
                if list.is_empty() {
                    return Err(CoreError::ShareEmpty);
                }
                item.kind = if *image { ShareKind::Image } else { ShareKind::Files };
                item.size = list.iter().map(|f| f.size).sum();
                if clipboard && item.size > MAX_CLIP_BYTES {
                    return Err(CoreError::ShareTooLarge);
                }
                item.file_count = list.len() as u32;
                item.names = paths.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
                item.paths = paths.clone();
                if let Some(id) = self.share().staged(paths) {
                    item.id = id;
                    item.cached = true;
                }
                if *image {
                    // 截图每次的文件名不同，按内容比较
                    hex(&Sha256::digest(std::fs::read(&list[0].path).map_err(file_err)?))
                } else {
                    clip_digest(ShareKind::Files, "", &list.into_iter().map(|f| (f.rel, f.size)).collect::<Vec<_>>())
                }
            }
        };
        let id = item.id.clone();
        {
            let mut s = self.share();
            if clipboard {
                if s.last_clip == digest {
                    return Err(CoreError::ShareEmpty);
                }
                s.last_clip = digest;
            }
            s.items.insert(0, item);
            s.save();
        }
        self.share_start(&id, targets);
        Ok(())
    }

    fn share_start(self: &Arc<Self>, id: &str, targets: Vec<(String, String)>) {
        for (peer, _) in targets {
            let (e, id) = (self.clone(), id.to_owned());
            std::thread::spawn(move || {
                let r = e.share_push(&id, &peer);
                e.share_finish(&id, &peer, r);
            });
        }
    }

    /// 等待新收到的内容，最多等 `timeout`；返回后这些内容不会再次返回。剪贴板内容只返回最新的一份。
    /// 界面用一个后台线程循环调用，收到后立即处理，不需要轮询。App 退出时返回 None，线程应随之结束。
    pub fn share_wait(&self, timeout: Duration) -> Option<Vec<ShareItem>> {
        let s = self.share();
        let (mut s, _) = self
            .share_cv
            .wait_timeout_while(s, timeout, |s| s.received.is_empty() && !s.closing)
            .unwrap_or_else(|e| e.into_inner());
        if s.closing {
            return None;
        }
        let ids = std::mem::take(&mut s.received);
        Some(ids.iter().filter_map(|id| s.items.iter().find(|i| i.id == *id).cloned()).collect())
    }

    pub(super) fn share_close(&self) {
        self.share().closing = true;
        self.share_cv.notify_all();
    }

    // ---------- 发送 ----------

    fn share_push(&self, id: &str, peer_id: &str) -> Result<()> {
        let route = self.lan_route(peer_id)?;
        let item = self.share().item(id).cloned().ok_or(CoreError::Cancelled)?;
        let list = files::collect(&item.paths).map_err(file_err)?;
        let keys = self.lan_keys()?;
        let stream = connect_any(&route.addrs)?;
        let _ = stream.set_nodelay(true);
        let mut ch = wire::share_initiator(stream, &keys).map_err(|e| if hung_up(&e) { CoreError::ShareOutdated } else { wire_err(e) })?;
        if hex(&ch.remote_static()) != route.public_key {
            return Err(CoreError::LanUntrusted);
        }
        ch.send_json(&Offer {
            v: 1,
            port: route.my_port,
            kind: item.kind,
            clipboard: item.clipboard,
            text: item.text,
            files: list.iter().map(|f| OfferFile { path: f.rel.clone(), size: f.size }).collect(),
        })
        .map_err(wire_err)?;
        let reply: Reply = ch.recv_json().map_err(|e| if hung_up(&e) { CoreError::ShareRefused } else { wire_err(e) })?;
        if !reply.accept {
            return Err(match reply.reason.as_str() {
                "off" => CoreError::SharePeerOff,
                "clip_off" => CoreError::ShareClipOff,
                "too_large" => CoreError::ShareTooLarge,
                _ => CoreError::ShareRefused,
            });
        }
        let mut buf = vec![0u8; CHUNK];
        let mut sent = 0;
        for f in &list {
            let mut file = File::open(&f.path).map_err(file_err)?;
            let mut left = f.size;
            while left > 0 {
                let want = CHUNK.min(usize::try_from(left).unwrap_or(CHUNK));
                let n = file.read(&mut buf[..want])?;
                if n == 0 {
                    return Err(CoreError::ShareGone); // 发送途中文件变短了
                }
                ch.send(&buf[..n]).map_err(wire_err)?;
                left -= n as u64;
                sent += n as u64;
                self.share_progress(id, peer_id, sent)?;
            }
        }
        let done: Finished = ch.recv_json().map_err(wire_err)?;
        if done.ok { Ok(()) } else { Err(CoreError::ShareRefused) }
    }

    /// 更新进度；记录被删除（用户取消）或局域网同步已关闭时中止。
    fn share_progress(&self, id: &str, peer: &str, bytes: u64) -> Result<()> {
        if !self.lan_running() {
            return Err(CoreError::Cancelled);
        }
        let mut s = self.share();
        s.item(id).and_then(|i| i.transfer(peer)).ok_or(CoreError::Cancelled)?.bytes = bytes;
        s.generation += 1;
        Ok(())
    }

    fn share_finish(&self, id: &str, peer: &str, r: Result<()>) {
        let mut s = self.share();
        let clip_off = matches!(r, Err(CoreError::ShareClipOff));
        let Some(item) = s.item(id) else { return };
        let (clipboard, incoming) = (item.clipboard, item.incoming);
        let size = item.size;
        let Some(t) = item.transfer(peer) else { return };
        let name = t.device_name.clone();
        match &r {
            Ok(()) => {
                t.state = ShareState::Done;
                t.bytes = size;
            }
            Err(e) => {
                crate::applog::log(format!("互传（{}{}）失败：{e}", if incoming { "接收" } else { "发送" }, if clipboard { "，剪贴板" } else { "" }));
                t.state = ShareState::Failed;
                t.error_code = Some(e.code().to_owned());
                t.error_detail = e.detail();
            }
        }
        // 剪贴板是自动同步的，没送到某台设备（休眠了、没开同步）不算需要用户处理的失败
        if clipboard && r.is_err() {
            item.transfers.retain(|t| t.device_id != peer);
            if item.transfers.is_empty() {
                s.remove(id);
            }
        }
        if clipboard && !incoming {
            if clip_off {
                s.clip_off.insert(name);
            } else if r.is_ok() {
                s.clip_off.remove(&name);
            }
        }
        s.save();
    }

    // ---------- 接收 ----------

    /// 已配对的设备连进来互传（身份已由调用方核对）。返回对方告知的监听端口。
    pub(super) fn share_accept(&self, ch: &mut Channel<TcpStream>, peer_id: &str, peer_name: &str) -> Option<u16> {
        self.share_load();
        let offer: Offer = ch.recv_json().ok()?;
        let port = offer.port;
        let refuse = |ch: &mut Channel<TcpStream>, reason: &str| {
            let _ = ch.send_json(&Reply { accept: false, reason: reason.into() });
            Some(port)
        };
        let config = self.share().config.clone();
        if !offer.clipboard && !config.enabled {
            return refuse(ch, "off");
        }
        if offer.clipboard && !config.clipboard {
            return refuse(ch, "clip_off");
        }
        let Some(files) = offer.files.iter().map(|f| Some((files::clean_rel(&f.path)?, f.size))).collect::<Option<Vec<_>>>() else {
            return refuse(ch, "invalid");
        };
        let Some(total) = files.iter().try_fold(0u64, |a, f| a.checked_add(f.1)) else { return refuse(ch, "invalid") };
        if files.len() > files::MAX_FILES || files.is_empty() != (offer.kind == ShareKind::Text) || (offer.kind == ShareKind::Image && files.len() != 1) {
            return refuse(ch, "invalid");
        }
        if offer.text.len() > MAX_TEXT || (offer.clipboard && total > MAX_CLIP_BYTES) {
            return refuse(ch, "too_large");
        }

        let id = random_hex(8);
        let is_text = offer.kind == ShareKind::Text;
        let mut names: Vec<String> = vec![];
        for (rel, _) in &files {
            let top = rel.split('/').next().unwrap_or_default();
            if names.iter().all(|n| n != top) {
                names.push(top.to_owned());
            }
        }
        let (dir, seq) = {
            let mut s = self.share();
            let dir = s.dir.join(&id);
            let seq = if offer.clipboard { s.next_clip() } else { 0 };
            s.items.insert(
                0,
                ShareItem {
                    id: id.clone(),
                    kind: offer.kind,
                    clipboard: offer.clipboard,
                    incoming: true,
                    size: if is_text { offer.text.len() as u64 } else { total },
                    text: if is_text { offer.text } else { String::new() },
                    paths: names.iter().map(|n| dir.join(n)).collect(),
                    names,
                    file_count: files.len() as u32,
                    created_at: now_ms(),
                    transfers: vec![ShareTransfer {
                        device_id: peer_id.to_owned(),
                        device_name: peer_name.to_owned(),
                        state: ShareState::Active,
                        bytes: 0,
                        error_code: None,
                        error_detail: String::new(),
                    }],
                    cached: !is_text,
                },
            );
            s.save();
            (dir, seq)
        };
        let r = self.share_receive(ch, &id, peer_id, &dir, &files);
        let notify = if r.is_ok() {
            self.share_received(&id, seq)
        } else {
            let _ = std::fs::remove_dir_all(&dir);
            false
        };
        self.share_finish(&id, peer_id, r);
        if notify {
            self.share_announce(&id);
        }
        Some(port)
    }

    fn share_receive(&self, ch: &mut Channel<TcpStream>, id: &str, peer: &str, dir: &Path, list: &[(String, u64)]) -> Result<()> {
        ch.send_json(&Reply { accept: true, reason: String::new() }).map_err(wire_err)?;
        let mut got = 0;
        for (rel, size) in list {
            let path = dir.join(rel);
            std::fs::create_dir_all(path.parent().unwrap_or(dir))?;
            // create_new：清理后的名字撞在一起时报错，不会互相覆盖
            let mut f = File::options().write(true).create_new(true).open(&path)?;
            let mut left = *size;
            while left > 0 {
                let b = ch.recv().map_err(wire_err)?;
                if b.is_empty() || b.len() as u64 > left {
                    return Err(CoreError::Lan("对方发送的数据与清单不符".into()));
                }
                f.write_all(&b)?;
                left -= b.len() as u64;
                got += b.len() as u64;
                self.share_progress(id, peer, got)?;
            }
        }
        ch.send_json(&Finished { ok: true }).map_err(wire_err)
    }

    /// 告诉界面有新内容。剪贴板只留最新的一份，还没取走的旧内容不再通知。
    fn share_announce(&self, id: &str) {
        let mut s = self.share();
        if s.item(id).is_some_and(|i| i.clipboard) {
            let clips: HashSet<String> = s.items.iter().filter(|i| i.clipboard).map(|i| i.id.clone()).collect();
            s.received.retain(|i| !clips.contains(i));
        }
        s.received.push(id.to_owned());
        drop(s);
        self.share_cv.notify_all();
    }

    /// 收完之后：主动发来的文件移到下载目录，剪贴板记下摘要。返回是否需要通知界面。
    fn share_received(&self, id: &str, seq: u64) -> bool {
        let (item, download) = {
            let mut s = self.share();
            let download = s.download_dir.clone();
            let Some(item) = s.item(id).cloned() else { return false };
            (item, download)
        };
        let mut moved = None;
        if !item.clipboard
            && item.kind != ShareKind::Text
            && let Some(dir) = download
        {
            let r: std::io::Result<Vec<PathBuf>> = item.paths.iter().map(|p| files::move_into(p, &dir)).collect();
            match r {
                Ok(p) => moved = Some(p),
                Err(e) => crate::applog::log(format!("互传：放到下载目录失败，文件留在数据目录：{e}")),
            }
        }
        let image_digest = (item.clipboard && item.kind == ShareKind::Image)
            .then(|| item.paths.first().and_then(|p| std::fs::read(p).ok()).map(|b| hex(&Sha256::digest(b))))
            .flatten();
        let mut s = self.share();
        if let Some(paths) = moved
            && let Some(i) = s.item(id)
        {
            i.names = paths.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect();
            i.paths = paths;
            i.cached = false;
            let _ = std::fs::remove_dir_all(s.dir.join(id));
        }
        if item.clipboard {
            if seq < s.clip_applied {
                return false; // 传输期间剪贴板已经有了更新的内容
            }
            s.clip_applied = seq;
            s.last_clip = match item.kind {
                ShareKind::Text => clip_digest(ShareKind::Text, &item.text, &[]),
                ShareKind::Image => image_digest.unwrap_or_default(),
                ShareKind::Files => {
                    let list = files::collect(&item.paths).unwrap_or_default();
                    clip_digest(ShareKind::Files, "", &list.into_iter().map(|f| (f.rel, f.size)).collect::<Vec<_>>())
                }
            };
        }
        true
    }

    /// 测试用：等到没有进行中的传输。
    #[doc(hidden)]
    pub fn share_settle(&self) {
        let start = Instant::now();
        while self.share().items.iter().any(ShareItem::active) {
            assert!(start.elapsed() < Duration::from_secs(20), "传输迟迟没有结束");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    const WAIT: Duration = Duration::from_secs(10);
    const SHORT: Duration = Duration::from_millis(200);

    struct Dev {
        e: Arc<Engine>,
        id: String,
        dir: tempfile::TempDir,
    }

    fn device(name: &str) -> Dev {
        let dir = tempfile::tempdir().unwrap();
        let e = Arc::new(Engine::new_ephemeral(dir.path().join("data"), None).unwrap());
        e.lan_set_discovery(false);
        e.lan_set_enabled(true, name).unwrap();
        e.share_set_download_dir(Some(dir.path().join("Downloads")));
        let id = e.lan_info().device_id;
        Dev { e, id, dir }
    }

    fn pair(a: &Dev, b: &Dev) {
        b.e.lan_add_nearby(&a.id, &a.e.lan_info().device_name, SocketAddr::from(([127, 0, 0, 1], a.e.lan_port())));
        a.e.lan_begin_pairing().unwrap();
        b.e.lan_begin_pairing().unwrap();
        let start = Instant::now();
        while ![a, b].iter().all(|d| d.e.lan_info().devices.iter().any(|x| x.paired)) {
            assert!(start.elapsed() < WAIT, "没有自动配对");
            std::thread::sleep(Duration::from_millis(20));
        }
        a.e.lan_cancel_pairing();
        b.e.lan_cancel_pairing();
    }

    fn pair_of() -> (Dev, Dev) {
        let (a, b) = (device("Mac"), device("PC"));
        pair(&a, &b);
        (a, b)
    }

    fn write(d: &Dev, rel: &str, data: &[u8]) -> PathBuf {
        let p = d.dir.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, data).unwrap();
        p
    }

    #[test]
    fn text_goes_both_ways_and_history_is_encrypted() {
        let (a, b) = pair_of();
        a.e.share_send_text("你好\r\n第二行 secret-text", None).unwrap();
        let got = b.e.share_wait(WAIT).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].text.as_str(), got[0].incoming, got[0].clipboard), ("你好\n第二行 secret-text", true, false));
        assert_eq!(got[0].transfers[0].device_name, "Mac");
        assert_eq!(got[0].transfers[0].state, ShareState::Done);
        assert!(b.e.share_wait(SHORT).unwrap().is_empty(), "同一条只通知一次");
        let txt = write(&b, "已有.txt", b"old");
        b.e.share_save(&got[0].id, &txt, false).unwrap();
        assert!(std::fs::read_to_string(&txt).unwrap().contains("secret-text"));
        a.e.share_settle();
        assert_eq!(a.e.share_info().items[0].transfers[0].state, ShareState::Done);

        b.e.share_send_text("回复", Some(&a.id)).unwrap();
        assert_eq!(a.e.share_wait(WAIT).unwrap()[0].text, "回复");
        assert!(matches!(a.e.share_send_text("", None), Err(CoreError::ShareEmpty)));

        let raw = std::fs::read(b.dir.path().join("data").join(SHARE_HISTORY)).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("secret-text"));
        let key = b.e.lan_state_key().unwrap();
        let items: Vec<ShareItem> = serde_json::from_slice(&open_bytes(&raw, &key, HISTORY_AAD).unwrap()).unwrap();
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn files_and_folders_land_in_downloads_without_overwriting() {
        let (a, b) = pair_of();
        let big: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        let f = write(&a, "视频.mov", &big);
        write(&a, "项目/src/main.rs", b"fn main() {}");
        write(&a, "项目/空.txt", b"");
        let paths = vec![f, a.dir.path().join("项目")];
        a.e.share_send_files(paths.clone(), false, None).unwrap();
        let got = b.e.share_wait(WAIT).unwrap().remove(0);
        let dl = b.dir.path().join("Downloads");
        assert_eq!(got.paths, [dl.join("视频.mov"), dl.join("项目")]);
        assert_eq!((got.file_count, got.size), (3, 3_000_012));
        assert_eq!(std::fs::read(dl.join("视频.mov")).unwrap(), big);
        assert_eq!(std::fs::read(dl.join("项目/src/main.rs")).unwrap(), b"fn main() {}");
        assert_eq!(std::fs::read(dl.join("项目/空.txt")).unwrap(), b"");
        assert_eq!(std::fs::read_dir(b.dir.path().join("data/share")).unwrap().count(), 0, "数据目录里不留副本");

        // 另存为：全部放进一个目录（重名加序号）
        let out = b.dir.path().join("别处");
        std::fs::create_dir_all(out.join("视频.mov")).unwrap();
        b.e.share_save(&got.id, &out, true).unwrap();
        assert_eq!(std::fs::read(out.join("视频 (2).mov")).unwrap(), big);
        assert!(out.join("项目/src/main.rs").exists() && dl.join("视频.mov").exists());

        // 再发一次：沿用原来的记录，对方那边另存一份
        a.e.share_settle();
        let id = a.e.share_info().items[0].id.clone();
        a.e.share_resend(&id, Some(&b.id)).unwrap();
        assert_eq!(b.e.share_wait(WAIT).unwrap()[0].names, ["视频 (2).mov", "项目 (2)"]);
        a.e.share_settle();
        assert_eq!(a.e.share_info().items.len(), 1);

        // 删除记录不删除下载目录里的文件
        b.e.share_clear();
        assert!(b.e.share_info().items.is_empty() && dl.join("视频.mov").exists());

        // 原文件不在了：报明确的错误
        std::fs::remove_file(&paths[0]).unwrap();
        assert!(matches!(a.e.share_send_files(paths, false, None), Err(CoreError::ShareGone)));
    }

    #[test]
    fn clipboard_needs_both_switches_and_does_not_echo() {
        let (a, b) = pair_of();
        assert!(!a.e.share_clip_text("x").unwrap(), "默认关闭");
        a.e.share_set_clipboard(true).unwrap();
        assert!(a.e.share_clip_text("x").unwrap());
        a.e.share_settle();
        assert_eq!(a.e.share_info().clip_off, ["PC"]);
        assert!(a.e.share_info().items.is_empty(), "没送到的剪贴板不留失败记录");
        assert!(b.e.share_wait(SHORT).unwrap().is_empty() && b.e.share_info().items.is_empty());

        b.e.share_set_clipboard(true).unwrap();
        assert!(a.e.share_clip_text("复制的内容").unwrap());
        let got = b.e.share_wait(WAIT).unwrap().remove(0);
        assert!(got.clipboard && got.text == "复制的内容");
        a.e.share_settle();
        assert!(a.e.share_info().clip_off.is_empty());
        // B 把它写进系统剪贴板后又读到同样的内容：不再发回去
        assert!(!b.e.share_clip_text("复制的内容\r\n".trim_end()).unwrap());
        assert!(!a.e.share_clip_text("复制的内容").unwrap(), "重复复制不重复发送");
        assert!(b.e.share_clip_text("B 复制的").unwrap());
        assert_eq!(a.e.share_wait(WAIT).unwrap()[0].text, "B 复制的");
        assert!(a.e.share_clip_text("复制的内容").unwrap(), "中间换过内容，可以再发");
        b.e.share_wait(WAIT).unwrap();
        // 与「收发文字和文件」互不影响
        b.e.share_set_enabled(false).unwrap();
        assert!(a.e.share_clip_text("只开剪贴板").unwrap());
        assert_eq!(b.e.share_wait(WAIT).unwrap()[0].text, "只开剪贴板");
    }

    #[test]
    fn clipboard_images_and_files_stay_in_the_data_folder() {
        let (a, b) = pair_of();
        for d in [&a, &b] {
            d.e.share_set_clipboard(true).unwrap();
        }
        let png = a.e.share_stage().unwrap().join("截图.png");
        std::fs::write(&png, b"png-data").unwrap();
        assert!(a.e.share_clip_files(vec![png.clone()], true).unwrap());
        let got = b.e.share_wait(WAIT).unwrap().remove(0);
        assert_eq!(got.kind, ShareKind::Image);
        assert!(got.paths[0].starts_with(b.dir.path().join("data/share")));
        assert_eq!(std::fs::read(&got.paths[0]).unwrap(), b"png-data");
        // 同样的图片换了文件名也认得出来，并且不留下暂存文件
        let again = b.e.share_stage().unwrap().join("另一个名字.png");
        std::fs::write(&again, b"png-data").unwrap();
        assert!(!b.e.share_clip_files(vec![again.clone()], true).unwrap());
        assert!(!again.exists());

        // 单个文件另存为：替换同名文件；选原来的位置时不动它
        let to = write(&b, "图.png", b"old");
        b.e.share_save(&got.id, &to, false).unwrap();
        b.e.share_save(&got.id, &got.paths[0], false).unwrap();
        assert_eq!((std::fs::read(&to).unwrap(), std::fs::read(&got.paths[0]).unwrap()), (b"png-data".to_vec(), b"png-data".to_vec()));

        let f = write(&a, "报告.pdf", b"pdf");
        assert!(a.e.share_clip_files(vec![f], false).unwrap());
        assert!(b.e.share_wait(WAIT).unwrap()[0].paths[0].starts_with(b.dir.path().join("data/share")));

        // 太大的不自动发送
        let huge = a.dir.path().join("huge.bin");
        File::create(&huge).unwrap().set_len(MAX_CLIP_BYTES + 1).unwrap();
        assert!(!a.e.share_clip_files(vec![huge], false).unwrap());

        b.e.share_clear();
        assert_eq!(std::fs::read_dir(b.dir.path().join("data/share")).unwrap().count(), 0);
    }

    #[test]
    fn switched_off_unpaired_and_offline_devices_are_reported() {
        let (a, b) = pair_of();
        let last_error = |d: &Dev| {
            d.e.share_settle();
            d.e.share_info().items[0].transfers[0].error_code.clone()
        };
        b.e.share_set_enabled(false).unwrap();
        a.e.share_send_text("x", None).unwrap();
        assert_eq!(last_error(&a).as_deref(), Some("share_peer_off"));
        assert!(matches!(b.e.share_send_text("x", None), Err(CoreError::ShareOff)));
        b.e.share_set_enabled(true).unwrap();

        b.e.lan_unpair(&a.id).unwrap();
        a.e.share_send_text("x", None).unwrap();
        assert_eq!(last_error(&a).as_deref(), Some("share_refused"));
        assert!(b.e.share_info().items.is_empty());

        assert!(matches!(a.e.share_send_text("x", Some("0000000000000000")), Err(CoreError::ShareNoDevice)));
        b.e.lan_set_enabled(false, "").unwrap();
        std::thread::sleep(Duration::from_millis(300));
        a.e.share_send_text("x", None).unwrap();
        assert!(last_error(&a).is_some());
        assert!(matches!(b.e.share_send_text("x", None), Err(CoreError::LanDisabled)));
    }

    /// 直接用协议发送：检查接收方不信任对方给的清单。
    #[test]
    fn receiver_rejects_bad_offers_and_cleans_up() {
        let (a, b) = pair_of();
        let offer = |kind, files: Vec<(&str, u64)>| Offer {
            v: 1,
            port: 0,
            kind,
            clipboard: false,
            text: String::new(),
            files: files.into_iter().map(|(p, size)| OfferFile { path: p.into(), size }).collect(),
        };
        let open = || {
            let s = TcpStream::connect(("127.0.0.1", b.e.lan_port())).unwrap();
            wire::share_initiator(s, &a.e.lan_keys().unwrap()).unwrap()
        };
        for bad in [
            offer(ShareKind::Files, vec![("../../evil", 1)]),
            offer(ShareKind::Files, vec![("/etc/evil", 1)]),
            offer(ShareKind::Files, vec![]),
            offer(ShareKind::Files, vec![("a", u64::MAX), ("b", 2)]),
        ] {
            let mut ch = open();
            ch.send_json(&bad).unwrap();
            assert!(!ch.recv_json::<Reply>().unwrap().accept);
        }
        assert!(b.e.share_info().items.is_empty());

        // 发来的数据比清单多；传到一半断开
        for data in [&b"123456"[..], &b"12"[..]] {
            let mut ch = open();
            ch.send_json(&offer(ShareKind::Files, vec![("a.txt", 4)])).unwrap();
            assert!(ch.recv_json::<Reply>().unwrap().accept);
            ch.send(data).unwrap();
            drop(ch);
            std::thread::sleep(Duration::from_millis(100));
            b.e.share_settle();
            assert_eq!(b.e.share_info().items[0].transfers[0].state, ShareState::Failed);
        }
        assert!(b.e.share_wait(SHORT).unwrap().is_empty());
        assert!(!b.dir.path().join("Downloads").exists());
        assert_eq!(std::fs::read_dir(b.dir.path().join("data/share")).map_or(0, Iterator::count), 0);
    }

    #[test]
    fn late_clipboard_does_not_replace_a_newer_copy() {
        let (a, b) = pair_of();
        for d in [&a, &b] {
            d.e.share_set_clipboard(true).unwrap();
        }
        let s = TcpStream::connect(("127.0.0.1", b.e.lan_port())).unwrap();
        let mut ch = wire::share_initiator(s, &a.e.lan_keys().unwrap()).unwrap();
        ch.send_json(&Offer { v: 1, port: 0, kind: ShareKind::Files, clipboard: true, text: String::new(), files: vec![OfferFile { path: "a".into(), size: 2 }] }).unwrap();
        assert!(ch.recv_json::<Reply>().unwrap().accept);
        ch.send(b"1").unwrap();
        b.e.share_clip_text("传输途中 B 又复制了别的").unwrap();
        ch.send(b"2").unwrap();
        assert!(ch.recv_json::<Finished>().unwrap().ok);
        assert!(b.e.share_wait(SHORT).unwrap().is_empty());
        b.e.share_settle();
        assert!(b.e.share_info().items.iter().any(|i| i.incoming), "仍留在记录里，可以手动取用");
    }

    #[test]
    fn removing_an_item_cancels_the_transfer() {
        let (a, b) = pair_of();
        let huge = a.dir.path().join("huge.bin");
        File::create(&huge).unwrap().set_len(4 << 30).unwrap();
        a.e.share_send_files(vec![huge], false, None).unwrap();
        let start = Instant::now();
        while b.e.share_info().items.first().is_none_or(|i| i.transfers[0].bytes == 0) {
            assert!(start.elapsed() < WAIT);
            std::thread::sleep(Duration::from_millis(10));
        }
        b.e.share_remove(&b.e.share_info().items[0].id.clone());
        a.e.share_settle();
        assert_eq!(a.e.share_info().items[0].transfers[0].state, ShareState::Failed);
        std::thread::sleep(SHORT);
        assert!(b.e.share_info().items.is_empty());
        assert_eq!(std::fs::read_dir(b.dir.path().join("data/share")).unwrap().count(), 0);
    }

    #[test]
    fn waiting_ends_when_the_app_quits() {
        let a = device("Mac");
        let e = a.e.clone();
        let t = std::thread::spawn(move || e.share_wait(Duration::from_secs(60)));
        std::thread::sleep(Duration::from_millis(100));
        let start = Instant::now();
        a.e.shutdown();
        assert_eq!(t.join().unwrap(), None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
