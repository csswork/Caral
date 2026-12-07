using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Data;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Path = Microsoft.UI.Xaml.Shapes.Path;

namespace Caral.Controls;

/// <summary>
/// 界面图标：24×24 网格、圆头圆角描边，与 macOS / 安卓版同一套路径（见 IconData.g.cs）。
/// 颜色取 Foreground（默认继承父元素，放在按钮里就随按钮文字变色）。
/// 与安卓版相同：实际绘制尺寸为 Size 的 1.15 倍，描边为线宽的 1.3 倍。
/// </summary>
public sealed partial class CaralIcon : ContentControl
{
    public static readonly DependencyProperty IconProperty = DependencyProperty.Register(
        nameof(Icon), typeof(string), typeof(CaralIcon), new PropertyMetadata("", (d, _) => ((CaralIcon)d).Build()));

    public static readonly DependencyProperty SizeProperty = DependencyProperty.Register(
        nameof(Size), typeof(double), typeof(CaralIcon), new PropertyMetadata(16.0, (d, _) => ((CaralIcon)d).Build()));

    public static readonly DependencyProperty WeightProperty = DependencyProperty.Register(
        nameof(Weight), typeof(double), typeof(CaralIcon), new PropertyMetadata(1.5, (d, _) => ((CaralIcon)d).Build()));

    /// <summary>图标名（与 macOS 版 IconName 相同，如 power、globe、trash）。</summary>
    public string Icon
    {
        get => (string)GetValue(IconProperty);
        set => SetValue(IconProperty, value);
    }

    /// <summary>设计尺寸（12 / 14 / 16 / 24 …）。</summary>
    public double Size
    {
        get => (double)GetValue(SizeProperty);
        set => SetValue(SizeProperty, value);
    }

    /// <summary>线宽：1.5 常规，1.8 加粗，2.4 实心圆里的对勾。</summary>
    public double Weight
    {
        get => (double)GetValue(WeightProperty);
        set => SetValue(WeightProperty, value);
    }

    public CaralIcon()
    {
        IsTabStop = false;
        HorizontalContentAlignment = HorizontalAlignment.Center;
        VerticalContentAlignment = VerticalAlignment.Center;
        Build();
    }

    private void Build()
    {
        var side = Size * 1.15;
        if (string.IsNullOrEmpty(Icon) || !IconData.Paths.TryGetValue(Icon, out var parts))
        {
            Content = new Grid { Width = side, Height = side };
            return;
        }
        var canvas = new Canvas { Width = 24, Height = 24 };
        foreach (var (data, fill) in parts)
        {
            var path = new Path
            {
                Data = (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), data),
                StrokeThickness = fill ? 0 : Weight * 1.3,
                StrokeStartLineCap = PenLineCap.Round,
                StrokeEndLineCap = PenLineCap.Round,
                StrokeLineJoin = PenLineJoin.Round,
            };
            path.SetBinding(fill ? Shape.FillProperty : Shape.StrokeProperty,
                new Binding { Source = this, Path = new PropertyPath(nameof(Foreground)) });
            canvas.Children.Add(path);
        }
        Content = new Viewbox { Width = side, Height = side, Stretch = Stretch.Uniform, Child = canvas };
    }
}
