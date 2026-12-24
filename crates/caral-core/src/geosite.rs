//! 内核自带的域名分类库（geosite.dat）的索引：查一个域名属于哪些分类。
//!
//! 只保存域名的 64 位哈希和分类编号，七万多条不到 1MB，不保留原文。
//! 关键词与正则写法的条目很少，也不适合用来认应用，忽略。

use std::path::Path;

/// 范围太大、不代表某个应用的分类：只登记名称，不建索引
fn is_broad(code: &str) -> bool {
    matches!(code, "CN" | "PRIVATE" | "GFW" | "GREATFIRE") || code.starts_with("GEOLOCATION-") || code.starts_with("TLD-")
}

#[derive(Debug)]
pub struct Code {
    pub name: String,
    /// 域名条数
    pub size: u32,
}

#[derive(Debug, Default)]
pub struct GeoIndex {
    codes: Vec<Code>,
    hashes: Vec<u64>,
    owners: Vec<u16>,
}

impl GeoIndex {
    pub fn load(path: &Path) -> Option<Self> {
        Self::parse(&std::fs::read(path).ok()?)
    }

    fn parse(buf: &[u8]) -> Option<Self> {
        let mut out = Self::default();
        let mut entries: Vec<(u64, u16)> = Vec::new();
        for site in Fields(buf) {
            let Field::Bytes(1, site) = site? else { continue };
            let id = u16::try_from(out.codes.len()).ok()?;
            let (mut name, mut size) = (String::new(), 0u32);
            let start = entries.len();
            for f in Fields(site) {
                match f? {
                    Field::Bytes(1, b) => name = String::from_utf8_lossy(b).to_uppercase(),
                    Field::Bytes(2, d) => {
                        let (mut kind, mut value) = (0, &[][..]);
                        for f in Fields(d) {
                            match f? {
                                Field::Int(1, v) => kind = v,
                                Field::Bytes(2, v) => value = v,
                                _ => {}
                            }
                        }
                        size += 1;
                        if kind == 2 || kind == 3 {
                            entries.push((hash(value, kind == 3), id));
                        }
                    }
                    _ => {}
                }
            }
            if is_broad(&name) {
                entries.truncate(start);
            }
            out.codes.push(Code { name, size });
        }
        entries.sort_unstable();
        (out.hashes, out.owners) = entries.into_iter().unzip();
        (!out.codes.is_empty()).then_some(out)
    }

    pub fn codes(&self) -> &[Code] {
        &self.codes
    }

    pub fn get(&self, code: &str) -> Option<&Code> {
        self.codes.iter().find(|c| c.name == code)
    }

    /// 域名所属的全部分类。`domain` 为小写。
    pub fn lookup(&self, domain: &str) -> Vec<&Code> {
        let mut out: Vec<u16> = Vec::new();
        let mut find = |h: u64| {
            let from = self.hashes.partition_point(|x| *x < h);
            out.extend(self.hashes[from..].iter().zip(&self.owners[from..]).take_while(|(x, _)| **x == h).map(|(_, id)| *id));
        };
        find(hash(domain.as_bytes(), true));
        let mut rest = Some(domain);
        while let Some(d) = rest {
            find(hash(d.as_bytes(), false));
            rest = d.split_once('.').map(|(_, r)| r);
        }
        out.sort_unstable();
        out.dedup();
        out.into_iter().map(|id| &self.codes[id as usize]).collect()
    }
}

/// 域名（小写）是否属于一个大分类，如 `CN`。这些分类没有建索引，每次都要读一遍文件（几十毫秒），只适合偶尔查一次。
pub fn belongs(path: &Path, code: &str, domain: &str) -> bool {
    let Ok(buf) = std::fs::read(path) else { return false };
    let site = Fields(&buf).flatten().find_map(|f| match f {
        Field::Bytes(1, site) if Fields(site).flatten().any(|f| matches!(f, Field::Bytes(1, n) if n.eq_ignore_ascii_case(code.as_bytes()))) => Some(site),
        _ => None,
    });
    Fields(site.unwrap_or_default()).flatten().any(|f| {
        let Field::Bytes(2, d) = f else { return false };
        let (mut kind, mut value) = (0, &[][..]);
        for f in Fields(d).flatten() {
            match f {
                Field::Int(1, v) => kind = v,
                Field::Bytes(2, v) => value = v,
                _ => {}
            }
        }
        match (kind, std::str::from_utf8(value)) {
            (2, Ok(v)) => crate::slowdirect::covers(v, domain),
            (3, Ok(v)) => v == domain,
            _ => false,
        }
    })
}

fn hash(s: &[u8], full: bool) -> u64 {
    let seed = if full { 0x9E37_79B9_7F4A_7C15 } else { 0xcbf2_9ce4_8422_2325u64 };
    s.iter().fold(seed, |h, b| (h ^ u64::from(b.to_ascii_lowercase())).wrapping_mul(0x100_0000_01b3))
}

/// protobuf 的字段：只需要整数和定长数据两种。
enum Field<'a> {
    Int(u64, u64),
    Bytes(u64, &'a [u8]),
}

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn varint(&mut self) -> Option<u64> {
        let mut v = 0;
        for shift in (0..64).step_by(7) {
            let (b, rest) = self.0.split_first()?;
            self.0 = rest;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }

    fn field(&mut self) -> Option<Field<'a>> {
        let tag = self.varint()?;
        match tag & 7 {
            0 => Some(Field::Int(tag >> 3, self.varint()?)),
            2 => {
                let n = usize::try_from(self.varint()?).ok()?;
                let (b, rest) = self.0.split_at_checked(n)?;
                self.0 = rest;
                Some(Field::Bytes(tag >> 3, b))
            }
            _ => None,
        }
    }
}

impl<'a> Iterator for Fields<'a> {
    /// None 表示格式不对
    type Item = Option<Field<'a>>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let f = self.field();
        if f.is_none() {
            self.0 = &[]; // 出错后不再继续
        }
        Some(f)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn bytes(tag: u8, b: &[u8]) -> Vec<u8> {
        let mut v = vec![tag << 3 | 2];
        let mut n = b.len();
        while n > 127 {
            v.push(n as u8 | 0x80);
            n >>= 7;
        }
        v.push(n as u8);
        v.extend(b);
        v
    }

    /// 生成一份分类库：（分类, [(类型, 域名)]），类型 2 = 含子域名，3 = 完整域名。
    pub fn build(sites: &[(&str, &[(u8, &str)])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (code, domains) in sites {
            let mut site = bytes(1, code.as_bytes());
            for (kind, d) in *domains {
                let mut m = vec![1 << 3, *kind];
                m.extend(bytes(2, d.as_bytes()));
                site.extend(bytes(2, &m));
            }
            out.extend(bytes(1, &site));
        }
        out
    }

    #[test]
    fn finds_codes_by_suffix_and_full_domain() {
        let dat = build(&[("GOOGLE", &[(2, "google.com"), (2, "youtube.com")]), ("youtube", &[(2, "youtube.com"), (3, "yt.be")]), ("CN", &[(2, "google.com")])]);
        let g = GeoIndex::parse(&dat).unwrap();
        let names = |d: &str| g.lookup(d).iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("www.youtube.com"), ["GOOGLE", "YOUTUBE"]);
        assert_eq!(names("google.com"), ["GOOGLE"]);
        assert_eq!(names("yt.be"), ["YOUTUBE"]);
        assert!(names("a.yt.be").is_empty() && names("notgoogle.com").is_empty());
        assert!(GeoIndex::parse(&dat[..dat.len() - 3]).is_none());
    }
}
