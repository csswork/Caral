//! Windows 命名管道客户端，用来连 mihomo 的控制接口（`external-controller-pipe`）。
//!
//! 标准库的 `File` 也能打开命名管道，但不支持读写超时；控制接口的流式订阅（速率、日志）
//! 要靠读超时定期检查停止标志，所以这里用重叠 I/O 自己实现带超时的读写。

use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY,
    ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, ReadFile, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::WaitNamedPipeW;
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, ResetEvent, WaitForSingleObject};

pub struct PipeStream {
    handle: HANDLE,
    event: HANDLE,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
}

// SAFETY：两个句柄只由持有者使用，Windows 句柄可以在线程间转移
unsafe impl Send for PipeStream {}

impl PipeStream {
    pub fn connect(path: &Path, read_timeout: Option<Duration>, write_timeout: Option<Duration>) -> io::Result<Self> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let deadline = Instant::now() + Duration::from_secs(2);
        let handle = loop {
            // SECURITY_IDENTIFICATION：管道另一端只能识别我们的身份，不能冒用我们的权限
            // SAFETY：wide 以 0 结尾，在调用期间有效
            let h = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    null_mut(),
                )
            };
            if h != INVALID_HANDLE_VALUE {
                break h;
            }
            let e = io::Error::last_os_error();
            // 所有管道实例都在忙（并发请求多时会出现）：等一个空出来
            if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && Instant::now() < deadline {
                // SAFETY：同上
                unsafe { WaitNamedPipeW(wide.as_ptr(), 200) };
                continue;
            }
            return Err(e);
        };
        // 手动复位的事件，每次读写前复位
        // SAFETY：参数都是合法的空值
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            let e = io::Error::last_os_error();
            // SAFETY：刚打开、未交出的句柄
            unsafe { CloseHandle(handle) };
            return Err(e);
        }
        Ok(Self { handle, event, read_timeout, write_timeout })
    }

    /// 发起一次重叠读写并等它完成或超时。超时时取消这次操作，并等取消真正完成后再返回，
    /// 保证 OVERLAPPED 和缓冲区在系统用完之前一直有效。
    fn io(&mut self, write: bool, ptr: *mut u8, len: usize, timeout: Option<Duration>) -> io::Result<usize> {
        let len = u32::try_from(len).unwrap_or(u32::MAX);
        // SAFETY：OVERLAPPED 是纯数据结构，全零是合法的初始值
        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = self.event;
        let mut n: u32 = 0;
        // SAFETY：handle/event 有效；ptr 指向至少 len 字节、在本函数返回前一直有效的缓冲区；
        // 本函数在 I/O 完成（或取消完成）之前不会返回
        unsafe {
            ResetEvent(self.event);
            let ok = if write {
                WriteFile(self.handle, ptr, len, null_mut(), &mut ov)
            } else {
                ReadFile(self.handle, ptr, len, null_mut(), &mut ov)
            };
            if ok == 0 {
                let e = GetLastError();
                if e != ERROR_IO_PENDING {
                    return Self::finish_err(write, e);
                }
                let ms = timeout.map_or(INFINITE, |d| d.as_millis().clamp(1, u128::from(INFINITE - 1)) as u32);
                match WaitForSingleObject(self.event, ms) {
                    WAIT_OBJECT_0 => {}
                    WAIT_TIMEOUT => {
                        CancelIoEx(self.handle, &ov);
                        if GetOverlappedResult(self.handle, &ov, &mut n, 1) != 0 {
                            return Ok(n as usize); // 取消前已经完成
                        }
                        let e = GetLastError();
                        if e == ERROR_OPERATION_ABORTED {
                            return Err(io::ErrorKind::TimedOut.into());
                        }
                        return Self::finish_err(write, e);
                    }
                    _ => {
                        let err = io::Error::last_os_error();
                        CancelIoEx(self.handle, &ov);
                        GetOverlappedResult(self.handle, &ov, &mut n, 1);
                        return Err(err);
                    }
                }
            }
            if GetOverlappedResult(self.handle, &ov, &mut n, 1) == 0 {
                return Self::finish_err(write, GetLastError());
            }
        }
        Ok(n as usize)
    }

    /// 读时对端关闭管道视为读到末尾（与 socket 行为一致）。
    fn finish_err(write: bool, code: u32) -> io::Result<usize> {
        if !write && (code == ERROR_BROKEN_PIPE || code == ERROR_PIPE_NOT_CONNECTED) {
            Ok(0)
        } else {
            Err(io::Error::from_raw_os_error(code as i32))
        }
    }
}

impl Read for PipeStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let t = self.read_timeout;
        self.io(false, buf.as_mut_ptr(), buf.len(), t)
    }
}

impl Write for PipeStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let t = self.write_timeout;
        // WriteFile 只读取缓冲区，不会写入
        self.io(true, buf.as_ptr().cast_mut(), buf.len(), t)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for PipeStream {
    fn drop(&mut self) {
        // SAFETY：本结构独占这两个句柄，此后不再使用
        unsafe {
            CloseHandle(self.handle);
            CloseHandle(self.event);
        }
    }
}
