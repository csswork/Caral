import Foundation

public extension Error {
    /// Rust 核心返回的中文错误信息。
    var readable: String {
        if let e = self as? MyClashError, case let .Failed(message) = e { return message }
        return localizedDescription
    }
}
