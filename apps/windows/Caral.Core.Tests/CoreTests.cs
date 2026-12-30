using System.Collections.ObjectModel;
using System.Globalization;
using Caral.Core;
using Caral.Ffi;
using Xunit;

namespace Caral.Core.Tests;

/// <summary>语言包：与 macOS / 安卓版相同的回退与单复数规则，Windows 改写覆盖共用文案。</summary>
public class LocalizerTests
{
    private static Localizer Load(string pref = "zh-Hans") =>
        Localizer.Load(
            [Path.Combine(AppContext.BaseDirectory, "i18n"), Path.Combine(AppContext.BaseDirectory, "i18n-windows")],
            pref,
            CultureInfo.GetCultureInfo("en-US"));

    [Fact]
    public void FallsBackAndFormats()
    {
        var l = Load();
        Assert.Equal("zh-Hans", l.Code);
        Assert.Equal("161 个节点", l.Text("subs.nodes", 161));
        Assert.Equal("no.such.key", l.Text("no.such.key"));
        // Windows 改写覆盖了「钥匙串」
        Assert.Contains("凭据管理器", l.Text("error.secret", "x"));
        Assert.Contains(l.Languages, x => x.Code == "en");
    }

    [Fact]
    public void FollowsSystemLanguage()
    {
        var l = Localizer.Load(
            [Path.Combine(AppContext.BaseDirectory, "i18n")], Localizer.System, CultureInfo.GetCultureInfo("zh-CN"));
        Assert.Equal("zh-Hans", l.Code);
        l = Localizer.Load(
            [Path.Combine(AppContext.BaseDirectory, "i18n")], Localizer.System, CultureInfo.GetCultureInfo("fr-FR"));
        Assert.Equal("en", l.Code);
    }

    [Fact]
    public void UsesSingularForm()
    {
        var l = Load("en");
        var one = l.Text("subs.nodes", 1);
        var many = l.Text("subs.nodes", 2);
        Assert.NotEqual(one.Replace("1", ""), many.Replace("2", ""));
        // 中文没有单数形式：不能回退成英文的「1 node」
        Assert.Equal("1 个节点", Load().Text("subs.nodes", 1));
    }
}

public class FmtTests
{
    [Fact]
    public void FormatsNumbers()
    {
        Assert.Equal("512 B/s", Fmt.Speed(512));
        Assert.Equal("2 KB/s", Fmt.Speed(2048));
        Assert.Equal("1.5 MB/s", Fmt.Speed(1_572_864));
        Assert.Equal("1.0 GB", Fmt.Bytes(1_073_741_824));
        Assert.Equal("1m 5s", Fmt.ShortDuration(65));
    }

    [Fact]
    public void InfersFlags()
    {
        Assert.Equal("🇭🇰", NodeFlag.Flag("香港 01"));
        Assert.Equal("🇯🇵", NodeFlag.Flag("🇯🇵 Tokyo"));
        Assert.Equal("🇬🇧", NodeFlag.Flag("UK-London"));
        Assert.Equal("Tokyo", NodeFlag.DisplayName("🇯🇵 Tokyo"));
        Assert.Null(NodeFlag.Flag("Auto"));
    }

    [Fact]
    public void SyncsCollectionsInPlace()
    {
        var target = new ObservableCollection<(string, int)> { ("a", 1), ("b", 1), ("c", 1) };
        var first = target[0];
        CollectionSync.Sync(target, [("c", 2), ("a", 1), ("d", 1)], x => x.Item1);
        Assert.Equal([("c", 2), ("a", 1), ("d", 1)], target);
        Assert.Equal(first, target[1]);
    }
}

/// <summary>经 C# 绑定调用真实的 Rust 核心（临时数据目录，不碰本机的订阅与系统代理）。</summary>
public class TableSortTests
{
    [Fact]
    public void TogglesDirectionAndUsesColumnDefaults()
    {
        var s = new TableSort<string>("time", ascending: false);
        s.Toggle("time", defaultAscending: false);
        Assert.True(s.Ascending);
        s.Toggle("host", defaultAscending: true);
        Assert.Equal(("host", true), (s.Key, s.Ascending));
        s.Toggle("traffic", defaultAscending: false);
        Assert.Equal(("traffic", false), (s.Key, s.Ascending));
    }

