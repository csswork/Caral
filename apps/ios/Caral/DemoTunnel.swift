import Foundation

/// 原型用的假隧道：模拟连接过程、流量和节点延迟，不接触系统网络。
/// 有付费开发者账号后，换成由 NETunnelProviderManager 控制的 VPN 扩展，接口保持这几个。
@MainActor
final class DemoTunnel {
    private(set) var connectedAt: Date?
    private(set) var traffic = DemoTunnel.idle
    private var t = 0.0

    static let idle = TrafficInfo(up: 0, down: 0, totalUp: 0, totalDown: 0, memory: 0, activeConnections: 0)

    var uptime: UInt64 { connectedAt.map { UInt64(max(0, Date().timeIntervalSince($0))) } ?? 0 }

    func connect() async throws {
        try await Task.sleep(for: .milliseconds(900))
        connectedAt = Date()
        traffic = Self.idle
        t = 0
    }

    func disconnect() async throws {
        try await Task.sleep(for: .milliseconds(350))
        connectedAt = nil
        traffic = Self.idle
    }

    /// 每秒调用一次：慢速起伏上叠加偶发的下载高峰。
    func tick() {
        guard connectedAt != nil else { return }
        t += 1
        let wave = (sin(t / 9) + 1.2) * 420_000
        let burst = Int.random(in: 0 ..< 9) == 0 ? Double.random(in: 2_000_000 ... 7_000_000) : 0
        let down = UInt64(wave * Double.random(in: 0.6 ... 1.3) + burst)
        let up = down / UInt64.random(in: 7 ... 14)
        traffic = TrafficInfo(
            up: up, down: down, totalUp: traffic.totalUp + up, totalDown: traffic.totalDown + down,
            memory: UInt64.random(in: 31_000_000 ... 34_000_000), activeConnections: UInt32.random(in: 18 ... 42)
        )
    }

    /// 同一个节点每次结果相近；少数节点固定超时（0）。
    func delay(of node: String) async throws -> UInt32 {
        try await Task.sleep(for: .milliseconds(Int.random(in: 150 ... 900)))
        // FNV-1a：名字只差一个数字时，延迟也能拉开差距
        let h = node.utf8.reduce(UInt32(2_166_136_261)) { ($0 ^ UInt32($1)) &* 16_777_619 } >> 8
        return h % 17 == 0 ? 0 : 45 + h % 330 + UInt32.random(in: 0 ... 12)
    }
}
