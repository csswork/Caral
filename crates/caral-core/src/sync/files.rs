//! 互传用到的文件处理：列出要发送的文件、校验对方给的文件名、把收到的文件放到目标目录。
//!
//! 对方给的路径一律当作不可信输入：只接受相对路径，逐段清理，不可能写到接收目录之外。

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

/// 一次最多发送的文件数
pub const MAX_FILES: usize = 10_000;
const MAX_DEPTH: usize = 32;
/// 单段文件名的字节上限（多数文件系统是 255，留出改名加序号的余地）
const MAX_NAME: usize = 200;

/// 要发送的一个文件
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// 对方看到的相对路径，用 `/` 分隔，第一段是顶层文件或文件夹的名字
    pub rel: String,
    pub size: u64,
}

/// 展开要发送的文件和文件夹。文件夹里的符号链接、`.DS_Store` 跳过；空文件夹不发送。
/// 超过 [`MAX_FILES`] 时报错。
pub fn collect(roots: &[PathBuf]) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    let mut used = HashSet::new();
    for r in roots {
        let name = r.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        let name = unique(&name, |n| !used.insert(n.to_lowercase()));
        let meta = std::fs::metadata(r)?; // 用户直接选中的符号链接：发送它指向的内容
        if meta.is_dir() {
            walk(r, &name, 1, &mut out)?;
        } else if meta.is_file() {
            push(&mut out, r.clone(), name, meta.len())?;
        }
    }
    Ok(out)
}

fn push(out: &mut Vec<Entry>, path: PathBuf, rel: String, size: u64) -> io::Result<()> {
    if out.len() >= MAX_FILES {
        return Err(io::Error::other(format!("文件超过 {MAX_FILES} 个")));
    }
    out.push(Entry { path, rel, size });
    Ok(())
}

fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<Entry>) -> io::Result<()> {
    if depth >= MAX_DEPTH {
        return Err(io::Error::other("文件夹层级过深"));
    }
    let mut list = std::fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    list.sort_by_key(std::fs::DirEntry::file_name);
    for e in list {
        let name = e.file_name().to_string_lossy().into_owned();
        let kind = e.file_type()?; // 不跟随符号链接
        let rel = format!("{rel}/{name}");
        if kind.is_dir() {
            walk(&e.path(), &rel, depth + 1, out)?;
        } else if kind.is_file() && name != ".DS_Store" {
            let size = e.metadata()?.len();
            push(out, e.path(), rel, size)?;
        }
    }
    Ok(())
}

/// 把对方给的相对路径清理成本机可用的写法；不合法（绝对路径、`..`、空段、过深）时返回 None。
pub fn clean_rel(rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.len() > MAX_DEPTH {
        return None;
    }
    let cleaned: Option<Vec<String>> = parts.into_iter().map(clean_name).collect();
    Some(cleaned?.join("/"))
}

fn clean_name(name: &str) -> Option<String> {
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    // macOS 允许文件名里有 ? * : 等字符，Windows 和安卓的共享存储不允许
    let strict = !cfg!(target_os = "macos");
    let replaced: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' => '_',
            ':' | '*' | '?' | '"' | '<' | '>' | '|' if strict => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    // Windows 会悄悄去掉末尾的点和空格，可能和别的文件重名
    let mut s = replaced.trim_end_matches(['.', ' ']).to_owned();
    if s.is_empty() {
        return None;
    }
    let stem = s.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if strict && reserved {
        s.insert(0, '_');
    }
    if s.len() > MAX_NAME {
        let (stem, ext) = split_ext(&s);
        let ext = if ext.len() > 20 { "" } else { ext };
        let mut end = MAX_NAME - ext.len();
        while !stem.is_char_boundary(end.min(stem.len())) {
            end -= 1;
        }
        s = format!("{}{ext}", &stem[..end.min(stem.len())]);
    }
    Some(s)
}

