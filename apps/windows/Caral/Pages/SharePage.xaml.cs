using System.Diagnostics;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace Caral.Pages;

/// <summary>互传：在已配对的设备之间直接传文字、图片和文件，以及同步剪贴板。</summary>
public sealed partial class SharePage : CaralPage
{
    /// <summary>正在用代码更新开关，不当作用户操作</summary>
    private bool _syncing;
    private IReadOnlyList<ShareRow> _shown = [];

    public SharePage() => InitializeComponent();

    protected override void OnShown() => _ = Model.RefreshShare();

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.Share) or nameof(AppModel.LanInfo) or nameof(AppModel.ShareTarget)) Refresh();
    }

    protected override void Refresh()
    {
        var paired = Model.HasPairedDevice;
        NeedPair.Visibility = Ui.Show(Model.LanInfo is not null && !paired);
        Main.Visibility = Ui.Show(paired && Model.Share is not null);
        if (Model.Share is not { } s) return;

        _syncing = true;
        ShareSwitch.IsOn = s.Enabled;
        ClipSwitch.IsOn = s.Clipboard;
        _syncing = false;
        Composer.Visibility = Ui.Show(s.Enabled);
        ClipPanel.Visibility = Ui.Show(s.Enabled);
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

    private void OpenPairing_Click(object sender, RoutedEventArgs e) => Go(Tab.Settings);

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

    // ---------- 记录 ----------

    private ShareItemInfo? ItemOf(object sender) =>
        (sender as FrameworkElement)?.Tag is string id ? Model.Share?.Items.FirstOrDefault(i => i.Id == id) : null;

    private async void Copy_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is not { } i) return;
        var ok = await ClipboardSync.Write(i.Kind, i.Kind == ShareKind.Text ? Model.ShareText(i.Id) : "", i.Paths);
        Model.Message = L.T(ok ? "share.copied" : "share.file_missing");
    }

    private void Reveal_Click(object sender, RoutedEventArgs e)
    {
        if (ItemOf(sender) is not { } i) return;
        if (i.Paths.FirstOrDefault(p => File.Exists(p) || Directory.Exists(p)) is { } path)
            Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{path}\"") { UseShellExecute = true });
        else
            Model.Message = L.T("share.file_missing");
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
