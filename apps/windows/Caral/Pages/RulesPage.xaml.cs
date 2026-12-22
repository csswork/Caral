using System.Globalization;
using Caral.Controls;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;

namespace Caral.Pages;

/// <summary>规则命中后的去向，用于筛选与配色（与 macOS 版 RuleStyle 相同）。顺序与筛选分段一致。</summary>
internal enum RulePolicy { All, Proxy, Direct, Reject }

/// <summary>规则表的一行：显示用的文字和颜色都已算好（只读属性的类，供 x:Bind 使用）。</summary>
public sealed partial class RuleLine
{
    internal RuleLine(RuleRow r)
    {
        Index = r.Index.ToString(CultureInfo.InvariantCulture);
        Kind = r.Kind;
        Payload = r.Payload.Length > 0 ? r.Payload : "—";
        PayloadBrush = Ui.Brush(r.Payload.Length > 0 ? "CaralText" : "CaralText3");
        KindBrush = Ui.Brush(r.Custom ? "CaralAccentText" : "CaralText2");
        KindBackground = Ui.Brush(r.Custom ? "CaralAccentSoft" : "CaralInset");
        KindTip = r.Custom ? L.T("custom.badge") : null;
        Proxy = r.Proxy;
        var (fg, bg) = RulesPage.Tint(RulesPage.PolicyOf(r.Proxy));
        ProxyBrush = Ui.Brush(fg);
        ProxyBackground = Ui.Brush(bg);
    }

    public string Index { get; }
    public string Kind { get; }
    public string Payload { get; }
    public Brush PayloadBrush { get; }
    public Brush KindBrush { get; }
    public Brush KindBackground { get; }
    public string? KindTip { get; }
    public string Proxy { get; }
    public Brush ProxyBrush { get; }
    public Brush ProxyBackground { get; }
}

/// <summary>规则集卡片（只读属性的类，供 x:Bind 使用）。</summary>
public sealed partial class ProviderLine
{
    internal ProviderLine(RuleProviderInfo p, bool connected, bool updating)
    {
        Name = p.Name;
        Behavior = p.Behavior;
        Vehicle = p.Vehicle;
        BehaviorVisibility = Ui.Show(p.Behavior.Length > 0);
        VehicleVisibility = Ui.Show(p.Vehicle.Length > 0);
        CountText = p.Count is { } c ? L.T("rules.count", c) : "";
        Meta = p.UpdatedAt is { } u ? L.T("subs.updated", Fmt.Relative(u)) : L.T("rules.not_loaded");
        UpdateVisibility = Ui.Show(p.Vehicle == "http");
        Updating = updating;
        CanUpdate = connected && !updating;
        IdleVisibility = Ui.Show(!updating);
        BusyVisibility = Ui.Show(updating);
        UpdateTip = L.T(connected ? "rules.update" : "rules.connect_to_update");
    }

    public string Name { get; }
    public string Behavior { get; }
    public string Vehicle { get; }
    public Visibility BehaviorVisibility { get; }
    public Visibility VehicleVisibility { get; }
    public string CountText { get; }
    public string Meta { get; }
    public Visibility UpdateVisibility { get; }
    public bool Updating { get; }
    public bool CanUpdate { get; }
    public Visibility IdleVisibility { get; }
    public Visibility BusyVisibility { get; }
    public string UpdateTip { get; }
}

public sealed partial class RulesPage : CaralPage
{
    private static readonly CustomRuleKind[] Kinds =
        [CustomRuleKind.DomainSuffix, CustomRuleKind.Domain, CustomRuleKind.DomainKeyword, CustomRuleKind.IpCidr, CustomRuleKind.ProcessName];

    /// <summary>编辑表单对应的规则序号：null 为未在编辑，<see cref="NewRule"/> 为新增。</summary>
    private const int NewRule = -1;

    /// <summary>
    /// 从连接记录「测试并判断」跳转过来时要测试的目标：规则页显示后填入并立即测试。
    /// </summary>
    public static string? PendingProbe { get; set; }

