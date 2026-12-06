using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Caral.Pages;

/// <summary>自定义规则列表的一行。</summary>
public sealed record CustomRuleRow(int Index, string Kind, string Value, string Target, bool Enabled);

public sealed partial class RulesPage : CaralPage
{
    private static readonly CustomRuleKind[] Kinds =
        [CustomRuleKind.DomainSuffix, CustomRuleKind.Domain, CustomRuleKind.DomainKeyword, CustomRuleKind.IpCidr, CustomRuleKind.ProcessName];

    public RulesPage()
    {
        InitializeComponent();
        KindBox.SelectedIndex = 0;
        TargetBox.SelectedIndex = 0;
    }

    protected override void OnShown() => _ = Model.RefreshRules();

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.RuleRows) or nameof(AppModel.CustomRules) or nameof(AppModel.LoadingRules)
            or nameof(AppModel.Probing) or nameof(AppModel.ProbeResult) or nameof(AppModel.Status))
            Refresh();
    }

    public static string KindText(CustomRuleKind k) => L.T(k switch
    {
        CustomRuleKind.Domain => "custom.kind_domain",
        CustomRuleKind.DomainKeyword => "custom.kind_keyword",
        CustomRuleKind.IpCidr => "custom.kind_ip",
        CustomRuleKind.ProcessName => "custom.kind_process",
        _ => "custom.kind_suffix",
    });

    private string TargetText(RuleTarget t) => t switch
    {
        RuleTarget.Direct => L.T("custom.target_direct"),
        RuleTarget.Reject => L.T("custom.target_reject"),
        RuleTarget.Group g => g.Name,
        _ => Model.CustomRules.MainGroup is { } main ? L.T("custom.target_proxy_to", main) : L.T("custom.target_proxy"),
    };

    protected override void Refresh()
    {
        var all = Model.RuleRows;
        Subtitle.Text = Model.LoadingRules ? L.T("rules.loading")
            : Model.Connected ? L.T("rules.subtitle", all.Count) : L.T("rules.from_profile");

        IEnumerable<RuleRow> rows = all;
        var q = Search.Text.Trim();
        if (q.Length > 0)
            rows = rows.Where(r => r.Payload.Contains(q, StringComparison.OrdinalIgnoreCase)
                || r.Kind.Contains(q, StringComparison.OrdinalIgnoreCase)
                || r.Proxy.Contains(q, StringComparison.OrdinalIgnoreCase));
        var list = rows.ToList();
        RuleList.ItemsSource = list;
        RulesEmpty.Visibility = Ui.Show(list.Count == 0 && !Model.LoadingRules);
        RulesEmpty.Text = all.Count == 0 ? L.T("rules.empty") : L.T("rules.no_match");

        var custom = Model.CustomRules;
        CustomHeader.Text = L.T("custom.title", custom.Rules.Length);
        CustomHint.Text = L.T("custom.hint", custom.MainGroup ?? "—");
        CustomEmpty.Visibility = Ui.Show(custom.Rules.Length == 0);
        CustomList.ItemsSource = custom.Rules
            .Select((r, i) => new CustomRuleRow(i, KindText(r.Kind), r.Value, TargetText(r.Target), r.Enabled))
            .ToList();

        ProbeButton.IsEnabled = !Model.Probing;
        ProbeButton.Content = L.T(Model.Probing ? "probe.testing" : "probe.test");
        ProbeResult.Text = Model.ProbeResult is { } p ? DescribeProbe(p) : "";
        ProbeActions.Visibility = Ui.Show(Model.ProbeResult is { Matched: true, Custom: false });
    }

    private static string DescribeProbe(ProbeInfo p)
    {
        var lines = new List<string>();
        var rule = p.RulePayload.Length > 0 ? $"{p.Rule}({p.RulePayload})" : p.Rule;
        lines.Add($"{L.T("probe.rule")}: {(p.Matched ? rule : L.T("probe.no_log"))}");
        if (p.Chain.Length > 0) lines.Add($"{L.T("probe.route")}: {string.Join(" → ", Enumerable.Reverse(p.Chain))}");
        lines.Add(p.Ok ? L.T("probe.ok", p.LatencyMs ?? 0) : L.T("probe.failed", p.Error ?? ""));
        return string.Join("\n", lines);
    }

    private void Reload_Click(object sender, RoutedEventArgs e) => _ = Model.RefreshRules();
    private void Probe_Click(object sender, RoutedEventArgs e) => _ = Model.Probe(ProbeBox.Text);
    private void Search_TextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => Refresh();

    private void ProbeBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) _ = Model.Probe(ProbeBox.Text);
    }

    private static RuleTarget TargetOf(string tag) => tag switch
    {
        "direct" => new RuleTarget.Direct(),
        "reject" => new RuleTarget.Reject(),
        _ => new RuleTarget.Proxy(),
    };

    private void ProbeAddRule_Click(object sender, RoutedEventArgs e)
    {
        if (Model.ProbeResult is { } p && sender is FrameworkElement { Tag: string tag }) _ = Model.AddRule(p.Host, TargetOf(tag));
    }

    private void KindBox_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        ValueBox.PlaceholderText = L.T(Kinds[Math.Max(0, KindBox.SelectedIndex)] switch
        {
            CustomRuleKind.Domain => "custom.ph_domain",
            CustomRuleKind.DomainKeyword => "custom.ph_keyword",
            CustomRuleKind.IpCidr => "custom.ph_ip",
            CustomRuleKind.ProcessName => "custom.ph_process",
            _ => "custom.ph_suffix",
        });
    }

    private void ValueBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) AddCustom_Click(sender, e);
    }

    private async void AddCustom_Click(object sender, RoutedEventArgs e)
    {
        var target = TargetBox.SelectedIndex switch { 1 => "direct", 2 => "reject", _ => "proxy" };
        var rule = new CustomRuleItem(Kinds[Math.Max(0, KindBox.SelectedIndex)], ValueBox.Text, TargetOf(target), true);
        var (ok, err) = await Model.CheckCustomRule(rule);
        CustomError.Text = err ?? "";
        CustomError.Visibility = Ui.ShowIf(err);
        if (ok is null) return;
        ValueBox.Text = "";
        await Model.SaveCustomRules([.. Model.CustomRules.Rules, ok]);
    }

    private void RemoveCustom_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not FrameworkElement { Tag: int i }) return;
        var list = Model.CustomRules.Rules.ToList();
        if (i < 0 || i >= list.Count) return;
        list.RemoveAt(i);
        _ = Model.SaveCustomRules(list);
    }

    private void ToggleCustom_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not CheckBox { Tag: int i } box) return;
        var list = Model.CustomRules.Rules.ToList();
        if (i < 0 || i >= list.Count) return;
        list[i] = list[i] with { Enabled = box.IsChecked == true };
        _ = Model.SaveCustomRules(list);
    }
}
