using System.Globalization;
using Caral.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
using Windows.System;

namespace Caral.Pages;

public sealed partial class SubscriptionsPage : CaralPage
{
    public SubscriptionsPage()
    {
        InitializeComponent();
        AutomationProperties.SetName(UrlBox, L.T("subs.link"));
    }

    protected override void OnModelChanged(string property)
    {
        if (property is nameof(AppModel.ProfileRows) or nameof(AppModel.Busy) or nameof(AppModel.VergeCount))
            Refresh();
    }

    protected override void Refresh()
    {
        var canUpdate = Model.UpdatingId is null;
        ProfileList.ItemsSource = Model.ProfileRows.Select(r => new ProfileCardItem(r, canUpdate, AvatarBrush(r.Name), Model.ActiveProfiles.Count)).ToList();
        MergedHint.Visibility = Ui.Show(Model.ActiveProfiles.Count > 1);
        MergedHint.Text = L.T("subs.merged_hint", Model.CurrentProfile?.Name ?? "");

        AddingRing.IsActive = Model.Busy;
        AddingRing.Visibility = Ui.Show(Model.Busy);
        AddText.Text = L.T(Model.Busy ? "subs.adding" : "subs.add");
        UpdateAddEnabled();

        VergeCard.Visibility = Ui.Show(Model.Features.VergeImport && Model.VergeCount > 0);
        VergeTitle.Text = L.T("subs.verge_found", Model.VergeCount);
        ImportButton.IsEnabled = !Model.Busy;
    }

    private Brush AvatarBrush(string name) => (Brush)Resources[$"SubAvatar{ProfileCardItem.AvatarIndex(name)}"];

    private void UpdateAddEnabled() => AddButton.IsEnabled = !Model.Busy && UrlBox.Text.Trim().Length > 0;

    private void UrlBox_TextChanged(object sender, TextChangedEventArgs e) => UpdateAddEnabled();

    private async void Add_Click(object sender, RoutedEventArgs e)
    {
        var url = UrlBox.Text.Trim();
        if (url.Length == 0 || Model.Busy) return;
        await Model.AddSubscription(url);
        if (Model.Message is null) UrlBox.Text = "";
    }

    private void UrlBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter) Add_Click(sender, e);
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

    private void ImportVerge_Click(object sender, RoutedEventArgs e) => _ = Model.ImportFromVerge();

    // 卡片悬停：未使用的卡片表面提亮、描边加深（使用中的卡片保持紫色）
    private void Card_PointerEntered(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Border b && b.DataContext is ProfileCardItem { InUse: false })
        {
            b.Background = Ui.Brush("CaralSurfaceHover");
            b.BorderBrush = Ui.Brush("CaralStrokeStrong");
        }
    }

    private void Card_PointerExited(object sender, PointerRoutedEventArgs e)
    {
        if (sender is Border b && b.DataContext is ProfileCardItem item)
        {
            b.Background = item.CardBackground;
            b.BorderBrush = item.CardBorder;
        }
    }

    private static string? IdOf(object sender) => (sender as FrameworkElement)?.Tag as string;

    private void Use_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id) _ = Model.UseProfile(id);
    }

    private void UseTogether_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id) _ = Model.AddActiveProfile(id);
    }

    private void Stop_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id) _ = Model.RemoveActiveProfile(id);
    }

    private void MakeMain_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id) _ = Model.MakeMainProfile(id);
    }

    private void Update_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is { } id && Model.UpdatingId is null) _ = Model.UpdateSubscription(id);
    }

    private async void Rename_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is not { } id || Model.Profiles.FirstOrDefault(p => p.Id == id) is not { } p) return;
        var name = await Prompt(L.T("subs.rename"), p.Name, L.T("subs.name"));
        if (!string.IsNullOrWhiteSpace(name)) _ = Model.RenameSubscription(id, name);
    }

    private async void Delete_Click(object sender, RoutedEventArgs e)
    {
        if (IdOf(sender) is not { } id || Model.Profiles.FirstOrDefault(p => p.Id == id) is not { } p) return;
        if (await Confirm(L.T("subs.delete_confirm", p.Name), L.T("subs.delete_hint"), L.T("common.delete"), destructive: true))
            _ = Model.RemoveSubscription(id);
    }
}

