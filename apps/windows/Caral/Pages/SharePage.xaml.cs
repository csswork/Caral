using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;

namespace Caral.Pages;

/// <summary>
/// 互传：自己的设备在同一网络里直接连起来（自动配对，不用验证码），下面有三个各自独立的子功能：
/// 收发文字和文件、同步剪贴板、同步配置。
/// </summary>
public sealed partial class SharePage : CaralPage
{
    /// <summary>正在用代码更新开关，不当作用户操作</summary>
    private bool _syncing;
    private IReadOnlyList<ShareRow> _shown = [];
    private IReadOnlyList<LanDeviceRow> _shownDevices = [];

    public SharePage()
    {
        InitializeComponent();
        PaneSegments.SetItems([new() { Text = L.T("share.tab_send"), Value = false }, new() { Text = L.T("share.history"), Value = true }]);
    }

    private void Pane_Changed(object? sender, int index) => Model.ShareHistoryShown = index == 1;

    protected override void OnShown() => _ = Model.RefreshShare();

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.Share) or nameof(AppModel.LanInfo) or nameof(AppModel.LanDeviceRows) or nameof(AppModel.ShareTarget) or nameof(AppModel.ShareHistoryShown)) Refresh();
    }

    protected override void Refresh()
    {
        PaneSegments.SelectedIndex = Model.ShareHistoryShown ? 1 : 0;
        SendPane.Visibility = Ui.Show(!Model.ShareHistoryShown);
        HistoryPanel.Visibility = Ui.Show(Model.ShareHistoryShown);
        RefreshDevices();
        var on = Model.LanInfo?.Enabled == true;
        var paired = Model.HasPairedDevice;
        FeaturePanel.Visibility = Ui.Show(on && Model.Share is not null);
        Composer.Visibility = Ui.Show(paired && Model.Share?.Enabled == true);
        if (Model.Share is not { } s) return;

        _syncing = true;
        ShareSwitch.IsOn = s.Enabled;
        ClipSwitch.IsOn = s.Clipboard;
        _syncing = false;
        ClipOffNotice.Text = L.T("share.clip_off", string.Join("、", s.ClipOff));
        ClipOffNotice.Visibility = Ui.Show(s.Clipboard && s.ClipOff.Length > 0);

        var devices = Model.ShareDevices;
        // 选中的设备离线了：回到「所有在线设备」，按钮上看得到
        if (Model.ShareTarget is { } t && devices.All(d => d.Id != t)) Model.ShareTarget = null;
        TargetText.Text = devices.Count == 0
            ? L.T("share.no_online")
            : $"{L.T("share.to")} {devices.FirstOrDefault(d => d.Id == Model.ShareTarget)?.Name ?? L.T("share.all_devices")}";
        TargetButton.IsEnabled = PickButton.IsEnabled = ClipButton.IsEnabled = devices.Count > 0;
        UpdateSend();

        // 每秒都会刷新一次在线状态：记录没变就不重建列表，免得打断鼠标悬停和键盘焦点
        var rows = Model.ShareRows;
        if (!rows.SequenceEqual(_shown))
        {
            _shown = rows;
            ItemList.ItemsSource = rows.Select((r, i) => new ShareLine(r, i > 0)).ToList();
        }
        EmptyText.Visibility = Ui.Show(rows.Count == 0);
        ClearButton.Visibility = Ui.Show(rows.Count > 0);
    }

    private void UpdateSend() => SendButton.IsEnabled = Model.ShareDevices.Count > 0 && !string.IsNullOrWhiteSpace(TextInput.Text);

    // ---------- 设备与配对 ----------

    private void RefreshDevices()
    {
        var info = Model.LanInfo;
        _syncing = true;
        LanSwitch.IsOn = info?.Enabled == true;
        ConfigSwitch.IsOn = info?.SyncConfig == true;
        AiKeySwitch.IsOn = info?.ShareAiKey == true;
        _syncing = false;
        LanPanel.Visibility = Ui.Show(info?.Enabled == true);
        if (info is null) return;
        AiKeyPanel.Visibility = Ui.Show(info.SyncConfig);

        PairTitle.Text = info.Pairing
            ? L.T("lan.pair_wait", $"{info.PairingSecsLeft / 60}:{info.PairingSecsLeft % 60:00}")
            : L.T("lan.this_device", info.DeviceName);
        PairTitle.Foreground = Ui.Brush(info.Pairing ? "CaralAccentText" : "CaralText");
        PairHint.Text = L.T(info.Pairing ? "lan.pair_wait_hint" : "lan.pair_new_help");
        PairRing.IsActive = info.Pairing;
        PairButton.Content = L.T(info.Pairing ? "lan.pair_stop" : "lan.pair_new");
        // 还没有配对过设备时，配对是这一页的主要操作
        PairButton.Style = Ui.Style(!info.Pairing && !Model.HasPairedDevice ? "CaralPrimaryButton" : "CaralSecondaryButton");

        var rows = Model.LanDeviceRows;
        LanSearching.Visibility = Ui.Show(rows.Count == 0);
        if (rows.SequenceEqual(_shownDevices)) return;
        _shownDevices = rows;
        DeviceList.ItemsSource = rows.Select((r, i) => new LanDeviceItem(r, i > 0)).ToList();
    }

    private void Lan_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncing) _ = Model.SetLanEnabled(LanSwitch.IsOn);
    }

    private void Pair_Click(object sender, RoutedEventArgs e) =>
        _ = Model.LanInfo?.Pairing == true ? Model.CancelLanPairing() : Model.BeginLanPairing();

    private void Sync_Click(object sender, RoutedEventArgs e) => _ = Model.SyncLan();

    private async void Unpair_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.Tag is not string id || Model.LanInfo?.Devices.FirstOrDefault(d => d.Id == id) is not { } d) return;
        if (await Confirm(L.T("lan.unpair_confirm", d.Name), L.T("lan.unpair_hint"), L.T("lan.unpair"), destructive: true)) await Model.UnpairLan(id);
    }

    // ---------- 发送 ----------

    private void TextInput_TextChanged(object sender, TextChangedEventArgs e) => UpdateSend();

    private async void Send_Click(object sender, RoutedEventArgs e)
    {
        // TextBox 里的换行是单个 \r
        var text = TextInput.Text.ReplaceLineEndings("\n");
        if (await Model.SendShare(ShareContent.OfText(text))) TextInput.Text = "";
    }

    private async void Pick_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            var picker = new Microsoft.Windows.Storage.Pickers.FileOpenPicker(XamlRoot.ContentIslandEnvironment.AppWindowId);
            picker.FileTypeFilter.Add("*");
            var files = await picker.PickMultipleFilesAsync();
            if (files.Count > 0) await Model.SendShare(ShareContent.OfFiles(files.Select(f => f.Path).ToList()));
        }
        catch (Exception ex)
        {
            Model.Message = ex.Message;
        }
    }

    private async void SendClipboard_Click(object sender, RoutedEventArgs e)
    {
        if (App.Instance?.Clipboard is not { } clipboard) return;
        if (await clipboard.ReadCurrent() is { } content) await Model.SendShare(content);
        else Model.Message = L.T("share.clipboard_empty");
    }

    private void Composer_DragOver(object sender, DragEventArgs e)
    {
        if (!e.DataView.Contains(StandardDataFormats.StorageItems) || Model.ShareDevices.Count == 0) return;
        e.AcceptedOperation = DataPackageOperation.Copy;
        e.DragUIOverride.Caption = L.T("share.drop");
        e.Handled = true;
    }

    private async void Composer_Drop(object sender, DragEventArgs e)
    {
        if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
        e.Handled = true;
        var deferral = e.GetDeferral();
        List<string> paths;
        try
        {
            paths = (await e.DataView.GetStorageItemsAsync()).Select(i => i.Path).Where(p => p.Length > 0).ToList();
        }
        catch (Exception ex)
        {
            Model.Message = ex.Message;
            return;
        }
        finally
        {
            deferral.Complete();
        }
        if (paths.Count > 0) await Model.SendShare(ShareContent.OfFiles(paths));
    }

    private void TargetMenu_Opening(object? sender, object e)
    {
        TargetMenu.Items.Clear();
        Add(L.T("share.all_devices"), null);
        TargetMenu.Items.Add(new MenuFlyoutSeparator());
        foreach (var d in Model.ShareDevices) Add(d.Name, d.Id);

        void Add(string text, string? id)
        {
            var item = new ToggleMenuFlyoutItem { Text = text, IsChecked = Model.ShareTarget == id };
            item.Click += (_, _) => Model.ShareTarget = id;
            TargetMenu.Items.Add(item);
        }
    }

    // ---------- 开关 ----------

    private void Share_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncing) _ = Model.SetShareEnabled(ShareSwitch.IsOn);
    }

    private void Clip_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncing) _ = Model.SetShareClipboard(ClipSwitch.IsOn);
    }

    private void Config_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncing) _ = Model.SetSyncConfig(ConfigSwitch.IsOn);
    }

    private void AiKey_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_syncing) _ = Model.SetLanShareAiKey(AiKeySwitch.IsOn);
    }

    // ---------- 记录 ----------

    private ShareItemInfo? ItemOf(object sender) =>
        (sender as FrameworkElement)?.Tag is string id ? Model.Share?.Items.FirstOrDefault(i => i.Id == id) : null;

    private async void Copy_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is not { } i) return;
        Model.Message = L.T(await ShareActions.Copy(Model, i) ? "share.copied" : "share.file_missing");
    }

    private async void Save_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is { } i) await ShareActions.SaveAs(Model, i, XamlRoot.ContentIslandEnvironment.AppWindowId);
    }

    private void Reveal_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is { } i) ShareActions.Reveal(Model, i);
    }

    private void Resend_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is not { } item || sender is not FrameworkElement button) return;
        var menu = new MenuFlyout();
        foreach (var d in Model.ShareDevices)
        {
            var m = new MenuFlyoutItem { Text = $"{L.T("share.to")} {d.Name}" };
            m.Click += (_, _) => _ = Model.ResendShare(item.Id, d.Id);
            menu.Items.Add(m);
        }
        if (menu.Items.Count == 0) menu.Items.Add(new MenuFlyoutItem { Text = L.T("share.no_online"), IsEnabled = false });
        menu.ShowAt(button);
    }

    private void Remove_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is { } i) _ = Model.RemoveShare(i.Id);
    }

    private async void Clear_Click(object sender, RoutedEventArgs e)
    {
        if (await Confirm(L.T("share.clear"), L.T("share.clear_hint"), L.T("share.clear"), destructive: true)) await Model.ClearShare();
    }
}

