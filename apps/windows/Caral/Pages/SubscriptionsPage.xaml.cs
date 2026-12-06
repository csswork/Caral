using Caral.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Caral.Pages;

public sealed partial class SubscriptionsPage : CaralPage
{
    public SubscriptionsPage()
    {
        InitializeComponent();
    }

    public static bool Not(bool v) => !v;
    public static Visibility HideIf(bool v) => Ui.Show(!v);

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.ProfileRows) or nameof(AppModel.Busy) or nameof(AppModel.VergeCount)) Refresh();
    }

    protected override void Refresh()
    {
        List.ItemsSource = Model.ProfileRows;
        AddButton.IsEnabled = !Model.Busy;
        AddingRing.IsActive = Model.Busy;
        AddingRing.Visibility = Ui.Show(Model.Busy);
        AddText.Text = L.T(Model.Busy ? "subs.adding" : "subs.add");
        VergeBar.IsOpen = Model.Features.VergeImport && Model.VergeCount > 0;
        VergeBar.Title = L.T("subs.verge_found", Model.VergeCount);
        VergeBar.Message = L.T("subs.verge_hint");
    }

    private async void Add_Click(object sender, RoutedEventArgs e)
    {
        var url = UrlBox.Text.Trim();
        if (url.Length == 0) return;
        await Model.AddSubscription(url);
        if (Model.Message is null) UrlBox.Text = "";
    }

    private void UrlBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) Add_Click(sender, e);
    }

    private void ImportVerge_Click(object sender, RoutedEventArgs e) => _ = Model.ImportFromVerge();

    private static string? IdOf(object sender) => (sender as FrameworkElement)?.Tag as string;

    private void Use_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id) _ = Model.UseProfile(id);
    }

    private void Update_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id) _ = Model.UpdateSubscription(id);
    }

    private async void Rename_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is not { } id || Model.Profiles.FirstOrDefault(p => p.Id == id) is not { } p) return;
        var name = await Prompt(L.T("subs.rename"), p.Name);
        if (!string.IsNullOrWhiteSpace(name)) _ = Model.RenameSubscription(id, name);
    }

    private async void Delete_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is not { } id || Model.Profiles.FirstOrDefault(p => p.Id == id) is not { } p) return;
        if (await Confirm(L.T("subs.delete_confirm", p.Name), L.T("subs.delete_hint"), L.T("common.delete"), destructive: true))
            _ = Model.RemoveSubscription(id);
    }
}
