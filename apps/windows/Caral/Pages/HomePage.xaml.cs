using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;

namespace Caral.Pages;

public sealed partial class HomePage : CaralPage
{
    private bool _syncingMode;

    public HomePage()
    {
        InitializeComponent();
    }

    protected override void OnShown()
    {
        if (Model.IpInfo is null) _ = Model.RefreshIp();
    }

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.History)) DrawChart();
        if (property is nameof(AppModel.Traffic) or nameof(AppModel.History)) RefreshTraffic();
        else Refresh();
    }

    protected override void Refresh()
    {
        Subtitle.Text = Model.StatusSubtitle;
        PowerButton.IsEnabled = !Model.Busy && Model.HasProfiles;
        PowerButton.Style = Model.Connected ? (Style)Application.Current.Resources["AccentButtonStyle"] : null;
        PowerIcon.Glyph = Model.Busy ? "" : "";
        ToolTipService.SetToolTip(PowerButton, L.T(Model.Connected ? "home.tap_disconnect" : "home.tap_connect"));

        var port = Model.Status?.MixedPort ?? Model.Settings?.MixedPort ?? 7890;
        TakeOverText.Text = Model.TakeOver switch
        {
            TakeOver.SystemProxy => $"{L.T("take.system")} · 127.0.0.1:{port}",
            TakeOver.PortOnly => L.T("take.port_hint", port),
            _ => L.T("take.tun"),
        };

        _syncingMode = true;
        ModeButtons.SelectedIndex = Model.Mode switch { ProxyMode.Global => 1, ProxyMode.Direct => 2, _ => 0 };
        _syncingMode = false;
        ModeHint.Text = L.T(Model.Mode switch { ProxyMode.Global => "mode.global_hint", ProxyMode.Direct => "mode.direct_hint", _ => "mode.rule_hint" });

        if (Model.CurrentNode is { } n)
        {
            NodeText.Text = $"{NodeFlag.Flag(n.Name)} {NodeFlag.DisplayName(n.Name)}".Trim();
            NodeDetail.Text = $"{Model.MainGroup?.Name} · {Fmt.NodeKind(n.Kind)} · {Fmt.Delay(n.DelayMs)}";
        }
        else
        {
            NodeText.Text = "—";
            NodeDetail.Text = Model.Connected ? L.T("nodes.no_group") : L.T("nodes.connect_to_test");
        }

        if (Model.CurrentProfile is { } p)
        {
            ProfileText.Text = p.Name;
            ProfileDetail.Text = p.TotalBytes > 0
                ? L.T("subs.used", Fmt.Bytes(p.UsedBytes), Fmt.Bytes(p.TotalBytes))
                : L.T("subs.nodes", p.Nodes);
            ProfileUsage.Visibility = Ui.Show(p.TotalBytes > 0);
            ProfileUsage.Value = p.TotalBytes > 0 ? Math.Clamp((double)p.UsedBytes / p.TotalBytes, 0, 1) : 0;
        }
        else
        {
            ProfileText.Text = "—";
            ProfileDetail.Text = "";
            ProfileUsage.Visibility = Visibility.Collapsed;
        }

        SiteHint.Text = L.T(Model.Connected ? "home.site_hint_proxy" : "home.site_hint_direct");

        if (Model.IpLoading) IpText.Text = L.T("home.ip_loading");
        else if (Model.IpError is { } err) IpText.Text = err;
        else if (Model.IpInfo is { } ip)
        {
            IpText.Text = $"{NodeFlag.FlagForCountry(ip.CountryCode)} {ip.Ip}".Trim();
            var place = string.Join(", ", new[] { ip.City, ip.Region, ip.Country }.Where(x => x.Length > 0).Distinct());
            IpDetail.Text = string.Join(" · ", new[] { place, ip.Isp.Length > 0 ? ip.Isp : ip.Org, L.T("home.ip_source", ip.Source) }.Where(x => x.Length > 0));
        }
        RefreshTraffic();
    }

    private void RefreshTraffic()
    {
        var t = Model.Traffic;
        UpSpeed.Text = Fmt.Speed(t.Up);
        DownSpeed.Text = Fmt.Speed(t.Down);
        SessionTotal.Text = $"↑ {Fmt.Bytes(t.TotalUp)}  ↓ {Fmt.Bytes(t.TotalDown)}";
        ActiveConns.Text = t.ActiveConnections.ToString();
        ChartLegendUp.Text = $"{L.T("home.upload")} {Fmt.Speed(t.Up)}";
        ChartLegendDown.Text = $"{L.T("home.download")} {Fmt.Speed(t.Down)}";
        if (Model.Connected) Subtitle.Text = Model.StatusSubtitle;
    }

    private void Chart_SizeChanged(object sender, SizeChangedEventArgs e) => DrawChart();

    /// <summary>上传、下载两条折线，纵轴按最近两分钟的最大值缩放。</summary>
    private void DrawChart()
    {
        var w = ChartHost.ActualWidth;
        var h = ChartHost.ActualHeight;
        if (w <= 0 || h <= 0) return;
        var hist = Model.History;
        var max = Math.Max(1024, hist.Max(s => Math.Max(s.Up, s.Down)));
        PointCollection Line(Func<TrafficSample, double> v)
        {
            var pts = new PointCollection();
            for (var i = 0; i < hist.Count; i++)
                pts.Add(new Point(w * i / Math.Max(1, hist.Count - 1), h - 2 - (h - 4) * v(hist[i]) / max));
            return pts;
        }
        UpLine.Points = Line(s => s.Up);
        DownLine.Points = Line(s => s.Down);
    }

    private void Power_Click(object sender, RoutedEventArgs e) => _ = Model.ToggleConnect();

    private void Mode_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncingMode || ModeButtons.SelectedIndex < 0) return;
        var m = ModeButtons.SelectedIndex switch { 1 => ProxyMode.Global, 2 => ProxyMode.Direct, _ => ProxyMode.Rule };
        if (m != Model.Mode) _ = Model.SetMode(m);
    }

    private void OpenNodes_Click(object sender, RoutedEventArgs e) => Go(Tab.Nodes);
    private void OpenSubs_Click(object sender, RoutedEventArgs e) => Go(Tab.Subscriptions);
    private void TestAll_Click(object sender, RoutedEventArgs e) => _ = Model.TestAllSites();
    private void RefreshIp_Click(object sender, RoutedEventArgs e) => _ = Model.RefreshIp();

    private void Site_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is SiteRow r) _ = Model.TestOneSite(r.Site);
    }

    private void RemoveSite_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string url }) Model.RemoveSite(url);
    }

    private void AddSite_Click(object sender, RoutedEventArgs e)
    {
        Model.AddSite(SiteName.Text, SiteUrl.Text);
        SiteName.Text = SiteUrl.Text = "";
        AddSiteFlyout.Hide();
    }
}
