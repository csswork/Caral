using System.Globalization;
using Caral.Core;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;

namespace Caral.Pages;

public sealed partial class NodesPage : CaralPage
{
    /// <summary>布局（列表 / 网格）与网格卡片大小：本次运行内记住（Prefs 里还没有对应字段）。</summary>
    private static bool s_grid;
    private static double s_gridSize = 220;

    /// <summary>窄窗口：列表里收起协议列；更窄时网格模式不显示卡片大小滑块。</summary>
    private const double NarrowWidth = 560;
    private const double SliderMinWidth = 640;

    private bool _ready;
    private bool _narrow;
    private IReadOnlyList<GroupRow>? _chips;
    private IReadOnlyList<RegionRow>? _listRegions;
    private List<NodeRow>? _shown;
    private (bool Grid, bool Narrow, bool CompactCard, bool Testing) _shownState;

    public NodesPage()
    {
        InitializeComponent();
        LayoutSeg.SelectedIndex = s_grid ? 1 : 0;
        SizeSlider.Value = s_gridSize;
        GridLayout.MinItemWidth = s_gridSize;
        PaneSeg.SelectedIndex = s_smart ? 1 : 0;
        PaneSeg.SelectionChanged += (s, i) =>
        {
            s_smart = i == 1;
            Refresh();
        };
        SortSeg.SelectionChanged += (s, i) => Refresh();
        ModeSeg.SelectionChanged += Mode_SelectionChanged;
        LayoutSeg.SelectionChanged += (s, i) =>
        {
            s_grid = i == 1;
            UpdateSizeBox();
            Refresh();
        };
        // 分组胶囊超出宽度时，鼠标滚轮横向滚动
        foreach (var s in new[] { ChipScroller, RegionScroller, RangeScroller, ParallelScroller })
            s.AddHandler(PointerWheelChangedEvent, new PointerEventHandler(Chips_PointerWheelChanged), true);
        _ready = true;
    }

