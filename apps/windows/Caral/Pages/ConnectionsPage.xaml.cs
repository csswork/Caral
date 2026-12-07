using System.Collections.ObjectModel;
using Caral.Controls;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Caral.Pages;

public sealed partial class ConnectionsPage : CaralPage
{
    /// <summary>界面一次最多显示的条数；更多的请用搜索缩小范围。</summary>
    private const int Limit = 500;

    /// <summary>原地更新的列表：每秒刷新时不会跳回顶部。</summary>
    public ObservableCollection<ConnRow> Rows { get; } = [];

    private readonly Brush _clear = new SolidColorBrush(Colors.Transparent);

    public ConnectionsPage()
    {
        InitializeComponent();
        List.ElementPrepared += (_, a) =>
        {
            if (a.Element is Panel p) p.Background = _clear; // 回收的行不要带着悬停底色
        };
    }

    protected override void OnShown() => _ = Model.RefreshConnections();

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.ConnectionRows) or nameof(AppModel.Status)) Refresh();
    }

    protected override void Refresh()
    {
        var all = Model.ConnectionRows;
        var active = all.Count(c => c.State == ConnectionState.Active);
        var failed = all.Count(c => c.State == ConnectionState.Failed);
        Subtitle.Text = all.Count == 0 && !Model.Connected
            ? L.T("conns.subtitle_idle")
            : L.T("conns.subtitle", active, all.Count - active - failed, failed);
        CloseAllButton.IsEnabled = active > 0;
        ClearButton.IsEnabled = all.Count > active;

        ConnectionState? state = FilterSeg.SelectedIndex switch
        {
            1 => ConnectionState.Active,
            2 => ConnectionState.Closed,
            3 => ConnectionState.Failed,
            _ => null,
        };
        var q = Search.Text.Trim();
        // 记录本身按时间从新到旧；再按表头选择的列稳定排序（默认按时间从新到旧，与 macOS 版相同）
        var filtered = all
            .Where(c => state is null || c.State == state)
            .Where(c => q.Length == 0 || Matches(c.Info, q))
            .OrderByDescending(c => c.Info.Start);
        var s = _sort;
        var matched = filtered.StableSorted((a, b) => s.Key switch
        {
            "host" => s.Order(a.Info.Host, b.Info.Host) ?? s.Order(a.Info.Port, b.Info.Port),
            "route" => s.Order(a.Info.Rule, b.Info.Rule) ?? s.Order(a.Info.RulePayload, b.Info.RulePayload)
                ?? s.Order(a.Info.Chain.LastOrDefault() ?? "", b.Info.Chain.LastOrDefault() ?? ""),
            "traffic" => s.Order(a.Info.Download + a.Info.Upload, b.Info.Download + b.Info.Upload),
            _ => s.Order(a.Info.Start, b.Info.Start),
        });
        UpdateSortHeaders();
        CollectionSync.Sync(Rows, matched.Take(Limit).ToList(), c => c.Id);
        More.Visibility = Ui.Show(matched.Count > Limit);
        More.Text = matched.Count > Limit ? L.T("conns.more", matched.Count - Limit) : "";

        var empty = matched.Count == 0;
        Empty.Visibility = Ui.Show(empty);
        ListScroll.Visibility = Ui.Show(!empty);
        EmptyIcon.Icon = all.Count == 0 ? "activity" : "search";
        EmptyText.Text = all.Count == 0 ? L.T(Model.Connected ? "conns.waiting" : "conns.empty") : L.T("conns.no_match");
    }

    private static bool Matches(ConnectionInfo c, string q) =>
        new[] { c.Host, c.Process, c.Rule, c.RulePayload, string.Join(" ", c.Chain), c.Error ?? "" }
            .Any(s => s.Contains(q, StringComparison.OrdinalIgnoreCase));

    // ---------- 行模板里 x:Bind 调用的函数 ----------

    /// <summary>状态点：活动紫色、已结束灰色、失败红色。</summary>
    public static Brush StateBrush(ConnectionState s) => Ui.Brush(s switch
    {
        ConnectionState.Active => "CaralAccent",
        ConnectionState.Failed => "CaralRed",
        _ => "CaralStrokeStrong",
    });

    public static Visibility ShowIfActive(ConnectionState s) => Ui.Show(s == ConnectionState.Active);

    public static string HostText(string host) => host.Length > 0 ? host : "—";

    public static string PortText(string port) => port.Length > 0 ? $":{port}" : "";

    /// <summary>「测试并判断」的目标：主机加端口。</summary>
    public static string ProbeTarget(ConnectionInfo c) => c.Port.Length > 0 ? $"{c.Host}:{c.Port}" : c.Host;

    /// <summary>第二行：失败时为原因，否则为「进程 · 协议」。</summary>
    public static string SubText(ConnectionInfo c) =>
        c.Error is { Length: > 0 } e ? e : string.Join(" · ", new[] { c.Process, c.Network.ToUpperInvariant() }.Where(s => s.Length > 0));

    public static Brush SubBrush(ConnectionInfo c) => Ui.Brush(c.Error is { Length: > 0 } ? "CaralRed" : "CaralText3");

    /// <summary>MATCH（兜底）用蜜桃色标出，其余为普通角标。</summary>
    public static Brush RuleBrush(string rule) => Ui.Brush(rule == "MATCH" ? "CaralAmber" : "CaralText2");

    public static Brush RuleBackground(string rule) => Ui.Brush(rule == "MATCH" ? "CaralAmberSoft" : "CaralInset");

    public static Visibility RuleVisibility(string rule) => Ui.Show(rule.Length > 0);

    public static string? RuleTip(string rule) => rule == "MATCH" ? L.T("conns.match_hint") : null;

    public static string PayloadText(ConnectionInfo c) => c.RulePayload.Length > 0 ? c.RulePayload : c.Rule.Length == 0 ? "—" : "";

    // 线路：内核给出的顺序是「策略分组 → … → 最终节点」，只显示首尾（悬停看完整路径），节点加粗

    public static string ChainHead(string[] chain) => chain.Length >= 2 ? chain[0] : "";

    public static string ChainSeparator(string[] chain) => chain.Length >= 2 ? " › " : "";

    public static string ChainTail(string[] chain) => chain.Length > 0 ? chain[^1] : "—";

    public static Brush ChainTailBrush(string[] chain) => Ui.Brush(chain.Length > 0 ? "CaralText" : "CaralText3");

    public static string? ChainTip(string[] chain) => chain.Length > 0 ? string.Join(" → ", chain) : null;

    public static string SpeedText(ConnectionInfo c) =>
        c.State == ConnectionState.Active && c.DownSpeed > 0 ? $"{Fmt.Speed(c.DownSpeed)}  " : "";

    public static string DownText(ulong bytes) => $"↓ {Fmt.Bytes(bytes)}";

    public static string UpText(ulong bytes) => $"↑ {Fmt.Bytes(bytes)}";

    // ---------- 操作 ----------

    private void FilterSeg_SelectionChanged(object? sender, int index) => Refresh();

    // 表格排序：在本次运行内记住（离开页面再回来保持）
    private static readonly TableSort<string> _sort = new("time", ascending: false);

    private void Sort_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not SortHeaderCell { Tag: string key } cell) return;
        _sort.Toggle(key, cell.DefaultAscending);
        Refresh();
    }

    private void UpdateSortHeaders()
    {
        foreach (var cell in new[] { SortHost, SortRoute, SortTraffic, SortTime })
        {
            cell.IsActive = (string)cell.Tag == _sort.Key;
            cell.Ascending = _sort.Ascending;
        }
    }

    private void Search_TextChanged(object sender, TextChangedEventArgs e) => Refresh();

    private void CloseAll_Click(object sender, RoutedEventArgs e) => _ = Model.CloseAllConnections();

    private void Clear_Click(object sender, RoutedEventArgs e) => _ = Model.ClearConnectionHistory();

    private static string? TagOf(object sender) => (sender as FrameworkElement)?.Tag as string;

    private void Close_Click(object sender, RoutedEventArgs e)
    {
        if (TagOf(sender) is { } id) _ = Model.CloseConnection(id);
    }

    private void CopyHost_Click(object sender, RoutedEventArgs e)
    {
        if (TagOf(sender) is { Length: > 0 } host) Ui.Copy(host);
    }

    /// <summary>只看这个域名：填入搜索框。</summary>
    private void FilterHost_Click(object sender, RoutedEventArgs e)
    {
        if (TagOf(sender) is { Length: > 0 } host) Search.Text = host;
    }

    /// <summary>测试并判断：跳到规则页，填入目标并立即测试。</summary>
    private void TestHost_Click(object sender, RoutedEventArgs e)
    {
        if (TagOf(sender) is not { Length: > 0 } target) return;
        RulesPage.PendingProbe = target;
        Go(Tab.Rules);
    }

    private void AddProxyRule_Click(object sender, RoutedEventArgs e) => AddRule(sender, new RuleTarget.Proxy());
    private void AddDirectRule_Click(object sender, RoutedEventArgs e) => AddRule(sender, new RuleTarget.Direct());
    private void AddRejectRule_Click(object sender, RoutedEventArgs e) => AddRule(sender, new RuleTarget.Reject());

    private void AddRule(object sender, RuleTarget target)
    {
        if (TagOf(sender) is { Length: > 0 } host) _ = Model.AddRule(host, target);
    }

    // ---------- 行的悬停底色 ----------

    private void Row_PointerEntered(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Panel p) p.Background = Ui.Brush("CaralHover");
    }

    private void Row_PointerExited(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Panel p) p.Background = _clear;
    }
}