/// <summary>订阅卡片要显示的内容（只读属性的类，供 x:Bind 使用）。</summary>
public sealed partial class ProfileCardItem
{
    public ProfileCardItem(ProfileRow row, bool canUpdate, Brush avatar, int activeCount)
    {
        var p = row.Info;
        Id = p.Id;
        Name = p.Name;
        Initial = InitialOf(p.Name);
        AvatarBrush = avatar;
        InUse = row.InUse;
        Merged = row.Role == ProfileRole.Merged;
        Together = Merged || row.Role == ProfileRole.Main;
        CanJoin = !InUse && activeCount > 0;
        BadgeText = L.T(row.Role switch { ProfileRole.Main => "subs.main", ProfileRole.Merged => "subs.merged", _ => "subs.in_use" });
        // 已有几个订阅一起使用时，「使用」会替换掉它们，按钮上写明
        UseText = L.T(activeCount > 1 ? "subs.use_only" : "subs.use");
        Updating = row.Updating;
        CanUpdate = canUpdate;
        Remote = p.Remote;

        NodesText = L.T("subs.nodes", p.Nodes);
        UpdatedText = L.T("subs.updated", Fmt.Relative(p.UpdatedAt));
        ScheduleIcon = p.Remote ? "sync" : "drive";
        ScheduleText = p.Remote ? L.T("subs.every_hours", p.UpdateIntervalHours) : L.T("subs.local");

        HasUsage = p.TotalBytes > 0;
        UsageFraction = HasUsage ? Math.Clamp((double)p.UsedBytes / p.TotalBytes, 0, 1) : 0;
        UsedText = HasUsage ? L.T("subs.used", Fmt.Bytes(p.UsedBytes), Fmt.Bytes(p.TotalBytes)) : "";
        PercentText = HasUsage ? $"  ·  {(int)(UsageFraction * 100)}%" : "";
        ExpiryText = p.ExpireAt is { } exp
            ? L.T("subs.expires_in", Fmt.Date(exp), Math.Max(0, Fmt.DaysLeft(exp)))
            : L.T("subs.forever");

        // 使用中：紫色描边 + 浅紫底（与 SelectCard 选中样式一致）
        CardBackground = Ui.Brush(InUse ? "CaralAccentSoft" : "CaralSurface");
        CardBorder = Ui.Brush(InUse ? "CaralAccentLine" : "CaralStroke");
        CardBorderThickness = new Thickness(InUse ? 1.5 : 1);
    }

    public string Id { get; }
    public string Name { get; }
    public string Initial { get; }
    public Brush AvatarBrush { get; }
    public bool InUse { get; }
    public bool Merged { get; }
    public bool Together { get; }
    public bool CanJoin { get; }
    public string BadgeText { get; }
    public string UseText { get; }
    public bool Updating { get; }
    public bool CanUpdate { get; }
    public bool Remote { get; }
    public bool HasUsage { get; }

    public string NodesText { get; }
    public string UpdatedText { get; }
    public string ScheduleIcon { get; }
    public string ScheduleText { get; }

    public double UsageFraction { get; }
    public string UsedText { get; }
    public string PercentText { get; }
    public string ExpiryText { get; }

    public Brush CardBackground { get; }
    public Brush CardBorder { get; }
    public Thickness CardBorderThickness { get; }

    public Visibility InUseVisibility => Ui.Show(InUse);
    public Visibility UseVisibility => Ui.Show(!InUse);
    public Visibility JoinVisibility => Ui.Show(CanJoin);
    public Visibility TogetherVisibility => Ui.Show(Together);
    public Visibility MergedVisibility => Ui.Show(Merged);
    public Visibility RemoteVisibility => Ui.Show(Remote);
    public Visibility UsageVisibility => Ui.Show(HasUsage);
    public Visibility UpdatingVisibility => Ui.Show(Updating);
    public Visibility IdleVisibility => Ui.Show(!Updating);