    private int? _editIndex;
    private bool _draftEnabled = true;
    private string? _draftGroup;
    private bool _fillingGroups;
    private bool _connected;
    /// <summary>正在更新的规则集（模型没有这个状态，由页面记录）。</summary>
    private readonly HashSet<string> _updating = [];
    private readonly Brush _clear = new SolidColorBrush(Colors.Transparent);

    public RulesPage()
    {
        InitializeComponent();
        CustomRows.Children.Clear(); // 编辑表单只在编辑时插入
        RuleList.ElementPrepared += (_, a) =>
        {
            if (a.Element is Panel p) p.Background = _clear; // 回收的行不要带着悬停底色
        };
    }

    protected override void OnShown()
    {
        _ = Model.RefreshRules();
        if (PendingProbe is { } target)
        {
            PendingProbe = null;
            ProbeBox.Text = target;
            _ = Model.Probe(target);
        }
    }

    protected override void OnModelChanged(string property)
    {
        switch (property)
        {
            case nameof(AppModel.RuleRows):
                RefreshHeader();
                RefreshTable();
                break;
            case nameof(AppModel.LoadingRules):
                RefreshHeader();
                if (Model.Rules.Count == 0) RefreshTable();
                break;
            case nameof(AppModel.CustomRules):
                RefreshCustom();
                break;
            case nameof(AppModel.RuleProviders):
                RefreshProviders();
                break;
            case nameof(AppModel.Probing):
            case nameof(AppModel.ProbeResult):
                RefreshProbe();
                break;
            case nameof(AppModel.Profiles):
                AddCustomButton.IsEnabled = _editIndex is null && Model.HasProfiles;
                break;
            case nameof(AppModel.Status):
                // 状态每秒都会更新：只在连接状态变化时刷新相关部分，并重新读取规则（连接后显示内核里实际生效的规则）
                if (Model.Connected != _connected)
                {
                    _connected = Model.Connected;
                    RefreshHeader();
                    RefreshProbe();
                    RefreshProviders();
                    _ = Model.RefreshRules();
                }
                break;
        }
    }

    protected override void Refresh()
    {
        _connected = Model.Connected;
        RefreshHeader();
        RefreshPaste();
        RefreshProbe();
        RefreshCustom();
        RefreshProviders();
        RefreshTable();
    }

    // ---------- 文案与配色 ----------

    public static string KindText(CustomRuleKind k) => L.T(k switch
    {
        CustomRuleKind.Domain => "custom.kind_domain",
        CustomRuleKind.DomainKeyword => "custom.kind_keyword",
        CustomRuleKind.IpCidr => "custom.kind_ip",
        CustomRuleKind.ProcessName => "custom.kind_process",
        _ => "custom.kind_suffix",
    });

    private static string Placeholder(CustomRuleKind k) => L.T(k switch
    {
        CustomRuleKind.Domain => "custom.ph_domain",
        CustomRuleKind.DomainKeyword => "custom.ph_keyword",
        CustomRuleKind.IpCidr => "custom.ph_ip",
        CustomRuleKind.ProcessName => "custom.ph_process",
        _ => "custom.ph_suffix",
    });

    private string TargetText(RuleTarget t) => t switch
    {
        RuleTarget.Direct => L.T("custom.target_direct"),
        RuleTarget.Reject => L.T("custom.target_reject"),
        RuleTarget.Group g => g.Name,
        _ => L.T("custom.target_proxy_to", Model.CustomRules.MainGroup ?? "—"),
    };

    /// <summary>内置策略精确判断；分组按名称关键词判断（订阅常把直连做成「🎯 Direct」「全球直连」这样的分组）。</summary>
    internal static RulePolicy PolicyOf(string proxy)
    {
        var u = proxy.ToUpperInvariant();
        if (u == "DIRECT") return RulePolicy.Direct;
        if (u is "REJECT" or "REJECT-DROP" or "REJECT-TINYGIF" or "PASS") return RulePolicy.Reject;
        var n = proxy.ToLowerInvariant();
        if (new[] { "direct", "直连", "直連" }.Any(k => n.Contains(k, StringComparison.Ordinal))) return RulePolicy.Direct;
        if (new[] { "reject", "block", "拦截", "攔截", "广告", "廣告" }.Any(k => n.Contains(k, StringComparison.Ordinal))) return RulePolicy.Reject;
        return RulePolicy.Proxy;
    }

