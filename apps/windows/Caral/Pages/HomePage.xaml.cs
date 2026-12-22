using System.Collections.Specialized;
using Caral.Controls;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Animation;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.System;
using Windows.UI;

namespace Caral.Pages;

/// <summary>连接首页（对应 macOS 版 HomeView.swift）。</summary>
public sealed partial class HomePage : CaralPage
{
    /// <summary>出口 IP 自动刷新间隔（仅首页显示期间）。</summary>
    private static readonly TimeSpan IpInterval = TimeSpan.FromMinutes(5);

    /// <summary>网站图标缓存：null 表示取不到（用首字母）。整个进程共用，页面重建（切换语言 / 主题）后不重新下载。</summary>
    private static readonly Dictionary<string, ImageSource?> IconCache = [];
    private static readonly HashSet<string> IconLoading = [];

    /// <summary>出口 IP 最近一次查询成功的时间（模型里没有这个值，由页面记录）。</summary>
    private static DateTimeOffset? _ipUpdatedAt;

    private readonly DispatcherTimer _ipTimer = new() { Interval = IpInterval };
    /// <summary>当前显示的网站图标块 → 网站地址（图标下载完成后据此更新）。</summary>
    private readonly Dictionary<Grid, string> _logos = [];
    private readonly Storyboard _pulse;
    private bool _pulsing;
    private bool? _lastConnected;
    private bool _ipRevealed;
    private bool _wasIpLoading;
    private Brush? _areaBrush;

    public HomePage()
    {
        InitializeComponent();
        _pulse = (Storyboard)Resources["PulseStoryboard"];

        ModeSegments.SetItems(
        [
            new SegmentItem { Text = L.T("mode.rule"), Icon = "split", Value = ProxyMode.Rule },
            new SegmentItem { Text = L.T("mode.global"), Icon = "globe", Value = ProxyMode.Global },
            new SegmentItem { Text = L.T("mode.direct"), Icon = "arrowRight", Value = ProxyMode.Direct },
        ]);
        ModeSegments.SelectionChanged += Mode_SelectionChanged;

        // 接管方式：Windows 版目前只有系统代理与仅本地端口（与设置页一致）；虚拟网卡在平台支持时才出现
        var takes = new List<SegmentItem>();
        if (Model.Features.SystemProxy) takes.Add(new SegmentItem { Text = L.T("take.system"), Icon = "monitor", Value = TakeOver.SystemProxy });
        if (Model.Features.Helper || Model.Features.TunFd) takes.Add(new SegmentItem { Text = L.T("take.tun"), Icon = "route", Value = TakeOver.Tun });
        takes.Add(new SegmentItem { Text = L.T("take.port"), Icon = "hash", Value = TakeOver.PortOnly });
        TakeSegments.SetItems(takes);
        TakeSegments.SelectionChanged += Take_SelectionChanged;

        RangeBadge.Text = L.T("home.traffic_range", AppModel.HistorySeconds / 60);

        _ipTimer.Tick += (_, _) => _ = Model.RefreshIp();
        Loaded += (_, _) =>
        {
            Model.Sites.CollectionChanged += Sites_CollectionChanged;
            _ipTimer.Start();
        };
        Unloaded += (_, _) =>
        {
            Model.Sites.CollectionChanged -= Sites_CollectionChanged;
            _ipTimer.Stop();
            _pulse.Stop();
            _pulsing = false;
        };
    }

    // ---------- x:Bind 用的小函数 ----------

    /// <summary>网站名首字母（取不到图标时显示）。</summary>
    public static string Initial(string name)
    {
        var s = name.Trim();
        if (s.Length == 0) return "?";
        var n = char.IsHighSurrogate(s[0]) && s.Length > 1 ? 2 : 1;
        return s[..n].ToUpperInvariant();
    }

    /// <summary>测完（成功或失败）显示结果角标。</summary>
    public static Visibility ShowResult(Quality q, bool testing) => Ui.Show(!testing && q != Quality.None);

    /// <summary>还没测过时显示「测试」。</summary>
    public static Visibility ShowIdle(Quality q, bool testing) => Ui.Show(!testing && q == Quality.None);

    // ---------- 刷新 ----------

