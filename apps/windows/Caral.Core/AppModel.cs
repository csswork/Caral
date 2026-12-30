using System.Collections.ObjectModel;
using CommunityToolkit.Mvvm.ComponentModel;
using Caral.Ffi;

namespace Caral.Core;

/// <summary>
/// 界面状态，对应 macOS 版 AppModel.swift、安卓版 AppModel.kt。
/// 必须在界面线程创建和调用：所有 Rust 调用都放到线程池执行，<c>await</c> 之后回到界面线程更新属性。
/// 公开的操作返回 Task，界面可以不等待（<c>_ = Model.ToggleConnect()</c>），测试里可以等待结果。
/// </summary>
public sealed partial class AppModel : ObservableObject, IDisposable
{
    /// <summary>流量曲线保留的秒数</summary>
    public const int HistorySeconds = 120;

    private readonly CaralEngine? _engine;
    private readonly Prefs _prefs;
    private readonly HashSet<string> _testingNodes = [];
    private bool _lanSyncing;
    private readonly Dictionary<string, (string Text, Quality Quality, bool Testing)> _siteResults = [];
    private CancellationTokenSource? _ticker;
    private bool _ticking;
    private ulong? _lanGeneration;

    public PlatformFeatures Features { get; } = CaralFfi.PlatformFeatures();

    /// <summary>界面「数据目录」显示与打开用；与核心的默认目录规则一致。</summary>
    public static string DefaultDataDir() =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Caral");
    public Prefs Prefs => _prefs;
    public bool HasEngine => _engine is not null;

    public AppModel(CaralEngine? engine, Prefs prefs, string? startupError = null)
    {
        _engine = engine;
        _prefs = prefs;
        Message = startupError;
        Sites = new(BuildSiteRows());
        var now = DateTimeOffset.Now;
        History = Enumerable.Range(0, HistorySeconds)
            .Select(i => new TrafficSample(0, 0, now.AddSeconds(i - HistorySeconds)))
            .ToList();
    }

    /// <summary>
    /// 创建引擎。<paramref name="dataDir"/> 为空时用默认目录（%APPDATA%\Caral）；
    /// <paramref name="resourcesDir"/> 是放 mihomo.exe 与 geo 数据的目录（程序所在目录）。
    /// </summary>
    public static AppModel Create(string? dataDir, string? resourcesDir, Prefs prefs)
    {
        try
        {
            return new AppModel(new CaralEngine(dataDir, resourcesDir), prefs);
        }
        catch (Exception e)
        {
            return new AppModel(null, prefs, Describe(e));
        }
    }

    // ---------- 状态 ----------