    protected override void OnShown() => _ = Model.RefreshGroups();

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.NodeRows) or nameof(AppModel.GroupRows) or nameof(AppModel.Testing)
            or nameof(AppModel.Status) or nameof(AppModel.Groups)
            or nameof(AppModel.Smart) or nameof(AppModel.SavingSmart) or nameof(AppModel.FindingFastest)
            or nameof(AppModel.SmartStatus) or nameof(AppModel.SpeedProgress) or nameof(AppModel.SpeedReports))
            Refresh();
    }

    protected override void Refresh()
    {
        var group = Model.CurrentGroup;

        // 页头
        Subtitle.Text = group is null
            ? ""
            : Model.Connected
                ? L.T("nodes.subtitle", group.Nodes.Length)
                : L.T("nodes.subtitle", group.Nodes.Length) + " · " + L.T("nodes.connect_to_test");
        TestAllButton.IsEnabled = !Model.Testing && group is not null;
        TestingRing.IsActive = Model.Testing;
        TestingRing.Visibility = Ui.Show(Model.Testing);
        TestAllIcon.Visibility = Ui.Show(!Model.Testing);
        TestAllText.Text = L.T(Model.Testing ? "nodes.testing" : "nodes.test_all");

        // 分组胶囊：只有一个分组时不显示
        var groups = Model.GroupRows;
        if (_chips is null || !_chips.SequenceEqual(groups))
        {
            _chips = groups;
            BuildChips(groups);
        }
        ChipScroller.Visibility = Ui.Show(groups.Count > 1);

        RefreshSmart();
        if (s_smart) return;

        // 国家 / 地区按钮：只有一个地区时不显示
        var regions = Model.ListRegionRows;
        if (_listRegions is null || !_listRegions.SequenceEqual(regions))
        {
            _listRegions = regions;
            BuildRegionChips(RegionPanel, regions, code => Model.ListRegion = code);
        }
        RegionScroller.Visibility = Ui.Show(regions.Count > 0);
        RefreshAutoRow();

        // 节点
        var rows = Visible();
        ColName.Text = L.T("nodes.col_name", rows.Count);
        ColKind.Visibility = Ui.Show(!_narrow);

        if (group is null)
        {
            ShowEmpty("globe", L.T("nodes.no_group"));
            ListCard.Visibility = Visibility.Collapsed;
            NodeGrid.Visibility = Visibility.Collapsed;
        }
        else if (s_grid)
        {
            ListCard.Visibility = Visibility.Collapsed;
            NodeGrid.Visibility = Ui.Show(rows.Count > 0);
            if (rows.Count == 0) ShowEmpty("search", L.T("nodes.no_match"));
            else EmptyCard.Visibility = Visibility.Collapsed;
        }
        else
        {
            EmptyCard.Visibility = Visibility.Collapsed;
            NodeGrid.Visibility = Visibility.Collapsed;
            ListCard.Visibility = Visibility.Visible;
            ListEmpty.Visibility = Ui.Show(rows.Count == 0);
            NodeList.Visibility = Ui.Show(rows.Count > 0);
        }

        // 状态每秒刷新一次：节点没变时不重建行，免得悬停与焦点闪动
        var state = (s_grid, _narrow, s_gridSize < 175, Model.Testing);
        if (_shown is not null && state == _shownState && rows.SequenceEqual(_shown)) return;
        _shown = rows;
        _shownState = state;
        var items = rows.Select(r => new NodeItem(r, Model.Testing, !_narrow, s_gridSize >= 175)).ToList();
        NodeList.ItemsSource = s_grid ? null : items;
        NodeGrid.ItemsSource = s_grid ? items : null;
    }

    /// <summary>搜索与排序后的节点。</summary>
    private List<NodeRow> Visible()
    {
        IEnumerable<NodeRow> rows = Model.NodeRows;
        var q = Search.Text.Trim();
        if (q.Length > 0) rows = rows.Where(r => r.Name.Contains(q, StringComparison.OrdinalIgnoreCase));
        // 按延迟排序：超时与未测速排在最后
        if (SortSeg.SelectedIndex == 1)
            rows = rows.OrderBy(r => r.DelayMs is null or 0 ? uint.MaxValue - (r.DelayMs is null ? 0u : 1u) : r.DelayMs.Value);
        return rows.ToList();
    }

    private void ShowEmpty(string icon, string text)
    {
        EmptyIcon.Icon = icon;
        EmptyText.Text = text;
        EmptyCard.Visibility = Visibility.Visible;
    }

    // ---------- 分组胶囊 ----------

    private void BuildChips(IReadOnlyList<GroupRow> groups)
    {
        ChipPanel.Children.Clear();
        foreach (var g in groups) ChipPanel.Children.Add(Chip(g));
    }

    /// <summary>分组胶囊：名称（含 emoji）+ 节点数；选中为反色块，未选中为白底细描边。</summary>
    private Button Chip(GroupRow g)
    {
        var b = Chip(g.Name, g.Count, g.Selected);
        b.Tag = g.Name;
        // 悬停显示该分组当前使用的节点（原分组列表里的第二行）
        if (!string.IsNullOrEmpty(g.Now)) ToolTipService.SetToolTip(b, g.Now);
        b.Click += Chip_Click;
        return b;
    }

    /// <summary>国家 / 地区按钮，样式与分组胶囊相同。</summary>
    private static void BuildRegionChips(StackPanel panel, IReadOnlyList<RegionRow> regions, Action<string> select)
    {
        panel.Children.Clear();
        foreach (var r in regions)
        {
            var b = Chip(r.Text, r.Count, r.Selected);
            b.Click += (_, _) => select(r.Code);
            panel.Children.Add(b);
        }
    }

    private static Button Chip(string text, int? number, bool selected)
    {
        var name = new TextBlock
        {
            Text = text,
            FontSize = 13,
            FontWeight = selected ? FontWeights.SemiBold : FontWeights.Medium,
            VerticalAlignment = VerticalAlignment.Center,
        };
        var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        row.Children.Add(name);
        if (number is { } n)
        {
            var count = new TextBlock
            {
                Text = n.ToString(CultureInfo.InvariantCulture),
                FontSize = 12,
                FontWeight = FontWeights.SemiBold,
                VerticalAlignment = VerticalAlignment.Center,
            };
            if (selected) count.Opacity = 0.6;
            else count.Foreground = Ui.Brush("CaralText3");
            row.Children.Add(count);
        }

        var b = new Button
        {
            Style = Ui.Style("CaralButtonBase"),
            Content = row,
            Height = 30,
            Padding = new Thickness(12, 0, 12, 0),
            Background = Ui.Brush(selected ? "CaralInverse" : "CaralSurface"),
            Foreground = Ui.Brush(selected ? "CaralOnInverse" : "CaralText2"),
            BorderBrush = Ui.Brush(selected ? "CaralInverse" : "CaralStroke"),
            BorderThickness = new Thickness(1),
        };
        AutomationProperties.SetName(b, text);
        AutomationProperties.SetItemStatus(b, selected ? "selected" : "");
        return b;
    }

    private void Chip_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string name } && name != Model.SelectedGroup) Model.SelectedGroup = name;
    }

    private void Chips_PointerWheelChanged(object sender, PointerRoutedEventArgs e)
    {
        if (e.Handled || sender is not ScrollViewer { ScrollableWidth: > 0 } scroller) return;
        var p = e.GetCurrentPoint(scroller).Properties;
        if (p.IsHorizontalMouseWheel) return;
        scroller.ChangeView(scroller.HorizontalOffset - p.MouseWheelDelta, null, null, false);
        e.Handled = true;
    }

    // ---------- 工具条 ----------

    private void Toolbar_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        UpdateSizeBox();
        var narrow = e.NewSize.Width < NarrowWidth;
        if (narrow == _narrow) return;
        _narrow = narrow;
        Refresh();
    }

    private void UpdateSizeBox() =>
        SizeBox.Visibility = Ui.Show(s_grid && Toolbar.ActualWidth >= SliderMinWidth);

    private void SizeSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (!_ready) return;
        s_gridSize = e.NewValue;
        GridLayout.MinItemWidth = s_gridSize;
        Refresh();
    }

    private void Search_TextChanged(object sender, TextChangedEventArgs e) => Refresh();

    // ---------- 操作 ----------

    private void Node_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string name } && Model.CurrentGroup is { } g && g.Now != name)
            _ = Model.Select(g.Name, name);
    }

    private void TestNode_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string name }) _ = Model.TestNode(name);
    }

    private void TestAll_Click(object sender, RoutedEventArgs e) => _ = Model.TestCurrentGroup();
}

