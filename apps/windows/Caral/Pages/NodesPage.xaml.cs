using Caral.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Caral.Pages;

public sealed partial class NodesPage : CaralPage
{
    private bool _syncing;

    public NodesPage()
    {
        InitializeComponent();
        Sort.SelectedIndex = 0;
    }

    /// <summary>当前选中的节点加一圈强调色边框。</summary>
    public static Thickness Border(bool selected) => new(selected ? 2 : 0);

    protected override void OnShown() => _ = Model.RefreshGroups();

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.NodeRows) or nameof(AppModel.GroupRows) or nameof(AppModel.Testing)
            or nameof(AppModel.Status) or nameof(AppModel.Groups))
            Refresh();
    }

    protected override void Refresh()
    {
        var groups = Model.GroupRows;
        _syncing = true;
        GroupList.ItemsSource = groups;
        GroupList.SelectedIndex = groups.ToList().FindIndex(g => g.Selected);
        _syncing = false;

        IEnumerable<NodeRow> rows = Model.NodeRows;
        var q = Search.Text.Trim();
        if (q.Length > 0) rows = rows.Where(r => r.Name.Contains(q, StringComparison.OrdinalIgnoreCase));
        // 按延迟排序：超时与未测速排在最后
        if (Sort.SelectedIndex == 1)
            rows = rows.OrderBy(r => r.DelayMs is null or 0 ? uint.MaxValue - (r.DelayMs is null ? 0u : 1u) : r.DelayMs.Value);
        var list = rows.ToList();
        NodeGrid.ItemsSource = list;

        var total = Model.CurrentGroup?.Nodes.Length ?? 0;
        Subtitle.Text = L.T("nodes.subtitle", total);
        Empty.Visibility = Ui.Show(list.Count == 0);
        Empty.Text = groups.Count == 0 ? L.T("nodes.no_group") : L.T("nodes.no_match");
        TestAllButton.IsEnabled = !Model.Testing && Model.CurrentGroup is not null;
        TestingRing.IsActive = Model.Testing;
        TestingRing.Visibility = Ui.Show(Model.Testing);
        TestAllText.Text = L.T(Model.Testing ? "nodes.testing" : "nodes.test_all");
    }

    private void Group_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_syncing && GroupList.SelectedItem is GroupRow g) Model.SelectedGroup = g.Name;
    }

    private void Node_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is NodeRow n && Model.CurrentGroup is { } g && !n.Selected) _ = Model.Select(g.Name, n.Name);
    }

    private void TestNode_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string name }) _ = Model.TestNode(name);
    }

    private void TestAll_Click(object sender, RoutedEventArgs e) => _ = Model.TestCurrentGroup();
    private void Search_TextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => Refresh();

    private void Sort_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (IsLoaded) Refresh();
    }
}