    protected override void OnShown()
    {
        if (Model.IpInfo is null) _ = Model.RefreshIp();
    }

    protected override void OnModelChanged(string property)
    {
        switch (property)
        {
            case nameof(AppModel.History):
                DrawChart();
                break;
            case nameof(AppModel.Traffic):
                RefreshTraffic();
                break;
            case nameof(AppModel.IpLoading):
                // 一次查询结束且成功：记下更新时间
                if (_wasIpLoading && !Model.IpLoading && Model.IpError is null && Model.IpInfo is not null)
                    _ipUpdatedAt = DateTimeOffset.Now;
                _wasIpLoading = Model.IpLoading;
                RefreshIpCard();
                break;
            case nameof(AppModel.IpInfo) or nameof(AppModel.IpError):
                RefreshIpCard();
                break;
            // 派生属性（Connected、Mode、CurrentNode…）随这些属性一起通知，只在源属性变化时刷新一次
            case nameof(AppModel.Status) or nameof(AppModel.Settings) or nameof(AppModel.Profiles)
                or nameof(AppModel.Groups) or nameof(AppModel.Busy):
                RefreshStatus();
                break;
        }
    }

    protected override void Refresh()
    {
        _wasIpLoading = Model.IpLoading;
        RefreshStatus();
        RefreshTraffic();
        RefreshSites();
        RefreshIpCard();
        DrawChart();
    }

    /// <summary>页头、连接按钮、当前节点、模式与接管方式。</summary>
    private void RefreshStatus()
    {
        var on = Model.Connected;
        var busy = Model.Busy;

        // 连接状态变化时出口会变：立即重新查询出口 IP
        if (_lastConnected is { } was && was != on) _ = Model.RefreshIp();
        _lastConnected = on;

        TitleText.Text = Model.StatusTitle;
        Subtitle.Text = Model.StatusSubtitle;

        if (Model.CurrentProfile is { } p)
        {
            ProfileButton.Visibility = Visibility.Visible;
            var more = Model.ActiveProfiles.Count - 1;
            ProfileText.Text = more > 0 ? $"{p.Name} +{more}" : p.TotalBytes > 0
                ? L.T("home.sub_left", p.Name, Fmt.Bytes(p.TotalBytes - Math.Min(p.UsedBytes, p.TotalBytes)))
                : p.Name;
        }
        else
        {
            ProfileButton.Visibility = Visibility.Collapsed;
        }

        // 连接按钮：未连接为浅色圆盘，已连接为紫色实心并带呼吸光环
        var action = L.T(busy
            ? (on ? "home.disconnecting" : "home.connecting")
            : (on ? "home.tap_disconnect" : "home.tap_connect"));
        PowerButton.IsEnabled = !busy && Model.HasProfiles;
        ToolTipService.SetToolTip(PowerButton, action);
        AutomationProperties.SetName(PowerButton, action);
        PowerRing.Stroke = Ui.Brush(on ? "CaralAccentLine" : "CaralStroke");
        PowerDisc.Fill = Ui.Brush(on ? "CaralAccent" : "CaralInset");
        PowerDisc.StrokeThickness = on ? 0 : 1;
        var glyph = Ui.Brush(on ? "CaralOnAccent" : "CaralText2");
        PowerIcon.Foreground = glyph;
        PowerIcon.Visibility = Ui.Show(!busy);
        PowerBusy.Foreground = glyph;
        PowerBusy.IsActive = busy;
        PowerBusy.Visibility = Ui.Show(busy);
        if (on && !_pulsing)
        {
            _pulse.Begin();
            _pulsing = true;
        }
        else if (!on && _pulsing)
        {
            _pulse.Stop();
            _pulsing = false;
        }

        // 当前节点：主分组正在用的节点
        var group = Model.MainGroup;
        var now = group?.Now is { Length: > 0 } n ? n : null;
        var flag = now is null ? null : Model.NodeFlagOf(now);
        NodeFlagText.Text = flag ?? "";
        NodeFlagText.Visibility = Ui.Show(flag is not null);
        NodeName.Text = now is null ? "—" : NodeFlag.DisplayName(now);
        NodeBadges.Visibility = Ui.Show(group is not null);
        if (group is not null)
        {
            var ms = Model.CurrentNode?.DelayMs;
            var q = QualityOf.Delay(ms);
            NodeDelayBadge.Visibility = Ui.Show(now is not null);
            NodeDelayBadge.Text = Fmt.Delay(ms);
            NodeDelayBadge.Foreground = Ui.QualityBrush(q);
            NodeDelayBadge.Background = Ui.QualitySoft(q);
            // 只有一个线路分组时，它的名字（多为「手动选择」）没有信息量
            NodeGroupBadge.Visibility = Ui.Show(Model.SelectableGroups.Skip(1).Any());
            NodeGroupBadge.Text = group.Name;
            NodesPage.SetSmartTag(NodeSmartBadge, Model, group);
        }
        NodeHint.Text = group is null ? L.T(on ? "nodes.no_group" : "nodes.connect_to_test") : "";
        NodeHint.Visibility = Ui.Show(group is null);

        int port = Model.Settings is { MixedPort: > 0 } st ? st.MixedPort : Model.Status?.MixedPort ?? 7890;
        ProxyAddress.Text = $"127.0.0.1:{port}";

        // 代理模式、接管方式（SelectionChanged 只在用户点选时触发，这里同步不会回调）
        ModeSegments.SelectedIndex = IndexOf(ModeSegments, Model.Mode);
        ToolTipService.SetToolTip(ModeSegments, L.T(Model.Mode switch
        {
            ProxyMode.Global => "mode.global_hint",
            ProxyMode.Direct => "mode.direct_hint",
            _ => "mode.rule_hint",
        }));
        TakeSegments.SelectedIndex = IndexOf(TakeSegments, Model.TakeOver);
        TakeSegments.IsEnabled = Model.Settings is not null && !busy;
        ToolTipService.SetToolTip(TakeSegments, Model.TakeOver switch
        {
            TakeOver.Tun => L.T("take.tun_hint"),
            TakeOver.PortOnly => L.T("take.port_hint", port),
            _ => L.T("take.system_hint"),
        });

        SiteHint.Text = L.T(on ? "home.site_hint_proxy" : "home.site_hint_direct");
    }

