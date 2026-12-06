using Caral.Core;
using Microsoft.UI.Xaml.Markup;

namespace Caral;

/// <summary>
/// XAML 里取文案：<c>Text="{local:Tr Key=nav.home}"</c>。页面加载时求值；切换语言后主窗口重新加载页面。
/// </summary>
[MarkupExtensionReturnType(ReturnType = typeof(string))]
public sealed partial class Tr : MarkupExtension
{
    public string Key { get; set; } = "";

    protected override object ProvideValue() => L.T(Key);
}
