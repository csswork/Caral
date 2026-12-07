using System.ComponentModel;
using Caral.Core;
using Caral.Pages;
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
    private bool _syncingNav;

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
        AppWindow.MoveAndResize(new RectInt32(work.X + (work.Width - w) / 2, work.Y + (work.Height - h) / 2, w, h));
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.PreferredMinimumWidth = 760;
            p.PreferredMinimumHeight = 560;
        }

        AppWindow.Closing += OnClosing;
        Model.PropertyChanged += OnModelChanged;
        Localizer.Shared.Changed += Reload;
        ApplyTheme();
        BuildNav();
        Navigate(Model.HasProfiles ? Model.Tab : Tab.Home);
        ShowMessage(Model.Message);
    }

    /// <summary>关闭按钮：默认缩到通知区域继续运行；托盘「退出」才真正结束。</summary>
    private void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (App.Instance?.Quitting == true || !Model.Prefs.CloseToTray) return;
        args.Cancel = true;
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
    }

    private void OnModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        switch (e.PropertyName)
        {
            case nameof(AppModel.Message):
                ShowMessage(Model.Message);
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
    }

    private void MessageBar_Closed(InfoBar sender, InfoBarClosedEventArgs args)
    {
        if (args.Reason == InfoBarCloseReason.CloseButton) Model.Message = null;
    }

    private static readonly (Tab Tab, string Key, string Glyph)[] Items =
    [
        (Tab.Home, "nav.home", ""),          // Power
        (Tab.Nodes, "nav.nodes", ""),        // World
        (Tab.Subscriptions, "nav.subscriptions", ""), // Library
        (Tab.Rules, "nav.rules", ""),        // Filter
        (Tab.Connections, "nav.connections", ""), // Sort / list
    ];

    private void BuildNav()
    {
        // 清空和重建导航项时 NavigationView 会触发选中变化，不能当成用户点击去切换页面
        _syncingNav = true;
        Nav.MenuItems.Clear();
        Nav.FooterMenuItems.Clear();
        foreach (var (tab, key, glyph) in Items)
            Nav.MenuItems.Add(new NavigationViewItem { Content = L.T(key), Tag = tab, Icon = new FontIcon { Glyph = glyph } });
        Nav.FooterMenuItems.Add(new NavigationViewItem { Content = L.T("nav.settings"), Tag = Tab.Settings, Icon = new FontIcon { Glyph = "" } });
        _syncingNav = false;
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
        Type page = !Model.HasProfiles && tab is not Tab.Settings ? typeof(WelcomePage) : tab switch
        {
            Tab.Home => typeof(HomePage),
            Tab.Nodes => typeof(NodesPage),
            Tab.Subscriptions => typeof(SubscriptionsPage),
            Tab.Rules => typeof(RulesPage),
            Tab.Connections => typeof(ConnectionsPage),
            _ => typeof(SettingsPage),
        };
        _syncingNav = true;
        Nav.SelectedItem = Nav.MenuItems.Concat(Nav.FooterMenuItems)
            .OfType<NavigationViewItem>()
            .FirstOrDefault(i => i.Tag is Tab t && t == tab);
        _syncingNav = false;
        if (force || ContentFrame.Content?.GetType() != page)
            ContentFrame.Navigate(page, null, new EntranceNavigationTransitionInfo());
    }

    private void Nav_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (_syncingNav || args.SelectedItem is not NavigationViewItem { Tag: Tab tab }) return;
        Navigate(tab);
    }
}
