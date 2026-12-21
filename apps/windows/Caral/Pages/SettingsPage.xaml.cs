using System.Reflection;
using Caral.Controls;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.System;

namespace Caral.Pages;

public sealed partial class SettingsPage : CaralPage
{
    /// <summary>把模型状态写回控件时为 true，期间控件的变化事件不再写回模型。</summary>
    private bool _syncing = true;
    private string? _shownPaired;
    /// <summary>点「输入配对码」后、还不能直接输入时的说明（没发现设备 / 发现了多台）。</summary>
    private string? _enterHint;
    /// <summary>本次编辑已提交的端口（回车后再失去焦点时不重复保存；重新获得焦点时清空）。</summary>
    private ushort? _portSent;
    private bool? _narrow;
    private readonly string _dataDir;

    public SettingsPage()
    {
        InitializeComponent();

        // 语言：跟随系统 + 已加载的语言包
        var langs = new List<SegmentItem> { new() { Text = L.T("settings.follow_system"), Value = Localizer.System } };
        langs.AddRange(Localizer.Shared.Languages.Select(l => new SegmentItem { Text = l.Name, Value = l.Code }));
        LanguageSegments.SetItems(langs);
        LanguageSegments.SelectedIndex = Math.Max(0, langs.FindIndex(i => i.Value as string == Localizer.Shared.Preference));
        LanguageSegments.SelectionChanged += Language_Changed;

        UpdateAppearance();
        LaunchSwitch.IsOn = Startup.Enabled;
        TraySwitch.IsOn = Model.Prefs.CloseToTray;
        _dataDir = Environment.GetEnvironmentVariable("CARAL_DATA_DIR") is { Length: > 0 } d ? d : AppModel.DefaultDataDir();
        DataDirRow.Hint = _dataDir;
        AppVersion.Text = Assembly.GetExecutingAssembly().GetName().Version?.ToString(3) ?? "";
        _syncing = false;
    }

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.Settings) or nameof(AppModel.Status) or nameof(AppModel.LanInfo) or nameof(AppModel.LanDeviceRows))
            Refresh();
    }

    protected override void Refresh()
    {
        _syncing = true;
        if (Model.Settings is { } s)
        {
            // 接管方式：Windows 没有虚拟网卡，除「仅本地端口」外都显示为系统代理
            var portOnly = s.TakeOver == TakeOver.PortOnly;
            SetTake(TakeSystemCard, TakeSystemTile, !portOnly);
            SetTake(TakePortCard, TakePortTile, portOnly);
            PortDetail.Text = L.T("take.port_detail", s.MixedPort);

            AutoConnectSwitch.IsOn = s.AutoConnect;
            AllowLanSwitch.IsOn = s.AllowLan;
            var lan = Model.LanAddresses();
            AllowLanRow.Hint = s.AllowLan && lan.Count > 0
                ? string.Join("  ", lan.Select(a => $"{a}:{s.MixedPort}"))
                : L.T("settings.allow_lan_hint");

            if (XamlRoot is null || !ReferenceEquals(FocusManager.GetFocusedElement(XamlRoot), PortBox))
                PortBox.Text = s.MixedPort.ToString();
        }
        CoreVersion.Text = Model.Status is { CoreVersion.Length: > 0 } st ? $"mihomo {st.CoreVersion}" : L.T("settings.core_idle");

        RefreshLan();
        _syncing = false;
    }

    private void RefreshLan()
    {
        var info = Model.LanInfo;
        LanSwitch.IsOn = info?.Enabled == true;
        LanPanel.Visibility = Ui.Show(info?.Enabled == true);
        if (info is null) return;

        ThisDeviceName.Text = L.T("lan.this_device", info.DeviceName);
        ThisDeviceId.Text = L.T("lan.device_id", Grouped(info.DeviceId));

        // 配对码框 / 配对失败 / 刚配对成功，同一时间只显示一种（与 macOS 版相同的优先级）
        var code = info.PairingCode;
        PairButtons.Visibility = Ui.Show(code is null);
        CodeBox.Visibility = Ui.Show(code is not null);
        if (code is not null)
        {
            CodeText.Text = code.Length == 6 ? $"{code[..3]} {code[3..]}" : code;
            CodeHint.Text = L.T("lan.code_hint", info.PairingSecsLeft);
            _enterHint = null;
        }
        PairFailedNotice.Visibility = Ui.Show(code is null && info.PairingFailed);
        PairedNotice.Visibility = Ui.Show(code is null && !info.PairingFailed && info.JustPaired is not null);
        PairedNotice.Text = info.JustPaired is { } paired ? L.T("lan.paired_with", paired) : "";
        if (info.JustPaired is { } name && name != _shownPaired) Model.Message = L.T("lan.paired_with", name);
        _shownPaired = info.JustPaired;

        // 说明是「没发现设备 / 发现了多台」时写的：附近正好剩一台未配对的设备后就过时了
        if (_enterHint is not null && info.Devices.Count(d => !d.Paired && d.Online) == 1) _enterHint = null;
        UpdateEnterHint();

        var rows = Model.LanDeviceRows;
        DeviceList.ItemsSource = rows.Select((r, i) => new LanDeviceItem(r, i > 0)).ToList();
        LanSearching.Visibility = Ui.Show(rows.Count == 0);
        SearchingRing.IsActive = rows.Count == 0;
    }

    private void UpdateEnterHint()
    {
        EnterHintNotice.Text = _enterHint ?? "";
        EnterHintNotice.Visibility = Ui.Show(_enterHint is not null && Model.LanInfo?.PairingCode is null);
    }

    /// <summary>设备 ID 每 4 位一组，方便两台设备上核对。</summary>
    private static string Grouped(string id) => string.Join(" ", id.Chunk(4).Select(c => new string(c)));

    private static void SetTake(SelectCard card, IconTile tile, bool selected)
    {
        card.IsSelected = selected;
        tile.Foreground = Ui.Brush(selected ? "CaralAccentText" : "CaralText2");
        tile.Background = Ui.Brush(selected ? "CaralAccentSoft" : "CaralInset");
    }

    /// <summary>窗口较窄时三张接管方式卡片改为上下排列，免得说明文字挤成一列。</summary>
    private void Body_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        var narrow = e.NewSize.Width < 700;
        if (narrow == _narrow) return;
        _narrow = narrow;
        TakeGrid.ColumnDefinitions.Clear();
        TakeGrid.RowDefinitions.Clear();
        for (var i = 0; i < TakeGrid.Children.Count; i++)
        {
            if (narrow) TakeGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            else TakeGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            var child = (FrameworkElement)TakeGrid.Children[i];
            Grid.SetColumn(child, narrow ? 0 : i);
            Grid.SetRow(child, narrow ? i : 0);
        }
    }

    // ---------- 外观与语言 ----------

    private void UpdateAppearance()
    {
        var a = Model.Prefs.Appearance;
        AppearSystemCard.IsSelected = AppearSystemMark.IsChecked = a == AppearancePref.System;
        AppearLightCard.IsSelected = AppearLightMark.IsChecked = a == AppearancePref.Light;
        AppearDarkCard.IsSelected = AppearDarkMark.IsChecked = a == AppearancePref.Dark;
    }

    private void Appearance_Click(object sender, RoutedEventArgs e)
    {
        var pref = ReferenceEquals(sender, AppearLightCard) ? AppearancePref.Light
            : ReferenceEquals(sender, AppearDarkCard) ? AppearancePref.Dark
            : AppearancePref.System;
        if (pref == Model.Prefs.Appearance) return;
        Model.Prefs.Appearance = pref;
        Model.Prefs.Save();
        UpdateAppearance();
        App.Instance?.ApplyTheme();
    }

    private void Language_Changed(object? sender, int index)
    {
        if (_syncing || LanguageSegments.SelectedItem?.Value is not string code) return;
        Model.Prefs.Language = code;
        Model.Prefs.Save();
        Localizer.Shared.Preference = code; // 主窗口收到通知后重新加载页面
    }

    // ---------- 常规、接管方式、端口 ----------

    private void Launch_Toggled(object sender, RoutedEventArgs e)
    {
        if (_syncing) return;
        try
        {
            Startup.Enabled = LaunchSwitch.IsOn;
        }
        catch (Exception ex)
        {
            Model.Message = L.T("settings.launch_failed", ex.Message);
        }
    }

    private void Tray_Toggled(object sender, RoutedEventArgs e)
    {
        if (_syncing) return;
        Model.Prefs.CloseToTray = TraySwitch.IsOn;
        Model.Prefs.Save();
    }

    private void AutoConnect_Toggled(object sender, RoutedEventArgs e) => Save(autoConnect: AutoConnectSwitch.IsOn);

    private void AllowLan_Toggled(object sender, RoutedEventArgs e) => Save(allowLan: AllowLanSwitch.IsOn);

    private void TakeSystem_Click(object sender, RoutedEventArgs e) => Save(take: TakeOver.SystemProxy);

    private void TakePort_Click(object sender, RoutedEventArgs e) => Save(take: TakeOver.PortOnly);

    /// <summary>端口：回车保存（失去焦点时也保存）；不合法时恢复为当前端口。</summary>
    private void PortBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        CommitPort();
    }

    private void PortBox_LostFocus(object sender, RoutedEventArgs e) => CommitPort();

    private void PortBox_GotFocus(object sender, RoutedEventArgs e) => _portSent = null;

    private void CommitPort()
    {
        if (Model.Settings is not { } s) return;
        if (ushort.TryParse(PortBox.Text.Trim(), out var port) && port >= 1024)
        {
            if (port == s.MixedPort || port == _portSent) return;
            _portSent = port;
            Save(port: port);
        }
        else
        {
            PortBox.Text = s.MixedPort.ToString();
        }
    }

    /// <summary>端口、局域网、接管方式、自动连接一起保存（连接中需要时核心会自动重连）。</summary>
    private void Save(ushort? port = null, bool? allowLan = null, TakeOver? take = null, bool? autoConnect = null)
    {
        if (_syncing || Model.Settings is not { } s) return;
        var p = port ?? s.MixedPort;
        var lan = allowLan ?? s.AllowLan;
        var t = take ?? s.TakeOver;
        var auto = autoConnect ?? s.AutoConnect;
        if (p == s.MixedPort && lan == s.AllowLan && t == s.TakeOver && auto == s.AutoConnect) return;
        _ = Model.SaveSettings(p, lan, t, auto);
    }

    // ---------- 局域网同步 ----------

    private void Lan_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncing) _ = Model.SetLanEnabled(LanSwitch.IsOn);
    }

    private void PairNew_Click(object sender, RoutedEventArgs e)
    {
        _enterHint = null;
        UpdateEnterHint();
        _ = Model.BeginLanPairing();
    }

    private void CancelPairing_Click(object sender, RoutedEventArgs e) => _ = Model.CancelLanPairing();

    /// 「输入配对码」：附近只有一台未配对的设备时直接输入；否则说明下一步怎么做
    private async void EnterCode_Click(object sender, RoutedEventArgs e)
    {
        var candidates = Model.LanInfo?.Devices.Where(d => !d.Paired && d.Online).ToList() ?? [];
        if (candidates.Count == 1)
        {
            _enterHint = null;
            UpdateEnterHint();
            await EnterCodeFor(candidates[0]);
            return;
        }
        _enterHint = L.T(candidates.Count == 0 ? "lan.enter_code_none" : "lan.enter_code_choose");
        UpdateEnterHint();
    }

    private async Task EnterCodeFor(LanDeviceInfo d)
    {
        var code = await Prompt($"{L.T("lan.pair")} · {d.Name}", "", L.T("lan.enter_code"));
        var digits = new string((code ?? "").Where(char.IsAsciiDigit).ToArray());
        if (digits.Length > 0) _ = Model.PairLan(d.Id, digits);
    }

    private static string? IdOf(object sender) => (sender as FrameworkElement)?.Tag as string;

    private async void Pair_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is not { } id || Model.LanInfo?.Devices.FirstOrDefault(d => d.Id == id) is not { } d) return;
        _enterHint = null;
        UpdateEnterHint();
        await EnterCodeFor(d);
    }

    private void Sync_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id) _ = Model.SyncLan(id);
    }

    private async void Unpair_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is not { } id || Model.LanInfo?.Devices.FirstOrDefault(d => d.Id == id) is not { } d) return;
        if (await Confirm(L.T("lan.unpair_confirm", d.Name), L.T("lan.unpair_hint"), L.T("lan.unpair"), destructive: true))
            _ = Model.UnpairLan(id);
    }

    // ---------- 高级 ----------

    private void Reveal_Click(object sender, RoutedEventArgs e) => Ui.OpenFolder(_dataDir);
}

