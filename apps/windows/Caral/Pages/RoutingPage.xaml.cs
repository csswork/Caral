using Caral.Controls;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Caral.Pages;

/// <summary>分流页：每个应用走哪条线路。手写规则、规则测试和完整规则表在 <see cref="RulesPage"/>。</summary>
public sealed partial class RoutingPage : CaralPage
{
    private const int MaxDomains = 50;
    private readonly HashSet<string> _selected = [];
    private readonly HashSet<string> _open = [];
    private readonly DispatcherTimer _timer = new() { Interval = TimeSpan.FromSeconds(5) };
    /// <summary>打开着的应用详情；数据变化时重建内容。</summary>
    private string? _detailId;
    private StackPanel? _detail;
    private ContentDialog? _dialog;

    public RoutingPage()
    {
        InitializeComponent();
        FilterSegments.SetItems([
            new SegmentItem { Text = L.T("routing.filter_all") },
            new SegmentItem { Text = L.T("routing.filter_set") },
            new SegmentItem { Text = L.T("routing.filter_new") },
        ]);
        FilterSegments.SelectedIndex = 0;
        AdvancedRows.Children.Add(NavRow("terminal", L.T("routing.manual"), $"{L.T("routing.tester")} · {L.T("routing.full")}", null, OpenAdvanced));
        _timer.Tick += (_, _) => _ = Model.RefreshRouting();
        Unloaded += (_, _) => _timer.Stop();
    }

    protected override void OnShown()
    {
        // 从连接记录跳过来测试网址：直接打开「高级」
        if (RulesPage.PendingProbe is not null)
        {
            OpenAdvanced();
            return;
        }
        _timer.Start();
        _ = Model.RefreshRules();
        _ = Model.RefreshRouting();
    }

    protected override void OnModelChanged(string property)
    {
        switch (property)
        {
            case nameof(AppModel.Routing) or nameof(AppModel.SavingRouting):
                Refresh();
                break;
            case nameof(AppModel.RoutingDomains):
                RefreshDetail();
                break;
            case nameof(AppModel.Groups) or nameof(AppModel.Status):
                RefreshHeader();
                break;
        }
    }

    protected override void Refresh()
    {
        RefreshHeader();
        RefreshLists();
        RefreshDetail();
    }

    private void OpenAdvanced() => Frame.Navigate(typeof(RulesPage));

    private void RefreshHeader()
    {
        ModeNote.Visibility = Ui.Show(Model.Mode != ProxyMode.Rule);
        MainNode.Text = Model.MainGroup is { Now.Length: > 0 } g ? NodeFlag.DisplayName(g.Now) : "—";
        AddButton.IsEnabled = Model.Routing is not null;
    }

    private void RefreshLists()
    {
        if (Model.Routing is not { } r) return;
        var q = SearchBox.Text.Trim();
        bool Hit(RoutingAppInfo a) => q.Length == 0 || a.Name.Contains(q, StringComparison.OrdinalIgnoreCase) || a.Id.Contains(q, StringComparison.OrdinalIgnoreCase);
        _selected.IntersectWith(r.Apps.Concat(r.Discovered).Select(a => a.Id));

        ConfiguredSection.Visibility = Ui.Show(FilterSegments.SelectedIndex != 2);
        ConfiguredTitle.Text = L.T("routing.configured", r.Apps.Length);
        Fill(ConfiguredRows, r.Apps.Where(Hit).ToList(), L.T("routing.no_match"));

        DiscoveredSection.Visibility = Ui.Show(FilterSegments.SelectedIndex != 1);
        DiscoveredTitle.Text = L.T("routing.discovered", r.Discovered.Length);
        var found = r.Discovered.Where(Hit).ToList();
        KeepButton.Visibility = Ui.Show(found.Count > 0);
        KeepButton.Tag = found.Select(a => a.Id).ToList();
        Fill(DiscoveredRows, found, L.T(q.Length == 0 ? "routing.discovered_empty" : "routing.no_match"));

        BuildRest(r);
        BulkBar.Visibility = Ui.Show(_selected.Count > 0);
        if (_selected.Count > 0)
        {
            var title = L.T("routing.selected", _selected.Count);
            BulkText.Text = title;
            BulkButton.IsEnabled = !Model.SavingRouting;
            BulkButton.Flyout = RouteMenu(null, true, null, route =>
            {
                var ids = _selected.ToList();
                _selected.Clear();
                _ = Model.SetAppRoute(ids, title, route);
            });
        }
    }

