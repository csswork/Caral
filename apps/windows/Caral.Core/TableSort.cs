using System.Globalization;

namespace Caral.Core;

/// <summary>
/// 表格的排序状态：按哪一列、升序还是降序（与 macOS 版 Components.swift 的 TableSort 相同）。
/// 点一列按该列排序，再点一次反转方向；首次点到某列时文字默认升序，数量、时间默认降序。
/// </summary>
public sealed class TableSort<TKey>(TKey key, bool ascending) where TKey : notnull
{
    public TKey Key { get; private set; } = key;
    public bool Ascending { get; private set; } = ascending;

    /// <summary>点击表头：同一列反转方向，换列时用该列的默认方向。</summary>
    public void Toggle(TKey key, bool defaultAscending)
    {
        if (EqualityComparer<TKey>.Default.Equals(Key, key))
        {
            Ascending = !Ascending;
        }
        else
        {
            Key = key;
            Ascending = defaultAscending;
        }
    }

    /// <summary>按当前方向比较两个值；相等时返回 null，交给下一个条件或原始顺序决定。</summary>
    public bool? Order<T>(T a, T b) where T : IComparable<T>
    {
        var c = a.CompareTo(b);
        return c == 0 ? null : Ascending ? c < 0 : c > 0;
    }

    /// <summary>字符串按「自然顺序」比较：忽略大小写，数字按数值（C2 排在 C10 前面）。</summary>
    public bool? Order(string a, string b)
    {
        var c = NaturalCompare(a, b);
        return c == 0 ? null : Ascending ? c < 0 : c > 0;
    }

    public static int NaturalCompare(string a, string b) =>
        CultureInfo.CurrentCulture.CompareInfo.Compare(a, b, CompareOptions.IgnoreCase | CompareOptions.NumericOrdering);
}

public static class TableSortExtensions
{
    /// <summary>稳定排序：比较结果为 null（相等）时保持原有顺序。</summary>
    public static List<T> StableSorted<T>(this IEnumerable<T> items, Func<T, T, bool?> before)
    {
        var list = items.Select((item, index) => (item, index)).ToList();
        list.Sort((x, y) =>
        {
            if (before(x.item, y.item) is { } xFirst) return xFirst ? -1 : 1;
            return x.index.CompareTo(y.index);
        });
        return list.ConvertAll(p => p.item);
    }
}
