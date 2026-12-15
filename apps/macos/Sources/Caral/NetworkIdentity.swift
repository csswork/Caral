import Foundation
import SystemConfiguration

/// 识别这台 Mac 当前连的是哪个网络，供智能选路分别记住各网络里最快的节点。
/// 不读取 Wi-Fi 名称（需要定位权限），用系统给每个网络算好的特征（路由器地址与硬件地址）。
enum NetworkIdentity {
    /// 没有网络时为空。虚拟网卡不是系统网络服务，不影响结果。
    static func current() -> String {
        guard let store = SCDynamicStoreCreate(nil, "Caral" as CFString, nil, nil),
              let global = SCDynamicStoreCopyValue(store, "State:/Network/Global/IPv4" as CFString) as? [String: Any],
              let service = global["PrimaryService"] as? String
        else { return "" }
        let ipv4 = SCDynamicStoreCopyValue(store, "State:/Network/Service/\(service)/IPv4" as CFString) as? [String: Any]
        return ipv4?["NetworkSignature"] as? String ?? global["Router"] as? String ?? ""
    }
}
