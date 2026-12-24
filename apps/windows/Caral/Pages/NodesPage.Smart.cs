using Caral.Controls;
using Caral.Core;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Caral.Pages;

/// <summary>节点页的「智能选路」标签：总开关、当前节点（选节点方式、范围、时间线、测速与结论）、切换记录与参数（对应 macOS 版 SmartRoutingView.swift）。</summary>
public sealed partial class NodesPage
{
    /// <summary>当前标签：本次运行内记住。</summary>
    private static bool s_smart;

    /// <summary>测速结果是否展开对比：本次运行内记住，默认收起。</summary>
    private static bool s_compare;

    /// <summary>代码同步开关状态时不当作用户操作。</summary>
    private bool _syncingSmart;
    private string? _speedUrl;
    private IReadOnlyList<SpeedRow>? _speedRows;
    private bool _rowsAuto;
    private IReadOnlyList<RegionRow>? _ranges;
    private IReadOnlyList<SwitchRow>? _switchRows;
    private string[]? _parallelSites;
    private IReadOnlyList<SlowSiteRow>? _slowSites;

    private void RefreshSmart()
    {
        ListPane.Visibility = Ui.Show(!s_smart);
        SmartPane.Visibility = Ui.Show(s_smart);
        TestAllButton.Visibility = Ui.Show(!s_smart);
        if (!s_smart) return;
        Subtitle.Text = L.T("smart.subtitle");

        _syncingSmart = true;
        SmartSwitch.IsOn = Model.Smart.Enabled;
        AutoBestSwitch.IsOn = Model.Smart.AutoBest;
        FailoverSwitch.IsOn = Model.Smart.Failover;
        KeepIdleSwitch.IsOn = Model.Smart.KeepIdle;
        SlowDirectSwitch.IsOn = Model.Smart.SlowDirect;
        ParallelSwitch.IsOn = Model.Smart.Parallel;
        RememberSwitch.IsOn = Model.Smart.Remember;
        _syncingSmart = false;
        SmartSwitch.IsEnabled = AutoBestSwitch.IsEnabled = FailoverSwitch.IsEnabled = KeepIdleSwitch.IsEnabled = SlowDirectSwitch.IsEnabled = ParallelSwitch.IsEnabled = RememberSwitch.IsEnabled = !Model.SavingSmart;
        RememberBox.Visibility = Ui.Show(Model.Smart.AutoBest);
        NetworksText.Text = Model.NetworksText;
        NetworksBox.Visibility = Ui.Show(Model.Smart.Remember && Model.SmartStatus.Networks > 0);
        SmartFeatures.Visibility = Ui.Show(Model.Smart.Enabled);
        RefreshSlowSites();
        RefreshParallel();
        RefreshCurrent();
        SmartRow.Hint = L.T(Model.Smart.Enabled ? "smart.on_hint" : "smart.off_hint");
        if (_speedUrl != Model.Smart.SpeedUrl)
        {
            _speedUrl = Model.Smart.SpeedUrl;
            SpeedUrlBox.Text = _speedUrl;
        }
    }

    /// <summary>当前节点卡片：节点与分组、选节点（自动 / 固定）、范围、时间线、测速与结论。</summary>
    private void RefreshCurrent()
    {
        var now = Model.SmartLeaf?.Now ?? "";
        CurrentNode.Text = string.Join(" ", new[] { Model.NodeFlagOf(now), NodeFlag.DisplayName(now) }.Where(x => !string.IsNullOrEmpty(x)));
        SetSmartTag(CurrentTag, Model, Model.CurrentGroup);
        GroupButton.Visibility = Ui.Show(Model.CurrentGroup is not null);
        GroupName.Text = Model.CurrentGroup?.Name ?? "";
        AutomationProperties.SetName(GroupButton, $"{L.T("smart.group_label")} {GroupName.Text}");

        var enabled = Model.Smart.Enabled;
        var policy = Model.SmartGroupOf(Model.CurrentGroup);
        var busy = Model.FindingFastest;
        var auto = Model.SmartAuto;

        // 选节点：自动优选关闭时锁定为「固定」
        var locked = !Model.Smart.AutoBest;
        ModeRow.Visibility = Ui.Show(enabled && policy is not null);
        ModeSeg.SelectedIndex = auto ? 0 : 1;
        ModeSeg.IsEnabled = !locked && !busy && !Model.SavingSmart;
        ModeHint.Text = L.T(locked ? "smart.mode_locked_hint" : auto ? "smart.mode_auto_hint" : "smart.mode_fixed_hint");

        // 范围：自动选择与测速共用，选了不改变是否固定
        var ranges = Model.SmartRangeRows;
        if (_ranges is null || !_ranges.SequenceEqual(ranges))
        {
            _ranges = ranges;
            BuildRegionChips(RangePanel, ranges, code =>
            {
                if (Model.SmartLeaf is { } leaf && Model.SmartGroupOf(leaf) is { } p) _ = Model.SetGroupPolicy(leaf.Name, p.Pinned, code);
            });
        }
        foreach (var chip in RangePanel.Children.OfType<Control>()) chip.IsEnabled = !busy;
        RangeRow.Visibility = Ui.Show(ranges.Count > 0);
        RangeLabel.Text = L.T(auto ? "smart.range" : "smart.range_test");

        TimelineBox.Visibility = Ui.Show(enabled);
        TestBox.Visibility = Ui.Show(enabled);
        EventsCard.Visibility = Ui.Show(enabled);
        if (!enabled) return;
        RefreshTest(auto);
        RefreshTimeline();
    }

