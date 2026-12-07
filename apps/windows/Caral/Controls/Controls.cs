using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;

namespace Caral.Controls;

// Caral 设计规范的复用控件（对应 macOS 版 Components.swift）。外观都在 Theme/Controls.xaml 的隐式样式里，
// 这里只定义属性和少量状态切换。

/// <summary>设置项、卡片标题左侧的图标底块（IconTile）。</summary>
public sealed partial class IconTile : Control
{
    public static readonly DependencyProperty IconProperty = DependencyProperty.Register(
        nameof(Icon), typeof(string), typeof(IconTile), new PropertyMetadata(""));

    public static readonly DependencyProperty IconSizeProperty = DependencyProperty.Register(
        nameof(IconSize), typeof(double), typeof(IconTile), new PropertyMetadata(16.0));

    public string Icon
    {
        get => (string)GetValue(IconProperty);
        set => SetValue(IconProperty, value);
    }

    public double IconSize
    {
        get => (double)GetValue(IconSizeProperty);
        set => SetValue(IconSizeProperty, value);
    }

    public IconTile() => IsTabStop = false;
}

/// <summary>
/// 设置行（ToggleRow / 设置项）：左侧图标底块、标题与说明，右侧放控件（Content）。
/// 放在 Card 里，多行之间用 <see cref="RowDivider"/> 分隔。
/// </summary>
public sealed partial class SettingRow : ContentControl
{
    public static readonly DependencyProperty IconProperty = DependencyProperty.Register(
        nameof(Icon), typeof(string), typeof(SettingRow), new PropertyMetadata("", (d, _) => ((SettingRow)d).Update()));

    public static readonly DependencyProperty TitleProperty = DependencyProperty.Register(
        nameof(Title), typeof(string), typeof(SettingRow), new PropertyMetadata(""));

    public static readonly DependencyProperty HintProperty = DependencyProperty.Register(
        nameof(Hint), typeof(string), typeof(SettingRow), new PropertyMetadata("", (d, _) => ((SettingRow)d).Update()));

    public static readonly DependencyProperty HintVisibilityProperty = DependencyProperty.Register(
        nameof(HintVisibility), typeof(Visibility), typeof(SettingRow), new PropertyMetadata(Visibility.Collapsed));

    public static readonly DependencyProperty IconVisibilityProperty = DependencyProperty.Register(
        nameof(IconVisibility), typeof(Visibility), typeof(SettingRow), new PropertyMetadata(Visibility.Collapsed));

    public string Icon
    {
        get => (string)GetValue(IconProperty);
        set => SetValue(IconProperty, value);
    }

    public string Title
    {
        get => (string)GetValue(TitleProperty);
        set => SetValue(TitleProperty, value);
    }

    public string Hint
    {
        get => (string)GetValue(HintProperty);
        set => SetValue(HintProperty, value);
    }

    /// <summary>没有说明时收起说明行（模板绑定用）。</summary>
    public Visibility HintVisibility => (Visibility)GetValue(HintVisibilityProperty);

    public Visibility IconVisibility => (Visibility)GetValue(IconVisibilityProperty);

    public SettingRow() => IsTabStop = false;

    private void Update()
    {
        SetValue(HintVisibilityProperty, string.IsNullOrEmpty(Hint) ? Visibility.Collapsed : Visibility.Visible);
        SetValue(IconVisibilityProperty, string.IsNullOrEmpty(Icon) ? Visibility.Collapsed : Visibility.Visible);
    }
}

/// <summary>小角标（Tag）：卡片右上角、协议名、「已配对」等。颜色用 Foreground / Background。</summary>
public sealed partial class Badge : Control
{
    public static readonly DependencyProperty TextProperty = DependencyProperty.Register(
        nameof(Text), typeof(string), typeof(Badge), new PropertyMetadata(""));

    public string Text
    {
        get => (string)GetValue(TextProperty);
        set => SetValue(TextProperty, value);
    }

    public Badge() => IsTabStop = false;
}