    [Fact]
    public void SortsNaturallyAndStably()
    {
        var s = new TableSort<int>(0, ascending: true);
        // 数字按数值比较，忽略大小写（中文与拉丁字母谁在前取决于系统区域，这里不断言）
        Assert.Equal(["加拿大 C2", "加拿大 C2", "加拿大 C10"], new[] { "加拿大 C10", "加拿大 C2", "加拿大 C2" }.StableSorted((a, b) => s.Order(a, b)));
        Assert.Equal(["a1", "B2", "c10"], new[] { "c10", "B2", "a1" }.StableSorted((a, b) => s.Order(a, b)));

        // 相等时保持原有顺序；降序反转比较方向
        var rows = new[] { (Name: "x", N: 1), (Name: "y", N: 3), (Name: "z", N: 1) };
        var desc = new TableSort<int>(0, ascending: false);
        Assert.Equal(["y", "x", "z"], rows.StableSorted((a, b) => desc.Order(a.N, b.N)).Select(r => r.Name));
    }
}

public sealed class EngineTests : IDisposable
{
    private readonly string _dir = Directory.CreateTempSubdirectory("caral-test-").FullName;

    public void Dispose()
    {
        try { Directory.Delete(_dir, true); } catch (IOException) { }
    }

    [Fact]
    public void ReportsPlatformFeatures()
    {
        var f = CaralFfi.PlatformFeatures();
        Assert.True(f.LanSync);
        Assert.False(f.TunFd);
        if (OperatingSystem.IsWindows())
        {
            Assert.True(f.SystemProxy);
            Assert.False(f.Helper);
        }
    }

    [Fact]
    public void EngineStartsEmptyAndKeepsSettings()
    {
        using var e = new CaralEngine(_dir, null);
        Assert.False(e.Status().Connected);
        Assert.Empty(e.Profiles());
        var s = e.Settings();
        Assert.False(e.UpdateSettings(17890, s.AllowLan, TakeOver.PortOnly, true));
        Assert.Equal((ushort)17890, e.Settings().MixedPort);
        Assert.Equal(TakeOver.PortOnly, e.Settings().TakeOver);
    }

    [Fact]
    public void ErrorsCarryCodesForLocalization()
    {
        using var e = new CaralEngine(_dir, null);
        var ex = Assert.Throws<CaralException.Failed>(() => e.UseProfile("missing"));
        Assert.Equal("unknown_profile", ex.code);
        Localizer.Load([Path.Combine(AppContext.BaseDirectory, "i18n")], "zh-Hans");
        Assert.Equal("找不到这个订阅", AppModel.Describe(ex));
        var bad = Assert.Throws<CaralException.Failed>(() => e.AddSubscription("http://example.com/sub", null));
        Assert.Equal("sub_insecure", bad.code);
    }

    [Fact]
    public async Task SmartRoutingTogglesAndReportsErrors()
    {
        Localizer.Load([Path.Combine(AppContext.BaseDirectory, "i18n")], "zh-Hans");
        using var m = new AppModel(new CaralEngine(_dir, null), Prefs.Load(Path.Combine(_dir, "ui.json")));
        await m.LoadSmart();
        Assert.True(m.Smart is { Enabled: false, AutoBest: true, Failover: true });
        Assert.False(m.AutoBest);
        await m.SaveSmart(m.Smart with { Enabled = true });
        Assert.True(m.AutoBest);
        Assert.True(m.Smart.Enabled);
        Assert.False(m.SavingSmart);
        // 网站可以粘贴网址，重复的不再添加；无效的保留原设置
        await m.AddParallelSite("https://DL.Google.com/x");
        await m.AddParallelSite("dl.google.com");
        Assert.Equal(["dl.google.com"], m.Smart.ParallelSites);
        Assert.DoesNotContain("dl.google.com", m.ParallelSuggestions);
        await m.AddParallelSite("a b");
        Assert.Equal(["dl.google.com"], m.Smart.ParallelSites);
        Assert.NotNull(m.Message);
        await m.RemoveParallelSite("dl.google.com");
        Assert.Empty(m.Smart.ParallelSites);
        // 地址无效：保留原设置，并提示原因
        await m.SaveSmart(m.Smart with { SpeedUrl = "http://example.com/x" });
        Assert.StartsWith("https://", m.Smart.SpeedUrl);
        Assert.False(m.SavingSmart);
        Assert.Contains("https://", m.Message);
        await m.SaveSmart(m.Smart with { Enabled = false });
        Assert.False(m.Smart.Enabled);
    }