    private static int IndexOf(Segmented s, object value)
    {
        for (var i = 0; i < s.Items.Count; i++)
            if (Equals(s.Items[i].Value, value)) return i;
        return -1;
    }

    /// <summary>统计格子：未连接时速率、连接数、内存显示「—」，本次流量照常显示。</summary>
    private void RefreshTraffic()
    {
        var t = Model.Traffic;
        var on = Model.Connected;
        SetParts(DownSpeedValue, DownSpeedUnit, on ? Fmt.SpeedParts(t.Down) : ("—", ""));
        SetParts(UpSpeedValue, UpSpeedUnit, on ? Fmt.SpeedParts(t.Up) : ("—", ""));
        ConnsValue.Text = on ? t.ActiveConnections.ToString() : "—";
        SetParts(TotalDownValue, TotalDownUnit, Fmt.BytesParts(t.TotalDown));
        SetParts(TotalUpValue, TotalUpUnit, Fmt.BytesParts(t.TotalUp));
        SetParts(MemoryValue, MemoryUnit, on && t.Memory > 0 ? Fmt.BytesParts(t.Memory) : ("—", ""));
        UpdateIpMeta(); // 「x 分钟前更新」随时间变化
    }

    private static void SetParts(TextBlock value, TextBlock unit, (string Value, string Unit) parts)
    {
        value.Text = parts.Value;
        unit.Text = parts.Unit;
        unit.Visibility = Ui.Show(parts.Unit.Length > 0);
    }

    // ---------- 流量曲线 ----------

    private void Chart_SizeChanged(object sender, SizeChangedEventArgs e) => DrawChart();