/// <summary>
/// 可选中的卡片按钮（CardButtonStyle）：悬停时表面提亮、描边加深；选中时为紫色描边与浅底。
/// 用于外观、接管方式等「大号单选」。
/// </summary>
public sealed partial class SelectCard : Button
{
    public static readonly DependencyProperty IsSelectedProperty = DependencyProperty.Register(
        nameof(IsSelected), typeof(bool), typeof(SelectCard), new PropertyMetadata(false, (d, _) => ((SelectCard)d).UpdateState(true)));

    public bool IsSelected
    {
        get => (bool)GetValue(IsSelectedProperty);
        set => SetValue(IsSelectedProperty, value);
    }

    public SelectCard()
    {
        Loaded += (_, _) => UpdateState(false);
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        UpdateState(false);
    }

    private void UpdateState(bool animate) =>
        VisualStateManager.GoToState(this, IsSelected ? "Selected" : "Unselected", animate);
}

/// <summary>选中标记：选中为紫色实心圆 + 对勾，未选中为空心圆。</summary>
public sealed partial class SelectionMark : Control
{
    public static readonly DependencyProperty IsCheckedProperty = DependencyProperty.Register(
        nameof(IsChecked), typeof(bool), typeof(SelectionMark), new PropertyMetadata(false, (d, _) => ((SelectionMark)d).UpdateState(true)));

    public bool IsChecked
    {
        get => (bool)GetValue(IsCheckedProperty);
        set => SetValue(IsCheckedProperty, value);
    }

    public SelectionMark()
    {
        IsTabStop = false;
        Loaded += (_, _) => UpdateState(false);
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        UpdateState(false);
    }

    private void UpdateState(bool animate) =>
        VisualStateManager.GoToState(this, IsChecked ? "Checked" : "Unchecked", animate);
}

/// <summary>
/// 条形进度（UsageBar / DelayBar）：圆头底槽 + 按比例填充。填充色用 Foreground，底槽用 Background。
/// </summary>
public sealed partial class Bar : Control
{
    public static readonly DependencyProperty FractionProperty = DependencyProperty.Register(
        nameof(Fraction), typeof(double), typeof(Bar), new PropertyMetadata(0.0, (d, _) => ((Bar)d).Layout()));

    public double Fraction
    {
        get => (double)GetValue(FractionProperty);
        set => SetValue(FractionProperty, value);
    }

    private FrameworkElement? _fill;

    public Bar()
    {
        IsTabStop = false;
        SizeChanged += (_, _) => Layout();
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        _fill = GetTemplateChild("Fill") as FrameworkElement;
        Layout();
    }

    private void Layout()
    {
        if (_fill is null || ActualWidth <= 0) return;
        var f = Math.Clamp(Fraction, 0, 1);
        // 有值时至少显示一个圆点那么宽，看得出「有一点」
        _fill.Width = f <= 0 ? 0 : Math.Max(ActualHeight, ActualWidth * f);
    }
}

/// <summary>分段控件的一项。</summary>
public sealed partial class SegmentItem : DependencyObject
{
    public static readonly DependencyProperty TextProperty = DependencyProperty.Register(
        nameof(Text), typeof(string), typeof(SegmentItem), new PropertyMetadata(""));

    public static readonly DependencyProperty IconProperty = DependencyProperty.Register(
        nameof(Icon), typeof(string), typeof(SegmentItem), new PropertyMetadata(""));

    public string Text
    {
        get => (string)GetValue(TextProperty);
        set => SetValue(TextProperty, value);
    }

    public string Icon
    {
        get => (string)GetValue(IconProperty);
        set => SetValue(IconProperty, value);
    }

    /// <summary>调用方自用的值（如枚举），不参与显示。</summary>
    public object? Value { get; set; }
}

/// <summary>
/// 分段控件（Segmented）：浅色底槽里一排按钮，选中项为反色实心块。
/// Compact 时各段等宽铺满（如连接记录的筛选）。
/// </summary>
[ContentProperty(Name = nameof(Items))]
public sealed partial class Segmented : Control
{
    public static readonly DependencyProperty SelectedIndexProperty = DependencyProperty.Register(
        nameof(SelectedIndex), typeof(int), typeof(Segmented), new PropertyMetadata(-1, (d, _) => ((Segmented)d).UpdateSelection()));

