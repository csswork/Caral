//! 局域网互传的绑定：文字、图片、文件与剪贴板同步。

use std::time::Duration;

use caral_core as core;

use crate::{CaralEngine, R};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ShareKind {
    Text,
    /// 剪贴板里的图片内容（复制的图片文件算 Files）
    Image,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ShareState {
    Active,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ShareTransferInfo {
    pub device_id: String,
    pub device_name: String,
    pub state: ShareState,
    /// 已传输的字节数
    pub bytes: u64,
    pub error_code: Option<String>,
    pub error_detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ShareItemInfo {
    pub id: String,
    pub kind: ShareKind,
    /// 由剪贴板同步产生
    pub clipboard: bool,
    pub incoming: bool,
    /// 文字内容；列表里只有开头一段，完整内容用 share_text 取
    pub text: String,
    /// 顶层文件和文件夹在本机的位置
    pub paths: Vec<String>,
    pub names: Vec<String>,
    pub file_count: u32,
    pub size: u64,
    /// Unix 秒
    pub created_at: i64,
    pub transfers: Vec<ShareTransferInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ShareInfo {
    pub enabled: bool,
    /// 同步剪贴板（双方都打开才生效）
    pub clipboard: bool,
    /// 没有打开「同步剪贴板」、因此没送到的设备
    pub clip_off: Vec<String>,
    /// 新的在前
    pub items: Vec<ShareItemInfo>,
}

fn item_out(i: core::ShareItem) -> ShareItemInfo {
    ShareItemInfo {
        id: i.id,
        kind: match i.kind {
            core::ShareKind::Text => ShareKind::Text,
            core::ShareKind::Image => ShareKind::Image,
            core::ShareKind::Files => ShareKind::Files,
        },
        clipboard: i.clipboard,
        incoming: i.incoming,
        text: i.text,
        paths: i.paths.into_iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        names: i.names,
        file_count: i.file_count,
        size: i.size,
        created_at: i.created_at / 1000,
        transfers: i
            .transfers
            .into_iter()
            .map(|t| ShareTransferInfo {
                device_id: t.device_id,
                device_name: t.device_name,
                state: match t.state {
                    core::ShareState::Active => ShareState::Active,
                    core::ShareState::Done => ShareState::Done,
                    core::ShareState::Failed => ShareState::Failed,
                },
                bytes: t.bytes,
                error_code: t.error_code,
                error_detail: t.error_detail,
            })
            .collect(),
    }
}

#[uniffi::export]
impl CaralEngine {
    pub fn share_info(&self) -> ShareInfo {
        let i = self.engine.share_info();
        ShareInfo { enabled: i.enabled, clipboard: i.clipboard, clip_off: i.clip_off, items: i.items.into_iter().map(item_out).collect() }
    }

    /// 记录、设置或进度变化时加一，界面据此决定要不要重新读取。
    pub fn share_generation(&self) -> u64 {
        self.engine.share_generation()
    }

    pub fn share_set_enabled(&self, on: bool) -> R<()> {
        Ok(self.engine.share_set_enabled(on)?)
    }

    pub fn share_set_clipboard(&self, on: bool) -> R<()> {
        Ok(self.engine.share_set_clipboard(on)?)
    }

    /// 主动发来的文件收完后放到哪里；nil 表示留在数据目录里。
    pub fn share_set_download_dir(&self, dir: Option<String>) {
        self.engine.share_set_download_dir(dir.map(Into::into));
    }

    /// 新建暂存目录：把剪贴板图片等写进去，再用其中的路径发送。
    pub fn share_stage(&self) -> R<String> {
        Ok(self.engine.share_stage()?.to_string_lossy().into_owned())
    }

    /// 发送文字。`target` 为 nil 时发给所有在线的已配对设备。立即返回，进度看 share_info。
    pub fn share_send_text(&self, text: String, target: Option<String>) -> R<()> {
        Ok(self.engine.share_send_text(&text, target.as_deref())?)
    }

    pub fn share_send_files(&self, paths: Vec<String>, image: bool, target: Option<String>) -> R<()> {
        Ok(self.engine.share_send_files(paths.into_iter().map(Into::into).collect(), image, target.as_deref())?)
    }

    /// 把一条记录再发一次。
    pub fn share_resend(&self, id: String, target: Option<String>) -> R<()> {
        Ok(self.engine.share_resend(&id, target.as_deref())?)
    }

    /// 本机剪贴板有了新文字：开着同步就发给其他设备。返回是否发出。
    pub fn share_clip_text(&self, text: String) -> R<bool> {
        Ok(self.engine.share_clip_text(&text)?)
    }

    pub fn share_clip_files(&self, paths: Vec<String>, image: bool) -> R<bool> {
        Ok(self.engine.share_clip_files(paths.into_iter().map(Into::into).collect(), image)?)
    }

    /// 一条记录的完整文字。
    pub fn share_text(&self, id: String) -> String {
        self.engine.share_text(&id)
    }

    /// 另存为：文字和单个文件写到 `dest`；`into_dir` 时把全部文件、文件夹复制到目录 `dest` 里。
    pub fn share_save(&self, id: String, dest: String, into_dir: bool) -> R<()> {
        Ok(self.engine.share_save(&id, dest.as_ref(), into_dir)?)
    }

    /// 删除记录；还在传输的随之取消。
    pub fn share_remove(&self, id: String) {
        self.engine.share_remove(&id);
    }

    pub fn share_clear(&self) {
        self.engine.share_clear();
    }

    /// 阻塞等待新收到的内容（每条只返回一次），超时返回空列表，退出时返回 nil。
    /// 请在专门的后台线程里循环调用，得到 nil 就结束。
    pub fn share_wait(&self, timeout_ms: u32) -> Option<Vec<ShareItemInfo>> {
        Some(self.engine.share_wait(Duration::from_millis(timeout_ms.into()))?.into_iter().map(item_out).collect())
    }
}