    /// <summary>去向的配色（文字、底色画刷键）：直连薄荷、拒绝玫瑰、其余紫色。</summary>
    internal static (string Fg, string Bg) Tint(RulePolicy p) => p switch
    {
        RulePolicy.Direct => ("CaralMint", "CaralMintSoft"),
        RulePolicy.Reject => ("CaralRed", "CaralRedSoft"),
        _ => ("CaralAccentText", "CaralAccentSoft"),
    };

    private static (string Fg, string Bg) Tint(RuleTarget t) => Tint(t switch
    {
        RuleTarget.Direct => RulePolicy.Direct,
        RuleTarget.Reject => RulePolicy.Reject,
        _ => RulePolicy.Proxy,
    });

    // ---------- 页头 ----------

    private void RefreshHeader()
    {
        var text = L.T("rules.subtitle", Model.Rules.Count);
        Subtitle.Text = Model.Connected ? text : $"{text} · {L.T("rules.from_profile")}";
        var loading = Model.LoadingRules;
        ReloadButton.IsEnabled = !loading;
        ReloadIcon.Visibility = Ui.Show(!loading);
        ReloadRing.IsActive = loading;
        ReloadRing.Visibility = Ui.Show(loading);
    }

    private void Reload_Click(object sender, RoutedEventArgs e) => _ = Model.RefreshRules();

    private void Back_Click(object sender, RoutedEventArgs e) => Frame.Navigate(typeof(RoutingPage));

    private void Paste_TextChanged(object sender, TextChangedEventArgs e) => RefreshPaste();

    private void RefreshPaste()
    {
        var p = CaralFfi.ParseCustomRules(PasteBox.Text.Replace('\r', '\n'));
        PasteButton.Content = L.T("routing.paste_save", p.Rules.Length);
        PasteButton.IsEnabled = p.Rules.Length > 0;
        PasteBad.Text = p.Invalid.Length > 0 ? L.T("routing.paste_bad", p.Invalid.Length) : "";
    }

    private void Paste_Click(object sender, RoutedEventArgs e)
    {
        var p = CaralFfi.ParseCustomRules(PasteBox.Text.Replace('\r', '\n'));
        _ = Model.AppendCustomRules(p.Rules);
        PasteBox.Text = string.Join('\n', p.Invalid);
    }

    // ---------- 测试规则 ----------

    private void RefreshProbe()
    {
        var probing = Model.Probing;
        UpdateProbeButton();
        ProbeRing.IsActive = probing;
        ProbeRing.Visibility = Ui.Show(probing);
        ProbeButtonText.Text = L.T(probing ? "probe.testing" : "probe.test");

        var r = Model.ProbeResult;
        ProbeHint.Visibility = Ui.Show(r is null);
        ProbeHint.Text = L.T(Model.Connected ? "probe.hint" : "probe.connect_first");
        ProbePanel.Visibility = Ui.Show(r is not null);
        if (r is null) return;

        ProbeStatusIcon.Icon = r.Ok ? "checkCircle" : "info";
        ProbeStatusIcon.Foreground = Ui.Brush(r.Ok ? "CaralMint" : "CaralRed");
        ProbeHost.Text = r.Host;
        ProbePort.Text = $":{r.Port}";
        ProbeOk.Visibility = Ui.Show(r.Ok);
        ProbeOk.Text = L.T("probe.ok", r.LatencyMs ?? 0);
        ProbeError.Visibility = Ui.Show(!r.Ok);
        ProbeError.Text = ProbeErrorText(r.Error);
        ToolTipService.SetToolTip(ProbeError, r.Error);
        BuildProbeRule(r);
        BuildProbeRoute(r);
    }

    private void UpdateProbeButton() =>
        ProbeButton.IsEnabled = !Model.Probing && Model.Connected && ProbeBox.Text.Trim().Length > 0;

