import Foundation
import Observation

/// 多语言。每种语言一个扁平 JSON（键 → 文案，`{0}` `{1}` 为参数占位），文件名即语言代码：
/// - 内置：App 资源里的 i18n/*.json（目前 zh-Hans、en）
/// - 扩展：放到 ~/Library/Application Support/MyClash/i18n/<代码>.json 即可出现在语言列表，无需重新编译
/// 缺失的键依次回退到 English、简体中文，最后显示键名本身。
/// 单复数：数量参数为 1 时优先使用 `<键>#one`。
struct LanguageInfo: Identifiable, Hashable {
    let code: String
    let name: String
    var id: String { code }
}

@MainActor @Observable
final class Localizer {
    static let shared = Localizer()
    static let system = "system"

    /// 用户选择："system" 或语言代码
    var preference: String {
        didSet {
            UserDefaults.standard.set(preference, forKey: "language")
            apply()
        }
    }

    private(set) var code = "zh-Hans"
    private(set) var languages: [LanguageInfo] = []
    private var table: [String: String] = [:]
    private var tables: [String: [String: String]] = [:]

    private init() {
        preference = UserDefaults.standard.string(forKey: "language") ?? Localizer.system
        discover()
        apply()
    }

    private static var bundledDir: URL? {
        // 打包后的 App：Contents/Resources/MyClash_MyClash.bundle；开发时由 SwiftPM 的 Bundle.module 提供
        if let url = Bundle.main.url(forResource: "MyClash_MyClash", withExtension: "bundle"),
           let bundle = Bundle(url: url) {
            return bundle.url(forResource: "i18n", withExtension: nil)
        }
        return Bundle.module.url(forResource: "i18n", withExtension: nil)
    }

    static var userDir: URL {
        FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/MyClash/i18n")
    }

    private func discover() {
        let fm = FileManager.default
        let urls = [Self.bundledDir, Self.userDir]
            .compactMap { $0 }
            .flatMap { (try? fm.contentsOfDirectory(at: $0, includingPropertiesForKeys: nil)) ?? [] }
            .filter { $0.pathExtension == "json" }
        for url in urls {
            guard let data = try? Data(contentsOf: url),
                  let dict = try? JSONSerialization.jsonObject(with: data) as? [String: String]
            else { continue }
            let code = url.deletingPathExtension().lastPathComponent
            tables[code, default: [:]].merge(dict) { _, new in new } // 用户目录可覆盖内置文案
        }
        let order = ["zh-Hans": 0, "en": 1]
        languages = tables
            .map { LanguageInfo(code: $0.key, name: $0.value["_meta.name"] ?? $0.key) }
            .sorted { (order[$0.code] ?? 9, $0.name) < (order[$1.code] ?? 9, $1.name) }
    }

    private func resolve() -> String {
        if preference != Self.system, tables[preference] != nil { return preference }
        for pref in Locale.preferredLanguages {
            if let c = tables.keys.first(where: { pref.hasPrefix($0) }) { return c }
            let base = String(pref.split(separator: "-").first ?? "")
            if base == "zh", tables["zh-Hans"] != nil { return "zh-Hans" }
            if let c = tables.keys.first(where: { $0.hasPrefix(base) }) { return c }
        }
        return "en"
    }

    private func apply() {
        code = resolve()
        table = tables[code] ?? [:]
    }

    func text(_ key: String, _ args: [String]) -> String {
        // 数量为 1 时优先用 "<键>#one"（如英文 "1 node"），没有就用普通写法
        let k = args.first == "1" && table[key + "#one"] != nil ? key + "#one" : key
        var s = table[k] ?? tables["en"]?[k] ?? tables["zh-Hans"]?[k] ?? key
        for (i, a) in args.enumerated() {
            s = s.replacingOccurrences(of: "{\(i)}", with: a)
        }
        return s
    }

    func has(_ key: String) -> Bool {
        table[key] != nil || tables["en"]?[key] != nil || tables["zh-Hans"]?[key] != nil
    }
}

/// 取当前语言的文案：`L("nav.home")`、`L("subs.nodes", 161)`。
@MainActor
func L(_ key: String, _ args: Any...) -> String {
    Localizer.shared.text(key, args.map { "\($0)" })
}