    [Fact]
    public void DescribesSpeedResults()
    {
        Localizer.Load([Path.Combine(AppContext.BaseDirectory, "i18n")], "zh-Hans");
        static SpeedReportInfo R(params SpeedNodeInfo[] nodes) => new("G", "HK", 0, 3, nodes, 0, false);
        var fast = new SpeedNodeInfo("香港 快", false, 50, 2_000_000, false);
        var faster = R(fast, new("香港 慢", true, 40, 1_000_000, false));
        Assert.Equal(1.0, AppModel.SpeedGain(faster));
        var v = AppModel.SpeedVerdict(faster, "香港 慢", auto: true);
        Assert.Contains("100%", v.Text);
        Assert.True(v.CanSwitch);
        Assert.Equal(L.T("smart.switch_note"), v.Note);
        Assert.Equal(L.T("smart.pin_note"), AppModel.SpeedVerdict(faster, "香港 慢", auto: false).Note);
        // 最快的就是正在用的：不给按钮
        var inUse = AppModel.SpeedVerdict(faster, "香港 快", auto: true);
        Assert.Equal(L.T("smart.verdict_in_use", "香港 快"), inUse.Text);
        Assert.True(inUse.Good);
        Assert.False(inUse.CanSwitch);
        // 差距在波动范围内：不用换
        var fine = AppModel.SpeedVerdict(R(fast, new("b", true, 40, 1_900_000, false)), "b", auto: true);
        Assert.Equal(L.T("smart.verdict_fine"), fine.Text);
        Assert.Equal(L.T("smart.verdict_fine_note", "香港 快", 5), fine.Note);
        Assert.False(fine.CanSwitch);
        // 当前节点没有测到上限：数字差得再多也不用换
        var rising = AppModel.SpeedVerdict(R(fast with { AtLeast = true }, new("b", true, 40, 1_000_000, true)), "b", auto: true);
        Assert.Equal((L.T("smart.verdict_fine"), L.T("smart.verdict_fine_rising"), false), (rising.Text, rising.Note, rising.CanSwitch));
        Assert.Equal(L.T("smart.verdict_current_down", "香港 快"), AppModel.SpeedVerdict(R(fast, new("b", true, null, null, false)), "b", true).Text);
        Assert.Equal(L.T("smart.verdict_best", "香港 快"), AppModel.SpeedVerdict(R(fast), null, true).Text);
        Assert.Equal(L.T("smart.switch_to"), AppModel.SwitchLabel(true));
        Assert.Equal(L.T("smart.pin_to"), AppModel.SwitchLabel(false));
        // 比较了 3 个里有延迟的 2 个
        Assert.StartsWith(L.T("smart.result_meta", 3, 2, Fmt.Bytes(0), "").TrimEnd(), AppModel.SpeedMeta(faster));
    }

    [Fact]
    public void NetworkIdentityIsStable()
    {
        Assert.Equal(NetworkIdentity.Current(), NetworkIdentity.Current());
    }

    [Fact]
    public void LaysOutTimeline()
    {
        const long now = 1_000_000, day = 86_400;
        TimelineSegmentInfo S(string n, long start, long end, bool rescued) => new(n, now - start, now - end, rescued);
        var rows = AppModel.TimelineRows([S("a", day, day / 2, false), S("b", day / 2, day / 4, true), S("a", day / 4, 100, false)], now, running: true);
        Assert.Equal([(0.0, 0.5, false, false), (0.5, 0.25, true, true), (0.75, 0.25, false, false)],
            rows.Select(r => (r.Start, r.Width, r.Rescued, r.Shade)));
    }

    [Fact]
    public void TranslatesEverySwitchReason()
    {
        Localizer.Load([Path.Combine(AppContext.BaseDirectory, "i18n")], "en");
        foreach (var r in Enum.GetValues<SwitchReason>())
            Assert.True(Localizer.Shared.Has($"smart.reason_{r.ToString().ToLowerInvariant()}"), r.ToString());
    }

    [Fact]
    public void GroupsNodesByRegion()
    {
        Localizer.Load([Path.Combine(AppContext.BaseDirectory, "i18n")], "zh-Hans");
        static ProxyNode N(string name, string region) => new(name, "Vless", null, region);
        var g = new ProxyGroup("G", "Selector", true, "a",
            [N("x", "other"), N("y", "other"), N("z", "other"), N("a", "JP"), N("b", "HK"), N("c", "HK"), N("自动", "")], Purpose: false);
        Assert.Equal([("HK", 2), ("JP", 1), ("other", 3)], AppModel.RegionsOf(g));
        Assert.Equal("香港", AppModel.RegionName("HK"));
        Assert.Equal("其他", AppModel.RegionName("other"));
        Assert.Equal("ZZ", AppModel.RegionName("ZZ"));
    }

    [Fact]
    public void ParsesHostsAndBypassEntries()
    {
        var parsed = CaralFfi.HostsParse("# dev\n10.0.0.2 dev.test\n");
        Assert.Contains(parsed.Rows, r => r.Hosts.Contains("dev.test"));
        Assert.Equal("*.example.com", CaralFfi.CheckBypassEntry("*.example.com"));
    }