    [ObservableProperty] public partial Tab Tab { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(Connected), nameof(Mode), nameof(TakeOver), nameof(CurrentProfile), nameof(StatusTitle), nameof(StatusSubtitle))]
    public partial CoreStatus? Status { get; set; }

    [ObservableProperty] public partial TrafficInfo Traffic { get; set; } = new(0, 0, 0, 0, 0, 0);
    [ObservableProperty] public partial IReadOnlyList<TrafficSample> History { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CurrentProfile), nameof(HasProfiles))]
    public partial IReadOnlyList<ProfileInfo> Profiles { get; private set; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(Mode), nameof(TakeOver))]
    public partial AppSettings? Settings { get; private set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(MainGroup), nameof(CurrentGroup), nameof(CurrentNode))]
    public partial IReadOnlyList<ProxyGroup> Groups { get; private set; } = [];

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(CurrentGroup))]
    public partial string? SelectedGroup { get; set; }

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(StatusTitle))]
    public partial bool Busy { get; private set; }

    [ObservableProperty] public partial bool Testing { get; private set; }
    [ObservableProperty] public partial string? UpdatingId { get; private set; }
    [ObservableProperty] public partial uint VergeCount { get; private set; }

    [ObservableProperty] public partial IReadOnlyList<RuleItem> Rules { get; private set; } = [];
    [ObservableProperty] public partial bool LoadingRules { get; private set; }
    [ObservableProperty] public partial CustomRulesInfo CustomRules { get; private set; } = new([], null, []);
    [ObservableProperty] public partial IReadOnlyList<RuleProviderInfo> RuleProviders { get; private set; } = [];
    [ObservableProperty] public partial bool Probing { get; private set; }
    [ObservableProperty] public partial ProbeInfo? ProbeResult { get; private set; }

    [ObservableProperty] public partial IReadOnlyList<ConnectionInfo> Connections { get; private set; } = [];

    [ObservableProperty] public partial IpInfoRecord? IpInfo { get; private set; }
    [ObservableProperty] public partial bool IpLoading { get; private set; }
    [ObservableProperty] public partial string? IpError { get; private set; }

    [ObservableProperty] public partial LanSyncInfo? LanInfo { get; private set; }

    /// <summary>界面顶部提示条的内容；界面关闭提示时置空。</summary>
    [ObservableProperty] public partial string? Message { get; set; }

    public ObservableCollection<SiteRow> Sites { get; }

    // ---------- 派生状态 ----------

    public bool Connected => Status?.Connected ?? false;
    public ProxyMode Mode => Status?.Mode ?? Settings?.Mode ?? ProxyMode.Rule;
    public TakeOver TakeOver => Status?.TakeOver ?? Settings?.TakeOver ?? TakeOver.SystemProxy;
    public bool HasProfiles => Profiles.Count > 0;
    public ProfileInfo? CurrentProfile => Profiles.FirstOrDefault(p => p.Id == Status?.ProfileId);
    /// <summary>「线路」页能选节点的分组；按用途分的组（Netflix 等）在「分流」页设置。</summary>
    public IEnumerable<ProxyGroup> SelectableGroups => Groups.Where(g => g.Selectable && !g.Purpose);
    public ProxyGroup? MainGroup => SelectableGroups.FirstOrDefault();
    public ProxyGroup? CurrentGroup => SelectableGroups.FirstOrDefault(g => g.Name == SelectedGroup) ?? MainGroup;
    public ProxyNode? CurrentNode => MainGroup is { } g ? g.Nodes.FirstOrDefault(n => n.Name == g.Now) : null;

    public string StatusTitle => Busy
        ? L.T(Connected ? "home.disconnecting" : "home.connecting")
        : L.T(Connected ? "home.connected" : "home.disconnected");

    public string StatusSubtitle => Connected
        ? L.T("home.subtitle_running", Fmt.Uptime(Status?.UptimeSecs ?? 0))
        : L.T("home.subtitle_idle");

    // ---------- 错误文案与后台执行 ----------

    /// <summary>Rust 错误码 → 当前语言文案；没有对应翻译时用核心给出的中文原文。</summary>
    public static string Describe(Exception e)
    {
        if (e is CaralException.Failed f)
        {
            var key = $"error.{f.code}";
            return Localizer.Shared.Has(key) ? L.T(key, f.detail) : f.fallback;
        }
        return e.Message;
    }

    private void ResetProgress()
    {
        Busy = false;
        Testing = false;
        _testingNodes.Clear();
        LoadingRules = false;
        Probing = false;
        UpdatingId = null;
        SavingSmart = false;
        _lanSyncing = false;
    }

    /// <summary>后台执行；出错时复位所有进行中的标记并显示错误。</summary>
    private async Task Perform<T>(Func<CaralEngine, T> work, Action<T>? done = null)
    {
        if (_engine is not { } engine) return;
        try
        {
            var r = await Task.Run(() => work(engine));
            done?.Invoke(r);
        }
        catch (Exception e)
        {
            ResetProgress();
            if (e is CaralException.Failed { code: "cancelled" }) return;
            Message = Describe(e);
        }
    }

    private Task Perform(Action<CaralEngine> work, Action? done = null) =>
        Perform(e => { work(e); return true; }, _ => done?.Invoke());

    // ---------- 启动与定时刷新 ----------

    /// <summary>读取全部状态；设置了「启动后自动连接」时随后连接。</summary>
    public async Task Start()
    {
        await ReloadAll();
        await AutoConnect();
    }

    /// <summary>设置了「启动后自动连接」且已有订阅时连接（状态需已读取）。</summary>
    public Task AutoConnect() =>
        Settings?.AutoConnect == true && HasProfiles && !Connected ? ToggleConnect() : Task.CompletedTask;

    /// <summary>每秒刷新状态与速率（在界面线程调用，计时回调也回到界面线程）。</summary>
    public void StartTicking()
    {
        _ticker?.Cancel();
        _ticker = new CancellationTokenSource();
        var token = _ticker.Token;
        _ = Loop();

        async Task Loop()
        {
            using var timer = new PeriodicTimer(TimeSpan.FromSeconds(1));
            try
            {
                while (await timer.WaitForNextTickAsync(token)) await Tick();
            }
            catch (OperationCanceledException)
            {
            }
        }
    }

    public async Task Tick()
    {
        if (_ticking || _engine is not { } engine) return;
        _ticking = true;
        try
        {
            var wantConnections = Tab == Tab.Connections;
            var wantLan = LanInfo?.Enabled == true || Tab == Tab.Share;
            if (wantLan) _ = RefreshShare();
            var (s, t, c, lan, generation) = await Task.Run(() =>
            {
                engine.SetNetwork(NetworkIdentity.Current()); // 没变时核心不做任何事
                return (
                engine.Status(),
                engine.Traffic(),
                wantConnections ? engine.Connections() : null,
                wantLan ? engine.LanInfo() : null,
                engine.SmartGeneration());
            });
            var was = Connected;
            if (!SameStatus(Status, s)) Status = s;
            Traffic = t;
            var h = History.Skip(History.Count - HistorySeconds + 1).ToList();
            h.Add(new TrafficSample(t.Up, t.Down, DateTimeOffset.Now));
            History = h;
            if (was != s.Connected)
            {
                Busy = false;
                await RefreshGroups();
            }
            NoteSmartGeneration(generation);
            if (c is not null) Connections = c;
            if (lan is not null) ApplyLan(lan);
        }
        catch (Exception)
        {
            // 状态读取失败（比如内核刚退出）：下一秒再试
        }
        finally
        {
            _ticking = false;
        }
    }

    public Task ReloadAll() => Perform(
        e => (e.Status(), e.Profiles(), e.Settings(), e.VergeImportable()),
        r =>
        {
            (Status, Profiles, Settings, VergeCount) = r;
            _ = RefreshGroups();
            _ = LoadSmart();
        });

    public Task RefreshGroups()
    {
        if (!HasProfiles)
        {
            Groups = [];
            return Task.CompletedTask;
        }
        return Perform(e => e.Groups(), ApplyGroups);
    }

    private void ApplyGroups(ProxyGroup[] g)
    {
        Groups = g;
        if (SelectedGroup is null || !g.Any(x => x.Name == SelectedGroup && x.Selectable && !x.Purpose))
            SelectedGroup = g.FirstOrDefault(x => x.Selectable && !x.Purpose)?.Name;
        OnPropertyChanged(nameof(NodeRows));
        OnPropertyChanged(nameof(GroupRows));
    }

    // ---------- 连接 ----------

    public Task ToggleConnect()
    {
        if (Busy) return Task.CompletedTask;
        Message = null;
        Busy = true;
        var wasConnected = Connected;
        return Perform(
            e =>
            {
                if (wasConnected) e.Disconnect();
                else e.Connect();
                return e.Status();
            },
            s =>
            {
                Status = s;
                Busy = false;
                _ = RefreshGroups();
            });
    }

    public Task SetMode(ProxyMode m) => Perform(e => { e.SetMode(m); return e.Status(); }, s =>
    {
        Status = s;
        _ = RefreshGroups();
    });

    public Task SaveSettings(ushort port, bool allowLan, TakeOver takeOver, bool autoConnect)
    {
        Busy = true;
        return Perform(
            e =>
            {
                if (e.UpdateSettings(port, allowLan, takeOver, autoConnect))
                {
                    e.Disconnect();
                    e.Connect();
                }
                return (e.Settings(), e.Status());
            },
            r =>
            {
                (Settings, Status) = r;
                Busy = false;
            });
    }

    /// <summary>退出前调用：断开并恢复系统代理。</summary>
    public void Shutdown()
    {
        _ticker?.Cancel();
        _engine?.Shutdown();
    }

    public void Dispose()
    {
        _ticker?.Cancel();
        _ticker?.Dispose();
        _engine?.Dispose();
    }

    // ---------- 节点 ----------

    public IReadOnlyList<GroupRow> GroupRows => SelectableGroups
        .Select(g => new GroupRow(g.Name, g.Now, g.Nodes.Length, g.Name == CurrentGroup?.Name))
        .ToList();

    /// <summary>节点的国旗：查过出口 IP 的按实际所在地区，其余按名称推断。</summary>
    public string? NodeFlagOf(string name) =>
        FlagFor(name, Groups.SelectMany(g => g.Nodes).FirstOrDefault(n => n.Name == name && n.Region.Length > 0)?.Region);

    private static string? FlagFor(string name, string? region) =>
        region is { Length: > 0 } r && r != "other" ? NodeFlag.FlagForCountry(r) : NodeFlag.Flag(name);

    public IReadOnlyList<NodeRow> NodeRows => CurrentGroup is not { } g
        ? []
        : g.Nodes.Where(n => EffectiveListRegion is var r && (r == "*" || n.Region == r)).Select(n => new NodeRow(
            n.Name,
            NodeFlag.DisplayName(n.Name),
            FlagFor(n.Name, n.Region) ?? "",
            Fmt.NodeKind(n.Kind),
            n.DelayMs,
            _testingNodes.Contains(n.Name) ? L.T("nodes.testing") : Fmt.Delay(n.DelayMs),
            QualityOf.Delay(n.DelayMs),
            n.Name == g.Now,
            _testingNodes.Contains(n.Name))).ToList();

    partial void OnSelectedGroupChanged(string? value)
    {
        OnPropertyChanged(nameof(NodeRows));
        OnPropertyChanged(nameof(GroupRows));
    }

    public Task Select(string group, string node) => Perform(e => { e.Select(group, node); return e.Groups(); }, ApplyGroups);

    public Task TestCurrentGroup() => CurrentGroup is { } g ? TestGroup(g.Name) : Task.CompletedTask;

    public Task TestGroup(string group)
    {
        if (!Connected)
        {
            Message = L.T("nodes.connect_first");
            return Task.CompletedTask;
        }
        Testing = true;
        return Perform(e => e.TestGroup(group), g =>
        {
            Testing = false;
            ApplyGroups(g);
        });
    }

    public Task TestNode(string name)
    {
        if (!Connected)
        {
            Message = L.T("nodes.connect_first");
            return Task.CompletedTask;
        }
        _testingNodes.Add(name);
        OnPropertyChanged(nameof(NodeRows));
        return Perform(e => e.TestNode(name), g =>
        {
            _testingNodes.Remove(name);
            ApplyGroups(g);
        });
    }

    // ---------- 订阅 ----------

    public IReadOnlyList<ProfileRow> ProfileRows => Profiles.Select(p =>
    {
        var parts = new List<string> { L.T("subs.nodes", p.Nodes) };
        if (p.Remote) parts.Add(L.T("subs.updated", Fmt.Relative(p.UpdatedAt)));
        else parts.Add(L.T("subs.local"));
        if (p.ExpireAt is { } exp) parts.Add(L.T("subs.expires_in", Fmt.Date(exp), Math.Max(0, Fmt.DaysLeft(exp))));
        var usage = p.TotalBytes > 0 ? L.T("subs.used", Fmt.Bytes(p.UsedBytes), Fmt.Bytes(p.TotalBytes)) : "";
        var fraction = p.TotalBytes > 0 ? Math.Clamp((double)p.UsedBytes / p.TotalBytes, 0, 1) : 0;
        return new ProfileRow(p, RoleOf(p.Id), p.Id == UpdatingId, string.Join(" · ", parts), usage, fraction);
    }).ToList();

    partial void OnProfilesChanged(IReadOnlyList<ProfileInfo> value) => OnPropertyChanged(nameof(ProfileRows));
    partial void OnUpdatingIdChanged(string? value) => OnPropertyChanged(nameof(ProfileRows));
    partial void OnStatusChanged(CoreStatus? oldValue, CoreStatus? newValue)
    {
        if (!(oldValue?.ActiveProfiles ?? []).SequenceEqual(newValue?.ActiveProfiles ?? [])) OnPropertyChanged(nameof(ProfileRows));
    }

    /// <summary>record 的相等比较对列表只看引用，每次读取都是新列表；按内容比较，没变时不通知界面。</summary>
    private static bool SameStatus(CoreStatus? a, CoreStatus b) =>
        a is not null && a.ActiveProfiles.SequenceEqual(b.ActiveProfiles) && a == b with { ActiveProfiles = a.ActiveProfiles };

    /// <summary>正在使用的订阅，主订阅在最前。</summary>
    public IReadOnlyList<string> ActiveProfiles => Status?.ActiveProfiles ?? [];

    private ProfileRole RoleOf(string id)
    {
        var active = ActiveProfiles;
        if (!active.Contains(id)) return ProfileRole.Unused;
        if (active.Count == 1) return ProfileRole.Only;
        return active[0] == id ? ProfileRole.Main : ProfileRole.Merged;
    }

    public Task AddSubscription(string url, string? name = null)
    {
        Busy = true;
        return Perform(
            e =>
            {
                var p = e.AddSubscription(url.Trim(), string.IsNullOrWhiteSpace(name) ? null : name.Trim());
                if (e.Status().ProfileId is null) e.UseProfile(p.Id);
                return (e.Status(), e.Profiles());
            },
            r =>
            {
                Busy = false;
                (Status, Profiles) = r;
                _ = RefreshGroups();
            });
    }

    public Task UpdateSubscription(string id)
    {
        UpdatingId = id;
        return Perform(e => { e.UpdateSubscription(id); return e.Profiles(); }, p =>
        {
            UpdatingId = null;
            Profiles = p;
            _ = RefreshGroups();
        });
    }

    /// <summary>切换为只使用这一个订阅。</summary>
    public Task UseProfile(string id) => SetActiveProfiles([id]);

    /// <summary>与正在使用的订阅一起使用：它的节点并入主订阅的分组。</summary>
    public Task AddActiveProfile(string id) => SetActiveProfiles([.. ActiveProfiles, id]);

    public Task RemoveActiveProfile(string id) => SetActiveProfiles([.. ActiveProfiles.Where(x => x != id)]);

    /// <summary>改由这个订阅提供规则和分组，其余的继续一起使用。</summary>
    public Task MakeMainProfile(string id) => SetActiveProfiles([id, .. ActiveProfiles.Where(x => x != id)]);

    private Task SetActiveProfiles(string[] ids) => Perform(e => { e.SetActiveProfiles(ids); return (e.Status(), e.Profiles()); }, r =>
    {
        (Status, Profiles) = r;
        _ = RefreshGroups();
        _ = LoadSmart();
    });

    public Task RenameSubscription(string id, string name) =>
        Perform(e => { e.RenameSubscription(id, name.Trim()); return e.Profiles(); }, p => Profiles = p);

    public Task RemoveSubscription(string id) => Perform(e => { e.RemoveSubscription(id); return (e.Status(), e.Profiles()); }, r =>
    {
        (Status, Profiles) = r;
        _ = RefreshGroups();
    });

    public Task ImportFromVerge() => Perform(e => (e.ImportFromVerge(), e.Status(), e.Profiles(), e.VergeImportable()), r =>
    {
        (var n, Status, Profiles, VergeCount) = r;
        Message = n > 0 ? L.T("subs.imported", n) : L.T("subs.nothing_to_import");
        _ = RefreshGroups();
    });

    // ---------- 规则 ----------

    public IReadOnlyList<RuleRow> RuleRows => Rules
        .Select((r, i) => new RuleRow(i + 1, r.Kind, r.Payload, r.Proxy, r.Custom))
        .ToList();

    partial void OnRulesChanged(IReadOnlyList<RuleItem> value) => OnPropertyChanged(nameof(RuleRows));

    public Task RefreshRules()
    {
        LoadingRules = true;
        var connected = Connected;
        return Perform(
            e => (e.Rules(), e.CustomRules(), connected ? e.RuleProviders() : []),
            r =>
            {
                LoadingRules = false;
                (Rules, CustomRules, RuleProviders) = r;
            });
    }

    public Task UpdateRuleProvider(string name) => Perform(e => e.UpdateRuleProvider(name), p => RuleProviders = p);

    public Task Probe(string target)
    {
        var t = target.Trim();
        if (t.Length == 0) return Task.CompletedTask;
        if (!Connected)
        {
            Message = L.T("probe.connect_first");
            return Task.CompletedTask;
        }
        Probing = true;
        ProbeResult = null;
        return Perform(e => e.Probe(t), r =>
        {
            Probing = false;
            ProbeResult = r;
        });
    }

    public Task SaveCustomRules(IReadOnlyList<CustomRuleItem> list) =>
        Perform(e => e.SetCustomRules(list.ToArray()), c =>
        {
            CustomRules = c;
            _ = RefreshRules();
        });

    /// <summary>校验一条自定义规则；返回规范化后的规则，或本地化的错误文案。</summary>
    public async Task<(CustomRuleItem? Rule, string? Error)> CheckCustomRule(CustomRuleItem rule)
    {
        if (_engine is not { } engine) return (null, L.T("error.unsupported"));
        try
        {
            return (await Task.Run(() => engine.CheckCustomRule(rule)), null);
        }
        catch (Exception e)
        {
            return (null, Describe(e));
        }
    }

    /// <summary>从连接记录「为此添加规则」：域名去掉 www.，IP 直接用。</summary>
    public async Task AddRule(string host, RuleTarget target)
    {
        var isIp = host.All(c => char.IsAsciiDigit(c) || c == '.') || host.Contains(':');
        var value = isIp ? host : host.StartsWith("www.", StringComparison.Ordinal) ? host[4..] : host;
        var kind = isIp ? CustomRuleKind.IpCidr : CustomRuleKind.DomainSuffix;
        var (ok, err) = await CheckCustomRule(new CustomRuleItem(kind, value, target, true));
        if (ok is null)
        {
            Message = err;
            return;
        }
        await SaveCustomRules([.. CustomRules.Rules, ok]);
    }

    // ---------- 连接记录 ----------

    public IReadOnlyList<ConnRow> ConnectionRows => Connections.Select(c =>
    {
        var title = c.Port is "" or "80" or "443" ? c.Host : $"{c.Host}:{c.Port}";
        var rule = c.RulePayload.Length > 0 ? $"{c.Rule}({c.RulePayload})" : c.Rule;
        var route = c.Chain.Length > 0 ? $"{rule} → {string.Join(" → ", c.Chain)}" : rule;
        if (c.Error is { Length: > 0 } err) route = $"{route} · {err}";
        var secs = (c.End ?? Fmt.Now()) - c.Start;
        return new ConnRow(c, title, route, $"↑{Fmt.Bytes(c.Upload)} ↓{Fmt.Bytes(c.Download)}", Fmt.ShortDuration(Math.Max(0, secs)), c.State);
    }).ToList();

    partial void OnConnectionsChanged(IReadOnlyList<ConnectionInfo> value) => OnPropertyChanged(nameof(ConnectionRows));

    public Task RefreshConnections() => Perform(e => e.Connections(), c => Connections = c);
    public Task CloseConnection(string id) => Perform(e => { e.CloseConnection(id); return e.Connections(); }, c => Connections = c);
    public Task CloseAllConnections() => Perform(e => { e.CloseAllConnections(); return e.Connections(); }, c => Connections = c);
    public Task ClearConnectionHistory() => Perform(e => { e.ClearConnectionHistory(); return e.Connections(); }, c => Connections = c);

    // ---------- 首页：网站测试、出口 IP ----------

    private List<TestSite> TestSites => _prefs.Sites ??= [.. TestSite.Defaults];

    private IEnumerable<SiteRow> BuildSiteRows() => TestSites.Select(s =>
    {
        var (text, q, testing) = _siteResults.GetValueOrDefault(s.Url, ("—", Quality.None, false));
        return new SiteRow(s, text, q, testing);
    });

    private void RefreshSiteRows() =>
        CollectionSync.Sync(Sites, BuildSiteRows().ToList(), r => r.Url);

    public void AddSite(string name, string url)
    {
        var u = url.Trim();
        if (u.Length == 0) return;
        if (!u.StartsWith("http://", StringComparison.OrdinalIgnoreCase) && !u.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
            u = "https://" + u;
        var n = name.Trim();
        if (n.Length == 0 && Uri.TryCreate(u, UriKind.Absolute, out var parsed))
            n = parsed.Host.StartsWith("www.", StringComparison.Ordinal) ? parsed.Host[4..] : parsed.Host;
        if (TestSites.Any(s => s.Url == u)) return;
        var site = new TestSite(n, u);
        TestSites.Add(site);
        _prefs.Save();
        RefreshSiteRows();
        _ = TestOneSite(site);
    }

    public void RemoveSite(string url)
    {
        TestSites.RemoveAll(s => s.Url == url);
        _siteResults.Remove(url);
        _prefs.Save();
        RefreshSiteRows();
    }

    public async Task TestOneSite(TestSite site)
    {
        if (_engine is not { } engine) return;
        _siteResults[site.Url] = (L.T("nodes.testing"), Quality.None, true);
        RefreshSiteRows();
        try
        {
            var ms = await Task.Run(() => engine.TestSite(site.Url));
            _siteResults[site.Url] = ($"{ms} ms", QualityOf.Delay(Math.Max(1, ms)), false);
        }
        catch (Exception)
        {
            _siteResults[site.Url] = (L.T("home.site_failed"), Quality.Poor, false);
        }
        RefreshSiteRows();
    }

    public Task TestAllSites() => Task.WhenAll(TestSites.ToList().Select(TestOneSite));

    public async Task RefreshIp()
    {
        if (IpLoading || _engine is not { } engine) return;
        IpLoading = true;
        IpError = null;
        try
        {
            IpInfo = await Task.Run(engine.IpInfo);
        }
        catch (Exception e)
        {
            IpError = Describe(e);
        }
        IpLoading = false;
    }

    public async Task<byte[]?> SiteIcon(string url)
    {
        if (_engine is not { } engine) return null;
        try
        {
            return await Task.Run(() => engine.SiteIcon(url));
        }
        catch (Exception)
        {
            return null;
        }
    }

    public IReadOnlyList<string> LanAddresses() => _engine?.LanAddresses() ?? [];

    // ---------- 互传：设备、配对与同步配置 ----------

    public IReadOnlyList<LanDeviceRow> LanDeviceRows => LanInfo is not { } info ? [] : info.Devices.Select(d =>
    {
        // 与 macOS 版相同的优先级：进行中 > 未配对的操作提示 > 错误（只有同步配置会留下错误）> 在线状态与上次同步
        var busy = d.Syncing || (_lanSyncing && d.Paired && d.Online);
        var failed = !busy && d.Paired && info.SyncConfig && d.ErrorCode is not null;
        var state = L.T(d.Online ? "lan.online" : "lan.offline");
        string detail;
        if (busy) detail = L.T("lan.syncing");
        else if (!d.Paired) detail = L.T(info.Pairing ? "lan.nearby_waiting" : "lan.nearby_hint");
        else if (failed) detail = Localizer.Shared.Has($"error.{d.ErrorCode}") ? L.T($"error.{d.ErrorCode}", d.ErrorDetail) : d.ErrorDetail;
        else if (!info.SyncConfig) detail = state;
        else if (d.ConfigOff) detail = $"{state} · {L.T("lan.config_off")}";
        else detail = $"{state} · {(d.LastSync is { } t ? L.T("lan.last_sync", Fmt.Relative(t)) : L.T("lan.never_synced"))}";
        return new LanDeviceRow(d, detail, busy, failed, d.Paired && info.SyncConfig);
    }).ToList();

    private void ApplyLan(LanSyncInfo info)
    {
        var gen = _lanGeneration;
        if (LanInfo is { } old && info.JustPaired is { } name && old.JustPaired != name) Message = L.T("lan.paired_with", name);
        LanInfo = info;
        _lanGeneration = info.Generation;
        OnPropertyChanged(nameof(LanDeviceRows));
        OnPropertyChanged(nameof(ClipboardSyncOn));
        // 其他设备的改动应用到了本机：重新读取订阅、规则等
        if (gen is not null && gen != info.Generation)
        {
            _ = ReloadAll();
            if (Tab == Tab.Rules) _ = RefreshRules();
            Message = L.T("lan.applied");
        }
    }

    public Task SetLanEnabled(bool on) => Perform(e => e.LanSetEnabled(on, Environment.MachineName), ApplyLan);
    public Task BeginLanPairing() => Perform(e => { e.LanBeginPairing(); return e.LanInfo(); }, ApplyLan);
    public Task CancelLanPairing() => Perform(e => { e.LanCancelPairing(); return e.LanInfo(); }, ApplyLan);

    /// <summary>立即与所有在线设备同步一次配置。</summary>
    public Task SyncLan()
    {
        _lanSyncing = true;
        OnPropertyChanged(nameof(LanDeviceRows));
        return Perform(e => { e.LanSync(null); return e.LanInfo(); }, info =>
        {
            _lanSyncing = false;
            ApplyLan(info);
            Message = L.T("lan.synced");
        });
    }

    public Task SetSyncConfig(bool on) => Perform(e => { e.LanSetSyncConfig(on); return e.LanInfo(); }, ApplyLan);
    public Task SetLanShareAiKey(bool on) => Perform(e => { e.LanSetShareAiKey(on); return e.LanInfo(); }, ApplyLan);

    public Task UnpairLan(string id) => Perform(e => { e.LanUnpair(id); return e.LanInfo(); }, ApplyLan);
}
