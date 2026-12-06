using System.ComponentModel;
using Caral.Core;
using Caral.Ffi;
using H.NotifyIcon;
using Microsoft.UI.Xaml.Controls;

namespace Caral;

/// <summary>
/// 通知区域图标：左键打开主窗口，右键菜单里连接/断开、切换模式、退出（对应 macOS 版的菜单栏）。
/// </summary>
public sealed class TrayIcon : IDisposable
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
        if (e.PropertyName is nameof(AppModel.Status) or nameof(AppModel.Busy)) Rebuild();
    }

    private void Rebuild()
    {
        _icon.ToolTipText = L.T("windows.tray_tooltip", _model.StatusTitle);
        var menu = new MenuFlyout();
        var toggle = new MenuFlyoutItem { Text = L.T(_model.Connected ? "home.tap_disconnect" : "home.tap_connect"), IsEnabled = !_model.Busy && _model.HasProfiles };
        toggle.Click += (_, _) => _ = _model.ToggleConnect();
        menu.Items.Add(toggle);
        menu.Items.Add(new MenuFlyoutSeparator());
        foreach (var (mode, key) in new[] { (ProxyMode.Rule, "mode.rule"), (ProxyMode.Global, "mode.global"), (ProxyMode.Direct, "mode.direct") })
        {
            var item = new ToggleMenuFlyoutItem { Text = L.T(key), IsChecked = _model.Mode == mode };
            item.Click += (_, _) => _ = _model.SetMode(mode);
            menu.Items.Add(item);
        }
        menu.Items.Add(new MenuFlyoutSeparator());
        var open = new MenuFlyoutItem { Text = L.T("menu.open_main") };
        open.Click += (_, _) => _show();
        menu.Items.Add(open);
        var quit = new MenuFlyoutItem { Text = L.T("menu.quit") };
        quit.Click += (_, _) => _quit();
        menu.Items.Add(quit);
        _icon.ContextFlyout = menu;
    }

    public void Dispose()
    {
        _model.PropertyChanged -= OnModelChanged;
        Localizer.Shared.Changed -= Rebuild;
        _icon.Dispose();
    }

    private sealed class Command(Action run) : System.Windows.Input.ICommand
    {
        public event EventHandler? CanExecuteChanged { add { } remove { } }
        public bool CanExecute(object? parameter) => true;
        public void Execute(object? parameter) => run();
    }
}
