import Foundation

public extension Error {
    /// Rust 核心返回的错误：(错误码, 可变部分, 中文兜底)。非核心错误返回 nil。
    var coreError: (code: String, detail: String, message: String)? {
        if let e = self as? MyClashError, case let .Failed(code, detail, message) = e {
            return (code, detail, message)
        }
        return nil
    }
}