    /// <summary>
    /// 上下行曲线共用一个刻度：纵轴约 3 个刻度（0 与若干整齐的速率），横轴按整分钟标时间，网格线为虚线。
    /// </summary>
    private void DrawChart()
    {
        var w = ChartHost.ActualWidth;
        var h = ChartHost.ActualHeight;
        var hist = Model.History;
        if (w <= 0 || h <= 0 || hist.Count == 0) return;

        var active = Model.Connected;
        var peak = Math.Max(16 * 1024, hist.Max(s => Math.Max(s.Up, s.Down))) * 1.15;
        var step = NiceStep(peak / 3);
        var stroke = Ui.Brush("CaralStroke");
        var axisBrush = Ui.Brush("CaralStrokeStrong");
        var labelBrush = Ui.Brush("CaralText3");
        ChartAxes.Children.Clear();

        // 纵轴文字：先量出最宽的，决定左侧留白
        var ticks = new List<(double Value, TextBlock Label)>();
        for (var i = 0; i <= 10; i++)
        {
            var v = step * i;
            if (v > peak) break;
            var tb = AxisLabel(v <= 0 ? "0" : Fmt.Speed((ulong)v), labelBrush);
            ticks.Add((v, tb));
        }
        var gutter = ticks.Max(t => t.Label.DesiredSize.Width) + 8;
        const double top = 6;
        const double bottomGap = 20;
        var plotBottom = h - bottomGap;
        var plotW = w - gutter;
        if (plotW <= 10 || plotBottom <= top) return;
        double Y(double v) => plotBottom - (plotBottom - top) * Math.Clamp(v / peak, 0, 1);

        foreach (var (v, label) in ticks)
        {
            var y = Y(v);
            ChartAxes.Children.Add(HLine(gutter, w, y, v <= 0 ? axisBrush : stroke, dashed: v > 0));
            Canvas.SetLeft(label, gutter - 8 - label.DesiredSize.Width);
            Canvas.SetTop(label, y - label.DesiredSize.Height / 2);
            ChartAxes.Children.Add(label);
        }

        // 横轴：整分钟
        var t0 = hist[0].Time;
        var tN = hist[^1].Time;
        var span = Math.Max(1, (tN - t0).TotalSeconds);
        double X(DateTimeOffset t) => gutter + plotW * Math.Clamp((t - t0).TotalSeconds / span, 0, 1);
        var minute = new DateTimeOffset(t0.Year, t0.Month, t0.Day, t0.Hour, t0.Minute, 0, t0.Offset);
        if (minute < t0) minute = minute.AddMinutes(1);
        for (; minute <= tN; minute = minute.AddMinutes(1))
        {
            var x = X(minute);
            var line = new Line { X1 = x, X2 = x, Y1 = top, Y2 = plotBottom, Stroke = stroke, StrokeThickness = 1, StrokeDashArray = new DoubleCollection { 3, 3 } };
            ChartAxes.Children.Add(line);
            var label = AxisLabel(minute.ToLocalTime().ToString("HH:mm"), labelBrush);
            Canvas.SetLeft(label, Math.Clamp(x - label.DesiredSize.Width / 2, gutter, Math.Max(gutter, w - label.DesiredSize.Width)));
            Canvas.SetTop(label, plotBottom + 4);
            ChartAxes.Children.Add(label);
        }

        // 曲线
        var down = new PointCollection();
        var up = new PointCollection();
        foreach (var s in hist)
        {
            var x = X(s.Time);
            down.Add(new Point(x, Y(s.Down)));
            up.Add(new Point(x, Y(s.Up)));
        }
        var area = new PointCollection();
        foreach (var p in down) area.Add(p);
        area.Add(new Point(X(tN), Y(0)));
        area.Add(new Point(X(t0), Y(0)));

        DownArea.Points = area;
        DownArea.Fill = _areaBrush ??= AreaBrush();
        DownLine.Points = down;
        UpLine.Points = up;
        DownLine.Stroke = active ? Ui.Brush("CaralAccent") : axisBrush;
        UpLine.Stroke = active ? Ui.Brush("CaralAmberFill") : axisBrush;
    }

