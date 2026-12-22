import Foundation
import Security

/// 订阅链接、AI 密钥、局域网同步密钥存在系统钥匙串里，只在本机、首次解锁后可读。
final class KeychainSecrets: SecretBackend, @unchecked Sendable {
    private func query(_ service: String, _ key: String) -> [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: key]
    }

    private func check(_ status: OSStatus) throws {
        guard status != errSecSuccess else { return }
        let text = SecCopyErrorMessageString(status, nil) as String? ?? "\(status)"
        throw CaralError.Failed(code: "secret", detail: text, fallback: text)
    }

    func set(service: String, key: String, value: String) throws {
        let data: [CFString: Any] = [
            kSecValueData: Data(value.utf8),
            kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]
        let q = query(service, key)
        let status = SecItemUpdate(q as CFDictionary, data as CFDictionary)
        if status == errSecItemNotFound {
            try check(SecItemAdd(q.merging(data) { $1 } as CFDictionary, nil))
        } else {
            try check(status)
        }
    }

    func get(service: String, key: String) throws -> String? {
        var q = query(service, key)
        q[kSecReturnData] = true
        var out: CFTypeRef?
        let status = SecItemCopyMatching(q as CFDictionary, &out)
        if status == errSecItemNotFound { return nil }
        try check(status)
        return (out as? Data).flatMap { String(data: $0, encoding: .utf8) }
    }

    func delete(service: String, key: String) throws {
        let status = SecItemDelete(query(service, key) as CFDictionary)
        if status != errSecItemNotFound { try check(status) }
    }
}