/// 拆成主名和扩展名（含点）；没有扩展名或以点开头的文件，扩展名为空。
fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// 名字已被占用时依次尝试「名字 (2).ext」「名字 (3).ext」…
fn unique(name: &str, mut taken: impl FnMut(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let (stem, ext) = split_ext(name);
    (2u32..).map(|i| format!("{stem} ({i}){ext}")).find(|n| !taken(n)).expect("总有没用过的序号")
}

/// 把收到的文件（或文件夹）移到目标目录，重名时加序号。返回新位置。
pub fn move_into(src: &Path, dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dest = dir.join(unique(&name, |n| dir.join(n).symlink_metadata().is_ok()));
    if std::fs::rename(src, &dest).is_ok() {
        return Ok(dest);
    }
    // 不在同一个磁盘上：复制后删除
    if let Err(e) = copy_all(src, &dest) {
        remove_any(&dest);
        return Err(e);
    }
    remove_any(src);
    Ok(dest)
}

/// 把一个文件另存到指定位置，已有同名文件时替换（由界面先问过用户）。先写临时文件再改名，中途失败不会弄坏原来的文件。
pub fn save_as(src: &Path, dest: &Path) -> io::Result<()> {
    if let (Ok(a), Ok(b)) = (src.canonicalize(), dest.canonicalize())
        && a == b
    {
        return Ok(()); // 选了它现在的位置
    }
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(".caral-part");
    let tmp = PathBuf::from(tmp);
    std::fs::copy(src, &tmp).and_then(|_| std::fs::rename(&tmp, dest)).inspect_err(|_| remove_any(&tmp))
}

/// 复制一份（文件或文件夹）到目录里，重名时加序号。
pub fn copy_into(src: &Path, dir: &Path) -> io::Result<()> {
    let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    copy_all(src, &dir.join(unique(&name, |n| dir.join(n).symlink_metadata().is_ok())))
}

pub fn copy_all(src: &Path, dest: &Path) -> io::Result<()> {
    if !src.is_dir() {
        return std::fs::copy(src, dest).map(|_| ());
    }
    std::fs::create_dir_all(dest)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        copy_all(&e.path(), &dest.join(e.file_name()))?;
    }
    Ok(())
}

fn remove_any(p: &Path) {
    let _ = if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_paths_are_rejected_or_neutralised() {
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "a//b", "a/.", "..", "...", "a/ . ", "a/"] {
            assert_eq!(clean_rel(bad), None, "{bad:?}");
        }
        assert_eq!(clean_rel("a\\..\\b").as_deref(), Some("a_.._b"));
        assert_eq!(clean_rel("a\0b\n.txt").as_deref(), Some("a_b_.txt"));
        assert_eq!(clean_rel("照片/海边 1.jpg").as_deref(), Some("照片/海边 1.jpg"));
        assert_eq!(clean_rel(&vec!["d"; MAX_DEPTH + 1].join("/")), None);
        let long = clean_rel(&format!("{}.jpeg", "长".repeat(200))).unwrap();
        assert!(long.len() <= MAX_NAME && long.ends_with("长.jpeg"));
    }

    #[test]
    fn collects_folders_without_following_links() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("项目");
        std::fs::create_dir_all(root.join("空")).unwrap();
        std::fs::create_dir_all(root.join("子")).unwrap();
        std::fs::write(root.join("子/a.txt"), "123").unwrap();
        std::fs::write(root.join(".DS_Store"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc", root.join("link")).unwrap();
        let other = d.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("项目"), "").unwrap();
        let got: Vec<(String, u64)> = collect(&[root, other.join("项目")]).unwrap().into_iter().map(|e| (e.rel, e.size)).collect();
        assert_eq!(got, [("项目/子/a.txt".to_owned(), 3), ("项目 (2)".to_owned(), 0)]);
    }

    #[test]
    fn moving_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("Downloads");
        for (i, want) in ["a.txt", "a (2).txt", "a (3).txt"].iter().enumerate() {
            let src = d.path().join("a.txt");
            std::fs::write(&src, i.to_string()).unwrap();
            let got = move_into(&src, &dest).unwrap();
            assert_eq!(got.file_name().unwrap().to_str().unwrap(), *want);
            assert_eq!(std::fs::read_to_string(got).unwrap(), i.to_string());
            assert!(!src.exists());
        }
    }
}