    /// <summary>下载面积：紫色由上到下渐隐（颜色取自 CaralAccent，不写死）。</summary>
    private static Brush AreaBrush()
    {
        var c = Ui.Brush("CaralAccent") is SolidColorBrush b ? b.Color : default;
        var brush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(0, 1) };
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(71, c.R, c.G, c.B), Offset = 0 });
        brush.GradientStops.Add(new GradientStop { Color = Color.FromArgb(5, c.R, c.G, c.B), Offset = 1 });
        return brush;
    }

    private static TextBlock AxisLabel(string text, Brush foreground)
    {
        var tb = new TextBlock { Text = text, Style = Ui.Style("CaralCaption"), FontWeight = Microsoft.UI.Text.FontWeights.Normal, Foreground = foreground };
        tb.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
        return tb;
    }

    private static Line HLine(double x1, double x2, double y, Brush brush, bool dashed)
    {
        var l = new Line { X1 = x1, X2 = x2, Y1 = y, Y2 = y, Stroke = brush, StrokeThickness = 1 };
        if (dashed) l.StrokeDashArray = new DoubleCollection { 3, 3 };
        return l;
    }

    /// <summary>整齐的刻度间隔：1 / 2 / 5 × 10ⁿ（按 B、KB、MB 为单位取整）。</summary>
    private static double NiceStep(double raw)
    {
        var unit = raw >= 1_048_576 ? 1_048_576.0 : raw >= 1024 ? 1024.0 : 1.0;
        var x = Math.Max(raw / unit, 1e-9);
        var mag = Math.Pow(10, Math.Floor(Math.Log10(x)));
        var n = x / mag;
        var nice = n < 1.5 ? 1 : n < 3 ? 2 : n < 7 ? 5 : 10;
        return Math.Max(1, nice * mag * unit);
    }

    // ---------- 自适应布局 ----------

    /// <summary>主控卡片：三栏放不下（节点栏不足 200）时，模式与接管方式换到第二行左对齐。</summary>
    private void ControlGrid_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        var need = PowerButton.Width + ControlGrid.ColumnSpacing * 2 + 200 + ControlsPanel.DesiredSize.Width;
        var row = e.NewSize.Width >= need;
        Grid.SetRow(ControlsPanel, row ? 0 : 1);
        Grid.SetColumn(ControlsPanel, row ? 2 : 0);
        Grid.SetColumnSpan(ControlsPanel, row ? 1 : 3);
        ControlsPanel.HorizontalAlignment = row ? HorizontalAlignment.Right : HorizontalAlignment.Left;
        ControlGrid.RowSpacing = row ? 0 : 16;
    }

    /// <summary>统计格子：宽时 3 列（速率 / 速率 / 连接，下载 / 上传 / 内存），窄时 2 列。</summary>
    private void StatGrid_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        var cols = e.NewSize.Width >= 600 ? 3 : 2;
        if (cols == StatGrid.ColumnDefinitions.Count) return;
        FrameworkElement[] order = cols == 3
            ? [StatDown, StatUp, StatConns, StatTotalDown, StatTotalUp, StatMemory]
            : [StatDown, StatUp, StatTotalDown, StatTotalUp, StatConns, StatMemory];
        // 按列数重建行列定义（空行 / 空列也会多出一份间距，所以不用宽度 0 的列）
        StatGrid.ColumnDefinitions.Clear();
        StatGrid.RowDefinitions.Clear();
        for (var i = 0; i < cols; i++) StatGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        for (var i = 0; i < order.Length / cols; i++) StatGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        for (var i = 0; i < order.Length; i++)
        {
            Grid.SetRow(order[i], i / cols);
            Grid.SetColumn(order[i], i % cols);
        }
    }

    /// <summary>网站测试与出口 IP：够宽时并排（等高），否则上下排列。</summary>
    private void InfoGrid_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        var wide = e.NewSize.Width >= 680;
        InfoGrid.ColumnDefinitions[1].Width = wide ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
        InfoGrid.ColumnSpacing = wide ? 16 : 0;
        InfoGrid.RowSpacing = wide ? 0 : 16;
        Grid.SetRow(IpCard, wide ? 0 : 1);
        Grid.SetColumn(IpCard, wide ? 1 : 0);
    }

    // ---------- 连接、模式、接管方式 ----------

    private void Power_Click(object sender, RoutedEventArgs e) => _ = Model.ToggleConnect();

    private void Mode_SelectionChanged(object? sender, int index)
    {
        if (ModeSegments.SelectedItem?.Value is ProxyMode m && m != Model.Mode) _ = Model.SetMode(m);
    }

    /// <summary>切换接管方式：与设置页相同，连同端口、局域网、自动连接一起保存（连接中时核心按需重连）。</summary>
    private void Take_SelectionChanged(object? sender, int index)
    {
        if (TakeSegments.SelectedItem?.Value is not TakeOver t || Model.Settings is not { } s)
        {
            RefreshStatus();
            return;
        }
        if (t != s.TakeOver) _ = Model.SaveSettings(s.MixedPort, s.AllowLan, t, s.AutoConnect);
    }

    private void OpenNodes_Click(object sender, RoutedEventArgs e) => Go(Tab.Nodes);
    private void OpenSubs_Click(object sender, RoutedEventArgs e) => Go(Tab.Subscriptions);

    // ---------- 网站测试 ----------

    private void Sites_CollectionChanged(object? sender, NotifyCollectionChangedEventArgs e) => RefreshSites();

    private void RefreshSites()
    {
        var empty = Model.Sites.Count == 0;
        SiteEmpty.Visibility = Ui.Show(empty);
        SiteRepeater.Visibility = Ui.Show(!empty);
    }

    private TestSite? SiteOf(object sender) =>
        sender is FrameworkElement { Tag: string url } ? Model.Sites.FirstOrDefault(r => r.Url == url)?.Site : null;

    private void TestAll_Click(object sender, RoutedEventArgs e) => _ = Model.TestAllSites();

    private void SiteTile_Click(object sender, RoutedEventArgs e)
    {
        if (SiteOf(sender) is { } s) _ = Model.TestOneSite(s);
    }

    private void TestSite_Click(object sender, RoutedEventArgs e)
    {
        if (SiteOf(sender) is { } s) _ = Model.TestOneSite(s);
    }

    private void RemoveSite_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string url }) Model.RemoveSite(url);
    }

    private void AddSiteFlyout_Opened(object sender, object e)
    {
        AddSiteButton.IsEnabled = SiteUrl.Text.Trim().Length > 0;
        SiteName.Focus(FocusState.Programmatic);
    }

    private void SiteUrl_TextChanged(object sender, TextChangedEventArgs e) =>
        AddSiteButton.IsEnabled = SiteUrl.Text.Trim().Length > 0;

    private void SiteUrl_KeyDown(object sender, Microsoft.UI.Xaml.Input.KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter || SiteUrl.Text.Trim().Length == 0) return;
        e.Handled = true;
        AddSite();
    }

    private void AddSite_Click(object sender, RoutedEventArgs e) => AddSite();

    private void CancelAddSite_Click(object sender, RoutedEventArgs e) => AddSiteFlyout.Hide();

    private void AddSite()
    {
        Model.AddSite(SiteName.Text, SiteUrl.Text);
        SiteName.Text = SiteUrl.Text = "";
        AddSiteFlyout.Hide();
    }

    /// <summary>网站格子换了数据（新建或复用）：显示已缓存的图标，没有就去取。</summary>
    private void SiteLogo_DataContextChanged(FrameworkElement sender, DataContextChangedEventArgs args)
    {
        if (sender is not Grid logo || args.NewValue is not SiteRow row) return;
        _logos[logo] = row.Url;
        ApplyLogo(logo, row.Url);
        if (!IconCache.ContainsKey(row.Url)) _ = LoadIcon(row.Url);
    }

    /// <summary>图标块：第 0 个子元素是首字母，第 1 个是白底图标（结构见 HomePage.xaml）。</summary>
    private static void ApplyLogo(Grid logo, string url)
    {
        if (logo.Children.Count < 2 || logo.Children[1] is not Grid host || host.Children.FirstOrDefault() is not Border { Child: Image img }) return;
        var src = IconCache.GetValueOrDefault(url);
        img.Source = src;
        host.Visibility = Ui.Show(src is not null);
        logo.Children[0].Visibility = Ui.Show(src is null);
    }

    private async Task LoadIcon(string url)
    {
        if (!IconLoading.Add(url)) return;
        ImageSource? src = null;
        try
        {
            if (await Model.SiteIcon(url) is { Length: > 0 } bytes)
            {
                var bmp = new BitmapImage { DecodePixelWidth = 44 };
                using var ms = new MemoryStream(bytes);
                await bmp.SetSourceAsync(ms.AsRandomAccessStream());
                src = bmp;
            }
        }
        catch (Exception)
        {
            src = null; // 格式不认识或下载失败：用首字母
        }
        IconLoading.Remove(url);
        IconCache[url] = src;
        foreach (var (logo, u) in _logos)
            if (u == url) ApplyLogo(logo, url);
    }

    // ---------- 出口 IP ----------

    private void RefreshIp_Click(object sender, RoutedEventArgs e) => _ = Model.RefreshIp();

    private void RevealIp_Click(object sender, RoutedEventArgs e)
    {
        _ipRevealed = !_ipRevealed;
        UpdateIpAddress();
    }

    private void RefreshIpCard()
    {
        var loading = Model.IpLoading;
        IpBusy.IsActive = loading;
        IpBusy.Visibility = Ui.Show(loading);
        IpRefreshButton.Visibility = Ui.Show(!loading);

        var info = Model.IpInfo;
        var err = Model.IpError;
        IpBody.Visibility = Ui.Show(info is not null);
        IpErrorPanel.Visibility = Ui.Show(info is null && err is not null);
        IpLoadingText.Visibility = Ui.Show(info is null && err is null);
        IpErrorText.Text = err ?? "";
        if (info is null)
        {
            UpdateIpMeta();
            return;
        }

        var flag = NodeFlag.FlagForCountry(info.CountryCode);
        IpFlag.Text = flag ?? "";
        IpFlag.Visibility = Ui.Show(flag is not null);
        IpCountry.Text = info.Country.Length > 0 ? info.Country : "—";
        UpdateIpAddress();

        IpRows.Children.Clear();
        IpRows.RowDefinitions.Clear();
        var location = string.Join(", ", new[] { info.City, info.Region }.Where(x => x.Length > 0).Distinct());
        var rows = new List<(string Label, string Value)>
        {
            (L.T("home.ip_asn"), info.Asn),
            (L.T("home.ip_isp"), info.Isp),
        };
        if (info.Org != info.Isp) rows.Add((L.T("home.ip_org"), info.Org));
        rows.Add((L.T("home.ip_location"), location));
        rows.Add((L.T("home.ip_timezone"), info.Timezone));
        for (var i = 0; i < rows.Count; i++)
        {
            IpRows.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            var label = new TextBlock { Text = rows[i].Label, Style = Ui.Style("CaralFootnote"), TextWrapping = TextWrapping.NoWrap, VerticalAlignment = VerticalAlignment.Center };
            var value = rows[i].Value.Length > 0 ? rows[i].Value : "—";
            var text = new TextBlock { Text = value, Style = Ui.Style("CaralBody"), IsTextSelectionEnabled = true, VerticalAlignment = VerticalAlignment.Center };
            if (rows[i].Value.Length > 0) ToolTipService.SetToolTip(text, value);
            Grid.SetRow(label, i);
            Grid.SetRow(text, i);
            Grid.SetColumn(text, 1);
            IpRows.Children.Add(label);
            IpRows.Children.Add(text);
        }
        UpdateIpMeta();
    }

    /// <summary>IP 默认用圆点遮住，点眼睛图标显示 / 隐藏。</summary>
    private void UpdateIpAddress()
    {
        var ip = Model.IpInfo?.Ip ?? "";
        IpAddress.Text = _ipRevealed ? ip : new string('•', 10);
        IpAddress.IsTextSelectionEnabled = _ipRevealed;
        IpRevealIcon.Icon = _ipRevealed ? "eyeOff" : "eye";
        var tip = L.T(_ipRevealed ? "home.ip_hide" : "home.ip_show");
        ToolTipService.SetToolTip(IpRevealButton, tip);
        AutomationProperties.SetName(IpRevealButton, tip);
    }

    /// <summary>底部：来源 · 更新时间。</summary>
    private void UpdateIpMeta()
    {
        if (Model.IpInfo is not { } info)
        {
            IpMeta.Visibility = Visibility.Collapsed;
            return;
        }
        var parts = new List<string> { L.T("home.ip_source", info.Source) };
        if (_ipUpdatedAt is { } at) parts.Add(L.T("home.ip_updated", Fmt.Relative(at.ToUnixTimeSeconds())));
        IpMeta.Text = string.Join("  ·  ", parts);
        IpMeta.Visibility = Visibility.Visible;
    }
}