    /// <summary>测速按钮、进度与结论。自动模式下测速是次要操作，固定模式下是换节点的主要方式。</summary>
    private void RefreshTest(bool auto)
    {
        var busy = Model.FindingFastest;
        var report = Model.SmartReport;
        FindButton.Visibility = FindHint.Visibility = Ui.Show(!busy);
        CancelFindButton.Visibility = FindProgressText.Visibility = FindProgressBar.Visibility = Ui.Show(busy);
        FindButton.IsEnabled = Model.CurrentGroup is not null && !Model.SavingSmart;
        FindText.Text = L.T(report is not null ? "smart.test_again" : auto ? "smart.test_now" : "smart.find");
        FindButton.Style = Ui.Style(auto ? "CaralSecondaryButton" : "CaralPrimaryButton");
        // 换样式后图标不会跟着按钮的新文字色变，直接设
        FindIcon.Foreground = Ui.Brush(auto ? "CaralText" : "CaralOnPrimary");
        var (text, fraction) = Model.SpeedProgressView;
        FindProgressText.Text = text;
        FindProgressBar.Fraction = fraction;

        ResultBox.Visibility = Ui.Show(report is not null);
        if (report is null) return;
        var verdict = AppModel.SpeedVerdict(report, Model.SmartLeaf?.Now, auto);
        VerdictMark.Visibility = Ui.Show(verdict.Good);
        VerdictText.Text = verdict.Text;
        VerdictNote.Text = verdict.Note;
        VerdictNote.Visibility = Ui.ShowIf(verdict.Note);
        VerdictButton.Visibility = Ui.Show(verdict.CanSwitch);
        VerdictButton.Content = AppModel.SwitchLabel(auto);
        VerdictButton.IsEnabled = !busy;
        AutomationProperties.SetName(VerdictButton, $"{AppModel.SwitchLabel(auto)} {NodeFlag.DisplayName(report.Nodes[0].Name)}");
        ResultMeta.Text = AppModel.SpeedMeta(report);
        CompareButton.Content = L.T(s_compare ? "smart.hide_compare" : "smart.show_compare");
        ResultRows.Visibility = Ui.Show(s_compare);
        if (!s_compare) return;
        var rows = Model.SpeedRows;
        if (_speedRows is not null && _speedRows.SequenceEqual(rows) && _rowsAuto == auto) return; // 每秒刷新时不重建，免得焦点闪动
        _speedRows = rows;
        _rowsAuto = auto;
        ResultRows.Children.Clear();
        foreach (var r in rows) ResultRows.Children.Add(ResultRow(r, report.Group, auto));
    }

