using CommunityToolkit.Mvvm.ComponentModel;
using Caral.Ffi;

namespace Caral.Core;

/// <summary>测速结果的一行：显示用的文字与比例都算好。</summary>
public sealed record SpeedRow(string Name, string Display, string Flag, string DelayText, Quality DelayQuality, string SpeedText, double Fraction, bool Failed, bool InUse);

/// <summary>一个国家 / 地区按钮：代码、显示名（含国旗）、节点数（固定项没有）。</summary>
public sealed record RegionRow(string Code, string Text, int? Count, bool Selected);

/// <summary>时间线的一段：起点与宽度为 24 小时的比例，<c>Shade</c> 区分相邻的节点。</summary>
public sealed record TimelineRow(double Start, double Width, bool Rescued, bool Shade, string Tip);

/// <summary>一条自动切换记录。</summary>
public sealed record SwitchRow(string Title, string Detail, SwitchReason Reason);

/// <summary>测速结论：一句话、下面的补充说明、是否不用换（显示对勾）、是否给出切换按钮。</summary>
public sealed record SpeedVerdictView(string Text, string Note, bool Good, bool CanSwitch);

/// <summary>走直连却很慢的网站的一行。</summary>
public sealed record SlowSiteRow(string Domain, string Detail, bool Switched);

/// <summary>智能选路：总开关与「找最快节点」，对应 macOS 版 SmartRoutingView.swift。</summary>
public sealed partial class AppModel
{
    [ObservableProperty] public partial SmartSettingsInfo Smart { get; private set; } = new(false, true, true, true, true, true, false, [], "");
    [ObservableProperty] public partial bool SavingSmart { get; private set; }
    [ObservableProperty] public partial bool FindingFastest { get; private set; }
    [ObservableProperty] public partial SpeedProgressInfo? SpeedProgress { get; private set; }

    /// <summary>当前订阅的测速历史，最新的在前。</summary>
    [ObservableProperty] public partial IReadOnlyList<SpeedReportInfo> SpeedReports { get; private set; } = [];

