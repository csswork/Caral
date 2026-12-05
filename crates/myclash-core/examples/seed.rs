//! 开发用：在指定目录准备一份演示数据（从本机 Clash Verge 导入订阅，"仅本地端口"模式，启动即自动连接）。
//! 订阅链接只存在内存里，不写钥匙串。用法：cargo run -p myclash-core --example seed -- <目录> [端口]
use myclash_core::{Engine, Take};

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("需要目录参数");
    let port: u16 = args.next().and_then(|p| p.parse().ok()).unwrap_or(17892);
    let e = Engine::new_ephemeral(dir.into(), None).unwrap();
    e.update_settings(port, false, Take::PortOnly, true)
        .unwrap();
    let n = e.import_from_verge().unwrap();
    if let Some(best) = e.profiles().into_iter().max_by_key(|p| p.nodes) {
        e.use_profile(&best.id).unwrap();
    }
    println!("已导入 {n} 个订阅，端口 {port}");
}