    /// <summary>头像取色：与 Mac 版相同，名称各 Unicode 码位之和对色板长度（6）取余。</summary>
    public static int AvatarIndex(string name)
    {
        long sum = 0;
        foreach (var r in name.EnumerateRunes()) sum += r.Value;
        return (int)(Math.Abs(sum) % 6);
    }

    /// <summary>名称的第一个字（按字形簇，emoji 不会被拆开），转大写。</summary>
    private static string InitialOf(string name) =>
        name.Length == 0 ? "" : StringInfo.GetNextTextElement(name).ToUpperInvariant();
}

/// <summary>
/// 自动换行的横向排列面板（订阅卡片的元信息在窄窗口里换到下一行）。
/// 建议移到 Controls 作为共用控件。
/// </summary>
public sealed partial class FlowPanel : Panel
{
    public static readonly DependencyProperty HorizontalSpacingProperty = DependencyProperty.Register(
        nameof(HorizontalSpacing), typeof(double), typeof(FlowPanel), new PropertyMetadata(12.0, (d, _) => ((FlowPanel)d).InvalidateMeasure()));

    public static readonly DependencyProperty VerticalSpacingProperty = DependencyProperty.Register(
        nameof(VerticalSpacing), typeof(double), typeof(FlowPanel), new PropertyMetadata(4.0, (d, _) => ((FlowPanel)d).InvalidateMeasure()));

    public double HorizontalSpacing
    {
        get => (double)GetValue(HorizontalSpacingProperty);
        set => SetValue(HorizontalSpacingProperty, value);
    }

    public double VerticalSpacing
    {
        get => (double)GetValue(VerticalSpacingProperty);
        set => SetValue(VerticalSpacingProperty, value);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        double lineWidth = 0, lineHeight = 0, height = 0, width = 0;
        var lineCount = 0;
        foreach (var child in Children)
        {
            child.Measure(new Size(availableSize.Width, double.PositiveInfinity));
            var s = child.DesiredSize;
            if (child.Visibility == Visibility.Collapsed || (s.Width <= 0 && s.Height <= 0)) continue;
            var next = lineCount == 0 ? s.Width : lineWidth + HorizontalSpacing + s.Width;
            if (lineCount > 0 && next > availableSize.Width)
            {
                width = Math.Max(width, lineWidth);
                height += lineHeight + VerticalSpacing;
                lineWidth = s.Width;
                lineHeight = s.Height;
                lineCount = 1;
            }
            else
            {
                lineWidth = next;
                lineHeight = Math.Max(lineHeight, s.Height);
                lineCount++;
            }
        }
        width = Math.Max(width, lineWidth);
        height += lineHeight;
        return new Size(width, height);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        double x = 0, y = 0, lineHeight = 0;
        var lineCount = 0;
        // 先按行分组，再让同一行的元素垂直居中
        var line = new List<(UIElement Child, double X, Size Size)>();
        void Flush()
        {
            foreach (var (child, cx, size) in line)
                child.Arrange(new Rect(cx, y + (lineHeight - size.Height) / 2, size.Width, size.Height));
            line.Clear();
        }
        foreach (var child in Children)
        {
            var s = child.DesiredSize;
            if (child.Visibility == Visibility.Collapsed || (s.Width <= 0 && s.Height <= 0))
            {
                child.Arrange(new Rect(0, 0, 0, 0));
                continue;
            }
            if (lineCount > 0 && x + HorizontalSpacing + s.Width > finalSize.Width)
            {
                Flush();
                y += lineHeight + VerticalSpacing;
                x = 0;
                lineHeight = 0;
                lineCount = 0;
            }
            if (lineCount > 0) x += HorizontalSpacing;
            line.Add((child, x, s));
            x += s.Width;
            lineHeight = Math.Max(lineHeight, s.Height);
            lineCount++;
        }
        Flush();
        return finalSize;
    }
}
