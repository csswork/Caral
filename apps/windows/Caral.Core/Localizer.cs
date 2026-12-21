using System.Globalization;
using System.Text.Json;

namespace Caral.Core;

/// <summary>
/// 多语言，与 macOS 版 L10n.swift、安卓版 L10n.kt 同一套规则和语言包：
/// <list type="bullet">
/// <item>语言包：程序目录 i18n\*.json（构建时从 macOS 版复制，各端共用）</item>
/// <item>Windows 改写：i18n-windows\*.json 覆盖少数平台相关的文案（钥匙串 → 凭据管理器、菜单栏 → 任务栏）</item>
/// <item>扩展：%APPDATA%\Caral\i18n\&lt;代码&gt;.json 放进去即出现在语言列表</item>
/// </list>
/// 缺失的键依次回退到 English、简体中文，最后显示键名；数量参数为 1 时优先 <c>&lt;键&gt;#one</c>。
/// </summary>
public sealed class Localizer
{
    public const string System = "system";

    public sealed record Language(string Code, string Name);

    public static Localizer Shared { get; private set; } = new();

    private readonly Dictionary<string, Dictionary<string, string>> _tables = new();
    private Dictionary<string, string> _table = new();
    private string _preference = System;

    public IReadOnlyList<Language> Languages { get; private set; } = [];

    /// <summary>当前生效的语言代码。</summary>
    public string Code { get; private set; } = "zh-Hans";

    /// <summary>用户偏好变化或语言包重新加载后触发，界面据此重新加载文字。</summary>
    public event Action? Changed;

    /// <summary>读取语言包并设为全局实例。目录按顺序加载，后面的覆盖前面的同名键。</summary>
    public static Localizer Load(IEnumerable<string> dirs, string preference, CultureInfo? ui = null)
    {
        var l = new Localizer();
        foreach (var dir in dirs)
        {
            if (!Directory.Exists(dir)) continue;
            foreach (var file in Directory.EnumerateFiles(dir, "*.json"))
            {
                Dictionary<string, string>? map;
                try
                {
                    map = JsonSerializer.Deserialize(File.ReadAllText(file), CoreJson.Default.DictionaryStringString);
                }
                catch (Exception)
                {
                    continue; // 用户放进来的语言包格式有误时跳过，不影响启动
                }
                if (map is null) continue;
                var code = Path.GetFileNameWithoutExtension(file);
                if (!l._tables.TryGetValue(code, out var t)) l._tables[code] = t = new();
                foreach (var (k, v) in map) t[k] = v;
            }
        }
        var order = new Dictionary<string, int> { ["zh-Hans"] = 0, ["en"] = 1 };
        l.Languages = l._tables
            .Select(kv => new Language(kv.Key, kv.Value.GetValueOrDefault("_meta.name") ?? kv.Key))
            .OrderBy(x => order.GetValueOrDefault(x.Code, 9))
            .ThenBy(x => x.Name, StringComparer.CurrentCulture)
            .ToList();
        l._preference = preference;
        l.Apply(ui ?? CultureInfo.CurrentUICulture);
        Shared = l;
        return l;
    }

    /// <summary>用户选择："system" 或语言代码。</summary>
    public string Preference
    {
        get => _preference;
        set
        {
            _preference = value;
            Apply(CultureInfo.CurrentUICulture);
            Changed?.Invoke();
        }
    }

    private string Resolve(CultureInfo ui)
    {
        if (_preference != System && _tables.ContainsKey(_preference)) return _preference;
        // zh-CN、zh-SG、zh-Hans → 简体中文；其余按完整标签、再按语言前缀匹配
        for (var c = ui; !string.IsNullOrEmpty(c.Name); c = c.Parent)
        {
            if (c.TwoLetterISOLanguageName == "zh" && _tables.ContainsKey("zh-Hans")) return "zh-Hans";
            if (_tables.ContainsKey(c.Name)) return c.Name;
            var prefix = _tables.Keys.FirstOrDefault(k => k.StartsWith(c.TwoLetterISOLanguageName, StringComparison.OrdinalIgnoreCase));
            if (prefix is not null) return prefix;
        }
        return "en";
    }

    private void Apply(CultureInfo ui)
    {
        Code = Resolve(ui);
        _table = _tables.GetValueOrDefault(Code) ?? new();
    }

    /// <summary>查找顺序：当前语言、English、简体中文。</summary>
    private IEnumerable<Dictionary<string, string>> Tables()
    {
        yield return _table;
        if (_tables.GetValueOrDefault("en") is { } en) yield return en;
        if (_tables.GetValueOrDefault("zh-Hans") is { } zh) yield return zh;
    }

    private string? Lookup(string key) =>
        _table.GetValueOrDefault(key)
        ?? _tables.GetValueOrDefault("en")?.GetValueOrDefault(key)
        ?? _tables.GetValueOrDefault("zh-Hans")?.GetValueOrDefault(key);

    public string Text(string key, params object?[] args)
    {
        // 单数形式只在提供这条文案的同一张表里找：中文没有 #one，不能因此用上英文的「1 node」
        var table = Tables().FirstOrDefault(t => t.ContainsKey(key));
        var one = args.Length > 0 && $"{args[0]}" == "1" ? table?.GetValueOrDefault($"{key}#one") : null;
        var s = one ?? table?.GetValueOrDefault(key) ?? Lookup(key) ?? key;
        for (var i = 0; i < args.Length; i++) s = s.Replace($"{{{i}}}", $"{args[i]}");
        return s;
    }

    public bool Has(string key) => Lookup(key) is not null;
}

/// <summary>取当前语言的文案：<c>L.T("nav.home")</c>、<c>L.T("subs.nodes", 161)</c>。</summary>
public static class L
{
    public static string T(string key, params object?[] args) => Localizer.Shared.Text(key, args);
}
