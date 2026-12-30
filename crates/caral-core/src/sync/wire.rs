//! 局域网同步的传输层：TCP 上的 Noise 加密通道。
//!
//! - 配对：双方先用 6 位配对码做 SPAKE2（口令认证密钥交换），得到的密钥作为 Noise XXpsk3 的预共享密钥。
//!   网络上的旁观者拿到全部报文也无法离线猜出配对码；猜错会让握手失败，配对码随即作废。
//!   握手过程中双方交换长期设备公钥，配对成功后各自记住对方。
//! - 同步：Noise XX，双方出示设备公钥，只与已配对的设备继续通信。
//! - 互传（文字、图片、文件、剪贴板）：与同步相同的握手，用途标记不同。
//!
//! 报文格式：TCP 上依次是 7 字节开头（魔数 + 模式），之后每帧为 2 字节长度 + 内容。
//! 应用消息可能超过单个 Noise 消息的上限，按块加密，每块首字节标记是否为最后一块。

use std::io::{Read, Write};

use snow::{Builder, HandshakeState, TransportState};
use spake2::{Ed25519Group, Identity, Password, Spake2};

const MAGIC: &[u8; 6] = b"CARAL1";
/// 连接用途：配对
pub const MODE_PAIR: u8 = b'P';
/// 连接用途：同步
pub const MODE_SYNC: u8 = b'S';
/// 连接用途：互传。旧版本不认识这个标记，会直接断开
pub const MODE_SHARE: u8 = b'X';

const NOISE_PAIR: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
const NOISE_SYNC: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const PROLOGUE_PAIR: &[u8] = b"caral-lan-pair-v1";
const PROLOGUE_SYNC: &[u8] = b"caral-lan-sync-v1";
const PROLOGUE_SHARE: &[u8] = b"caral-lan-share-v1";
const SPAKE_ID_A: &[u8] = b"caral-pair-initiator";
const SPAKE_ID_B: &[u8] = b"caral-pair-responder";

const MAX_NOISE: usize = 65535;
const TAG: usize = 16;
const CHUNK: usize = MAX_NOISE - TAG - 1;
/// 单条应用消息的上限（规则、订阅链接等，正常远小于此）
pub const MAX_MESSAGE: usize = 8 << 20;

#[derive(Debug, thiserror::Error)]
pub enum WireError {
    #[error("网络错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("加密握手或解密失败")]
    Crypto,
    #[error("报文格式不正确")]
    Protocol,
}

pub type WResult<T> = std::result::Result<T, WireError>;

impl From<snow::Error> for WireError {
    fn from(_: snow::Error) -> Self {
        WireError::Crypto
    }
}

/// 设备长期密钥（X25519）。
#[derive(Clone)]
pub struct Keypair {
    pub private: Vec<u8>,
    pub public: Vec<u8>,
}

impl Keypair {
    pub fn generate() -> Keypair {
        let k = Builder::new(NOISE_SYNC.parse().expect("Noise 参数"))
            .generate_keypair()
            .expect("生成设备密钥");
        Keypair { private: k.private, public: k.public }
    }
}

fn write_frame(s: &mut impl Write, b: &[u8]) -> WResult<()> {
    let len = u16::try_from(b.len()).map_err(|_| WireError::Protocol)?;
    // 长度和内容一次写出：分两次写会多出一个 2 字节的小包
    let mut frame = Vec::with_capacity(b.len() + 2);
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(b);
    s.write_all(&frame)?;
    s.flush()?;
    Ok(())
}

fn read_frame(s: &mut impl Read) -> WResult<Vec<u8>> {
    let mut l = [0u8; 2];
    s.read_exact(&mut l)?;
    let mut b = vec![0u8; u16::from_be_bytes(l) as usize];
    s.read_exact(&mut b)?;
    Ok(b)
}

/// 发起方写入连接开头。
fn write_intro(s: &mut impl Write, mode: u8) -> WResult<()> {
    s.write_all(MAGIC)?;
    s.write_all(&[mode])?;
    Ok(())
}

/// 接收方读取连接开头，返回模式。
pub fn read_intro(s: &mut impl Read) -> WResult<u8> {
    let mut b = [0u8; 7];
    s.read_exact(&mut b)?;
    if &b[..6] != MAGIC || !matches!(b[6], MODE_PAIR | MODE_SYNC | MODE_SHARE) {
        return Err(WireError::Protocol);
    }
    Ok(b[6])
}

