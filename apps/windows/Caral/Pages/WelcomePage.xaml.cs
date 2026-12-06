using Caral.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Caral.Pages;

/// <summary>还没有订阅时显示：粘贴链接即可开始（添加后主窗口自动切到首页）。</summary>
public sealed partial class WelcomePage : CaralPage
{
    public WelcomePage()
    {
        InitializeComponent();
    }

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.Busy) or nameof(AppModel.VergeCount)) Refresh();
    }

    protected override void Refresh()
    {
        StartButton.IsEnabled = !Model.Busy;
        Ring.IsActive = Model.Busy;
        Ring.Visibility = Ui.Show(Model.Busy);
        StartText.Text = L.T(Model.Busy ? "subs.adding" : "welcome.start");
        VergeLink.Visibility = Ui.Show(Model.Features.VergeImport && Model.VergeCount > 0);
        VergeLink.Content = L.T("welcome.import_verge", Model.VergeCount);
    }

    private void Start_Click(object sender, RoutedEventArgs e)
    {
        if (UrlBox.Text.Trim().Length > 0) _ = Model.AddSubscription(UrlBox.Text);
    }

    private void UrlBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) Start_Click(sender, e);
    }

    private void Verge_Click(object sender, RoutedEventArgs e) => _ = Model.ImportFromVerge();
}
