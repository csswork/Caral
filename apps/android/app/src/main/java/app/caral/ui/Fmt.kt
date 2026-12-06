package app.caral.ui

import java.text.DateFormat
import java.util.Date
import java.util.Locale

/** 数值格式，与 macOS 版 Fmt 相同。 */
object Fmt {
    fun speed(b: ULong): String {
        val v = b.toDouble()
        return when {
            v >= 1_048_576 -> "%.1f MB/s".format(v / 1_048_576)
            v >= 1024 -> "%.0f KB/s".format(v / 1024)
            else -> "$b B/s"
        }
    }

    fun speedParts(b: ULong): Pair<String, String> {
        val v = b.toDouble()
        return when {
            v >= 1_048_576 -> "%.1f".format(v / 1_048_576) to "MB/s"
            v >= 1024 -> "%.0f".format(v / 1024) to "KB/s"
            else -> "$b" to "B/s"
        }
    }

    fun bytesParts(b: ULong): Pair<String, String> {
        val v = b.toDouble()
        return when {
            v >= 1_099_511_627_776 -> "%.2f".format(v / 1_099_511_627_776) to "TB"
            v >= 1_073_741_824 -> "%.1f".format(v / 1_073_741_824) to "GB"
            v >= 1_048_576 -> "%.1f".format(v / 1_048_576) to "MB"
            else -> "%.0f".format(v / 1024) to "KB"
        }
    }

    fun bytes(b: ULong) = bytesParts(b).let { "${it.first} ${it.second}" }

    fun uptime(s: ULong): String {
        val h = s / 3600u
        val m = (s % 3600u) / 60u
        return when {
            h > 0u -> L("time.hours_minutes", h, m)
            m > 0u -> L("time.minutes", m)
            else -> L("time.under_minute")
        }
    }

    fun shortDuration(secs: Long): String = when {
        secs < 60 -> "${secs}s"
        secs < 3600 -> "${secs / 60}m ${secs % 60}s"
        else -> "${secs / 3600}h ${(secs % 3600) / 60}m"
    }

    fun relative(unix: Long): String {
        val d = System.currentTimeMillis() / 1000 - unix
        return when {
            d < 60 -> L("time.just_now")
            d < 3600 -> L("time.minutes_ago", d / 60)
            d < 86400 -> L("time.hours_ago", d / 3600)
            else -> L("time.days_ago", d / 86400)
        }
    }

    fun date(unix: Long): String =
        DateFormat.getDateInstance(DateFormat.MEDIUM, Locale.forLanguageTag(Localizer.code)).format(Date(unix * 1000))

    fun daysLeft(unix: Long) = ((unix - System.currentTimeMillis() / 1000) / 86400).toInt()

    fun delay(ms: UInt?): String = when (ms) {
        null -> "—"
        0u -> L("nodes.timeout")
        else -> "$ms ms"
    }

    fun nodeKind(k: String): String = when (k) {
        "Selector", "URLTest", "Fallback", "LoadBalance", "select", "url-test", "fallback", "load-balance" -> L("kind.group")
        "Direct", "DIRECT" -> L("kind.direct")
        "Reject", "RejectDrop", "REJECT" -> L("kind.reject")
        "Shadowsocks", "ss" -> "Shadowsocks"
        "ShadowsocksR", "ssr" -> "SSR"
        "Vless" -> "VLESS"
        "Vmess" -> "VMess"
        else -> k
    }
}

/** 从节点名推断国旗，与 macOS 版 Flags.swift 相同的规则与关键词表。 */
object NodeFlag {
    private fun isRegional(cp: Int) = cp in 0x1F1E6..0x1F1FF

    fun flag(name: String): String? = leadingFlag(name) ?: countryCode(name)?.let(::emoji)

    fun flagForCountry(countryCode: String): String? =
        if (countryCode.length == 2 && countryCode.all { it in 'A'..'Z' || it in 'a'..'z' }) emoji(countryCode) else null

    /** 去掉名称里的旗帜 emoji（旗帜已单独显示）。 */
    fun displayName(name: String): String {
        val cps = name.codePoints().toArray()
        val sb = StringBuilder()
        var i = 0
        while (i < cps.size) {
            if (isRegional(cps[i]) && i + 1 < cps.size && isRegional(cps[i + 1])) {
                i += 2; continue
            }
            sb.appendCodePoint(cps[i]); i++
        }
        return sb.toString().trim().ifEmpty { name }
    }

    private fun leadingFlag(name: String): String? {
        val cps = name.codePoints().toArray()
        for (i in 0 until cps.size - 1) {
            if (isRegional(cps[i]) && isRegional(cps[i + 1])) return String(cps, i, 2)
        }
        return null
    }

    private fun emoji(code: String): String {
        val sb = StringBuilder()
        code.uppercase().forEach { sb.appendCodePoint(0x1F1E6 + (it - 'A')) }
        return sb.toString()
    }

