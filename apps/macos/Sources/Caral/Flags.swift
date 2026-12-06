import Foundation

/// 从节点名推断国旗：优先使用名称里已有的旗帜 emoji，否则按国家 / 城市关键词匹配。
enum NodeFlag {
    /// 返回国旗 emoji；识别不出时为 nil。
    static func flag(for name: String) -> String? {
        let f = leadingFlag(in: name) ?? countryCode(for: name).map(emoji)
        // 系统地区为中国大陆时 macOS 不渲染 🇹🇼，会显示成方框，改用占位图标
        if f == emoji("TW"), hidesTaiwanFlag { return nil }
        return f
    }

    private static let hidesTaiwanFlag = Locale.current.region?.identifier == "CN"

    /// 去掉名称里的旗帜 emoji（旗帜已单独显示，避免重复）。
    static func displayName(_ name: String) -> String {
        let scalars = Array(name.unicodeScalars)
        var i = 0
        var out = String.UnicodeScalarView()
        while i < scalars.count {
            if isRegional(scalars[i]), i + 1 < scalars.count, isRegional(scalars[i + 1]) {
                i += 2
                continue
            }
            out.append(scalars[i])
            i += 1
        }
        let s = String(out).trimmingCharacters(in: .whitespaces)
        return s.isEmpty ? name : s
    }

    // MARK: - 内部

    private static func isRegional(_ u: Unicode.Scalar) -> Bool { (0x1F1E6 ... 0x1F1FF).contains(u.value) }

    private static func leadingFlag(in name: String) -> String? {
        let u = Array(name.unicodeScalars)
        guard u.count >= 2 else { return nil }
        for i in 0 ..< u.count - 1 where isRegional(u[i]) && isRegional(u[i + 1]) {
            var v = String.UnicodeScalarView()
            v.append(u[i]); v.append(u[i + 1])
            return String(v)
        }
        return nil
    }

    /// 两位国家代码 → 国旗 emoji（用于出口 IP 的国家）；识别不出或不宜显示时为 nil。
    static func flag(countryCode code: String) -> String? {
        guard code.count == 2, code.allSatisfy({ $0.isLetter && $0.isASCII }) else { return nil }
        if code.uppercased() == "TW", hidesTaiwanFlag { return nil }
        return emoji(code)
    }

    private static func emoji(_ code: String) -> String {
        var v = String.UnicodeScalarView()
        for c in code.uppercased().unicodeScalars {
            if let r = Unicode.Scalar(0x1F1E6 + c.value - 65) { v.append(r) }
        }
        return String(v)
    }

    /// 关键词按顺序匹配，较长或易混的放前面（如「印度尼西亚」在「印度」之前）。
    private static let keywords: [(String, [String])] = [
        ("HK", ["香港", "Hong Kong", "HongKong"]),
        ("MO", ["澳门", "澳門", "Macau", "Macao"]),
        ("TW", ["台湾", "台灣", "台北", "新北", "Taiwan", "Taipei"]),
        ("JP", ["日本", "东京", "東京", "大阪", "Japan", "Tokyo", "Osaka"]),
        ("KR", ["韩国", "韓國", "首尔", "首爾", "春川", "Korea", "Seoul"]),
        ("SG", ["新加坡", "狮城", "獅城", "Singapore"]),
        ("ID", ["印度尼西亚", "印尼", "雅加达", "Indonesia", "Jakarta"]),
        ("IN", ["印度", "孟买", "India", "Mumbai"]),
        ("US", ["美国", "美國", "洛杉矶", "硅谷", "圣何塞", "纽约", "西雅图", "达拉斯", "芝加哥", "凤凰城", "United States", "America", "Los Angeles", "San Jose", "Seattle", "New York"]),
        ("CA", ["加拿大", "多伦多", "温哥华", "蒙特利尔", "Canada", "Toronto", "Vancouver"]),
        ("GB", ["英国", "英國", "伦敦", "United Kingdom", "Britain", "London"]),
        ("DE", ["德国", "德國", "法兰克福", "Germany", "Frankfurt"]),
        ("FR", ["法国", "法國", "巴黎", "France", "Paris"]),
        ("NL", ["荷兰", "荷蘭", "阿姆斯特丹", "Netherlands", "Amsterdam"]),
        ("RU", ["俄罗斯", "俄羅斯", "莫斯科", "Russia", "Moscow"]),
        ("TR", ["土耳其", "伊斯坦布尔", "Turkey", "Türkiye", "Istanbul"]),
        ("AU", ["澳大利亚", "澳洲", "悉尼", "墨尔本", "Australia", "Sydney"]),
        ("NZ", ["新西兰", "New Zealand"]),
        ("MY", ["马来西亚", "馬來西亞", "吉隆坡", "Malaysia"]),
        ("TH", ["泰国", "泰國", "曼谷", "Thailand", "Bangkok"]),
        ("VN", ["越南", "Vietnam"]),
        ("PH", ["菲律宾", "Philippines", "Manila"]),
        ("KH", ["柬埔寨", "Cambodia"]),
        ("AR", ["阿根廷", "Argentina"]),
        ("BR", ["巴西", "Brazil"]),
        ("CL", ["智利", "Chile"]),
        ("MX", ["墨西哥", "Mexico"]),
        ("IT", ["意大利", "米兰", "Italy", "Milan"]),
        ("ES", ["西班牙", "马德里", "Spain", "Madrid"]),
        ("CH", ["瑞士", "苏黎世", "Switzerland", "Zurich"]),
        ("SE", ["瑞典", "Sweden"]),
        ("FI", ["芬兰", "Finland"]),
        ("NO", ["挪威", "Norway"]),
        ("DK", ["丹麦", "Denmark"]),
        ("IE", ["爱尔兰", "Ireland"]),
        ("PL", ["波兰", "Poland"]),
        ("UA", ["乌克兰", "Ukraine"]),
        ("AT", ["奥地利", "Austria"]),
        ("BE", ["比利时", "Belgium"]),
        ("PT", ["葡萄牙", "Portugal"]),
        ("AE", ["阿联酋", "迪拜", "Dubai", "Emirates"]),
        ("IL", ["以色列", "Israel"]),
        ("ZA", ["南非", "South Africa"]),
        ("EG", ["埃及", "Egypt"]),
        ("NG", ["尼日利亚", "Nigeria"]),
        ("KZ", ["哈萨克", "Kazakhstan"]),
        ("PK", ["巴基斯坦", "Pakistan"]),
        ("MN", ["蒙古", "Mongolia"]),
        ("IS", ["冰岛", "Iceland"]),
    ]

    /// 独立出现的两字母代码（如「HK 01」「US-LA」），只认大写，避免误伤普通单词。
    private static let codes: Set<String> = [
        "HK", "MO", "TW", "JP", "KR", "SG", "US", "UK", "GB", "DE", "FR", "CA", "AU", "IN", "RU", "NL", "TR", "MY", "TH", "VN", "PH", "ID", "AR", "BR",
    ]

    private static func countryCode(for name: String) -> String? {
        let lower = name.lowercased()
        for (code, words) in keywords where words.contains(where: { lower.contains($0.lowercased()) }) {
            return code
        }
        let tokens = name.split { !$0.isLetter || !$0.isASCII }.map(String.init)
        if let t = tokens.first(where: { codes.contains($0) }) { return t == "UK" ? "GB" : t }
        return nil
    }
}