    private static string ProbeErrorText(string? error) => error switch
    {
        "timeout" => L.T("probe.timeout"),
        "rejected" or null => L.T("probe.rejected"),
        "remote_closed" => L.T("probe.remote_closed"),
        "proxy_port" => L.T("probe.proxy_port"),
        _ => L.T("probe.failed", error),
    };

    /// <summary>命中规则：类型 + 内容 +「自定义规则」标记 + 第几条。</summary>
    private void BuildProbeRule(ProbeInfo r)
    {
        ProbeRuleLine.Children.Clear();
        ProbeMatchHint.Visibility = Visibility.Collapsed;
        if (!r.Matched)
        {
            ProbeRuleLine.Children.Add(Footnote(L.T("probe.no_log"), "CaralText3"));
            return;
        }
        if (r.Rule.Length == 0)
        {
            ProbeRuleLine.Children.Add(Footnote(L.T("probe.no_rule", ModeName()), "CaralText2"));
            return;
        }
        var match = r.Rule == "MATCH";
        ProbeRuleLine.Children.Add(new Badge
        {
            Text = r.Rule,
            FontFamily = new FontFamily("Cascadia Mono, Consolas"),
            Foreground = Ui.Brush(r.Custom ? "CaralAccentText" : match ? "CaralAmber" : "CaralText2"),
            Background = Ui.Brush(r.Custom ? "CaralAccentSoft" : match ? "CaralAmberSoft" : "CaralInset"),
        });
        if (r.RulePayload.Length > 0)
        {
            ProbeRuleLine.Children.Add(new TextBlock
            {
                Text = r.RulePayload,
                Style = Ui.Style("CaralRowTitle"),
                IsTextSelectionEnabled = true,
                MaxWidth = 360,
                VerticalAlignment = VerticalAlignment.Center,
            });
        }
        if (r.Custom)
        {
            ProbeRuleLine.Children.Add(new Badge
            {
                Text = L.T("custom.badge"),
                Foreground = Ui.Brush("CaralAccentText"),
                Background = Ui.Brush("CaralAccentSoft"),
            });
        }
        var rules = Model.Rules;
        for (var i = 0; i < rules.Count; i++)
        {
            if (rules[i].Kind != r.Rule || rules[i].Payload != r.RulePayload) continue;
            ProbeRuleLine.Children.Add(Footnote(L.T("probe.index", i + 1), "CaralText3"));
            break;
        }
        ProbeMatchHint.Visibility = Ui.Show(match);
    }

    /// <summary>线路：分组 → … → 节点（内核给出的顺序），节点加粗。</summary>
    private void BuildProbeRoute(ProbeInfo r)
    {
        ProbeRouteLine.Children.Clear();
        var chain = r.Chain;
        if (chain.Length == 0)
        {
            ProbeRouteLine.Children.Add(Footnote("—", "CaralText3"));
            return;
        }
        for (var i = 0; i < chain.Length; i++)
        {
            var last = i == chain.Length - 1;
            if (i > 0)
                ProbeRouteLine.Children.Add(new CaralIcon { Icon = "chevronRight", Size = 10, VerticalAlignment = VerticalAlignment.Center, Foreground = Ui.Brush("CaralText3") });
            ProbeRouteLine.Children.Add(new TextBlock
            {
                Text = chain[i],
                Style = Ui.Style("CaralBody"),
                FontWeight = last ? Microsoft.UI.Text.FontWeights.SemiBold : Microsoft.UI.Text.FontWeights.Normal,
                Foreground = Ui.Brush(last ? "CaralText" : "CaralText2"),
                MaxWidth = 240,
                VerticalAlignment = VerticalAlignment.Center,
            });
        }
    }

    private static TextBlock Footnote(string text, string brush) => new()
    {
        Text = text,
        Style = Ui.Style("CaralFootnote"),
        Foreground = Ui.Brush(brush),
        VerticalAlignment = VerticalAlignment.Center,
    };

    private string ModeName() => L.T(Model.Mode switch
    {
        ProxyMode.Global => "mode.global",
        ProxyMode.Direct => "mode.direct",
        _ => "mode.rule",
    });

    private void Probe_Click(object sender, RoutedEventArgs e) => _ = Model.Probe(ProbeBox.Text);