    public static readonly DependencyProperty CompactProperty = DependencyProperty.Register(
        nameof(Compact), typeof(bool), typeof(Segmented), new PropertyMetadata(false, (d, _) => ((Segmented)d).Rebuild()));

    public static readonly DependencyProperty ItemStyleProperty = DependencyProperty.Register(
        nameof(ItemStyle), typeof(Style), typeof(Segmented), new PropertyMetadata(null, (d, _) => ((Segmented)d).UpdateSelection()));

    public static readonly DependencyProperty SelectedItemStyleProperty = DependencyProperty.Register(
        nameof(SelectedItemStyle), typeof(Style), typeof(Segmented), new PropertyMetadata(null, (d, _) => ((Segmented)d).UpdateSelection()));

    public IList<SegmentItem> Items { get; } = new List<SegmentItem>();

    /// <summary>未选中各段的按钮样式（由 Theme/Controls.xaml 的隐式样式设置）。</summary>
    public Style? ItemStyle
    {
        get => (Style?)GetValue(ItemStyleProperty);
        set => SetValue(ItemStyleProperty, value);
    }

    public Style? SelectedItemStyle
    {
        get => (Style?)GetValue(SelectedItemStyleProperty);
        set => SetValue(SelectedItemStyleProperty, value);
    }

    public int SelectedIndex
    {
        get => (int)GetValue(SelectedIndexProperty);
        set => SetValue(SelectedIndexProperty, value);
    }

    public bool Compact
    {
        get => (bool)GetValue(CompactProperty);
        set => SetValue(CompactProperty, value);
    }

    public SegmentItem? SelectedItem => SelectedIndex >= 0 && SelectedIndex < Items.Count ? Items[SelectedIndex] : null;

    /// <summary>用户点选了另一段（代码设置 SelectedIndex 不触发）。</summary>
    public event EventHandler<int>? SelectionChanged;

    private Grid? _panel;
    private readonly List<Button> _buttons = [];

    public Segmented() => IsTabStop = false;

    /// <summary>用代码重新设置各段（文字随语言变化时）。</summary>
    public void SetItems(IEnumerable<SegmentItem> items)
    {
        Items.Clear();
        foreach (var i in items) Items.Add(i);
        Rebuild();
    }

    protected override void OnApplyTemplate()
    {
        base.OnApplyTemplate();
        _panel = GetTemplateChild("Panel") as Grid;
        Rebuild();
    }

    private void Rebuild()
    {
        if (_panel is null) return;
        _panel.Children.Clear();
        _panel.ColumnDefinitions.Clear();
        _buttons.Clear();
        for (var i = 0; i < Items.Count; i++)
        {
            var item = Items[i];
            _panel.ColumnDefinitions.Add(new ColumnDefinition { Width = Compact ? new GridLength(1, GridUnitType.Star) : GridLength.Auto });
            var row = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6, HorizontalAlignment = HorizontalAlignment.Center };
            if (!string.IsNullOrEmpty(item.Icon)) row.Children.Add(new CaralIcon { Icon = item.Icon, Size = Compact ? 12 : 14 });
            if (!string.IsNullOrEmpty(item.Text)) row.Children.Add(new TextBlock { Text = item.Text, VerticalAlignment = VerticalAlignment.Center });
            var b = new Button
            {
                Content = row,
                Tag = i,
                Height = Compact ? 24 : 28,
                Padding = new Thickness(Compact ? 8 : 12, 0, Compact ? 8 : 12, 0),
                FontSize = Compact ? 12 : 14,
                HorizontalAlignment = Compact ? HorizontalAlignment.Stretch : HorizontalAlignment.Left,
            };
            AutomationPropertiesHelper.SetName(b, item.Text);
            b.Click += (s, _) =>
            {
                var index = (int)((Button)s).Tag;
                if (index == SelectedIndex) return;
                SelectedIndex = index;
                SelectionChanged?.Invoke(this, index);
            };
            Grid.SetColumn(b, i);
            _panel.Children.Add(b);
            _buttons.Add(b);
        }
        UpdateSelection();
    }

    private void UpdateSelection()
    {
        for (var i = 0; i < _buttons.Count; i++)
        {
            var selected = i == SelectedIndex;
            var style = selected ? SelectedItemStyle : ItemStyle;
            if (style is not null) _buttons[i].Style = style;
            // 换样式后图标不会跟着按钮的新文字色变，直接设
            if (_buttons[i].Content is StackPanel { Children: [CaralIcon icon, ..] })
                icon.Foreground = Ui.Brush(selected ? "CaralOnInverse" : "CaralText2");
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(_buttons[i], i == SelectedIndex ? "selected" : "");
        }
    }
}

