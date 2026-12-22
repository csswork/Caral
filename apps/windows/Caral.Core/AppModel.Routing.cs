using CommunityToolkit.Mvvm.ComponentModel;
using Caral.Ffi;

namespace Caral.Core;

/// <summary>分流：每个应用走哪条线路（对应 macOS 版 AppModel 的「分流」一节）。</summary>
public sealed partial class AppModel
{
    [ObservableProperty] public partial RoutingInfo? Routing { get; private set; }
    [ObservableProperty] public partial IReadOnlyList<SeenDomainInfo> RoutingDomains { get; private set; } = [];
    [ObservableProperty] public partial bool SavingRouting { get; private set; }

    /// <summary>最近一次分流修改：提示文字与修改前的快照，供撤销。</summary>
    public (string Message, string Snapshot)? RoutingUndo { get; private set; }

    private string _routingSignature = "";

    /// <summary>定期刷新，失败时保留原来的内容，不打扰用户；内容没变时不通知界面。</summary>
    public async Task RefreshRouting()
    {
        if (_engine is not { } engine || !HasProfiles || SavingRouting) return;
        var lang = Localizer.Shared.Code;
        try
        {
            var r = await Task.Run(() => engine.Routing(lang));
            if (!SavingRouting) SetRouting(r);
        }
        catch (CaralException)
        {
        }
    }

    private void SetRouting(RoutingInfo r)
    {
        // 生成的 record 里列表按引用比较，这里按内容比较，避免每次刷新都重建列表（会关掉打开着的菜单）
        static string Domains(IEnumerable<SeenDomainInfo> l) => string.Join(';', l.Select(d => d.ToString()));
        var signature = string.Join('\n', r.Apps.Concat(r.Discovered).Select(a => a.ToString()))
            + string.Join('\n', r.Unknown.Select(u => u.Program + Domains(u.Domains))) + Domains(r.Domains)
            + $"{r.UnknownToday}|{r.Other}|{r.OtherChanged}|{r.MainGroup}|{string.Join(';', r.Regions.Select(x => x.ToString()))}|{r.Nodes.Length}";
        if (signature == _routingSignature) return;
        _routingSignature = signature;
        Routing = r;
    }

    public Task RefreshRoutingDomains(string id)
    {
        RoutingDomains = [];
        return Perform(e => e.RoutingDomains(id), d => RoutingDomains = d);
    }

    public async Task<IReadOnlyList<CatalogAppInfo>> SearchCatalog(string query)
    {
        if (_engine is not { } engine) return [];
        var lang = Localizer.Shared.Code;
        return await Task.Run(() => engine.RoutingCatalog(query, lang));
    }

    /// <summary>修改分流设置：立即生效，提示里可以撤销。返回是否成功。</summary>
    private async Task<bool> ChangeRouting(string message, Action<CaralEngine> work)
    {
        if (SavingRouting) return false;
        SavingRouting = true;
        var lang = Localizer.Shared.Code;
        var ok = false;
        await Perform(
            e =>
            {
                var snapshot = e.RoutingSnapshot();
                work(e);
                return (snapshot, e.Routing(lang));
            },
            r =>
            {
                ok = true;
                RoutingUndo = (message, r.snapshot);
                SetRouting(r.Item2);
                Message = message;
                _ = RefreshRules();
            });
        SavingRouting = false;
        return ok;
    }

    public Task<bool> SetAppRoute(IReadOnlyList<string> ids, string name, AppRoute? route, string? message = null) =>
        ChangeRouting(message ?? L.T("routing.changed", name, route is null ? L.T("routing.not_set") : RouteText(route)), e => e.SetAppRoute([.. ids], route));

    public Task<bool> SetAppWhole(RoutingAppInfo a, bool on) =>
        ChangeRouting(L.T("routing.changed", a.Name, L.T(on ? "routing.whole" : "routing.not_set")), e => e.SetAppWhole(a.Id, on, a.Route));