    private void ProbeBox_TextChanged(object sender, TextChangedEventArgs e) => UpdateProbeButton();

    private void ProbeBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        _ = Model.Probe(ProbeBox.Text);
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

    // ---------- 自定义规则 ----------

    private void RefreshCustom()
    {
        var custom = Model.CustomRules;
        var rules = custom.Rules;
        var main = custom.MainGroup ?? "—";
        if (_editIndex is { } at && at >= rules.Length) _editIndex = null; // 正在编辑的规则已不存在

        CustomHeader.Text = L.T("custom.title", rules.Length);
        CustomHint.Text = L.T("custom.hint", main);
        FallbackLine.Visibility = Ui.Show(custom.Fallback.Length > 0);
        FallbackText.Text = custom.Fallback.Length > 0 ? L.T("custom.fallback", string.Join("、", custom.Fallback), main) : "";
        AddCustomButton.IsEnabled = _editIndex is null && Model.HasProfiles;

        var editing = _editIndex is not null;
        CustomRows.Children.Clear();
        if (_editIndex == NewRule)
        {
            CustomRows.Children.Add(new RowDivider { Padding = new Thickness(0) });
            CustomRows.Children.Add(Editor);
        }
        if (rules.Length == 0 && !editing)
        {
            CustomRows.Children.Add(new RowDivider { Padding = new Thickness(0) });
            CustomRows.Children.Add(new TextBlock
            {
                Text = L.T("custom.empty"),
                Style = Ui.Style("CaralFootnote2"),
                Margin = new Thickness(16),
            });
        }
        for (var i = 0; i < rules.Length; i++)
        {
            CustomRows.Children.Add(new RowDivider { Padding = new Thickness(0) });
            CustomRows.Children.Add(_editIndex == i ? Editor : BuildCustomRow(i, rules[i], rules.Length, custom.Fallback, editing));
        }
    }

