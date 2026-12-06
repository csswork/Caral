using System.Reflection;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;

namespace Caral.Pages;

public sealed partial class SettingsPage : CaralPage
{
    /// <summary>把模型状态写回控件时为 true，期间控件的变化事件不再写回模型。</summary>
    private bool _syncing = true;
    private string? _shownPaired;

    public SettingsPage()
    {
        InitializeComponent();
        LanguageBox.Items.Add(new ComboBoxItem { Content = L.T("settings.follow_system"), Tag = Localizer.System });
        foreach (var lang in Localizer.Shared.Languages)
            LanguageBox.Items.Add(new ComboBoxItem { Content = lang.Name, Tag = lang.Code });
        LanguageBox.SelectedItem = LanguageBox.Items.OfType<ComboBoxItem>()
            .FirstOrDefault(i => i.Tag as string == Localizer.Shared.Preference) ?? LanguageBox.Items[0];
        AppearanceBox.SelectedIndex = (int)Model.Prefs.Appearance;
        LaunchSwitch.IsOn = Startup.Enabled;
        TraySwitch.IsOn = Model.Prefs.CloseToTray;
        DataDir.Text = Environment.GetEnvironmentVariable("CARAL_DATA_DIR") is { Length: > 0 } d ? d : AppModel.DefaultDataDir();
        AppVersion.Text = $"{L.T("home.app_version")} {Assembly.GetExecutingAssembly().GetName().Version?.ToString(3)}";
        _syncing = false;
    }

    /// <summary>在线、未配对的设备显示「配对」。</summary>
    public static Visibility ShowPair(LanDeviceInfo d) => Ui.Show(d.Online && !d.Paired);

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
            AutoConnectSwitch.IsOn = s.AutoConnect;
            AllowLanSwitch.IsOn = s.AllowLan;
            TakeOverButtons.SelectedIndex = s.TakeOver == TakeOver.PortOnly ? 1 : 0;
            if (FocusManager.GetFocusedElement(XamlRoot) != PortBox) PortBox.Value = s.MixedPort;
            PortDetail.Text = L.T("take.port_detail", s.MixedPort);
            var lan = Model.LanAddresses();
            AllowLanHint.Text = s.AllowLan && lan.Count > 0
                ? string.Join("  ", lan.Select(a => $"{a}:{s.MixedPort}"))
                : L.T("settings.allow_lan_hint");
        }
        CoreVersion.Text = Model.Status is { CoreVersion.Length: > 0 } st ? st.CoreVersion : L.T("settings.core_idle");

        var info = Model.LanInfo;
        LanSwitch.IsOn = info?.Enabled == true;
        LanPanel.Visibility = Ui.Show(info?.Enabled == true);
        if (info is not null)
        {
            ThisDevice.Text = L.T("lan.this_device", info.DeviceName);
            CodeBar.IsOpen = info.PairingCode is not null;
            CodeBar.Title = info.PairingCode is { } code ? $"{L.T("lan.code_title")}  {code}" : "";
            CodeBar.Message = L.T("lan.code_hint", info.PairingSecsLeft);
            var rows = Model.LanDeviceRows;
            DeviceList.ItemsSource = rows;
            LanSearching.Visibility = Ui.Show(rows.Count == 0);
            if (info.JustPaired is { } name && name != _shownPaired) Model.Message = L.T("lan.paired_with", name);
            _shownPaired = info.JustPaired;
        }
        _syncing = false;
    }

    private void Language_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncing || LanguageBox.SelectedItem is not ComboBoxItem { Tag: string code }) return;
        Model.Prefs.Language = code;
        Model.Prefs.Save();
        Localizer.Shared.Preference = code; // 主窗口收到通知后重新加载页面
    }

    private void Appearance_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_syncing || AppearanceBox.SelectedIndex < 0) return;
        Model.Prefs.Appearance = (AppearancePref)AppearanceBox.SelectedIndex;
        Model.Prefs.Save();
        App.Instance?.ApplyTheme();
    }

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

    private void Port_ValueChanged(NumberBox sender, NumberBoxValueChangedEventArgs args) => Network_Changed(sender, null);

    /// <summary>接管方式、端口、局域网、自动连接：一起保存（连接中需要时核心会自动重连）。</summary>
    private void Network_Changed(object sender, object? e)
    {
        if (_syncing || Model.Settings is not { } s) return;
        var port = double.IsNaN(PortBox.Value) ? s.MixedPort : (ushort)Math.Clamp(PortBox.Value, 1024, 65535);
        var take = TakeOverButtons.SelectedIndex == 1 ? TakeOver.PortOnly : TakeOver.SystemProxy;
        if (port == s.MixedPort && take == s.TakeOver && AllowLanSwitch.IsOn == s.AllowLan && AutoConnectSwitch.IsOn == s.AutoConnect) return;
        _ = Model.SaveSettings(port, AllowLanSwitch.IsOn, take, AutoConnectSwitch.IsOn);
    }

    private void Lan_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncing) _ = Model.SetLanEnabled(LanSwitch.IsOn);
    }

    private void PairNew_Click(object sender, RoutedEventArgs e) => _ = Model.BeginLanPairing();

    private void CodeBar_Closed(InfoBar sender, InfoBarClosedEventArgs args)
    {
        if (args.Reason == InfoBarCloseReason.CloseButton) _ = Model.CancelLanPairing();
    }

    private static string? IdOf(object sender) => (sender as FrameworkElement)?.Tag as string;

    private async void Pair_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is not { } id) return;
        var code = await Prompt(L.T("lan.pair"), "", L.T("lan.enter_code"));
        if (!string.IsNullOrWhiteSpace(code)) _ = Model.PairLan(id, code);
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

    private void Reveal_Click(object sender, RoutedEventArgs e) => Ui.OpenFolder(DataDir.Text);
}
