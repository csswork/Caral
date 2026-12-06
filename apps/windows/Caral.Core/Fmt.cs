using System.Globalization;
using System.Text;
using System.Text.RegularExpressions;

namespace Caral.Core;

/// <summary>数值格式，与 macOS / 安卓版 Fmt 相同。</summary>
public static class Fmt
{
    private static readonly CultureInfo Inv = CultureInfo.InvariantCulture;

    public static (string Value, string Unit) SpeedParts(ulong b)
    {
        double v = b;
        if (v >= 1_048_576) return ((v / 1_048_576).ToString("0.0", Inv), "MB/s");
        if (v >= 1024) return ((v / 1024).ToString("0", Inv), "KB/s");
        return (b.ToString(Inv), "B/s");
    }

    public static string Speed(ulong b)
    {
        var (v, u) = SpeedParts(b);
        return $"{v} {u}";
    }

    public static (string Value, string Unit) BytesParts(ulong b)
    {
        double v = b;
        if (v >= 1_099_511_627_776) return ((v / 1_099_511_627_776).ToString("0.00", Inv), "TB");
        if (v >= 1_073_741_824) return ((v / 1_073_741_824).ToString("0.0", Inv), "GB");
        if (v >= 1_048_576) return ((v / 1_048_576).ToString("0.0", Inv), "MB");
        return ((v / 1024).ToString("0", Inv), "KB");
    }

    public static string Bytes(ulong b)
    {
        var (v, u) = BytesParts(b);
        return $"{v} {u}";
    }

    public static string Uptime(ulong s)
    {
        var h = s / 3600;
        var m = s % 3600 / 60;
        if (h > 0) return L.T("time.hours_minutes", h, m);
        if (m > 0) return L.T("time.minutes", m);
        return L.T("time.under_minute");
    }

    public static string ShortDuration(long secs) => secs switch
    {
        < 60 => $"{secs}s",
        < 3600 => $"{secs / 60}m {secs % 60}s",
        _ => $"{secs / 3600}h {secs % 3600 / 60}m",
    };

    public static long Now() => DateTimeOffset.UtcNow.ToUnixTimeSeconds();

    public static string Relative(long unix)
    {
        var d = Now() - unix;
        if (d < 60) return L.T("time.just_now");
        if (d < 3600) return L.T("time.minutes_ago", d / 60);
        if (d < 86400) return L.T("time.hours_ago", d / 3600);
        return L.T("time.days_ago", d / 86400);
    }

    public static string Date(long unix)
    {
        CultureInfo culture;
        try { culture = CultureInfo.GetCultureInfo(Localizer.Shared.Code); }
        catch (CultureNotFoundException) { culture = CultureInfo.CurrentCulture; }
        return DateTimeOffset.FromUnixTimeSeconds(unix).ToLocalTime().ToString("d", culture);
    }

    public static int DaysLeft(long unix) => (int)((unix - Now()) / 86400);

    public static string Delay(uint? ms) => ms switch
    {
        null => "—",
        0 => L.T("nodes.timeout"),
        _ => $"{ms} ms",
    };

    public static string NodeKind(string k) => k switch
    {
        "Selector" or "URLTest" or "Fallback" or "LoadBalance" or "select" or "url-test" or "fallback" or "load-balance" => L.T("kind.group"),
        "Direct" or "DIRECT" => L.T("kind.direct"),
        "Reject" or "RejectDrop" or "REJECT" => L.T("kind.reject"),
        "Shadowsocks" or "ss" => "Shadowsocks",
        "ShadowsocksR" or "ssr" => "SSR",
        "Vless" => "VLESS",
        "Vmess" => "VMess",
        _ => k,
    };
}

/// <summary>从节点名推断国旗，与 macOS 版 Flags.swift、安卓版相同的规则与关键词表。</summary>
public static partial class NodeFlag
{
    private static bool IsRegional(int cp) => cp is >= 0x1F1E6 and <= 0x1F1FF;

    private static int[] CodePoints(string s)
    {
        var list = new List<int>(s.Length);
        for (var i = 0; i < s.Length; i++)
        {
            var cp = char.ConvertToUtf32(s, i);
            if (char.IsHighSurrogate(s[i])) i++;
            list.Add(cp);
        }
        return list.ToArray();
    }

    public static string? Flag(string name) => LeadingFlag(name) ?? (CountryCode(name) is { } c ? Emoji(c) : null);

    public static string? FlagForCountry(string code) =>
        code.Length == 2 && code.All(char.IsAsciiLetter) ? Emoji(code) : null;

    /// <summary>去掉名称里的旗帜 emoji（旗帜已单独显示）。</summary>
    public static string DisplayName(string name)
    {
        var cps = CodePoints(name);
        var sb = new StringBuilder();
        for (var i = 0; i < cps.Length; i++)
        {
            if (IsRegional(cps[i]) && i + 1 < cps.Length && IsRegional(cps[i + 1]))
            {
                i++;
                continue;
            }
            sb.Append(char.ConvertFromUtf32(cps[i]));
        }
        var r = sb.ToString().Trim();
        return r.Length == 0 ? name : r;
    }

    private static string? LeadingFlag(string name)
    {
        var cps = CodePoints(name);
        for (var i = 0; i + 1 < cps.Length; i++)
            if (IsRegional(cps[i]) && IsRegional(cps[i + 1]))
                return char.ConvertFromUtf32(cps[i]) + char.ConvertFromUtf32(cps[i + 1]);
        return null;
    }

    private static string Emoji(string code) =>
        string.Concat(code.ToUpperInvariant().Select(c => char.ConvertFromUtf32(0x1F1E6 + (c - 'A'))));

    private static readonly (string Code, string[] Words)[] Keywords =
    [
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
    ];

    private static readonly HashSet<string> Codes =
    [
        "HK", "MO", "TW", "JP", "KR", "SG", "US", "UK", "GB", "DE", "FR", "CA", "AU", "IN", "RU", "NL", "TR", "MY", "TH", "VN", "PH", "ID", "AR", "BR",
    ];

    [GeneratedRegex("[^A-Za-z]+")]
    private static partial Regex NonLetters();

    private static string? CountryCode(string name)
    {
        foreach (var (code, words) in Keywords)
            if (words.Any(w => name.Contains(w, StringComparison.OrdinalIgnoreCase)))
                return code;
        var token = NonLetters().Split(name).FirstOrDefault(Codes.Contains);
        return token is null ? null : token == "UK" ? "GB" : token;
    }
}
