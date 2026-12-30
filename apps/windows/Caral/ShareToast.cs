using System.Diagnostics;
using Caral.Controls;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Windows.Graphics;

namespace Caral;

/// <summary>
/// 收到其他设备主动发来的内容时，在屏幕右下角弹出的提醒：文字可以直接复制，文件和图片可以另存为或打开所在目录（对应 macOS 版 ShareAlerts.swift）。
/// 用自己的置顶小窗口：主窗口关着、在别的程序里都看得到，也不会抢走输入焦点。只在界面线程上使用。
/// </summary>
public sealed class ShareToast(AppModel model)
{
    /// <summary>同时显示的上限，更早的可以在「记录」里找到。</summary>
    private const int Limit = 3;
    private const double CardWidth = 360;

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    private Window? _window;
    private StackPanel? _list;

    public void Show(ShareItemInfo item)
    {
        EnsureWindow();
        _list!.Children.Insert(0, Card(item));
        while (_list.Children.Count > Limit) _list.Children.RemoveAt(_list.Children.Count - 1);
        _window!.AppWindow.Show(activateWindow: false);
    }

    public void Close()
    {
        _window?.Close();
        _window = null;
        _list = null;
    }

    private void EnsureWindow()
    {
        if (_window is not null) return;
        _list = new StackPanel { Spacing = 8, Width = CardWidth, Padding = new Thickness(12), VerticalAlignment = VerticalAlignment.Top, HorizontalAlignment = HorizontalAlignment.Left };
        var root = new Grid { RequestedTheme = Ui.ActualTheme, Background = Ui.Brush("CaralBg"), Children = { _list } };
        var w = new Window { Content = root, Title = "Caral" };
        var p = OverlappedPresenter.Create();
        p.SetBorderAndTitleBar(hasBorder: true, hasTitleBar: false);
        p.IsAlwaysOnTop = true;
        p.IsResizable = p.IsMaximizable = p.IsMinimizable = false;
        w.AppWindow.SetPresenter(p);
        w.AppWindow.IsShownInSwitchers = false;
        w.Closed += (_, _) =>
        {
            if (_window != w) return;
            _window = null;
            _list = null;
        };
        _window = w;
        Place(150); // 先放到大概的位置，排好版后再按实际高度调整
        _list.SizeChanged += (_, e) => Place(e.NewSize.Height);
    }