    public async Task SetDomainRoute(string domain, string app, AppRoute? route)
    {
        var d = domain.StartsWith("www.", StringComparison.Ordinal) ? domain[4..] : domain;
        var target = route is null ? L.T(app.Length == 0 ? "route.follow_other" : "route.follow_app") : RouteText(route);
        if (await ChangeRouting(L.T("routing.changed", d, target), e => e.SetDomainRoute(d, app, route)) && app.Length > 0)
            await RefreshRoutingDomains(app);
    }

    public Task<bool> SetOtherRoute(AppRoute? route) =>
        ChangeRouting(L.T("routing.changed", L.T("routing.other"), route is null ? L.T("route.restore_sub") : RouteText(route)), e => e.SetOtherRoute(route));

    /// <summary>用域名自己建一个应用，返回它的 ID；失败时为 null。</summary>
    public async Task<string?> AddCustomApp(string name, IReadOnlyList<string> entries)
    {
        string? id = null;
        return await ChangeRouting(L.T("routing.added", name), e => id = e.AddCustomApp(name, [.. entries])) ? id : null;
    }

    public Task<bool> DismissApps(IReadOnlyList<string> ids) =>
        ChangeRouting(L.T("routing.kept", ids.Count), e => e.DismissApps([.. ids]));

    public async Task UndoRouting()
    {
        if (RoutingUndo is not { } u || SavingRouting) return;
        RoutingUndo = null;
        SavingRouting = true;
        var lang = Localizer.Shared.Code;
        await Perform(e => { e.RestoreRouting(u.Snapshot); return e.Routing(lang); }, r =>
        {
            SetRouting(r);
            Message = L.T("routing.undone");
            _ = RefreshRules();
        });
        SavingRouting = false;
    }

    /// <summary>把粘贴的规则接在现有手写规则后面，已有的跳过。</summary>
    public Task AppendCustomRules(IReadOnlyList<CustomRuleItem> rules)
    {
        var add = rules.Where(r => !CustomRules.Rules.Any(x => x.Kind == r.Kind && x.Value == r.Value)).ToList();
        if (add.Count > 0) return SaveCustomRules([.. CustomRules.Rules, .. add]);
        Message = L.T("batch.exists");
        return Task.CompletedTask;
    }

    // ---------- 文案 ----------

    public static string RouteText(AppRoute r) => r switch
    {
        AppRoute.Region x => L.T("route.region", RegionName(x.Code)),
        AppRoute.Node x => NodeFlag.DisplayName(x.Name),
        AppRoute.Direct => L.T("custom.target_direct"),
        AppRoute.Reject => L.T("custom.target_reject"),
        AppRoute.Group x => x.Name.Length > 0 ? x.Name : "—",
        _ => L.T("route.main"),
    };

    /// <summary>选了国家时：现在自动用的是哪个节点，或这个国家的节点都连不上；其他去向为 null。</summary>
    public (string Text, bool Down)? RegionStatus(AppRoute route)
    {
        if (route is not AppRoute.Region r || Routing?.Regions.FirstOrDefault(x => x.Code == r.Code) is not { } x) return null;
        if (x.Down) return (L.T("route.region_down"), true);
        return x.Current is { } node ? (L.T("route.region_now", NodeFlag.DisplayName(node)), false) : null;
    }

    /// <summary>应用名下面的说明：来源、是否改过、例外个数。</summary>
    public static string RoutingSummary(RoutingAppInfo a)
    {
        var parts = new List<string>();
        if (a.Category) parts.Add(L.T("routing.category"));
        parts.Add(a.DefaultRoute is { } d ? L.T("routing.modified", RouteText(d))
            : L.T(a.FromSubscription ? "routing.from_sub" : a.Configured ? "routing.mine" : "routing.not_set"));
        if (a.Exceptions > 0) parts.Add(L.T("routing.exceptions", a.Exceptions));
        if (a.Whole) parts.Add(L.T("routing.whole"));
        return string.Join(" · ", parts);
    }
}
