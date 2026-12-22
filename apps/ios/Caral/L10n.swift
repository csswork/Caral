import Foundation
import Observation

/// 多语言。文案与 macOS 版共用（构建脚本把 macOS 语言包与 i18n-ios 的少量改写合并成 lang-<代码>.json）。
/// 缺失的键依次回退到 English、简体中文，最后显示键名；数量为 1 时优先用 `<键>#one`。
@MainActor @Observable
final class Localizer {
    static let shared = Localizer()
    static let system = "system"
    static let codes = ["zh-Hans", "en"]

    /// "system" 或语言代码
    var preference: String {
        didSet {
            UserDefaults.standard.set(preference, forKey: "language")
            code = Self.resolve(preference)
        }
    }

    private(set) var code: String
    private let tables: [String: [String: String]]

    private init() {
        var t: [String: [String: String]] = [:]
        for c in Self.codes {
            guard let url = Bundle.main.url(forResource: "lang-\(c)", withExtension: "json"),
                  let data = try? Data(contentsOf: url),
                  let dict = try? JSONSerialization.jsonObject(with: data) as? [String: String]
            else { continue }
            t[c] = dict
        }
        tables = t
        let p = UserDefaults.standard.string(forKey: "language") ?? Self.system
        preference = p
        code = Self.resolve(p)
    }

    private static func resolve(_ preference: String) -> String {
        if codes.contains(preference) { return preference }
        return Locale.preferredLanguages.first?.hasPrefix("zh") == true ? "zh-Hans" : "en"
    }

    func name(_ code: String) -> String { tables[code]?["_meta.name"] ?? code }

    private func lookup(_ key: String) -> String? {
        tables[code]?[key] ?? tables["en"]?[key] ?? tables["zh-Hans"]?[key]
    }

    func has(_ key: String) -> Bool { lookup(key) != nil }

    func text(_ key: String, _ args: [String]) -> String {
        let k = args.first == "1" && tables[code]?[key + "#one"] != nil ? key + "#one" : key
        var s = lookup(k) ?? key
        for (i, a) in args.enumerated() { s = s.replacingOccurrences(of: "{\(i)}", with: a) }
        return s
    }
}

/// 取当前语言的文案：`L("nav.home")`、`L("subs.nodes", 161)`。
@MainActor
func L(_ key: String, _ args: Any...) -> String {
    Localizer.shared.text(key, args.map { "\($0)" })
}

/// 地区代码的显示名（other = 其他，* = 全部）。
@MainActor
func regionName(_ code: String) -> String {
    if code == "*" { return L("region.all") }
    return Localizer.shared.has("region.\(code)") ? L("region.\(code)") : code
}