    private void Fill(StackPanel panel, List<RoutingAppInfo> list, string empty)
    {
        panel.Children.Clear();
        if (list.Count == 0) panel.Children.Add(new TextBlock { Text = empty, Style = Ui.Style("CaralFootnote2"), Margin = new Thickness(16) });
        foreach (var a in list)
        {
            if (panel.Children.Count > 0) panel.Children.Add(new RowDivider { Padding = new Thickness(0) });
            panel.Children.Add(AppRow(a));
        }
    }

    // ---------- 行 ----------

    private Grid AppRow(RoutingAppInfo a)
    {
        var row = Columns(new Thickness(16, 8, 12, 8), GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto);
        row.MinHeight = 56;
        if (_selected.Contains(a.Id)) row.Background = Ui.Brush("CaralAccentSoft");

        var check = new CheckBox { IsChecked = _selected.Contains(a.Id), MinWidth = 0, VerticalAlignment = VerticalAlignment.Center };
        AutomationProperties.SetName(check, a.Name);
        check.Click += (_, _) =>
        {
            if (!_selected.Remove(a.Id)) _selected.Add(a.Id);
            RefreshLists();
        };
        row.Children.Add(check);

        var body = Columns(new Thickness(0), GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto);
        body.Children.Add(Avatar(a.Name, 32));
        Put(body, 1, RouteLines(a.Name, a.Route, AppModel.RoutingSummary(a)));
        Put(body, 2, Footnote(a.Today > 0 ? L.T("routing.today", a.Today) : a.LastSeen is { } t ? Fmt.Relative(t) : ""));
        var open = new Button
        {
            Content = body,
            Style = Ui.Style("CaralRowButton"),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
        };
        AutomationProperties.SetName(open, a.Name);
        open.Click += (_, _) => _ = ShowDetail(a.Id);
        Put(row, 1, open);
        Put(row, 2, RouteButton(a.Route, "", true, ResetOf(a), route => _ = Model.SetAppRoute([a.Id], a.Name, route)));
        return row;
    }

    /// <summary>恢复订阅的设置，或移除用户添加的；没有可恢复的为 null。</summary>
    private (string, Action)? ResetOf(RoutingAppInfo a)
    {
        if (!a.Configured) return null;
        var title = L.T(a.FromSubscription ? "route.restore_sub" : "route.remove");
        return (title, () => _ = Model.SetAppRoute([a.Id], a.Name, null, L.T("routing.changed", a.Name, title)));
    }

    private Grid DomainRow(SeenDomainInfo d, string app, string follow)
    {
        var row = Columns(new Thickness(0, 4, 0, 4), new GridLength(1, GridUnitType.Star), GridLength.Auto, GridLength.Auto);
        var name = new TextBlock { Text = d.Domain, Style = Ui.Style("CaralMono"), TextTrimming = TextTrimming.CharacterEllipsis, IsTextSelectionEnabled = true, VerticalAlignment = VerticalAlignment.Center };
        ToolTipService.SetToolTip(name, d.Domain);
        row.Children.Add(name);
        Put(row, 1, Footnote(d.Count > 0 ? $"×{d.Count}" : ""));
        (string, Action)? reset = d.Route is null ? null : (follow, () => _ = Model.SetDomainRoute(d.Domain, app, null));
        Put(row, 2, RouteButton(d.Route, follow, true, reset, route => _ = Model.SetDomainRoute(d.Domain, app, route)));
        return row;
    }

    private Button NavRow(string icon, string title, string hint, bool? open, Action click)
    {
        var body = Columns(new Thickness(16, 8, 16, 8), GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto);
        body.MinHeight = 52;
        body.Children.Add(new IconTile { Icon = icon, VerticalAlignment = VerticalAlignment.Center });
        Put(body, 1, Lines(title, hint));
        Put(body, 2, new CaralIcon
        {
            Icon = "chevronRight",
            Size = 12,
            Foreground = Ui.Brush("CaralText3"),
            VerticalAlignment = VerticalAlignment.Center,
            RenderTransformOrigin = new Windows.Foundation.Point(0.5, 0.5),
            RenderTransform = new RotateTransform { Angle = open == true ? 90 : 0 },
        });
        var b = new Button { Content = body, Style = Ui.Style("CaralRowButton"), Padding = new Thickness(0), HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch };
        AutomationProperties.SetName(b, title);
        b.Click += (_, _) => click();
        return b;
    }