/// 握手完成后的加密通道。
pub struct Channel<S> {
    s: S,
    t: TransportState,
}

impl<S: Read + Write> Channel<S> {
    /// 对方的设备公钥（握手中已验证对方持有对应私钥）。
    pub fn remote_static(&self) -> Vec<u8> {
        self.t.get_remote_static().map(<[u8]>::to_vec).unwrap_or_default()
    }

    pub fn send(&mut self, data: &[u8]) -> WResult<()> {
        if data.len() > MAX_MESSAGE {
            return Err(WireError::Protocol);
        }
        let mut out = vec![0u8; MAX_NOISE];
        let mut plain = Vec::with_capacity(CHUNK + 1);
        let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[]] } else { data.chunks(CHUNK).collect() };
        let last = chunks.len() - 1;
        for (i, c) in chunks.into_iter().enumerate() {
            plain.clear();
            plain.push(u8::from(i == last));
            plain.extend_from_slice(c);
            let n = self.t.write_message(&plain, &mut out)?;
            write_frame(&mut self.s, &out[..n])?;
        }
        Ok(())
    }

    pub fn recv(&mut self) -> WResult<Vec<u8>> {
        let mut buf = vec![0u8; MAX_NOISE];
        let mut out = Vec::new();
        loop {
            let frame = read_frame(&mut self.s)?;
            let n = self.t.read_message(&frame, &mut buf)?;
            if n == 0 {
                return Err(WireError::Protocol);
            }
            out.extend_from_slice(&buf[1..n]);
            if out.len() > MAX_MESSAGE {
                return Err(WireError::Protocol);
            }
            if buf[0] == 1 {
                return Ok(out);
            }
        }
    }

    pub fn send_json<T: serde::Serialize>(&mut self, v: &T) -> WResult<()> {
        self.send(&serde_json::to_vec(v).map_err(|_| WireError::Protocol)?)
    }

    pub fn recv_json<T: serde::de::DeserializeOwned>(&mut self) -> WResult<T> {
        serde_json::from_slice(&self.recv()?).map_err(|_| WireError::Protocol)
    }
}

fn handshake<S: Read + Write>(mut s: S, mut hs: HandshakeState) -> WResult<Channel<S>> {
    let mut buf = vec![0u8; MAX_NOISE];
    while !hs.is_handshake_finished() {
        if hs.is_my_turn() {
            let n = hs.write_message(&[], &mut buf)?;
            write_frame(&mut s, &buf[..n])?;
        } else {
            let f = read_frame(&mut s)?;
            hs.read_message(&f, &mut buf)?;
        }
    }
    Ok(Channel { s, t: hs.into_transport_mode()? })
}

/// 用配对码做 SPAKE2，得到 Noise 的预共享密钥。
fn spake<S: Read + Write>(s: &mut S, code: &str, initiator: bool) -> WResult<[u8; 32]> {
    let (pw, a, b) = (Password::new(code.as_bytes()), Identity::new(SPAKE_ID_A), Identity::new(SPAKE_ID_B));
    let (state, msg) = if initiator {
        Spake2::<Ed25519Group>::start_a(&pw, &a, &b)
    } else {
        Spake2::<Ed25519Group>::start_b(&pw, &a, &b)
    };
    let theirs = if initiator {
        write_frame(s, &msg)?;
        read_frame(s)?
    } else {
        let theirs = read_frame(s)?;
        write_frame(s, &msg)?;
        theirs
    };
    let key = state.finish(&theirs).map_err(|_| WireError::Crypto)?;
    key.try_into().map_err(|_| WireError::Crypto)
}

/// 发起配对（输入配对码的一方）。配对码不对时，握手本身可能成功，但随后的第一条消息会解密失败。
pub fn pair_initiator<S: Read + Write>(mut s: S, me: &Keypair, code: &str) -> WResult<Channel<S>> {
    write_intro(&mut s, MODE_PAIR)?;
    let psk = spake(&mut s, code, true)?;
    let hs = Builder::new(NOISE_PAIR.parse()?)
        .local_private_key(&me.private)?
        .prologue(PROLOGUE_PAIR)?
        .psk(3, &psk)?
        .build_initiator()?;
    handshake(s, hs)
}

