using System.ComponentModel;
using Caral.Core;
using Caral.Ffi;
using H.NotifyIcon;
using Microsoft.UI.Xaml.Controls;

namespace Caral;

/// <summary>
/// 通知区域图标：左键打开主窗口，右键菜单里连接/断开、切换模式、退出（对应 macOS 版的菜单栏）。
/// </summary>
public sealed partial class TrayIcon : IDisposable
{
    private readonly AppModel _model;
    private readonly Action _show;
    private readonly Action _quit;
    private readonly TaskbarIcon _icon;

    public TrayIcon(AppModel model, Action show, Action quit)
    {
        _model = model;
        _show = show;
        _quit = quit;
        _icon = new TaskbarIcon
        {
            IconSource = new Microsoft.UI.Xaml.Media.Imaging.BitmapImage(new Uri("ms-appx:///Assets/Caral.ico")),
            ContextMenuMode = ContextMenuMode.PopupMenu,
            LeftClickCommand = new Command(_show),
            NoLeftClickDelay = true,
        };
        Rebuild();
        _icon.ForceCreate();
        _model.PropertyChanged += OnModelChanged;
        Localizer.Shared.Changed += Rebuild;
    }

    private void OnModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(AppModel.Status) or nameof(AppModel.Busy) or nameof(AppModel.Smart)) Rebuild();
    }

    private void Rebuild()
    {
        _icon.ToolTipText = L.T("windows.tray_tooltip", _model.StatusTitle);
        var menu = new MenuFlyout();
        // 通知区域菜单是系统原生菜单（PopupMenu 模式），点击通过 Command 回调
        menu.Items.Add(new MenuFlyoutItem
        {
            Text = L.T(_model.Connected ? "home.tap_disconnect" : "home.tap_connect"),
            IsEnabled = !_model.Busy && _model.HasProfiles,
            Command = new Command(() => _ = _model.ToggleConnect()),
        });
        menu.Items.Add(new MenuFlyoutSeparator());
        foreach (var (mode, key) in new[] { (ProxyMode.Rule, "mode.rule"), (ProxyMode.Global, "mode.global"), (ProxyMode.Direct, "mode.direct") })
        {
            menu.Items.Add(new ToggleMenuFlyoutItem
            {
                Text = L.T(key),
                IsChecked = _model.Mode == mode,
                Command = new Command(() => _ = _model.SetMode(mode)),
            });
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(new ToggleMenuFlyoutItem
        {
            Text = L.T("smart.title"),
            IsChecked = _model.Smart.Enabled,
            Command = new Command(() => _ = _model.SaveSmart(_model.Smart with { Enabled = !_model.Smart.Enabled })),
        });
        menu.Items.Add(new MenuFlyoutSeparator());
        menu.Items.Add(new MenuFlyoutItem { Text = L.T("menu.open_main"), Command = new Command(_show) });
        menu.Items.Add(new MenuFlyoutItem { Text = L.T("menu.quit"), Command = new Command(_quit) });
        _icon.ContextFlyout = menu;
    }

    /// <summary>从通知区域弹出一条系统通知。</summary>
    public void Notify(string text) => _icon.ShowNotification("Caral", text);

    public void Dispose()
    {
        _model.PropertyChanged -= OnModelChanged;
        Localizer.Shared.Changed -= Rebuild;
        _icon.Dispose();
    }

    // 实现了 WinRT 接口的类必须是 partial（CsWinRT 要为它生成互操作代码）
    private sealed partial class Command(Action run) : System.Windows.Input.ICommand
    {
        public event EventHandler? CanExecuteChanged { add { } remove { } }
        public bool CanExecute(object? parameter) => true;
        public void Execute(object? parameter) => run();
    }
}
