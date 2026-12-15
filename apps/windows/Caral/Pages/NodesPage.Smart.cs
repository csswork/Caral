using Caral.Controls;
using Caral.Core;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Caral.Pages;

/// <summary>节点页的「智能选路」标签：总开关、找最快节点、候选对比与参数（对应 macOS 版 SmartRoutingView.swift）。</summary>
public sealed partial class NodesPage
{
    /// <summary>当前标签：本次运行内记住。</summary>
    private static bool s_smart;

    /// <summary>代码同步开关状态时不当作用户操作。</summary>
    private bool _syncingSmart;
    private string? _speedUrl;
    private IReadOnlyList<SpeedRow>? _speedRows;
    private IReadOnlyList<RegionRow>? _smartRegions;
    private IReadOnlyList<RegionRow>? _autoRegions;
    private IReadOnlyList<SwitchRow>? _switchRows;
    private string[]? _parallelSites;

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
        ParallelSwitch.IsOn = Model.Smart.Parallel;
        RememberSwitch.IsOn = Model.Smart.Remember;
        var policy = Model.SmartGroupOf(Model.CurrentGroup);
        GroupAutoSwitch.IsOn = policy is { Pinned: false };
        _syncingSmart = false;
        SmartSwitch.IsEnabled = AutoBestSwitch.IsEnabled = FailoverSwitch.IsEnabled = ParallelSwitch.IsEnabled = RememberSwitch.IsEnabled = !Model.SavingSmart;
        RememberBox.Visibility = Ui.Show(Model.Smart.AutoBest);
        NetworksText.Text = Model.NetworksText;
        NetworksBox.Visibility = Ui.Show(Model.Smart.Remember && Model.SmartStatus.Networks > 0);
        SmartFeatures.Visibility = Ui.Show(Model.Smart.Enabled);
        RefreshParallel();
        RefreshCurrent(policy is not null);
        SmartRow.Hint = L.T(Model.Smart.Enabled ? "smart.on_hint" : "smart.off_hint");
        if (_speedUrl != Model.Smart.SpeedUrl)
        {
            _speedUrl = Model.Smart.SpeedUrl;
            SpeedUrlBox.Text = _speedUrl;
        }

        // 找最快节点
        var regions = Model.SmartRegionRows;
        if (_smartRegions is null || !_smartRegions.SequenceEqual(regions))
        {
            _smartRegions = regions;
            BuildRegionChips(SmartRegionPanel, regions, code => Model.SmartRegion = code);
        }
        SmartRegionBox.Visibility = Ui.Show(regions.Count > 0);
        FindButton.IsEnabled = Model.CurrentGroup is not null && !Model.SavingSmart;
        FindButton.Visibility = Ui.Show(!Model.FindingFastest);
        CancelFindButton.Visibility = Ui.Show(Model.FindingFastest);
        FindProgress.Visibility = Ui.Show(Model.FindingFastest);
        var (text, fraction) = Model.SpeedProgressView;
        FindProgressText.Text = text;
        FindProgressBar.Fraction = fraction;

        // 最近一次结果
        var report = Model.SpeedReports.FirstOrDefault();
        ResultCard.Visibility = Ui.Show(report is not null);
        if (report is null) return;
        ResultMeta.Text = AppModel.SpeedMeta(report);
        ResultVerdict.Text = AppModel.SpeedVerdict(report);
        ResultNote.Text = Model.SpeedNote;
        var rows = Model.SpeedRows;
        if (_speedRows is not null && _speedRows.SequenceEqual(rows)) return; // 每秒刷新时不重建，免得焦点闪动
        _speedRows = rows;
        ResultRows.Children.Clear();
        foreach (var r in rows) ResultRows.Children.Add(ResultRow(r, report.Group));
    }

    /// <summary>当前节点、自动选择的范围、时间线与切换记录。</summary>
    private void RefreshCurrent(bool hasPolicy)
    {
        var now = Model.SmartLeaf?.Now ?? "";
        CurrentNode.Text = string.Join(" ", new[] { NodeFlag.Flag(now), NodeFlag.DisplayName(now) }.Where(x => !string.IsNullOrEmpty(x)));
        SetSmartTag(CurrentTag, Model, Model.CurrentGroup);
        GroupAutoRow.Visibility = Ui.Show(Model.AutoBest && hasPolicy && AppModel.RegionsOf(Model.SmartLeaf).Count > 0);

        var regions = Model.AutoRegionRows;
        if (_autoRegions is null || !_autoRegions.SequenceEqual(regions))
        {
            _autoRegions = regions;
            BuildRegionChips(AutoRegionPanel, regions, code =>
            {
                if (Model.SmartLeaf is { } leaf) _ = Model.SetGroupPolicy(leaf.Name, false, code);
            });
        }
        AutoRegionBox.Visibility = Ui.Show(regions.Count > 0);

        TimelineBox.Visibility = Ui.Show(Model.Smart.Enabled);
        EventsCard.Visibility = Ui.Show(Model.Smart.Enabled);
        if (!Model.Smart.Enabled) return;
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

    private void GroupAuto_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncingSmart && Model.SmartLeaf is { } leaf && Model.SmartGroupOf(leaf) is { } p)
            _ = Model.SetGroupPolicy(leaf.Name, !GroupAutoSwitch.IsOn, p.Region);
    }

    private void ClearEvents_Click(object sender, RoutedEventArgs e) => _ = Model.ClearSmartLog();

    /// <summary>候选节点一行：名称、延迟、速度条、速度、切换。</summary>
    private Grid ResultRow(SpeedRow r, string group)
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
            var use = new Button { Content = L.T("smart.use"), Style = Ui.Style("CaralLinkButton"), HorizontalAlignment = HorizontalAlignment.Right };
            AutomationProperties.SetName(use, $"{L.T("smart.use")} {r.Display}");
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