/// <summary>
/// 设备列表的一行（x:Bind 用，只读属性）：在 <see cref="LanDeviceRow"/> 之上算好显示用的颜色与可见性。
/// 主题切换时页面会重新加载，所以颜色在创建时取一次即可。
/// </summary>
public sealed partial class LanDeviceItem
{
    public LanDeviceItem(LanDeviceRow row, bool divider)
    {
        var d = row.Info;
        Id = d.Id;
        Name = d.Name;
        Detail = row.Detail;
        Busy = row.Busy;
        Online = d.Online;
        DividerVisibility = Ui.Show(divider);
        PairedBadgeVisibility = Ui.Show(d.Paired);
        BusyVisibility = Ui.Show(row.Busy);
        // 未配对、在线的设备可以输入配对码；已配对的可以立即同步或取消配对；进行中只显示转圈
        PairVisibility = Ui.Show(!row.Busy && !d.Paired && d.Online);
        PairedActionsVisibility = Ui.Show(!row.Busy && d.Paired);
        DotFill = Ui.Brush(d.Online ? "CaralMint" : "CaralText3");
        DotOpacity = d.Online ? 1 : 0.5;
        DetailForeground = Ui.Brush(d.ErrorCode is not null && !row.Busy ? "CaralRed" : "CaralText3");
    }

    public string Id { get; }
    public string Name { get; }
    public string Detail { get; }
    public bool Busy { get; }
    public bool Online { get; }
    public Visibility DividerVisibility { get; }
    public Visibility PairedBadgeVisibility { get; }
    public Visibility BusyVisibility { get; }
    public Visibility PairVisibility { get; }
    public Visibility PairedActionsVisibility { get; }
    public Brush DotFill { get; }
    public double DotOpacity { get; }
    public Brush DetailForeground { get; }
}
