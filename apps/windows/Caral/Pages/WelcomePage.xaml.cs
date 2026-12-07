using Caral.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace Caral.Pages;

/// <summary>还没有订阅时显示：粘贴链接即可开始（添加后主窗口自动切到首页）。</summary>
public sealed partial class WelcomePage : CaralPage
{
    public WelcomePage()
    {
        InitializeComponent();
        AutomationProperties.SetName(UrlBox, L.T("subs.link"));
    }

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.Busy) or nameof(AppModel.VergeCount)) Refresh();
    }

    protected override void Refresh()
    {
        Ring.IsActive = Model.Busy;
        Ring.Visibility = Ui.Show(Model.Busy);
        StartText.Text = L.T(Model.Busy ? "subs.adding" : "welcome.start");
        UpdateStartEnabled();
        VergeLink.Visibility = Ui.Show(Model.Features.VergeImport && Model.VergeCount > 0);
        VergeLink.Content = L.T("welcome.import_verge", Model.VergeCount);
        VergeLink.IsEnabled = !Model.Busy;
    }

    private void UpdateStartEnabled() => StartButton.IsEnabled = !Model.Busy && UrlBox.Text.Trim().Length > 0;

    private void UrlBox_TextChanged(object sender, TextChangedEventArgs e) => UpdateStartEnabled();

    private void Start_Click(object sender, RoutedEventArgs e)
    {
        if (UrlBox.Text.Trim().Length > 0 && !Model.Busy) _ = Model.AddSubscription(UrlBox.Text);
    }

    private void UrlBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) Start_Click(sender, e);
    }

    /// <summary>读剪贴板里的文字填进输入框（与 Mac 版「粘贴」按钮相同）。</summary>
    private async void Paste_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            var content = Clipboard.GetContent();
            if (!content.Contains(StandardDataFormats.Text)) return;
            var text = (await content.GetTextAsync()).Trim();
            if (text.Length == 0) return;
            UrlBox.Text = text;
            UrlBox.SelectionStart = text.Length;
            UrlBox.Focus(FocusState.Programmatic);
        }
        catch (Exception)
        {
            // 剪贴板被其他程序占用时读不到，忽略即可
        }
    }

    private void Verge_Click(object sender, RoutedEventArgs e) => _ = Model.ImportFromVerge();
}
