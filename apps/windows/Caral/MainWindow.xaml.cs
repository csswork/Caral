using System.ComponentModel;
using Caral.Controls;
using Caral.Core;
using Caral.Ffi;
using Caral.Pages;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Animation;
using Windows.Graphics;

namespace Caral;

public sealed partial class MainWindow : Window
{
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);

    private static AppModel Model => App.Model;

    public MainWindow()
    {
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(TitleBar);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "Caral.ico"));
        // AppWindow 的尺寸是物理像素：按窗口所在显示器的缩放比例换算
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        if (scale <= 0) scale = 1;
        // 小屏幕（如 1366×768 的笔记本）上不超出工作区、不盖住任务栏，并居中
        var work = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
        var margin = (int)(24 * scale);
        var w = Math.Min((int)(1120 * scale), work.Width - margin);
        var h = Math.Min((int)(780 * scale), work.Height - margin);
        var initial = new RectInt32(work.X + (work.Width - w) / 2, work.Y + (work.Height - h) / 2, w, h);
        AppWindow.MoveAndResize(LastPlacement() ?? initial);
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.PreferredMinimumWidth = 760;
            p.PreferredMinimumHeight = 560;
            if (Model.Prefs.Window?.Maximized == true) p.Maximize();
        }
        _saveTimer.Tick += (_, _) =>
        {
            _saveTimer.Stop();
            Model.Prefs.Save();
        };
        AppWindow.Changed += OnPlacementChanged;

        AppWindow.Closing += OnClosing;
        Model.PropertyChanged += OnModelChanged;
        Localizer.Shared.Changed += Reload;
        Root.ActualThemeChanged += (_, _) => SyncTheme();
        ApplyTheme();
        BuildNav();
        Navigate(Model.HasProfiles ? Model.Tab : Tab.Home);
        ShowMessage(Model.Message);
    }

    /// <summary>移动、缩放停下来之后再写文件。</summary>
    private readonly DispatcherTimer _saveTimer = new() { Interval = TimeSpan.FromMilliseconds(500) };

    /// <summary>上次的位置和大小；那台显示器已断开、标题栏露不出来时为 null，用默认位置。</summary>
    private static RectInt32? LastPlacement()
    {
        if (Model.Prefs.Window is not { Width: > 0, Height: > 0 } last) return null;
        var rect = new RectInt32(last.X, last.Y, last.Width, last.Height);
        var work = DisplayArea.GetFromRect(rect, DisplayAreaFallback.None)?.WorkArea;
        if (work is not { } area) return null;
        var visible = Math.Min(rect.X + rect.Width, area.X + area.Width) - Math.Max(rect.X, area.X);
        return visible >= 120 && rect.Y >= area.Y - 16 && rect.Y < area.Y + area.Height - 32 ? rect : null;
    }

    private void OnPlacementChanged(AppWindow sender, AppWindowChangedEventArgs args)
    {
        if (!args.DidPositionChange && !args.DidSizeChange && !args.DidPresenterChange) return;
        if (!sender.IsVisible || sender.Presenter is not OverlappedPresenter p || p.State == OverlappedPresenterState.Minimized) return;
        var maximized = p.State == OverlappedPresenterState.Maximized;
        // 最大化时保留之前的普通大小，取消最大化后能回去
        Model.Prefs.Window = maximized && Model.Prefs.Window is { } last
            ? last with { Maximized = true }
            : new WindowPlacement(sender.Position.X, sender.Position.Y, sender.Size.Width, sender.Size.Height, maximized);
        _saveTimer.Stop();
        _saveTimer.Start();
    }

    /// <summary>关闭按钮：默认缩到通知区域继续运行；托盘「退出」才真正结束。</summary>
    private void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (App.Instance?.Quitting == true || !Model.Prefs.CloseToTray) return;
        args.Cancel = true;
        Model.Prefs.Save();
        sender.Hide();
    }

    public void ShowAndFocus()
    {
        AppWindow.Show();
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } p) p.Restore();
        Activate();
    }

    public void ApplyTheme()
    {
        Root.RequestedTheme = Ui.Theme(Model.Prefs.Appearance);
        SyncTheme();
    }

    /// <summary>
    /// 实际主题变了（切换外观，或跟随系统时系统切换了深浅色）：更新代码里取色用的主题、标题栏按钮颜色，
    /// 并重新加载侧边栏与当前页面（页面里由代码着色的部分在加载时取色）。
    /// </summary>
    private void SyncTheme()
    {
        var theme = Root.ActualTheme == ElementTheme.Dark ? ElementTheme.Dark : ElementTheme.Light;
        var changed = theme != Ui.ActualTheme;
        Ui.ActualTheme = theme;
        var tb = AppWindow.TitleBar;
        var dark = theme == ElementTheme.Dark;
        tb.ButtonBackgroundColor = Colors.Transparent;
        tb.ButtonInactiveBackgroundColor = Colors.Transparent;
        tb.ButtonForegroundColor = dark ? ColorHelper.FromArgb(255, 0xF3, 0xF1, 0xFA) : ColorHelper.FromArgb(255, 0x17, 0x15, 0x1F);
        tb.ButtonInactiveForegroundColor = dark ? ColorHelper.FromArgb(255, 0x8C, 0x88, 0x9C) : ColorHelper.FromArgb(255, 0x6B, 0x67, 0x7A);
        tb.ButtonHoverBackgroundColor = dark ? ColorHelper.FromArgb(0x1A, 0xFF, 0xFF, 0xFF) : ColorHelper.FromArgb(0x12, 0x1A, 0x16, 0x30);
        tb.ButtonHoverForegroundColor = tb.ButtonForegroundColor;
        tb.ButtonPressedBackgroundColor = dark ? ColorHelper.FromArgb(0x26, 0xFF, 0xFF, 0xFF) : ColorHelper.FromArgb(0x1F, 0x1A, 0x16, 0x30);
        tb.ButtonPressedForegroundColor = tb.ButtonForegroundColor;
        if (changed && _navButtons.Count > 0) Reload();
    }

    private void OnModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(AppModel.Message):
                ShowMessage(Model.Message);
                break;
            case nameof(AppModel.Status) or nameof(AppModel.Traffic) or nameof(AppModel.Settings):
                UpdateStatus();
                break;
            case nameof(AppModel.Profiles):
                // 没有订阅时显示欢迎页；添加第一个订阅后回到首页
                var onWelcome = ContentFrame.Content is WelcomePage;
                if (onWelcome == Model.HasProfiles) Navigate(Model.Tab);
                break;
        }
    }

    private void ShowMessage(string? text)
    {
        MessageBar.Message = text ?? "";
        MessageBar.IsOpen = !string.IsNullOrEmpty(text);
        // 分流修改后的提示带「撤销」
        if (text is not null && Model.RoutingUndo?.Message == text)
        {
            var undo = new Button { Content = L.T("routing.undo") };
            undo.Click += (_, _) => _ = Model.UndoRouting();
            MessageBar.ActionButton = undo;
        }
        else
        {
            MessageBar.ActionButton = null;
        }
    }

    private void MessageBar_Closed(InfoBar sender, InfoBarClosedEventArgs args)
    {
        if (args.Reason == InfoBarCloseReason.CloseButton) Model.Message = null;
    }

    // 与 macOS 版相同的顺序与图标
    private static readonly (Tab Tab, string Key, string Icon)[] Items =
    [
        (Tab.Home, "nav.home", "power"),
        (Tab.Nodes, "nav.nodes", "globe"),
        (Tab.Rules, "nav.rules", "split"),
        (Tab.Connections, "nav.connections", "activity"),
        (Tab.Subscriptions, "nav.subscriptions", "layers"),
        (Tab.Share, "nav.share", "send"),
        (Tab.Settings, "nav.settings", "sliders"),
    ];

    private readonly Dictionary<Tab, Button> _navButtons = [];

    private void BuildNav()
    {
        NavPanel.Children.Clear();
        _navButtons.Clear();
        foreach (var (tab, key, icon) in Items)
        {
            var text = L.T(key);
            var b = new Button
            {
                Tag = tab,
                Content = new StackPanel
                {
                    Orientation = Orientation.Horizontal,
                    Spacing = 12,
                    Children =
                    {
                        new CaralIcon { Icon = icon, Size = 16 },
                        new TextBlock { Text = text, VerticalAlignment = VerticalAlignment.Center },
                    },
                },
            };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(b, text);
            b.Click += (_, _) => Navigate(tab);
            NavPanel.Children.Add(b);
            _navButtons[tab] = b;
        }
        UpdateNav();
        UpdateStatus();
    }

    private void UpdateNav()
    {
        foreach (var (tab, b) in _navButtons)
        {
            var selected = tab == Model.Tab;
            b.Style = Ui.Style(selected ? "CaralNavSelectedButton" : "CaralNavButton");
            // 换样式后图标不会跟着按钮的新文字色变，直接设
            if (b.Content is StackPanel { Children: [CaralIcon icon, ..] })
                icon.Foreground = Ui.Brush(selected ? "CaralOnInverse" : "CaralText");
        }
    }

    /// <summary>侧边栏底部的状态卡片：状态 + 模式、实时速度、累计流量。</summary>
    private void UpdateStatus()
    {
        var on = Model.Connected;
        var t = Model.Traffic;
        StatusText.Text = L.T(on ? "status.connected" : "status.disconnected");
        StatusText.Foreground = Ui.Brush(on ? "CaralText" : "CaralText2");
        StatusDot.Fill = Ui.Brush(on ? "CaralAccent" : "CaralText3");
        ModeBadge.Text = L.T(Model.Mode switch
        {
            ProxyMode.Global => "mode.global",
            ProxyMode.Direct => "mode.direct",
            _ => "mode.rule",
        });
        DownLabel.Text = L.T("home.download");
        UpLabel.Text = L.T("home.upload");
        DownSpeed.Text = on ? Fmt.Speed(t.Down) : "—";
        UpSpeed.Text = on ? Fmt.Speed(t.Up) : "—";
        UsedLabel.Text = L.T("sidebar.used");
        UsedTotal.Text = Fmt.Bytes(t.TotalDown + t.TotalUp);
        TotalDown.Text = Fmt.Bytes(t.TotalDown);
        TotalUp.Text = Fmt.Bytes(t.TotalUp);
    }

    /// <summary>切换语言：重建导航文字并重新加载当前页面（页面里的文字在加载时取值）。</summary>
    private void Reload()
    {
        BuildNav();
        Navigate(Model.Tab, force: true);
    }

    public void Navigate(Tab tab, bool force = false)
    {
        Model.Tab = tab;
        Type page = !Model.HasProfiles && tab is not (Tab.Settings or Tab.Share) ? typeof(WelcomePage) : tab switch
        {
            Tab.Home => typeof(HomePage),
            Tab.Nodes => typeof(NodesPage),
            Tab.Subscriptions => typeof(SubscriptionsPage),
            Tab.Rules => typeof(RoutingPage),
            Tab.Connections => typeof(ConnectionsPage),
            Tab.Share => typeof(SharePage),
            _ => typeof(SettingsPage),
        };
        UpdateNav();
        if (force || ContentFrame.Content?.GetType() != page)
            ContentFrame.Navigate(page, null, new EntranceNavigationTransitionInfo());
    }
}