    // ---------- 其余流量 ----------

    private void Toggle(string key)
    {
        if (!_open.Remove(key)) _open.Add(key);
        RefreshLists();
    }

    private void BuildRest(RoutingInfo r)
    {
        var follow = L.T("route.follow_other");
        RestRows.Children.Clear();
        var open = _open.Contains("?");
        var hint = L.T("routing.unknown_hint") + (r.UnknownToday > 0 ? " · " + L.T("routing.today", r.UnknownToday) : "");
        RestRows.Children.Add(NavRow("search", L.T("routing.unknown"), hint, open, () => Toggle("?")));
        if (open)
        {
            var box = new StackPanel { Padding = new Thickness(16, 0, 12, 8) };
            if (r.Unknown.Length == 0) box.Children.Add(Footnote(L.T("routing.unknown_empty")));
            foreach (var u in r.Unknown)
            {
                var key = "p:" + u.Program;
                var name = u.Program.Length == 0 ? L.T("routing.unknown_program") : u.Program;
                var row = Columns(new Thickness(0), new GridLength(1, GridUnitType.Star), GridLength.Auto);
                row.Children.Add(NavRow("window", name, L.T("routing.domains_count", u.Domains.Length), _open.Contains(key), () => Toggle(key)));
                // 不知道来源的不能按程序设置
                if (u.Program.Length > 0)
                    Put(row, 1, RouteButton(null, follow, true, null, route => _ = Model.SetAppRoute([$"prog:{u.Program}"], u.Program, route)));
                box.Children.Add(row);
                if (!_open.Contains(key)) continue;
                var inner = new StackPanel { Padding = new Thickness(24, 0, 0, 8) };
                foreach (var d in u.Domains.Take(MaxDomains)) inner.Children.Add(DomainRow(d, "", follow));
                if (u.Domains.Length > MaxDomains) inner.Children.Add(Footnote(L.T("conns.more", u.Domains.Length - MaxDomains)));
                box.Children.Add(inner);
            }
            RestRows.Children.Add(box);
        }
        if (r.Domains.Length > 0)
        {
            RestRows.Children.Add(new RowDivider { Padding = new Thickness(0) });
            var box = new StackPanel { Padding = new Thickness(16, 12, 12, 8) };
            box.Children.Add(Footnote(L.T("routing.own_domains")));
            foreach (var d in r.Domains) box.Children.Add(DomainRow(d, "", follow));
            RestRows.Children.Add(box);
        }
        RestRows.Children.Add(new RowDivider { Padding = new Thickness(0) });
        var other = Columns(new Thickness(16, 8, 12, 8), GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto);
        other.MinHeight = 56;
        other.Children.Add(new IconTile { Icon = "globe", VerticalAlignment = VerticalAlignment.Center });
        Put(other, 1, RouteLines(L.T("routing.other"), r.Other, L.T("routing.other_hint")));
        (string, Action)? reset = r.OtherChanged ? (L.T("route.restore_sub"), () => _ = Model.SetOtherRoute(null)) : null;
        Put(other, 2, RouteButton(r.Other, "", false, reset, route => _ = Model.SetOtherRoute(route)));
        RestRows.Children.Add(other);
    }

    // ---------- 去向 ----------

    private Button RouteButton(AppRoute? route, string placeholder, bool allowReject, (string, Action)? reset, Action<AppRoute> pick)
    {
        var (fg, bg) = route switch
        {
            null or AppRoute.Main => ("CaralText2", "CaralInset"),
            AppRoute.Direct => ("CaralMint", "CaralMintSoft"),
            AppRoute.Reject => ("CaralRed", "CaralRedSoft"),
            _ => ("CaralAccentText", "CaralAccentSoft"),
        };
        var text = route is null ? placeholder : AppModel.RouteText(route);
        var body = Columns(new Thickness(0), new GridLength(1, GridUnitType.Star), GridLength.Auto);
        body.ColumnSpacing = 6;
        body.Children.Add(new TextBlock { Text = text, FontSize = 12, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, Foreground = Ui.Brush(fg), TextTrimming = TextTrimming.CharacterEllipsis });
        Put(body, 1, new CaralIcon
        {
            Icon = "chevronRight",
            Size = 10,
            Foreground = Ui.Brush(fg),
            VerticalAlignment = VerticalAlignment.Center,
            RenderTransformOrigin = new Windows.Foundation.Point(0.5, 0.5),
            RenderTransform = new RotateTransform { Angle = 90 },
        });
        var b = new Button
        {
            Content = body,
            Style = Ui.Style("CaralSecondaryCompactButton"),
            Background = Ui.Brush(bg),
            Width = 176,
            HorizontalContentAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Center,
            IsEnabled = !Model.SavingRouting,
            Flyout = RouteMenu(route, allowReject, reset, pick),
        };
        AutomationProperties.SetName(b, $"{L.T("routing.route_title")}: {text}");
        return b;
    }

