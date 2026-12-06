using System.ComponentModel;
using Caral.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Caral.Pages;

/// <summary>
/// 页面基类：提供 <see cref="Model"/>，页面显示期间转发模型的属性变化给 <see cref="OnModelChanged"/>。
/// 简单的文字用 x:Bind 绑定模型；需要拼接的内容在 <see cref="Refresh"/> 里用代码更新。
/// </summary>
public partial class CaralPage : Page
{
    public AppModel Model => App.Model;

    public CaralPage()
    {
        Loaded += (_, _) =>
        {
            Model.PropertyChanged += Forward;
            Refresh();
            OnShown();
        };
        Unloaded += (_, _) => Model.PropertyChanged -= Forward;
    }

    private void Forward(object? sender, PropertyChangedEventArgs e) => OnModelChanged(e.PropertyName ?? "");

    /// <summary>页面显示时调用一次（适合触发刷新）。</summary>
    protected virtual void OnShown() { }

    /// <summary>模型属性变化（在界面线程上）。默认整体刷新。</summary>
    protected virtual void OnModelChanged(string property) => Refresh();

    /// <summary>用当前状态更新页面上由代码维护的部分。</summary>
    protected virtual void Refresh() { }

    protected static void Go(Tab tab) => App.Instance?.Navigate(tab);

    /// <summary>弹出确认框，返回用户是否点了主按钮。</summary>
    protected async Task<bool> Confirm(string title, string content, string primary, bool destructive = false)
    {
        var d = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = title,
            Content = content,
            PrimaryButtonText = primary,
            CloseButtonText = L.T("common.cancel"),
            DefaultButton = destructive ? ContentDialogButton.Close : ContentDialogButton.Primary,
        };
        return await d.ShowAsync() == ContentDialogResult.Primary;
    }

    /// <summary>弹出单行输入框，取消时返回 null。</summary>
    protected async Task<string?> Prompt(string title, string initial, string placeholder = "")
    {
        var box = new TextBox { Text = initial, PlaceholderText = placeholder, MinWidth = 320 };
        var d = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = title,
            Content = box,
            PrimaryButtonText = L.T("common.save"),
            CloseButtonText = L.T("common.cancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        box.Loaded += (_, _) => box.Focus(FocusState.Programmatic);
        return await d.ShowAsync() == ContentDialogResult.Primary ? box.Text : null;
    }
}