internal static class AutomationPropertiesHelper
{
    public static void SetName(DependencyObject o, string name) =>
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(o, name);
}

/// <summary>分组列表的分隔线：默认与设置行的文字对齐（行内边距 + 图标底块 + 间距）。</summary>
public sealed partial class RowDivider : Control
{
    public RowDivider() => IsTabStop = false;
}

/// <summary>
/// 可点击排序的表头单元（SortHeaderCell）：当前排序列文字加深并显示方向箭头，悬停时文字加深。
/// 点击后由页面调用 TableSort.Toggle 并更新各列的 IsActive / Ascending。
/// </summary>
public sealed partial class SortHeaderCell : Button
{
    public static readonly DependencyProperty TitleProperty = DependencyProperty.Register(
        nameof(Title), typeof(string), typeof(SortHeaderCell), new PropertyMetadata("", (d, _) => ((SortHeaderCell)d).Update()));

    public static readonly DependencyProperty IsActiveProperty = DependencyProperty.Register(
        nameof(IsActive), typeof(bool), typeof(SortHeaderCell), new PropertyMetadata(false, (d, _) => ((SortHeaderCell)d).Update()));

    public static readonly DependencyProperty AscendingProperty = DependencyProperty.Register(
        nameof(Ascending), typeof(bool), typeof(SortHeaderCell), new PropertyMetadata(true, (d, _) => ((SortHeaderCell)d).Update()));

    public string Title
    {
        get => (string)GetValue(TitleProperty);
        set => SetValue(TitleProperty, value);
    }

    public bool IsActive
    {
        get => (bool)GetValue(IsActiveProperty);
        set => SetValue(IsActiveProperty, value);
    }

    public bool Ascending
    {
        get => (bool)GetValue(AscendingProperty);
        set => SetValue(AscendingProperty, value);
    }

    /// <summary>首次点到这一列时的方向：文字默认升序，数量、时间默认降序。</summary>
    public bool DefaultAscending { get; set; } = true;

    private readonly TextBlock _text = new() { FontSize = 11, FontWeight = Microsoft.UI.Text.FontWeights.Medium, VerticalAlignment = VerticalAlignment.Center, TextTrimming = TextTrimming.CharacterEllipsis };
    private readonly CaralIcon _arrow = new() { Size = 10, Weight = 1.8, VerticalAlignment = VerticalAlignment.Center };
    private bool _hover;

    public SortHeaderCell()
    {
        Content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 4, Children = { _text, _arrow } };
        PointerEntered += (_, _) => { _hover = true; Update(); };
        PointerExited += (_, _) => { _hover = false; Update(); };
        Update();
    }

    private void Update()
    {
        _text.Text = Title;
        _arrow.Icon = Ascending ? "arrowUp" : "arrowDown";
        _arrow.Visibility = IsActive ? Visibility.Visible : Visibility.Collapsed;
        var brush = Ui.Brush(IsActive || _hover ? "CaralText" : "CaralText3");
        _text.Foreground = brush;
        _arrow.Foreground = brush;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(this, Title);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(this, IsActive ? (Ascending ? "ascending" : "descending") : "");
    }
}