    private val keywords: List<Pair<String, List<String>>> = listOf(
        "HK" to listOf("香港", "Hong Kong", "HongKong"),
        "MO" to listOf("澳门", "澳門", "Macau", "Macao"),
        "TW" to listOf("台湾", "台灣", "台北", "新北", "Taiwan", "Taipei"),
        "JP" to listOf("日本", "东京", "東京", "大阪", "Japan", "Tokyo", "Osaka"),
        "KR" to listOf("韩国", "韓國", "首尔", "首爾", "春川", "Korea", "Seoul"),
        "SG" to listOf("新加坡", "狮城", "獅城", "Singapore"),
        "ID" to listOf("印度尼西亚", "印尼", "雅加达", "Indonesia", "Jakarta"),
        "IN" to listOf("印度", "孟买", "India", "Mumbai"),
        "US" to listOf("美国", "美國", "洛杉矶", "硅谷", "圣何塞", "纽约", "西雅图", "达拉斯", "芝加哥", "凤凰城", "United States", "America", "Los Angeles", "San Jose", "Seattle", "New York"),
        "CA" to listOf("加拿大", "多伦多", "温哥华", "蒙特利尔", "Canada", "Toronto", "Vancouver"),
        "GB" to listOf("英国", "英國", "伦敦", "United Kingdom", "Britain", "London"),
        "DE" to listOf("德国", "德國", "法兰克福", "Germany", "Frankfurt"),
        "FR" to listOf("法国", "法國", "巴黎", "France", "Paris"),
        "NL" to listOf("荷兰", "荷蘭", "阿姆斯特丹", "Netherlands", "Amsterdam"),
        "RU" to listOf("俄罗斯", "俄羅斯", "莫斯科", "Russia", "Moscow"),
        "TR" to listOf("土耳其", "伊斯坦布尔", "Turkey", "Türkiye", "Istanbul"),
        "AU" to listOf("澳大利亚", "澳洲", "悉尼", "墨尔本", "Australia", "Sydney"),
        "NZ" to listOf("新西兰", "New Zealand"),
        "MY" to listOf("马来西亚", "馬來西亞", "吉隆坡", "Malaysia"),
        "TH" to listOf("泰国", "泰國", "曼谷", "Thailand", "Bangkok"),
        "VN" to listOf("越南", "Vietnam"),
        "PH" to listOf("菲律宾", "Philippines", "Manila"),
        "KH" to listOf("柬埔寨", "Cambodia"),
        "AR" to listOf("阿根廷", "Argentina"),
        "BR" to listOf("巴西", "Brazil"),
        "CL" to listOf("智利", "Chile"),
        "MX" to listOf("墨西哥", "Mexico"),
        "IT" to listOf("意大利", "米兰", "Italy", "Milan"),
        "ES" to listOf("西班牙", "马德里", "Spain", "Madrid"),
        "CH" to listOf("瑞士", "苏黎世", "Switzerland", "Zurich"),
        "SE" to listOf("瑞典", "Sweden"),
        "FI" to listOf("芬兰", "Finland"),
        "NO" to listOf("挪威", "Norway"),
        "DK" to listOf("丹麦", "Denmark"),
        "IE" to listOf("爱尔兰", "Ireland"),
        "PL" to listOf("波兰", "Poland"),
        "UA" to listOf("乌克兰", "Ukraine"),
        "AT" to listOf("奥地利", "Austria"),
        "BE" to listOf("比利时", "Belgium"),
        "PT" to listOf("葡萄牙", "Portugal"),
        "AE" to listOf("阿联酋", "迪拜", "Dubai", "Emirates"),
        "IL" to listOf("以色列", "Israel"),
        "ZA" to listOf("南非", "South Africa"),
        "EG" to listOf("埃及", "Egypt"),
        "NG" to listOf("尼日利亚", "Nigeria"),
        "KZ" to listOf("哈萨克", "Kazakhstan"),
        "PK" to listOf("巴基斯坦", "Pakistan"),
        "MN" to listOf("蒙古", "Mongolia"),
        "IS" to listOf("冰岛", "Iceland"),
    )

    private val codes = setOf(
        "HK", "MO", "TW", "JP", "KR", "SG", "US", "UK", "GB", "DE", "FR", "CA", "AU", "IN", "RU", "NL", "TR", "MY", "TH", "VN", "PH", "ID", "AR", "BR",
    )

    private fun countryCode(name: String): String? {
        val lower = name.lowercase()
        keywords.firstOrNull { (_, words) -> words.any { lower.contains(it.lowercase()) } }?.let { return it.first }
        val tokens = name.split(Regex("[^A-Za-z]+"))
        return tokens.firstOrNull { it in codes }?.let { if (it == "UK") "GB" else it }
    }
}