/// <summary>节点行 / 卡片的显示数据（在 <see cref="NodeRow"/> 之上算好颜色、可见性等，供 x:Bind 直接绑定）。</summary>
public sealed partial class NodeItem
{
    public NodeItem(NodeRow row, bool testingAll, bool showKind, bool showCardKind)
    {
        Name = row.Name;
        Display = row.Display;
        Flag = row.Flag;
        Kind = row.Kind;
        DelayText = row.DelayText;
        Selected = row.Selected;
        Busy = row.Testing || testingAll;

        var hasFlag = !string.IsNullOrEmpty(row.Flag);
        FlagVisibility = Ui.Show(hasFlag);
        GlobeVisibility = Ui.Show(!hasFlag);
        KindVisibility = Ui.Show(showKind);
        CardKindVisibility = Ui.Show(showCardKind && !string.IsNullOrEmpty(row.Kind));
        BusyVisibility = Ui.Show(Busy);
        IdleVisibility = Ui.Show(!Busy);

        // 延迟条：越慢越长；超时满格；未测速为空
        Fraction = row.DelayMs switch
        {
            null => 0,
            0 => 1,
            { } ms => Math.Clamp(ms / 600.0, 0.08, 1),
        };
        BarBrush = Ui.QualityFill(row.Quality);
        DelayBrush = Ui.QualityBrush(row.Quality);
        DelaySoft = Ui.QualitySoft(row.Quality);
        Indicator = row.Selected ? Ui.Brush("CaralAccent") : Ui.QualityFill(row.Quality);
        IndicatorOpacity = !row.Selected && row.DelayMs is null ? 0.6 : 1;
        RowBackground = row.Selected ? Ui.Brush("CaralAccentSoft") : new SolidColorBrush(Microsoft.UI.Colors.Transparent);
        NameWeight = row.Selected ? FontWeights.SemiBold : FontWeights.Normal;
        CardNameWeight = row.Selected ? FontWeights.SemiBold : FontWeights.Medium;
    }

    public string Name { get; }
    public string Display { get; }
    public string Flag { get; }
    public string Kind { get; }
    public string DelayText { get; }
    public bool Selected { get; }
    public bool Busy { get; }
    public bool CanTest => !Busy;

    public Visibility FlagVisibility { get; }
    public Visibility GlobeVisibility { get; }
    public Visibility KindVisibility { get; }
    public Visibility CardKindVisibility { get; }
    public Visibility BusyVisibility { get; }
    public Visibility IdleVisibility { get; }

    public double Fraction { get; }
    public Brush BarBrush { get; }
    public Brush DelayBrush { get; }
    public Brush DelaySoft { get; }
    public Brush Indicator { get; }
    public double IndicatorOpacity { get; }
    public Brush RowBackground { get; }
    public Windows.UI.Text.FontWeight NameWeight { get; }
    public Windows.UI.Text.FontWeight CardNameWeight { get; }
}