/// <summary>设备列表的一行（x:Bind 用，只读属性）。主题切换时页面会重新加载，所以颜色在创建时取一次即可。</summary>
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
        PairedVisibility = Ui.Show(d.Paired);
        BusyVisibility = Ui.Show(row.Busy);
        SyncVisibility = Ui.Show(row.CanSync && !row.Busy);
        DotFill = Ui.Brush(d.Online ? "CaralMint" : "CaralText3");
        DotOpacity = d.Online ? 1 : 0.5;
        DetailForeground = Ui.Brush(row.Failed ? "CaralRed" : "CaralText3");
    }

    public string Id { get; }
    public string Name { get; }
    public string Detail { get; }
    public bool Busy { get; }
    public bool Online { get; }
    public Visibility DividerVisibility { get; }
    public Visibility PairedVisibility { get; }
    public Visibility BusyVisibility { get; }
    public Visibility SyncVisibility { get; }
    public Brush DotFill { get; }
    public double DotOpacity { get; }
    public Brush DetailForeground { get; }
}

/// <summary>记录列表的一行（x:Bind 用，只读属性）：在 <see cref="ShareRow"/> 之上算好图标与可见性。</summary>
public sealed partial class ShareLine
{
    public ShareLine(ShareRow row, bool divider)
    {
        var i = row.Info;
        Id = i.Id;
        Title = i.Clipboard ? $"{L.T("share.clip_tag")} · {row.Title}" : row.Title;
        TitleLines = i.Kind == ShareKind.Text ? 3 : 1;
        Summary = row.Summary;
        Progress = row.Progress;
        Fraction = row.Fraction;
        Error = row.Error;
        Icon = i.Kind switch
        {
            ShareKind.Text => i.Clipboard ? "clipboard" : "listRows",
            ShareKind.Image => "image",
            _ => "file",
        };
        RemoveIcon = row.Active ? "close" : "trash";
        RemoveText = L.T(row.Active ? "share.cancel" : "share.remove");
        DividerVisibility = Ui.Show(divider);
        ProgressVisibility = Ui.Show(row.Active);
        ErrorVisibility = Ui.Show(row.Error.Length > 0);
        ActionsVisibility = Ui.Show(!row.Active);
        RevealVisibility = Ui.Show(!row.Active && i.Kind != ShareKind.Text);
    }

    public string Id { get; }
    public string Title { get; }
    public int TitleLines { get; }
    public string Summary { get; }
    public string Progress { get; }
    public double Fraction { get; }
    public string Error { get; }
    public string Icon { get; }
    public string RemoveIcon { get; }
    public string RemoveText { get; }
    public Visibility DividerVisibility { get; }
    public Visibility ProgressVisibility { get; }
    public Visibility ErrorVisibility { get; }
    public Visibility ActionsVisibility { get; }
    public Visibility RevealVisibility { get; }
}