    /// <summary>按内容高度调整大小，贴着工作区右下角（不盖住任务栏）。</summary>
    private void Place(double height)
    {
        if (_window is not { } w) return;
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(w)) / 96.0;
        if (scale <= 0) scale = 1;
        var area = DisplayArea.Primary.WorkArea;
        var margin = (int)(12 * scale);
        w.AppWindow.ResizeClient(new SizeInt32((int)Math.Ceiling(CardWidth * scale), (int)Math.Ceiling(Math.Max(height, 40) * scale)));
        var size = w.AppWindow.Size;
        w.AppWindow.Move(new PointInt32(area.X + area.Width - size.Width - margin, area.Y + area.Height - size.Height - margin));
    }

    private void Dismiss(FrameworkElement card)
    {
        if (_list is null) return;
        _list.Children.Remove(card);
        if (_list.Children.Count == 0) Close();
    }

    private FrameworkElement Card(ShareItemInfo item)
    {
        var text = item.Kind == ShareKind.Text;
        var body = new StackPanel { Spacing = 2 };
        body.Children.Add(new TextBlock
        {
            Text = L.T(text ? "share.got_text" : "share.got_file", item.Transfers.FirstOrDefault()?.DeviceName ?? ""),
            Style = Ui.Style("CaralFootnote"),
        });
        body.Children.Add(new TextBlock
        {
            Text = AppModel.TitleOf(item), Style = Ui.Style("CaralRowTitle"),
            TextWrapping = TextWrapping.Wrap, MaxLines = text ? 4 : 2, TextTrimming = TextTrimming.CharacterEllipsis,
        });
        if (!text) body.Children.Add(new TextBlock { Text = $"{Fmt.Bytes(item.Size)} · {L.T("share.in_downloads")}", Style = Ui.Style("CaralFootnote") });

        var close = new Button { Style = Ui.Style("CaralIconButton"), Content = new CaralIcon { Icon = "close", Size = 12 }, VerticalAlignment = VerticalAlignment.Top };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(close, L.T("common.close"));

        var top = new Grid { ColumnSpacing = 8 };
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        top.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        top.Children.Add(body);
        Grid.SetColumn(close, 1);
        top.Children.Add(close);
        var actions = new Grid { ColumnSpacing = 8 };
        Button Action(string key, string style)
        {
            var b = new Button { Content = L.T(key), Style = Ui.Style(style), HorizontalAlignment = HorizontalAlignment.Stretch };
            Grid.SetColumn(b, actions.ColumnDefinitions.Count);
            actions.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            actions.Children.Add(b);
            return b;
        }

        var card = new Border
        {
            Style = Ui.Style("CaralCard"), Background = Ui.Brush("CaralSurface"), Padding = new Thickness(12),
            Child = new StackPanel { Spacing = 12, Children = { top, actions } },
        };

        // 十几秒后自动收起；鼠标停在上面、正在选保存位置时不收
        var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(15) };
        timer.Tick += (_, _) => { timer.Stop(); Dismiss(card); };
        card.PointerEntered += (_, _) => timer.Stop();
        card.PointerExited += (_, _) => timer.Start();
        card.Unloaded += (_, _) => timer.Stop();
        timer.Start();

        close.Click += (_, _) => Dismiss(card);
        body.Tapped += (_, _) =>
        {
            Dismiss(card);
            App.Instance?.ShowShareHistory();
        };
        if (text)
        {
            var copy = Action("common.copy", "CaralPrimaryButton");
            copy.Click += async (_, _) =>
            {
                timer.Stop();
                copy.Content = L.T(await ShareActions.Copy(model, item) ? "share.copied" : "share.file_missing");
                await Task.Delay(900);
                Dismiss(card);
            };
            return card;
        }
        Action("share.save_as", "CaralPrimaryButton").Click += async (_, _) =>
        {
            timer.Stop();
            if (_window is not { } w) return;
            if (await ShareActions.SaveAs(model, item, w.AppWindow.Id)) Dismiss(card);
            else timer.Start();
        };
        Action("share.open_folder", "CaralSecondaryButton").Click += (_, _) =>
        {
            ShareActions.Reveal(model, item);
            Dismiss(card);
        };
        return card;
    }
}

/// <summary>互传记录与弹出提醒共用的操作。</summary>
public static class ShareActions
{
    public static Task<bool> Copy(AppModel model, ShareItemInfo i) =>
        ClipboardSync.Write(i.Kind, i.Kind == ShareKind.Text ? model.ShareText(i.Id) : "", i.Paths);

    /// <summary>在资源管理器里打开所在目录并选中。</summary>
    public static void Reveal(AppModel model, ShareItemInfo i)
    {
        if (i.Paths.FirstOrDefault(p => File.Exists(p) || Directory.Exists(p)) is { } path)
            Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{path}\"") { UseShellExecute = true });
        else
            model.Message = L.T("share.file_missing");
    }

    /// <summary>另存为：文字和单个文件选保存位置，多个文件或文件夹选目标目录。返回是否已保存。</summary>
    public static async Task<bool> SaveAs(AppModel model, ShareItemInfo i, Microsoft.UI.WindowId owner)
    {
        try
        {
            if (i.Kind == ShareKind.Text || (i.Paths.Length == 1 && File.Exists(i.Paths[0])))
            {
                var name = i.Kind == ShareKind.Text ? L.T("share.text_name", i.Transfers.FirstOrDefault()?.DeviceName ?? "") : i.Names[0];
                var ext = Path.GetExtension(name);
                var picker = new Microsoft.Windows.Storage.Pickers.FileSavePicker(owner) { SuggestedFileName = name };
                if (ext.Length > 1)
                {
                    picker.FileTypeChoices.Add(ext[1..].ToUpperInvariant(), [ext]);
                    picker.DefaultFileExtension = ext;
                }
                return await picker.PickSaveFileAsync() is { } file && await model.SaveShare(i.Id, file.Path, intoDir: false);
            }
            var folder = await new Microsoft.Windows.Storage.Pickers.FolderPicker(owner).PickSingleFolderAsync();
            return folder is not null && await model.SaveShare(i.Id, folder.Path, intoDir: true);
        }
        catch (Exception e)
        {
            model.Message = e.Message;
            return false;
        }
    }
}