    /// <summary>一条自定义规则：启用开关、类型、内容、目标胶囊、更多菜单（右键同样的菜单）。</summary>
    private Grid BuildCustomRow(int index, CustomRuleItem r, int count, string[] fallback, bool locked)
    {
        var row = new Grid
        {
            Padding = new Thickness(16, 6, 12, 6),
            MinHeight = 48,
            ColumnSpacing = 12,
            Background = _clear,
        };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(96) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(0.7, GridUnitType.Star), MaxWidth = 200 });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        row.PointerEntered += Row_PointerEntered;
        row.PointerExited += Row_PointerExited;

        var toggle = new ToggleSwitch
        {
            Style = Ui.Style("CaralToggle"),
            IsOn = r.Enabled,
            IsEnabled = !locked,
            VerticalAlignment = VerticalAlignment.Center,
        };
        AutomationProperties.SetName(toggle, L.T("custom.enabled"));
        toggle.Toggled += (_, _) => SetEnabled(index, toggle.IsOn);
        row.Children.Add(toggle);

        // 停用的规则整行变淡（开关本身保持清晰）
        var dim = r.Enabled ? 1.0 : 0.5;

        var kind = new Badge { Text = KindText(r.Kind), HorizontalAlignment = HorizontalAlignment.Left, Opacity = dim };
        Grid.SetColumn(kind, 1);
        row.Children.Add(kind);

        var value = new TextBlock
        {
            Text = r.Value,
            Style = Ui.Style("CaralRowTitle"),
            IsTextSelectionEnabled = true,
            VerticalAlignment = VerticalAlignment.Center,
            Opacity = dim,
        };
        ToolTipService.SetToolTip(value, r.Value);
        Grid.SetColumn(value, 2);
        row.Children.Add(value);

        // 目标：所选分组在当前订阅里找不到时，前面加提示图标
        var (fg, bg) = Tint(r.Target);
        var target = new Grid { ColumnSpacing = 4, VerticalAlignment = VerticalAlignment.Center, Opacity = dim };
        target.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        target.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        if (r.Target is RuleTarget.Group g && fallback.Contains(g.Name))
        {
            var warn = new CaralIcon { Icon = "info", Size = 12, Foreground = Ui.Brush("CaralAmber"), VerticalAlignment = VerticalAlignment.Center };
            ToolTipService.SetToolTip(warn, L.T("custom.missing_group", Model.CustomRules.MainGroup ?? "—"));
            target.Children.Add(warn);
        }
        var tag = new Badge
        {
            Text = TargetText(r.Target),
            Foreground = Ui.Brush(fg),
            Background = Ui.Brush(bg),
            HorizontalAlignment = HorizontalAlignment.Left,
        };
        Grid.SetColumn(tag, 1);
        target.Children.Add(tag);
        Grid.SetColumn(target, 3);
        row.Children.Add(target);

        var more = new Button
        {
            Style = Ui.Style("CaralIconButton"),
            Content = new CaralIcon { Icon = "more", Size = 16 },
            IsEnabled = !locked,
            Flyout = BuildCustomMenu(index, count),
        };
        ToolTipService.SetToolTip(more, L.T("common.more"));
        AutomationProperties.SetName(more, L.T("common.more"));
        Grid.SetColumn(more, 4);
        row.Children.Add(more);

        if (!locked) row.ContextFlyout = BuildCustomMenu(index, count);
        return row;
    }

    private MenuFlyout BuildCustomMenu(int index, int count)
    {
        var menu = new MenuFlyout();
        menu.Items.Add(MenuItem(L.T("custom.edit"), () => OpenEditor(index)));
        var up = MenuItem(L.T("custom.move_up"), () => Move(index, -1));
        up.IsEnabled = index > 0;
        menu.Items.Add(up);
        var down = MenuItem(L.T("custom.move_down"), () => Move(index, 1));
        down.IsEnabled = index < count - 1;
        menu.Items.Add(down);
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(MenuItem(L.T("common.delete"), () => Remove(index)));
        return menu;
    }

    private static MenuFlyoutItem MenuItem(string text, Action action)
    {
        var item = new MenuFlyoutItem { Text = text };
        item.Click += (_, _) => action();
        return item;
    }

    private void SetEnabled(int index, bool on)
    {
        var list = Model.CustomRules.Rules.ToList();
        if (index < 0 || index >= list.Count || list[index].Enabled == on) return;
        list[index] = list[index] with { Enabled = on };
        _ = Model.SaveCustomRules(list);
    }

    private void Move(int index, int delta)
    {
        var list = Model.CustomRules.Rules.ToList();
        var to = index + delta;
        if (index < 0 || index >= list.Count || to < 0 || to >= list.Count) return;
        (list[index], list[to]) = (list[to], list[index]);
        _ = Model.SaveCustomRules(list);
    }

    private void Remove(int index)
    {
        var list = Model.CustomRules.Rules.ToList();
        if (index < 0 || index >= list.Count) return;
        list.RemoveAt(index);
        _ = Model.SaveCustomRules(list);
    }

    // ---------- 编辑表单 ----------

    private void AddCustom_Click(object sender, RoutedEventArgs e) => OpenEditor(NewRule);

    private void OpenEditor(int index)
    {
        var rules = Model.CustomRules.Rules;
        var r = index >= 0 && index < rules.Length
            ? rules[index]
            : new CustomRuleItem(CustomRuleKind.DomainSuffix, "", new RuleTarget.Proxy(), true);
        _editIndex = index >= 0 && index < rules.Length ? index : NewRule;
        _draftEnabled = r.Enabled;
        _draftGroup = r.Target is RuleTarget.Group g ? g.Name : null;
        KindSeg.SelectedIndex = Math.Max(0, Array.IndexOf(Kinds, r.Kind));
        TargetSeg.SelectedIndex = r.Target switch
        {
            RuleTarget.Direct => 1,
            RuleTarget.Reject => 2,
            RuleTarget.Group => 3,
            _ => 0,
        };
        ValueBox.Text = r.Value;
        if (TargetSeg.SelectedIndex == 3) FillGroups();
        ShowEditorError(null);
        UpdateEditor();
        RefreshCustom();
        DispatcherQueue.TryEnqueue(() =>
        {
            ValueBox.Focus(FocusState.Programmatic);
            ValueBox.SelectionStart = ValueBox.Text.Length;
        });
    }

    private void CloseEditor()
    {
        _editIndex = null;
        RefreshCustom();
    }

    private CustomRuleKind DraftKind => Kinds[Math.Clamp(KindSeg.SelectedIndex, 0, Kinds.Length - 1)];

    private RuleTarget DraftTarget() => TargetSeg.SelectedIndex switch
    {
        1 => new RuleTarget.Direct(),
        2 => new RuleTarget.Reject(),
        3 => new RuleTarget.Group(_draftGroup ?? ""),
        _ => new RuleTarget.Proxy(),
    };

    private void UpdateEditor()
    {
        var kind = DraftKind;
        var target = TargetSeg.SelectedIndex;
        ValueBox.PlaceholderText = Placeholder(kind);
        GroupBox.Visibility = Ui.Show(target == 3);
        ProxyMeans.Visibility = Ui.Show(target == 0);
        ProxyMeans.Text = L.T("custom.proxy_means", Model.CustomRules.MainGroup ?? "—");
        ProcessHint.Visibility = Ui.Show(kind == CustomRuleKind.ProcessName && EditorError.Visibility == Visibility.Collapsed);
        SaveButton.IsEnabled = ValueBox.Text.Trim().Length > 0;
    }

    private void ShowEditorError(string? error)
    {
        EditorErrorText.Text = error ?? "";
        EditorError.Visibility = Ui.ShowIf(error);
        ProcessHint.Visibility = Ui.Show(error is null && DraftKind == CustomRuleKind.ProcessName);
    }

    /// <summary>当前订阅的所有分组（含自动测速等类型，都可以作为目标）。</summary>
    private void FillGroups()
    {
        var names = Model.Groups.Select(g => g.Name).Where(n => n != "GLOBAL").ToList();
        if (_draftGroup is { Length: > 0 } current && !names.Contains(current)) names.Insert(0, current);
        _fillingGroups = true;
        GroupBox.ItemsSource = names;
        GroupBox.SelectedIndex = _draftGroup is { } name ? names.IndexOf(name) : names.Count > 0 ? 0 : -1;
        _fillingGroups = false;
        _draftGroup = GroupBox.SelectedItem as string;
    }

    private void KindSeg_SelectionChanged(object? sender, int index)
    {
        ShowEditorError(null);
        UpdateEditor();
    }

    private void TargetSeg_SelectionChanged(object? sender, int index)
    {
        if (index == 3) FillGroups();
        UpdateEditor();
    }

    private void GroupBox_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_fillingGroups) _draftGroup = GroupBox.SelectedItem as string;
    }

    private void ValueBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (EditorError.Visibility == Visibility.Visible) ShowEditorError(null);
        UpdateEditor();
    }

    private void ValueBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        _ = SubmitEditor();
    }

    private void Editor_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Escape) return;
        e.Handled = true;
        CloseEditor();
    }

    private void CancelEdit_Click(object sender, RoutedEventArgs e) => CloseEditor();

    private void SaveEdit_Click(object sender, RoutedEventArgs e) => _ = SubmitEditor();

    /// <summary>先校验（得到规范化后的内容，如从网址中提取域名），通过后再保存。</summary>
    private async Task SubmitEditor()
    {
        if (_editIndex is not { } index || ValueBox.Text.Trim().Length == 0) return;
        var rule = new CustomRuleItem(DraftKind, ValueBox.Text, DraftTarget(), _draftEnabled);
        var (ok, err) = await Model.CheckCustomRule(rule);
        if (_editIndex != index) return; // 校验期间表单已关闭或换了一条
        if (ok is null)
        {
            ShowEditorError(err ?? "");
            return;
        }
        var list = Model.CustomRules.Rules.ToList();
        if (index >= 0 && index < list.Count) list[index] = ok;
        else list.Add(ok);
        CloseEditor();
        await Model.SaveCustomRules(list);
    }

    // ---------- 规则集 ----------

    private void RefreshProviders()
    {
        var providers = Model.RuleProviders;
        var connected = Model.Connected;
        ProvidersSection.Visibility = Ui.Show(providers.Count > 0);
        ProvidersHeader.Text = L.T("rules.providers", providers.Count);
        UpdateAllButton.IsEnabled = connected && _updating.Count == 0 && providers.Any(p => p.Vehicle == "http");
        ToolTipService.SetToolTip(UpdateAllButton, connected ? null : L.T("rules.connect_to_update"));
        ProviderList.ItemsSource = providers.Select(p => new ProviderLine(p, connected, _updating.Contains(p.Name))).ToList();
    }

    private async Task UpdateProviders(IReadOnlyList<string> names)
    {
        foreach (var n in names) _updating.Add(n);
        RefreshProviders();
        foreach (var n in names)
        {
            await Model.UpdateRuleProvider(n);
            _updating.Remove(n);
            RefreshProviders();
        }
    }

    private void UpdateProvider_Click(object sender, RoutedEventArgs e)
    {
        if (sender is FrameworkElement { Tag: string name } && !_updating.Contains(name)) _ = UpdateProviders([name]);
    }

    /// <summary>只更新远程（http）规则集，本地文件和内联的没有可更新的内容。</summary>
    private void UpdateAll_Click(object sender, RoutedEventArgs e) =>
        _ = UpdateProviders(Model.RuleProviders.Where(p => p.Vehicle == "http").Select(p => p.Name).ToList());

    // ---------- 规则表 ----------

    private void RefreshTable()
    {
        var all = Model.RuleRows;
        var policy = (RulePolicy)Math.Clamp(PolicySeg.SelectedIndex, 0, 3);
        var q = RulesSearch.Text.Trim();
        var matched = all
            .Where(r => policy == RulePolicy.All || PolicyOf(r.Proxy) == policy)
            .Where(r => q.Length == 0
                || r.Payload.Contains(q, StringComparison.OrdinalIgnoreCase)
                || r.Kind.Contains(q, StringComparison.OrdinalIgnoreCase)
                || r.Proxy.Contains(q, StringComparison.OrdinalIgnoreCase));
        var s = _sort;
        var list = matched
            .StableSorted((a, b) => s.Key switch
            {
                "kind" => s.Order(a.Kind, b.Kind) ?? s.Order(a.Index, b.Index),
                "payload" => s.Order(a.Payload, b.Payload) ?? s.Order(a.Index, b.Index),
                "proxy" => s.Order(a.Proxy, b.Proxy) ?? s.Order(a.Index, b.Index),
                _ => s.Order(a.Index, b.Index),
            })
            .ConvertAll(r => new RuleLine(r));
        RuleList.ItemsSource = list;
        PayloadHeader.Title = L.T("rules.col_payload", list.Count);
        foreach (var cell in new[] { SortIndex, SortKind, PayloadHeader, SortProxy })
        {
            cell.IsActive = (string)cell.Tag == _sort.Key;
            cell.Ascending = _sort.Ascending;
        }

        var empty = list.Count == 0;
        RuleList.Visibility = Ui.Show(!empty);
        RulesEmpty.Visibility = Ui.Show(empty);
        RulesEmptyIcon.Icon = all.Count == 0 ? "filter" : "search";
        RulesEmptyText.Text = all.Count == 0
            ? L.T(Model.LoadingRules ? "rules.loading" : "rules.empty")
            : L.T("rules.no_match");
    }

    private void RulesSearch_TextChanged(object sender, TextChangedEventArgs e) => RefreshTable();

    private void PolicySeg_SelectionChanged(object? sender, int index) => RefreshTable();

    // 表格排序：在本次运行内记住（离开页面再回来保持）
    private static readonly TableSort<string> _sort = new("index", ascending: true);

    private void Sort_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not SortHeaderCell { Tag: string key } cell) return;
        _sort.Toggle(key, cell.DefaultAscending);
        RefreshTable();
    }

    // ---------- 行的悬停底色 ----------

    private void Row_PointerEntered(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Panel p) p.Background = Ui.Brush("CaralHover");
    }

    private void Row_PointerExited(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Panel p) p.Background = _clear;
    }
}