    [Fact]
    public async Task ModelLoadsStateFromEngine()
    {
        Localizer.Load([Path.Combine(AppContext.BaseDirectory, "i18n")], "zh-Hans");
        using var m = new AppModel(new CaralEngine(_dir, null), Prefs.Load(Path.Combine(_dir, "ui.json")));
        await m.ReloadAll();
        Assert.NotNull(m.Status);
        Assert.False(m.HasProfiles);
        Assert.Equal("未连接", m.StatusTitle);
        // 本机可能正开着 Caral（占着默认端口），换一个空闲端口
        var l = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, 0);
        l.Start();
        var port = (ushort)((System.Net.IPEndPoint)l.LocalEndpoint).Port;
        l.Stop();
        await m.SaveSettings(port, false, TakeOver.PortOnly, false);
        Assert.Equal(port, m.Settings!.MixedPort);
        await m.ToggleConnect(); // 没有订阅：连接失败，错误显示在提示条
        Assert.Equal("还没有订阅，请先添加一个订阅链接", m.Message);
        Assert.False(m.Busy);

        m.AddSite("", "example.com");
        Assert.Contains(m.Sites, s => s.Url == "https://example.com" && s.Name == "example.com");
        m.RemoveSite("https://example.com");
        Assert.True(File.Exists(Path.Combine(_dir, "ui.json")));
        Assert.DoesNotContain(Prefs.Load(Path.Combine(_dir, "ui.json")).Sites!, s => s.Url == "https://example.com");
    }
}

/// <summary>互传：设置读写、没有设备时的提示、记录行的文字，以及退出时接收线程能结束。</summary>
public sealed class ShareTests : IDisposable
{
    private readonly string _dir = Directory.CreateTempSubdirectory("caral-share-").FullName;

    public ShareTests() => Localizer.Load(
        [Path.Combine(AppContext.BaseDirectory, "i18n"), Path.Combine(AppContext.BaseDirectory, "i18n-windows")], "zh-Hans");

    public void Dispose()
    {
        try { Directory.Delete(_dir, true); } catch (IOException) { }
    }

    [Fact]
    public async Task TogglesAndReportsMissingDevices()
    {
        using var m = new AppModel(new CaralEngine(_dir, null), new Prefs());
        await m.RefreshShare();
        Assert.True(m.Share!.Enabled);
        Assert.False(m.Share.Clipboard);
        Assert.False(m.HasPairedDevice);
        await m.SetShareClipboard(true);
        await m.RefreshShare();
        Assert.True(m.Share.Clipboard);
        Assert.False(m.ClipboardSyncOn, "局域网同步没开时不监视剪贴板");

        Assert.False(await m.SendShare(ShareContent.OfText("x")));
        Assert.Equal(L.T("error.lan_disabled"), m.Message);
        Assert.False(await m.SyncClipboard(ShareContent.OfText("x")));
        m.Shutdown();
    }

    [Fact]
    public async Task PairingStartsAutomaticallyAndConfigSyncIsSeparate()
    {
        using var m = new AppModel(new CaralEngine(_dir, null), new Prefs());
        await m.SetLanEnabled(true);
        Assert.True(m.LanInfo!.Pairing, "第一次开启互传时直接进入配对");
        Assert.True(m.LanInfo.SyncConfig);
        await m.CancelLanPairing();
        Assert.False(m.LanInfo.Pairing);
        await m.SetSyncConfig(false);
        Assert.False(m.LanInfo.SyncConfig);
        await m.BeginLanPairing();
        Assert.True(m.LanInfo.Pairing);
        await m.SetLanEnabled(false);
        Assert.False(m.LanInfo.Pairing);
        m.Shutdown();
    }

    [Fact]
    public async Task ReceiverStopsWhenAppQuits()
    {
        var token = TestContext.Current.CancellationToken;
        var e = new CaralEngine(_dir, null);
        var t = Task.Run(() => e.ShareWait(60_000), token);
        await Task.Delay(100, token);
        e.Shutdown();
        Assert.Null(await t.WaitAsync(TimeSpan.FromSeconds(5), token));
    }

    [Fact]
    public void DescribesItems()
    {
        var files = new ShareItemInfo("1", ShareKind.Files, false, true, "", ["a", "b"], ["a.txt", "b"], 3, 1000, 0,
            [new ShareTransferInfo("d", "Mac", ShareState.Failed, 0, "share_gone", "")]);
        Assert.Equal("a.txt 等 2 项", AppModel.TitleOf(files));
        Assert.Equal("hi", AppModel.TitleOf(files with { Kind = ShareKind.Text, Text = " hi\n" }));
    }
}