/// 接受配对（显示配对码的一方），连接开头已由调用方读过。
pub fn pair_responder<S: Read + Write>(mut s: S, me: &Keypair, code: &str) -> WResult<Channel<S>> {
    let psk = spake(&mut s, code, false)?;
    let hs = Builder::new(NOISE_PAIR.parse()?)
        .local_private_key(&me.private)?
        .prologue(PROLOGUE_PAIR)?
        .psk(3, &psk)?
        .build_responder()?;
    handshake(s, hs)
}

/// 发起同步。调用方需核对 [`Channel::remote_static`] 是预期的设备。
pub fn sync_initiator<S: Read + Write>(s: S, me: &Keypair) -> WResult<Channel<S>> {
    initiator(s, me, MODE_SYNC, PROLOGUE_SYNC)
}

/// 发起互传。与同步一样，调用方需核对对方是预期的设备。
pub fn share_initiator<S: Read + Write>(s: S, me: &Keypair) -> WResult<Channel<S>> {
    initiator(s, me, MODE_SHARE, PROLOGUE_SHARE)
}

fn initiator<S: Read + Write>(mut s: S, me: &Keypair, mode: u8, prologue: &[u8]) -> WResult<Channel<S>> {
    write_intro(&mut s, mode)?;
    let hs = Builder::new(NOISE_SYNC.parse()?)
        .local_private_key(&me.private)?
        .prologue(prologue)?
        .build_initiator()?;
    handshake(s, hs)
}

/// 接受同步，连接开头已由调用方读过。调用方需核对对方是已配对的设备。
pub fn sync_responder<S: Read + Write>(s: S, me: &Keypair) -> WResult<Channel<S>> {
    responder(s, me, PROLOGUE_SYNC)
}

/// 接受互传，要求同 [`sync_responder`]。
pub fn share_responder<S: Read + Write>(s: S, me: &Keypair) -> WResult<Channel<S>> {
    responder(s, me, PROLOGUE_SHARE)
}

fn responder<S: Read + Write>(s: S, me: &Keypair, prologue: &[u8]) -> WResult<Channel<S>> {
    let hs = Builder::new(NOISE_SYNC.parse()?)
        .local_private_key(&me.private)?
        .prologue(prologue)?
        .build_responder()?;
    handshake(s, hs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    fn pair(code_a: &'static str, code_b: &'static str) -> (WResult<Vec<u8>>, WResult<Vec<u8>>, Keypair, Keypair) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let (a, b) = (Keypair::generate(), Keypair::generate());
        let b2 = b.clone();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            assert_eq!(read_intro(&mut s).unwrap(), MODE_PAIR);
            let mut ch = pair_responder(s, &b2, code_b)?;
            let hello = ch.recv()?;
            ch.send(b"from-b")?;
            assert_eq!(hello, b"from-a");
            Ok(ch.remote_static())
        });
        let client = (|| {
            let mut ch = pair_initiator(TcpStream::connect(addr)?, &a, code_a)?;
            ch.send(b"from-a")?;
            let r = ch.recv()?;
            assert_eq!(r, b"from-b");
            Ok(ch.remote_static())
        })();
        (client, server.join().unwrap(), a, b)
    }

    #[test]
    fn pairing_with_right_code_exchanges_device_keys() {
        let (client, server, a, b) = pair("482913", "482913");
        assert_eq!(client.unwrap(), b.public);
        assert_eq!(server.unwrap(), a.public);
    }

    #[test]
    fn pairing_with_wrong_code_fails_on_both_sides() {
        let (client, server, _, _) = pair("482913", "482914");
        assert!(client.is_err());
        assert!(matches!(server, Err(WireError::Crypto)));
    }

    #[test]
    fn sync_channel_carries_large_messages_and_reveals_peer_key() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let (a, b) = (Keypair::generate(), Keypair::generate());
        let b2 = b.clone();
        let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let big2 = big.clone();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            assert_eq!(read_intro(&mut s).unwrap(), MODE_SYNC);
            let mut ch = sync_responder(s, &b2).unwrap();
            assert_eq!(ch.recv().unwrap(), big2);
            ch.send(&[]).unwrap();
            ch.remote_static()
        });
        let mut ch = sync_initiator(TcpStream::connect(addr).unwrap(), &a).unwrap();
        assert_eq!(ch.remote_static(), b.public);
        ch.send(&big).unwrap();
        assert!(ch.recv().unwrap().is_empty());
        assert_eq!(server.join().unwrap(), a.public);
    }

    #[test]
    fn rejects_garbage_intro() {
        let mut r: &[u8] = b"HTTP/1.1";
        assert!(read_intro(&mut r).is_err());
    }
}
