using System.Collections.ObjectModel;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Caral.Pages;

public sealed partial class ConnectionsPage : CaralPage
{
    /// <summary>界面一次最多显示的条数；更多的请用搜索缩小范围。</summary>
    private const int Limit = 500;

    /// <summary>原地更新的列表：每秒刷新时不会跳回顶部。</summary>
    public ObservableCollection<ConnRow> Rows { get; } = [];

    private static readonly SolidColorBrush Active = new(ColorHelper.FromArgb(255, 0x2E, 0x9E, 0x5B));
    private static readonly SolidColorBrush Closed = new(ColorHelper.FromArgb(255, 0x8A, 0x8A, 0x8A));
    private static readonly SolidColorBrush Failed = new(ColorHelper.FromArgb(255, 0xD1, 0x34, 0x38));

    public static Brush StateBrush(ConnectionState s) => s switch
    {
        ConnectionState.Active => Active,
        ConnectionState.Failed => Failed,
        _ => Closed,
    };

    public ConnectionsPage()
    {
        InitializeComponent();
        Filter.SelectedIndex = 0;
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
        Subtitle.Text = Model.Connected
            ? L.T("conns.subtitle", active, all.Count - active - failed, failed)
            : L.T("conns.subtitle_idle");

        IEnumerable<ConnRow> rows = all;
        rows = Filter.SelectedIndex switch
        {
            1 => rows.Where(c => c.State == ConnectionState.Active),
            2 => rows.Where(c => c.State == ConnectionState.Closed),
            3 => rows.Where(c => c.State == ConnectionState.Failed),
            _ => rows,
        };
        var q = Search.Text.Trim();
        if (q.Length > 0)
            rows = rows.Where(c => c.Title.Contains(q, StringComparison.OrdinalIgnoreCase)
                || c.Route.Contains(q, StringComparison.OrdinalIgnoreCase)
                || c.Info.Process.Contains(q, StringComparison.OrdinalIgnoreCase));
        var list = rows.Take(Limit).ToList();
        CollectionSync.Sync(Rows, list, c => c.Id);

        Empty.Visibility = Ui.Show(list.Count == 0);
        Empty.Text = all.Count == 0 ? L.T(Model.Connected ? "conns.waiting" : "conns.empty") : L.T("conns.no_match");
    }

    private void Filter_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (IsLoaded) Refresh();
    }

    private void Search_TextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => Refresh();
    private void CloseAll_Click(object sender, RoutedEventArgs e) => _ = Model.CloseAllConnections();
    private void Clear_Click(object sender, RoutedEventArgs e) => _ = Model.ClearConnectionHistory();

    private static string? TagOf(object sender) => (sender as FrameworkElement)?.Tag as string;

    private void Close_Click(object sender, RoutedEventArgs e)
    {
        if (TagOf(sender) is { } id) _ = Model.CloseConnection(id);
    }

    private void CopyHost_Click(object sender, RoutedEventArgs e)
    {
        if (TagOf(sender) is { } host) Ui.Copy(host);
    }

    private void AddProxyRule_Click(object sender, RoutedEventArgs e) => AddRule(sender, new RuleTarget.Proxy());
    private void AddDirectRule_Click(object sender, RoutedEventArgs e) => AddRule(sender, new RuleTarget.Direct());
    private void AddRejectRule_Click(object sender, RoutedEventArgs e) => AddRule(sender, new RuleTarget.Reject());

    private void AddRule(object sender, RuleTarget target)
    {
        if (TagOf(sender) is { Length: > 0 } host) _ = Model.AddRule(host, target);
    }
}