    /// <summary>节点列表只显示这个地区（* = 全部）。</summary>
    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(NodeRows))]
    public partial string ListRegion { get; set; } = "*";

    /// <summary>地区代码的显示名（other = 其他，* = 全部）。语言包里没有的国家直接显示代码。</summary>
    public static string RegionName(string code) =>
        code == "*" ? L.T("region.all") : Localizer.Shared.Has($"region.{code}") ? L.T($"region.{code}") : code;

    /// <summary>分组里有哪些地区及节点数：节点多的在前，「其他」在最后。</summary>
    public static IReadOnlyList<(string Code, int Count)> RegionsOf(ProxyGroup? g) => (g?.Nodes ?? [])
        .Where(n => n.Region.Length > 0)
        .GroupBy(n => n.Region)
        .Select(x => (Code: x.Key, Count: x.Count()))
        .OrderBy(x => x.Code == "other")
        .ThenByDescending(x => x.Count)
        .ThenBy(x => x.Code, StringComparer.Ordinal)
        .ToList();

    /// <summary>分组选中的可能是另一个分组：沿引用找到真正放节点的分组。</summary>
    private ProxyGroup? LeafGroup(ProxyGroup? g)
    {
        var seen = new HashSet<string>();
        while (g is not null && seen.Add(g.Name) && Groups.FirstOrDefault(x => x.Name == g.Now) is { } next) g = next;
        return g;
    }

    // 指定的国家在当前分组里没有时，列表回到全部
    private string EffectiveListRegion => RegionsOf(CurrentGroup).Any(r => r.Code == ListRegion) ? ListRegion : "*";

    /// <summary>节点列表上方的国家按钮；只有一个地区时为空。</summary>
    public IReadOnlyList<RegionRow> ListRegionRows => RegionRows(RegionsOf(CurrentGroup), EffectiveListRegion, "*");

    private static List<RegionRow> RegionRows(IReadOnlyList<(string Code, int Count)> regions, string selected, params string[] leading)
    {
        if (regions.Count < 2) return [];
        var rows = leading.Select(c => new RegionRow(c, c.Length == 0 ? L.T("region.current") : RegionName(c), null, c == selected)).ToList();
        rows.AddRange(regions.Select(r =>
        {
            var flag = NodeFlag.FlagForCountry(r.Code) is { } f ? f + " " : "";
            return new RegionRow(r.Code, flag + RegionName(r.Code), r.Count, r.Code == selected);
        }));
        return rows;
    }

    [ObservableProperty] public partial SmartStatusInfo SmartStatus { get; private set; } = new([], [], [], 0, [], 0, []);
    private ulong? _smartGeneration;

    /// <summary>自动优选是否生效（总开关与功能开关都开着）。</summary>
    public bool AutoBest => Smart.Enabled && Smart.AutoBest;

    /// <summary>当前分组真正选节点的那个分组，及其自动选路状态。</summary>
    public ProxyGroup? SmartLeaf => LeafGroup(CurrentGroup);
    public SmartGroupInfo? SmartGroupOf(ProxyGroup? g) => LeafGroup(g) is { } leaf ? SmartStatus.Groups.FirstOrDefault(x => x.Name == leaf.Name) : null;

    /// <summary>后台自动切换了节点：更新分组与切换记录（每秒检查一次）。</summary>
    private void NoteSmartGeneration(ulong generation)
    {
        if (_smartGeneration == generation) return;
        _smartGeneration = generation;
        _ = RefreshGroups();
        _ = Perform(e => e.SmartStatus(), s => SmartStatus = s);
    }

    public Task SetGroupPolicy(string group, bool pinned, string region) => Perform(
        e => { e.SetGroupPolicy(group, pinned, region); return (e.SmartStatus(), e.Groups()); },
        r =>
        {
            SmartStatus = r.Item1;
            ApplyGroups(r.Item2);
        });

    /// <summary>采用测速结果：不算固定节点，之后仍可自动切换。</summary>
    public Task UseFastest(string group, string node) => Perform(e => { e.SelectKeepAuto(group, node); return e.Groups(); }, ApplyGroups);

    public Task ClearNetworkMemory() => Perform(e => { e.ClearNetworkMemory(); return e.SmartStatus(); }, s => SmartStatus = s);

    public string NetworksText => SmartStatus.Networks == 0 ? "" : L.T("smart.remembered", SmartStatus.Networks);

    /// <summary>走直连却很慢的网站，还没处理的在前。</summary>
    public IReadOnlyList<SlowSiteRow> SlowSites => SmartStatus.SlowSites
        .Select(s => new SlowSiteRow(
            s.Domain,
            s.Proxied is { } p ? L.T("smart.slow_compare", Fmt.Speed(s.Direct), Fmt.Speed(p))
                : s.Switched ? L.T("smart.slow_switched")
                : L.T("smart.slow_speed", Fmt.Speed(s.Direct), Fmt.Relative(s.At)),
            s.Switched))
        .ToList();

    /// <summary>让这个网站走代理，或恢复跟随订阅。</summary>
    public Task SwitchSlowSite(string domain, bool proxy) => SetDomainRoute(domain, "", proxy ? new AppRoute.Main() : null);

    /// <summary>不再提示这个网站。已经改走代理的，线路不变。</summary>
    public Task IgnoreSlowSite(string domain) => Perform(e => { e.IgnoreSlowSite(domain); return e.SmartStatus(); }, s => SmartStatus = s);

    public Task ClearSmartLog() => Perform(e => { e.ClearSmartLog(); return e.SmartStatus(); }, s => SmartStatus = s);

    /// <summary>当前分组是否在自动选节点（自动优选生效且没有固定节点）。</summary>
    public bool SmartAuto => AutoBest && SmartGroupOf(CurrentGroup) is { Pinned: false };

    /// <summary>
    /// 当前分组的范围：自动选择与测速共用（空 = 当前节点所在地区，* = 全部）。
    /// 分组策略里的国家在分组里已经没有了、或还没有策略时，回到当前地区。
    /// </summary>
    public string SmartRange => SmartGroupOf(CurrentGroup) is { } p && (p.Region == "*" || RegionsOf(SmartLeaf).Any(r => r.Code == p.Region))
        ? p.Region
        : "";

    /// <summary>范围按钮（当前地区、全部、各个国家）；没有启用、没有策略或只有一个地区时为空。</summary>
    public IReadOnlyList<RegionRow> SmartRangeRows =>
        Smart.Enabled && SmartGroupOf(CurrentGroup) is not null ? RegionRows(RegionsOf(SmartLeaf), SmartRange, "", "*") : [];

    /// <summary>
    /// 节点列表最前面的「自动选择」一行：范围跟随筛选的国家；没有按国家筛选时为现有的范围。不适用时为 null。
    /// </summary>
    public (string Group, string Region, string Title, string Hint, bool On)? AutoRow
    {
        get
        {
            if (!AutoBest || CurrentGroup is not { } g || RegionsOf(g).Count == 0 || SmartGroupOf(g) is not { } p || p.Name != g.Name) return null;
            var region = EffectiveListRegion == "*" ? p.Region : EffectiveListRegion;
            var on = !p.Pinned && p.Region == region;
            return (g.Name, region, L.T("smart.row_auto", region.Length == 0 ? L.T("region.current") : RegionName(region)),
                on ? L.T("smart.row_on") : p.Pinned ? L.T("smart.row_off") : "", on);
        }
    }

    /// <summary>「自动 / 已固定 / 临时使用」角标的文字与是否强调；不显示时为 null。</summary>
    public (string Text, Quality Quality)? SmartTag(ProxyGroup? g)
    {
        if (!Smart.Enabled || SmartGroupOf(g) is not { } p) return null;
        if (p.Temporary && (p.Pinned || !Smart.AutoBest)) return (L.T("smart.tag_temporary"), Quality.Fair);
        if (!Smart.AutoBest) return null;
        return p.Pinned ? (L.T("smart.tag_pinned"), Quality.None) : (L.T("smart.tag_auto"), Quality.Good);
    }

    public static IReadOnlyList<TimelineRow> TimelineRows(IReadOnlyList<TimelineSegmentInfo> segments, long now, bool running)
    {
        const double day = 86_400;
        var order = new Dictionary<string, int>();
        return segments.Select((s, i) =>
        {
            order.TryAdd(s.Node, order.Count);
            var end = running && i == segments.Count - 1 ? now : s.End;
            var start = Math.Clamp((s.Start - (now - day)) / day, 0, 1);
            string Clock(long t) => DateTimeOffset.FromUnixTimeSeconds(t).ToLocalTime().ToString("t");
            return new TimelineRow(start, Math.Clamp((end - s.Start) / day, 0, 1 - start), s.Rescued, order[s.Node] % 2 == 1,
                $"{NodeFlag.DisplayName(s.Node)}  {Clock(s.Start)} – {Clock(end)}");
        }).ToList();
    }

    /// <summary>可能用得上多节点并行的下载网站。</summary>
    private static readonly string[] SuggestedSites = ["githubusercontent.com", "dl.google.com", "gvt1.com", "steamcontent.com", "hf.co"];

    public IEnumerable<string> ParallelSuggestions => SuggestedSites.Except(Smart.ParallelSites);

    public Task AddParallelSite(string site) => site.Trim().Length == 0
        ? Task.CompletedTask
        : SaveSmart(Smart with { ParallelSites = [.. Smart.ParallelSites, site.Trim()] });

    public Task RemoveParallelSite(string site) => SaveSmart(Smart with { ParallelSites = [.. Smart.ParallelSites.Where(s => s != site)] });

    public string ParallelNodesText => SmartStatus.Parallel.Length == 0
        ? ""
        : L.T("smart.parallel_nodes", string.Join(" · ", SmartStatus.Parallel.Select(NodeFlag.DisplayName)));

    public string RescuedText => SmartStatus.Timeline.Length == 0 ? ""
        : SmartStatus.Rescued > 0 ? L.T("smart.rescued", SmartStatus.Rescued) : L.T("smart.rescued_none");

    public IReadOnlyList<SwitchRow> SwitchRows => SmartStatus.Events.Take(20).Select(e => new SwitchRow(
        $"{NodeFlag.DisplayName(e.FromNode)} → {NodeFlag.DisplayName(e.ToNode)}",
        $"{L.T($"smart.reason_{e.Reason.ToString().ToLowerInvariant()}")} · {e.Group} · {Fmt.Relative(e.At)}",
        e.Reason)).ToList();

    public Task LoadSmart() => Perform(e => (e.SmartSettings(), e.SpeedReports()), r =>
    {
        Smart = r.Item1;
        SpeedReports = r.Item2;
    });

    /// <summary>修改设置并立即生效。开关会让内核热重载配置，不主动断开连接；失败时核心会恢复原设置。</summary>
    public Task SaveSmart(SmartSettingsInfo value)
    {
        if (SavingSmart || value == Smart) return Task.CompletedTask;
        SavingSmart = true;
        return Perform(e => e.SetSmartSettings(value), s =>
        {
            Smart = s;
            SavingSmart = false;
            _ = RefreshGroups();
        });
    }

    /// <summary>找最快节点：先测延迟再实测下载，期间每 0.3 秒刷新一次进度。</summary>
    public async Task FindFastest()
    {
        if (FindingFastest || _engine is not { } engine || CurrentGroup is not { } group) return;
        FindingFastest = true;
        SpeedProgress = null;
        var region = SmartRange;
        try
        {
            var work = Task.Run(() =>
            {
                engine.FindFastest(group.Name, region);
                return engine.SpeedReports();
            });
            while (await Task.WhenAny(work, Task.Delay(300)) != work)
                SpeedProgress = await Task.Run(engine.SpeedProgress);
            SpeedReports = await work;
            _ = RefreshGroups();
        }
        catch (Exception e)
        {
            if (e is not CaralException.Failed { code: "cancelled" }) Message = Describe(e);
        }
        finally
        {
            FindingFastest = false;
            SpeedProgress = null;
        }
    }

    public Task CancelFindFastest() => Perform(e => e.CancelSpeedTest());

    /// <summary>进度说明与完成比例。</summary>
    public (string Text, double Fraction) SpeedProgressView => SpeedProgress is not { Total: > 0 } p
        ? (L.T("nodes.testing"), 0)
        : (p.Stage == SpeedStage.Downloading
            ? L.T("smart.downloading", p.Done + 1, p.Total, NodeFlag.DisplayName(p.Node))
            : L.T("smart.screening", p.Done, p.Total), (double)p.Done / p.Total);

    /// <summary>最近一次测速，只有测的是当前分组（或它真正选节点的分组）时才有。</summary>
    public SpeedReportInfo? SmartReport => SpeedReports.FirstOrDefault() is { Nodes.Length: > 0 } r
        && (r.Group == CurrentGroup?.Name || r.Group == SmartLeaf?.Name)
            ? r
            : null;

    /// <summary>当前分组最近一次测速的各节点，从快到慢。</summary>
    public IReadOnlyList<SpeedRow> SpeedRows
    {
        get
        {
            if (SmartReport is not { } r) return [];
            var best = r.Nodes.FirstOrDefault()?.Speed ?? 0;
            var now = SmartLeaf?.Now;
            return r.Nodes.Select(n =>
            {
                var delay = n.DelayMs ?? 0;
                return new SpeedRow(
                    n.Name,
                    NodeFlag.DisplayName(n.Name),
                    NodeFlagOf(n.Name) ?? "",
                    Fmt.Delay(delay),
                    QualityOf.Delay(delay),
                    n.Speed is { } s ? (n.AtLeast ? "≥ " : "") + Fmt.Speed(s) : L.T("smart.failed"),
                    best > 0 ? (double)(n.Speed ?? 0) / best : 0,
                    n.Speed is null,
                    n.Name == now);
            }).ToList();
        }
    }

    /// <summary>
    /// 最快节点比测速时正在用的节点快多少（0.3 = 快 30%）。没有正在用的节点时为 null；它连不上时为无穷大。
    /// </summary>
    public static double? SpeedGain(SpeedReportInfo r)
    {
        if (r.Nodes.FirstOrDefault(n => n.Current) is not { } cur || r.Nodes[0].Speed is not { } best) return null;
        return cur.Speed is { } s and > 0 ? (double)best / s - 1 : double.PositiveInfinity;
    }

    /// <summary>结果下方的说明：比较了多少个、用了多少流量、什么时候测的。</summary>
    public static string SpeedMeta(SpeedReportInfo r) =>
        (r.Unstable ? L.T("smart.unstable") + " " : "")
        + L.T("smart.result_meta", r.Screened, r.Nodes.Count(n => n.DelayMs is not null), Fmt.Bytes(r.Bytes), Fmt.Relative(r.TestedAt));

    /// <summary>切换按钮的文字：自动模式下「换过去」，固定模式下「固定到它」。</summary>
    public static string SwitchLabel(bool auto) => L.T(auto ? "smart.switch_to" : "smart.pin_to");

    /// <summary>测速结论。<paramref name="now"/> 为分组现在用的节点，<paramref name="auto"/> 为是否在自动选节点。</summary>
    public static SpeedVerdictView SpeedVerdict(SpeedReportInfo r, string? now, bool auto)
    {
        var best = r.Nodes.FirstOrDefault()?.Name ?? "";
        var name = NodeFlag.DisplayName(best);
        if (best == now) return new(L.T("smart.verdict_in_use", name), "", true, false);
        // 当前节点下完时还在提速，没有拖后腿：数字上的差别多半来自连接的新旧
        if (r.Nodes.Any(n => n.Current && n.AtLeast)) return new(L.T("smart.verdict_fine"), L.T("smart.verdict_fine_rising"), true, false);
        var note = L.T(auto ? "smart.switch_note" : "smart.pin_note");
        return SpeedGain(r) switch
        {
            null => new(L.T("smart.verdict_best", name), note, false, true),
            double.PositiveInfinity => new(L.T("smart.verdict_current_down", name), note, false, true),
            // 差距在波动范围内，不值得换
            double g when g < 0.15 => new(L.T("smart.verdict_fine"), L.T("smart.verdict_fine_note", name, (int)Math.Round(g * 100)), true, false),
            { } g => new(L.T("smart.verdict_faster", name, (int)Math.Round(g * 100)), note, false, true),
        };
    }
}
