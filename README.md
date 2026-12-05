# MyClash

轻量、安全、跨平台的代理客户端，兼容 Clash / Clash Meta 订阅。界面原生（macOS SwiftUI，Windows WinUI 规划中），核心用 Rust，内核为 mihomo 官方稳定版。

## 目录

| 路径 | 内容 |
|---|---|
| `crates/myclash-profile` | 订阅下载、解析（Clash YAML / 节点链接）、引用校验、安全生成运行配置 |
| `crates/myclash-core` | 订阅存储（链接在钥匙串）、mihomo 进程与控制接口、系统代理、`Engine` 门面 |
| `crates/myclash-ffi` | UniFFI 导出给原生界面 |
| `apps/macos` | SwiftUI 主窗口 + 菜单栏 |
| `scripts/` | `fetch-mihomo.sh`（固定版本 + SHA-256 校验）、`build-macos.sh` |

## 开发

```bash
scripts/fetch-mihomo.sh          # 下载内核到 vendor/（首次）
cargo test                       # 单元测试 + 本机 Clash Verge 订阅兼容性测试
cargo test -p myclash-core --test e2e -- --ignored --nocapture   # 启动真实内核的端到端测试
scripts/build-macos.sh --run     # 构建并打开 build/MyClash.app
```

调试时可用独立数据目录，避免影响日常使用：

```bash
open -n --env MYCLASH_DATA_DIR=/tmp/myclash-dev build/MyClash.app
```