    /// <summary>24 小时时间线与切换记录。</summary>
    private void RefreshTimeline()
    {
        var segments = AppModel.TimelineRows(Model.SmartStatus.Timeline, DateTimeOffset.UtcNow.ToUnixTimeSeconds(), Model.Connected);
        TimelineNote.Text = Model.RescuedText;
        TimelineEmpty.Visibility = Ui.Show(segments.Count == 0);
        TimelineFrame.Visibility = TimelineAxis.Visibility = Ui.Show(segments.Count > 0);
        TimelineLegend.Visibility = Ui.Show(segments.Any(s => s.Rescued));
        // 用按比例分配的列铺开：空白、各段、空白
        TimelineBar.Children.Clear();
        TimelineBar.ColumnDefinitions.Clear();
        var at = 0.0;
        foreach (var s in segments)
        {
            if (s.Start > at) TimelineBar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(s.Start - at, GridUnitType.Star) });
            var part = new Border { Background = Ui.Brush(s.Rescued ? "CaralAmberFill" : "CaralAccent"), Opacity = s is { Rescued: false, Shade: true } ? 0.5 : 1 };
            ToolTipService.SetToolTip(part, s.Tip);
            Grid.SetColumn(part, TimelineBar.ColumnDefinitions.Count);
            TimelineBar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(s.Width, GridUnitType.Star), MinWidth = 2 });
            TimelineBar.Children.Add(part);
            at = s.Start + s.Width;
        }
        if (at < 1) TimelineBar.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1 - at, GridUnitType.Star) });

        var rows = Model.SwitchRows;
        EventsEmpty.Visibility = Ui.Show(rows.Count == 0);
        ClearEvents.Visibility = Ui.Show(rows.Count > 0);
        if (_switchRows is not null && _switchRows.SequenceEqual(rows)) return;
        _switchRows = rows;
        EventRows.Children.Clear();
        foreach (var r in rows) EventRows.Children.Add(EventRow(r));
    }

    /// <summary>分组菜单：打开时按当前分组生成。</summary>
    private void GroupMenu_Opening(object sender, object e)
    {
        GroupMenu.Items.Clear();
        foreach (var g in Model.GroupRows)
        {
            var item = new ToggleMenuFlyoutItem { Text = g.Name, IsChecked = g.Selected };
            item.Click += (_, _) =>
            {
                if (g.Name != Model.SelectedGroup) Model.SelectedGroup = g.Name;
            };
            GroupMenu.Items.Add(item);
        }
    }

    /// <summary>用户点了「自动 / 固定」。</summary>
    private void Mode_SelectionChanged(object? sender, int index)
    {
        if (Model.SmartLeaf is { } leaf && Model.SmartGroupOf(leaf) is { } p) _ = Model.SetGroupPolicy(leaf.Name, index == 1, p.Region);
    }

    /// <summary>结论里的「换过去 / 固定到它」：采用最快的节点，分组是否固定不变。</summary>
    private void Verdict_Click(object sender, RoutedEventArgs e)
    {
        if (Model.SmartReport is { } r) _ = Model.UseFastest(r.Group, r.Nodes[0].Name);
    }

    private void Compare_Click(object sender, RoutedEventArgs e)
    {
        s_compare = !s_compare;
        Refresh();
    }

    private static Grid EventRow(SwitchRow r)
    {
        var (icon, brush) = r.Reason switch
        {
            Caral.Ffi.SwitchReason.Failed or Caral.Ffi.SwitchReason.Slow => ("bolt", "CaralAmber"),
            Caral.Ffi.SwitchReason.Recovered => ("checkCircle", "CaralMint"),
            Caral.Ffi.SwitchReason.Remembered => ("wifi", "CaralAccentText"),
            _ => ("route", "CaralAccentText"),
        };
        var grid = new Grid { ColumnSpacing = 12, MinHeight = 28 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var mark = new CaralIcon { Icon = icon, Size = 14, Foreground = Ui.Brush(brush), VerticalAlignment = VerticalAlignment.Center };
        var title = new TextBlock { Text = r.Title, Style = Ui.Style("CaralBody"), TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center };
        var detail = new TextBlock { Text = r.Detail, Style = Ui.Style("CaralFootnote"), VerticalAlignment = VerticalAlignment.Center };
        Grid.SetColumn(title, 1);
        Grid.SetColumn(detail, 2);
        grid.Children.Add(mark);
        grid.Children.Add(title);
        grid.Children.Add(detail);
        return grid;
    }

    /// <summary>「自动 / 已固定 / 临时使用」角标（首页也用）。</summary>
    internal static void SetSmartTag(Badge badge, AppModel model, Caral.Ffi.ProxyGroup? group)
    {
        var tag = model.SmartTag(group);
        badge.Visibility = Ui.Show(tag is not null);
        if (tag is not { } t) return;
        badge.Text = t.Text;
        badge.Foreground = Ui.Brush(t.Quality switch { Quality.Good => "CaralAccentText", Quality.Fair => "CaralAmber", _ => "CaralText2" });
        badge.Background = Ui.Brush(t.Quality switch { Quality.Good => "CaralAccentSoft", Quality.Fair => "CaralAmberSoft", _ => "CaralInset" });
    }

    /// <summary>节点列表最前面的「自动选择」一行。</summary>
    private void RefreshAutoRow()
    {
        var row = Model.AutoRow;
        AutoCard.Visibility = Ui.Show(row is not null);
        if (row is not { } r) return;
        AutoCard.IsSelected = r.On;
        AutoTitle.Text = r.Title;
        AutoHint.Text = r.Hint;
        AutoMark.IsChecked = r.On;
        AutomationProperties.SetName(AutoCard, r.Title);
    }

    private void Auto_Click(object sender, RoutedEventArgs e)
    {
        if (Model.AutoRow is { On: false } r) _ = Model.SetGroupPolicy(r.Group, false, r.Region);
    }

    /// <summary>走直连却很慢的网站：只列出来，要不要改走代理由用户决定。</summary>
    private void RefreshSlowSites()
    {
        SlowBox.Visibility = Ui.Show(Model.Smart.SlowDirect);
        var sites = Model.SlowSites;
        if (_slowSites is not null && _slowSites.SequenceEqual(sites)) return;
        _slowSites = sites;
        SlowEmpty.Visibility = Ui.Show(sites.Count == 0);
        SlowNote.Visibility = Ui.Show(sites.Count > 0);
        SlowList.Children.Clear();
        foreach (var site in sites)
        {
            var row = new Grid { Padding = new Thickness(12, 6, 4, 6), ColumnSpacing = 8, CornerRadius = new CornerRadius(8), Background = Ui.Brush("CaralInset") };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var text = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            text.Children.Add(new TextBlock { Text = site.Domain, Style = Ui.Style("CaralBody"), TextTrimming = TextTrimming.CharacterEllipsis });
            text.Children.Add(new TextBlock { Text = site.Detail, Style = Ui.Style(site.Switched ? "CaralFootnote2" : "CaralFootnote"), TextTrimming = TextTrimming.CharacterEllipsis });
            row.Children.Add(text);
            var change = new Button
            {
                Style = Ui.Style(site.Switched ? "CaralLinkButton" : "CaralSecondaryCompactButton"),
                Content = L.T(site.Switched ? "smart.slow_back" : "smart.slow_switch"),
                VerticalAlignment = VerticalAlignment.Center,
            };
            change.Click += (_, _) => _ = Model.SwitchSlowSite(site.Domain, !site.Switched);
            Grid.SetColumn(change, 1);
            row.Children.Add(change);
            var ignore = new Button
            {
                Style = Ui.Style("CaralIconButton"),
                Content = new CaralIcon { Icon = "close", Size = 12 },
                Width = 24,
                Height = 24,
                VerticalAlignment = VerticalAlignment.Center,
            };
            ToolTipService.SetToolTip(ignore, L.T("smart.slow_ignore"));
            AutomationProperties.SetName(ignore, $"{L.T("smart.slow_ignore")} {site.Domain}");
            ignore.Click += (_, _) => _ = Model.IgnoreSlowSite(site.Domain);
            Grid.SetColumn(ignore, 2);
            row.Children.Add(ignore);
            SlowList.Children.Add(row);
        }
    }

    private void SlowDirect_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart) _ = Model.SaveSmart(Model.Smart with { SlowDirect = SlowDirectSwitch.IsOn });
    }

    /// <summary>多节点并行用于哪些网站。</summary>
    private void RefreshParallel()
    {
        ParallelBox.Visibility = Ui.Show(Model.Smart.Parallel);
        ParallelNodes.Text = Model.ParallelNodesText;
        ParallelNodes.Visibility = Ui.ShowIf(ParallelNodes.Text);
        var sites = Model.Smart.ParallelSites;
        if (_parallelSites is not null && _parallelSites.SequenceEqual(sites)) return;
        _parallelSites = sites;
        ParallelInput.Text = "";
        ParallelEmpty.Visibility = Ui.Show(sites.Length == 0);
        ParallelList.Children.Clear();
        foreach (var site in sites)
        {
            var row = new Grid { Height = 32, Padding = new Thickness(12, 0, 4, 0), CornerRadius = new CornerRadius(8), Background = Ui.Brush("CaralInset") };
            row.Children.Add(new TextBlock { Text = site, Style = Ui.Style("CaralBody"), VerticalAlignment = VerticalAlignment.Center });
            var remove = new Button
            {
                Style = Ui.Style("CaralIconButton"),
                Content = new CaralIcon { Icon = "close", Size = 12 },
                Width = 24,
                Height = 24,
                HorizontalAlignment = HorizontalAlignment.Right,
                VerticalAlignment = VerticalAlignment.Center,
            };
            AutomationProperties.SetName(remove, $"{L.T("common.delete")} {site}");
            remove.Click += (_, _) => _ = Model.RemoveParallelSite(site);
            row.Children.Add(remove);
            ParallelList.Children.Add(row);
        }
        ParallelMore.Children.Clear();
        foreach (var site in Model.ParallelSuggestions)
        {
            var chip = Chip($"+ {site}", null, false);
            chip.Click += (_, _) => _ = Model.AddParallelSite(site);
            ParallelMore.Children.Add(chip);
        }
        ParallelMoreBox.Visibility = Ui.Show(ParallelMore.Children.Count > 0);
    }

    private void Remember_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart) _ = Model.SaveSmart(Model.Smart with { Remember = RememberSwitch.IsOn });
    }

    private void ClearNetworks_Click(object sender, RoutedEventArgs e) => _ = Model.ClearNetworkMemory();

    private void Parallel_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart) _ = Model.SaveSmart(Model.Smart with { Parallel = ParallelSwitch.IsOn });
    }

    private void AddParallel_Click(object sender, RoutedEventArgs e) => _ = Model.AddParallelSite(ParallelInput.Text);

    private void Parallel_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        _ = Model.AddParallelSite(ParallelInput.Text);
    }

    private void AutoBest_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart) _ = Model.SaveSmart(Model.Smart with { AutoBest = AutoBestSwitch.IsOn });
    }

    private void Failover_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart) _ = Model.SaveSmart(Model.Smart with { Failover = FailoverSwitch.IsOn });
    }

    private void KeepIdle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart) _ = Model.SaveSmart(Model.Smart with { KeepIdle = KeepIdleSwitch.IsOn });
    }

    private void ClearEvents_Click(object sender, RoutedEventArgs e) => _ = Model.ClearSmartLog();

    /// <summary>候选节点一行：名称、延迟、速度条、速度、切换。</summary>
    private Grid ResultRow(SpeedRow r, string group, bool auto)
    {
        var grid = new Grid { Height = 36, ColumnSpacing = 12 };
        foreach (var w in new[] { new GridLength(1, GridUnitType.Star), GridLength.Auto, new GridLength(120), new GridLength(88), new GridLength(72) })
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = w });

        void Add(FrameworkElement e, int column)
        {
            e.VerticalAlignment = VerticalAlignment.Center;
            Grid.SetColumn(e, column);
            grid.Children.Add(e);
        }

        Add(new TextBlock
        {
            Text = r.Flag.Length > 0 ? $"{r.Flag}  {r.Display}" : r.Display,
            Style = Ui.Style("CaralBody"),
            FontWeight = r.InUse ? FontWeights.SemiBold : FontWeights.Normal,
            TextTrimming = TextTrimming.CharacterEllipsis,
        }, 0);
        Add(new Badge { Text = r.DelayText, Foreground = Ui.QualityBrush(r.DelayQuality), Background = Ui.QualitySoft(r.DelayQuality) }, 1);
        Add(new Bar { Height = 6, CornerRadius = new CornerRadius(3), Fraction = r.Fraction, Foreground = Ui.Brush("CaralAccent") }, 2);
        Add(new TextBlock
        {
            Text = r.SpeedText,
            Style = Ui.Style("CaralMono"),
            TextAlignment = TextAlignment.Right,
            Foreground = Ui.Brush(r.Failed ? "CaralRed" : "CaralText"),
        }, 3);

        if (r.InUse)
        {
            Add(new Badge
            {
                Text = L.T("smart.in_use"),
                Foreground = Ui.Brush("CaralAccentText"),
                Background = Ui.Brush("CaralAccentSoft"),
                HorizontalAlignment = HorizontalAlignment.Right,
            }, 4);
        }
        else if (!r.Failed)
        {
            var label = AppModel.SwitchLabel(auto);
            var use = new Button { Content = label, Style = Ui.Style("CaralLinkButton"), HorizontalAlignment = HorizontalAlignment.Right };
            AutomationProperties.SetName(use, $"{label} {r.Display}");
            use.Click += (_, _) => _ = Model.UseFastest(group, r.Name);
            Add(use, 4);
        }
        return grid;
    }

    private void Smart_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart) _ = Model.SaveSmart(Model.Smart with { Enabled = SmartSwitch.IsOn });
    }

    private void Find_Click(object sender, RoutedEventArgs e) => _ = Model.FindFastest();

    private void CancelFind_Click(object sender, RoutedEventArgs e) => _ = Model.CancelFindFastest();

    private void SaveSpeedUrl_Click(object sender, RoutedEventArgs e) => SaveSpeedUrl();

    private void SpeedUrl_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        SaveSpeedUrl();
    }

    private void SaveSpeedUrl()
    {
        _speedUrl = null; // 保存后按核心规范化的结果重新显示（留空会变成默认地址）
        _ = Model.SaveSmart(Model.Smart with { SpeedUrl = SpeedUrlBox.Text.Trim() });
    }
}