    private MenuFlyout RouteMenu(AppRoute? current, bool allowReject, (string Text, Action Run)? reset, Action<AppRoute> pick)
    {
        var menu = new MenuFlyout();
        MenuFlyoutItemBase Item(AppRoute r)
        {
            var i = new ToggleMenuFlyoutItem { Text = AppModel.RouteText(r), IsChecked = r == current };
            i.Click += (_, _) => pick(r);
            return i;
        }
        if (reset is { } x)
        {
            var i = new MenuFlyoutItem { Text = x.Text };
            i.Click += (_, _) => x.Run();
            menu.Items.Add(i);
            menu.Items.Add(new MenuFlyoutSeparator());
        }
        menu.Items.Add(Item(new AppRoute.Main()));
        if (Model.Routing is { } info)
        {
            if (info.Regions.Length > 0)
            {
                var sub = new MenuFlyoutSubItem { Text = L.T("route.pick_region") };
                foreach (var g in info.Regions) sub.Items.Add(Item(new AppRoute.Region(g.Code)));
                menu.Items.Add(sub);
            }
            if (info.Nodes.Length > 0)
            {
                var sub = new MenuFlyoutSubItem { Text = L.T("route.pick_node") };
                foreach (var g in info.Nodes.GroupBy(n => n.Region).OrderBy(g => g.Key == "other").ThenBy(g => g.Key, StringComparer.Ordinal))
                {
                    var region = new MenuFlyoutSubItem { Text = AppModel.RegionName(g.Key) };
                    foreach (var n in g) region.Items.Add(Item(new AppRoute.Node(n.Name)));
                    sub.Items.Add(region);
                }
                menu.Items.Add(sub);
            }
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(Item(new AppRoute.Direct()));
        if (allowReject) menu.Items.Add(Item(new AppRoute.Reject()));
        return menu;
    }

    // ---------- 详情 ----------

    private async Task ShowDetail(string id)
    {
        if (_dialog is not null) return;
        _detailId = id;
        _detail = new StackPanel { Spacing = 16, Width = 480 };
        RefreshDetail();
        _ = Model.RefreshRoutingDomains(id);
        await Show(new ContentDialog
        {
            Title = Model.Routing?.Apps.Concat(Model.Routing.Discovered).FirstOrDefault(a => a.Id == id)?.Name ?? "",
            Content = new ScrollViewer { Content = _detail, MaxHeight = 480 },
            CloseButtonText = L.T("common.done"),
        });
        _detailId = null;
        _detail = null;
    }

    private async Task<ContentDialogResult> Show(ContentDialog d)
    {
        d.XamlRoot = XamlRoot;
        d.RequestedTheme = ActualTheme;
        _dialog = d;
        try
        {
            return await d.ShowAsync();
        }
        finally
        {
            _dialog = null;
        }
    }

    private void RefreshDetail()
    {
        if (_detail is not { } box || Model.Routing is not { } r) return;
        if (r.Apps.Concat(r.Discovered).FirstOrDefault(x => x.Id == _detailId) is not { } a)
        {
            _dialog?.Hide(); // 已移除
            return;
        }
        box.Children.Clear();
        var card = new StackPanel();
        var route = Columns(new Thickness(16, 10, 12, 10), new GridLength(1, GridUnitType.Star), GridLength.Auto);
        route.Children.Add(RouteLines(L.T("routing.route_title"), a.Route, AppModel.RoutingSummary(a)));
        Put(route, 1, RouteButton(a.Route, "", true, ResetOf(a), x => _ = Model.SetAppRoute([a.Id], a.Name, x)));
        card.Children.Add(route);
        if (a.Program is { } program)
        {
            card.Children.Add(new RowDivider { Padding = new Thickness(0) });
            var whole = Columns(new Thickness(16, 10, 12, 10), new GridLength(1, GridUnitType.Star), GridLength.Auto);
            whole.Children.Add(Lines(L.T("routing.whole_title"), L.T("routing.whole_hint", program)));
            var toggle = new ToggleSwitch { Style = Ui.Style("CaralToggle"), IsOn = a.Whole, IsEnabled = !Model.SavingRouting, VerticalAlignment = VerticalAlignment.Center };
            AutomationProperties.SetName(toggle, L.T("routing.whole_title"));
            toggle.Toggled += (_, _) => _ = Model.SetAppWhole(a, toggle.IsOn);
            Put(whole, 1, toggle);
            card.Children.Add(whole);
        }
        box.Children.Add(new Border { Style = Ui.Style("CaralListCard"), Child = card });

        box.Children.Add(new TextBlock { Text = L.T("routing.recent_domains"), Style = Ui.Style("CaralSectionLabel") });
        var domains = new StackPanel { Padding = new Thickness(16, 4, 12, 4) };
        if (Model.RoutingDomains.Count == 0) domains.Children.Add(Footnote(L.T("routing.no_domains")));
        foreach (var d in Model.RoutingDomains) domains.Children.Add(DomainRow(d, a.Id, L.T("route.follow_app")));
        box.Children.Add(new Border { Style = Ui.Style("CaralListCard"), Child = domains });
        if (a.Category) box.Children.Add(Footnote(L.T("routing.category_note")));
        if (a.Size > 0) box.Children.Add(Footnote(L.T("routing.basis", a.Size)));
    }

    // ---------- 添加 ----------

    private async void Add_Click(object sender, RoutedEventArgs e)
    {
        if (_dialog is not null) return;
        CatalogAppInfo? picked = null;
        var search = new TextBox { PlaceholderText = L.T("routing.add_search"), Style = Ui.Style("CaralTextBox") };
        var list = new StackPanel();
        var version = 0;
        async Task Load()
        {
            var mine = ++version;
            var found = await Model.SearchCatalog(search.Text);
            if (mine != version) return; // 又输入了新的内容
            list.Children.Clear();
            if (found.Count == 0) list.Children.Add(Footnote(L.T("routing.not_found", search.Text)));
            foreach (var group in found.GroupBy(x => x.Category).OrderByDescending(g => g.Key))
            {
                list.Children.Add(new TextBlock { Text = L.T(group.Key ? "routing.categories" : "routing.apps"), Style = Ui.Style("CaralSectionLabel"), Margin = new Thickness(8, 12, 0, 4) });
                foreach (var x in group)
                {
                    var body = Columns(new Thickness(8, 6, 8, 6), GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto);
                    body.Children.Add(Avatar(x.Name, 32));
                    Put(body, 1, Lines(x.Name, L.T("routing.domain_rules", x.Size)));
                    Put(body, 2, x.Configured ? Footnote(L.T("routing.already")) : new CaralIcon { Icon = "plus", Size = 14, VerticalAlignment = VerticalAlignment.Center });
                    var b = new Button { Content = body, Style = Ui.Style("CaralRowButton"), Padding = new Thickness(0), IsEnabled = !x.Configured, HorizontalAlignment = HorizontalAlignment.Stretch, HorizontalContentAlignment = HorizontalAlignment.Stretch };
                    AutomationProperties.SetName(b, x.Name);
                    b.Click += (_, _) =>
                    {
                        picked = x;
                        _dialog?.Hide();
                    };
                    list.Children.Add(b);
                }
            }
        }
        search.TextChanged += (_, _) => _ = Load();
        _ = Load();
        var panel = new StackPanel { Spacing = 8, Width = 440 };
        panel.Children.Add(search);
        panel.Children.Add(new ScrollViewer { Content = list, Height = 380 });
        var result = await Show(new ContentDialog
        {
            Title = L.T("routing.add_title"),
            Content = panel,
            SecondaryButtonText = L.T("routing.custom_new"),
            CloseButtonText = L.T("common.cancel"),
        });
        if (picked is { } p)
        {
            if (await Model.SetAppRoute([p.Id], p.Name, new AppRoute.Main(), L.T("routing.added", p.Name))) await ShowDetail(p.Id);
        }
        else if (result == ContentDialogResult.Secondary)
        {
            await AddCustom(search.Text.Trim());
        }
    }

    private async Task AddCustom(string name)
    {
        var title = new TextBox { Text = name, PlaceholderText = L.T("routing.custom_name"), Style = Ui.Style("CaralTextBox") };
        var entries = new TextBox { PlaceholderText = L.T("routing.custom_entries"), AcceptsReturn = true, Height = 180, FontFamily = new FontFamily("Cascadia Mono, Consolas") };
        var panel = new StackPanel { Spacing = 12, Width = 440 };
        panel.Children.Add(title);
        panel.Children.Add(entries);
        var result = await Show(new ContentDialog
        {
            Title = L.T("routing.custom_new"),
            Content = panel,
            PrimaryButtonText = L.T("routing.create"),
            CloseButtonText = L.T("common.cancel"),
            DefaultButton = ContentDialogButton.Primary,
        });
        if (result != ContentDialogResult.Primary) return;
        var id = await Model.AddCustomApp(title.Text.Trim(), entries.Text.Split(['\r', '\n'], StringSplitOptions.RemoveEmptyEntries));
        if (id is not null) await ShowDetail(id);
    }

    // ---------- 事件 ----------

    private void Change_Click(object sender, RoutedEventArgs e) => Go(Tab.Nodes);

    private void Search_TextChanged(object sender, TextChangedEventArgs e) => RefreshLists();

    private void Filter_Changed(object? sender, int index) => RefreshLists();

    private void Keep_Click(object sender, RoutedEventArgs e)
    {
        if (KeepButton.Tag is List<string> { Count: > 0 } ids) _ = Model.DismissApps(ids);
    }

    private void BulkCancel_Click(object sender, RoutedEventArgs e)
    {
        _selected.Clear();
        RefreshLists();
    }

    // ---------- 小部件 ----------

    private static Grid Columns(Thickness padding, params GridLength[] widths)
    {
        var g = new Grid { Padding = padding, ColumnSpacing = 12, Background = new SolidColorBrush(Colors.Transparent) };
        foreach (var w in widths) g.ColumnDefinitions.Add(new ColumnDefinition { Width = w });
        return g;
    }

    private static void Put(Grid g, int column, FrameworkElement e)
    {
        Grid.SetColumn(e, column);
        g.Children.Add(e);
    }

    /// <summary>第二行优先显示国家自动选择的结果。</summary>
    private StackPanel RouteLines(string title, AppRoute route, string hint)
    {
        var s = Model.RegionStatus(route);
        var lines = Lines(title, s?.Text ?? hint);
        if (s is { } x) ((TextBlock)lines.Children[1]).Foreground = Ui.Brush(x.Down ? "CaralRed" : "CaralAccentText");
        return lines;
    }

    private static StackPanel Lines(string title, string hint) => new()
    {
        Spacing = 2,
        VerticalAlignment = VerticalAlignment.Center,
        Children =
        {
            new TextBlock { Text = title, Style = Ui.Style("CaralRowTitle"), TextTrimming = TextTrimming.CharacterEllipsis },
            new TextBlock { Text = hint, Style = Ui.Style("CaralFootnote"), TextTrimming = TextTrimming.CharacterEllipsis },
        },
    };

    private static TextBlock Footnote(string text) => new() { Text = text, Style = Ui.Style("CaralFootnote"), VerticalAlignment = VerticalAlignment.Center, TextWrapping = TextWrapping.Wrap };

    /// <summary>应用头像：名称首字 + 按名称取色（与订阅头像同一套色板）。</summary>
    private static Grid Avatar(string name, double size)
    {
        var g = new Grid { Width = size, Height = size, CornerRadius = new CornerRadius(size * 0.28), Background = Palette[ProfileCardItem.AvatarIndex(name)], VerticalAlignment = VerticalAlignment.Center };
        g.Children.Add(new TextBlock
        {
            Text = name.Length == 0 ? "" : System.Globalization.StringInfo.GetNextTextElement(name).ToUpperInvariant(),
            Foreground = new SolidColorBrush(Colors.White),
            FontWeight = Microsoft.UI.Text.FontWeights.Bold,
            FontSize = size * 0.42,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        });
        return g;
    }

    private static readonly SolidColorBrush[] Palette =
    [
        new(ColorHelper.FromArgb(255, 0x7A, 0x9A, 0x2E)), new(ColorHelper.FromArgb(255, 0x4F, 0x7B, 0xD1)), new(ColorHelper.FromArgb(255, 0x8A, 0x6B, 0xD1)),
        new(ColorHelper.FromArgb(255, 0xC9, 0x8A, 0x2E)), new(ColorHelper.FromArgb(255, 0xC4, 0x60, 0x7A)), new(ColorHelper.FromArgb(255, 0x3C, 0x9A, 0x8C)),
    ];
}
