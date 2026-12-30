using System.Collections.ObjectModel;
using System.Text.Json;
using System.Text.Json.Serialization;
using Caral.Ffi;

namespace Caral.Core;

public enum Tab { Home, Nodes, Subscriptions, Rules, Connections, Share, Settings }

public enum AppearancePref { System, Light, Dark }

/// <summary>首页「网站测试」里的一个网站（默认列表与 macOS 版相同）。</summary>
public sealed record TestSite(string Name, string Url)
{
    public static readonly IReadOnlyList<TestSite> Defaults =
    [
        new("Apple", "https://www.apple.com"),
        new("GitHub", "https://github.com"),
        new("Google", "https://www.google.com"),
        new("YouTube", "https://www.youtube.com"),
        new("Bilibili", "https://www.bilibili.com"),
        new("百度", "https://www.baidu.com"),
    ];
}

public sealed record TrafficSample(double Up, double Down, DateTimeOffset Time);

/// <summary>延迟的好坏，界面据此着色。</summary>
public enum Quality { None, Good, Fair, Poor }

public static class QualityOf
{
    public static Quality Delay(uint? ms) => ms switch
    {
        null => Quality.None,
        0 => Quality.Poor,
        < 200 => Quality.Good,
        < 500 => Quality.Fair,
        _ => Quality.Poor,
    };
}

// ---------- 界面直接绑定的行：显示用的文字都在这里算好，XAML 只绑定字符串和布尔值 ----------

public sealed record NodeRow(string Name, string Display, string Flag, string Kind, uint? DelayMs, string DelayText, Quality Quality, bool Selected, bool Testing);

public sealed record GroupRow(string Name, string Now, int Count, bool Selected);

/// <summary>订阅的使用状态：未使用、单独使用、一起使用时的主订阅（提供规则和分组）、并入主订阅的（只提供节点）。</summary>
public enum ProfileRole { Unused, Only, Main, Merged }

public sealed record ProfileRow(ProfileInfo Info, ProfileRole Role, bool Updating, string Detail, string Usage, double UsageFraction)
{
    public bool InUse => Role != ProfileRole.Unused;
    public string Id => Info.Id;
    public string Name => Info.Name;
}

public sealed record SiteRow(TestSite Site, string Result, Quality Quality, bool Testing)
{
    public string Name => Site.Name;
    public string Url => Site.Url;
}

public sealed record RuleRow(int Index, string Kind, string Payload, string Proxy, bool Custom);

// 用只读属性的普通类而不是 record：XAML 编译器会为 record 的 init 属性生成赋值代码，编译不过
public sealed class ConnRow(ConnectionInfo info, string title, string route, string traffic, string time, ConnectionState state) : IEquatable<ConnRow>
{
    public ConnectionInfo Info { get; } = info;
    public string Title { get; } = title;
    public string Route { get; } = route;
    public string Traffic { get; } = traffic;
    public string Time { get; } = time;
    public ConnectionState State { get; } = state;
    public string Id => Info.Id;

    // 只比较显示的内容：ConnectionInfo 里有数组，按引用比较的话每次刷新都会判为变化
    public bool Equals(ConnRow? o) =>
        o is not null && Id == o.Id && Title == o.Title && Route == o.Route && Traffic == o.Traffic && Time == o.Time && State == o.State;

    public override bool Equals(object? obj) => Equals(obj as ConnRow);

    public override int GetHashCode() => HashCode.Combine(Id, Title, Route, Traffic, Time, State);
}

/// <summary>设备列表的一行。CanSync：显示「立即同步」（已配对且开着同步配置）。</summary>
public sealed record LanDeviceRow(LanDeviceInfo Info, string Detail, bool Busy, bool Failed, bool CanSync)
{
    public string Id => Info.Id;
    public string Name => Info.Name;
}

/// <summary>界面偏好（不属于核心设置的部分），存在数据目录的 ui.json。</summary>
public sealed record WindowPlacement(int X, int Y, int Width, int Height, bool Maximized);

public sealed class Prefs
{
    public string Language { get; set; } = Localizer.System;
    public AppearancePref Appearance { get; set; } = AppearancePref.System;
    public List<TestSite>? Sites { get; set; }
    /// <summary>关闭主窗口时缩到通知区域而不是退出。</summary>
    public bool CloseToTray { get; set; } = true;

    /// <summary>主窗口上次的位置和大小（物理像素）。</summary>
    public WindowPlacement? Window { get; set; }

    [JsonIgnore] public string? Path { get; private set; }

    public static Prefs Load(string path)
    {
        Prefs p;
        try
        {
            p = JsonSerializer.Deserialize(File.ReadAllText(path), CoreJson.Default.Prefs) ?? new();
        }
        catch (Exception)
        {
            p = new(); // 文件不存在或损坏：用默认值
        }
        p.Path = path;
        return p;
    }

    public void Save()
    {
        if (Path is null) return;
        try
        {
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(Path)!);
            var tmp = Path + ".tmp";
            File.WriteAllText(tmp, JsonSerializer.Serialize(this, CoreJson.Default.Prefs));
            File.Move(tmp, Path, overwrite: true);
        }
        catch (IOException)
        {
            // 偏好写不进去不影响使用，下次修改时再试
        }
    }
}

public static class CollectionSync
{
    /// <summary>
    /// 原地更新列表：按键对齐，只替换变化的项、插入新项、删除消失的项。
    /// 每秒刷新的连接记录用它更新，列表不会跳回顶部、选中项也不会丢。
    /// </summary>
    public static void Sync<T, TKey>(ObservableCollection<T> target, IReadOnlyList<T> source, Func<T, TKey> key)
        where TKey : notnull
    {
        var wanted = new HashSet<TKey>(source.Select(key));
        for (var i = target.Count - 1; i >= 0; i--)
            if (!wanted.Contains(key(target[i])))
                target.RemoveAt(i);
        for (var i = 0; i < source.Count; i++)
        {
            var k = key(source[i]);
            if (i < target.Count && EqualityComparer<TKey>.Default.Equals(key(target[i]), k))
            {
                if (!EqualityComparer<T>.Default.Equals(target[i], source[i])) target[i] = source[i];
                continue;
            }
            var at = -1;
            for (var j = i + 1; j < target.Count; j++)
                if (EqualityComparer<TKey>.Default.Equals(key(target[j]), k)) { at = j; break; }
            if (at >= 0)
            {
                target.Move(at, i);
                if (!EqualityComparer<T>.Default.Equals(target[i], source[i])) target[i] = source[i];
            }
            else
            {
                target.Insert(i, source[i]);
            }
        }
        while (target.Count > source.Count) target.RemoveAt(target.Count - 1);
    }
}
