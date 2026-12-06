using System.Diagnostics;
using Caral.Core;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Microsoft.Win32;
using Windows.ApplicationModel.DataTransfer;

namespace Caral;

/// <summary>XAML 里 x:Bind 调用的小函数与 Windows 集成。</summary>
public static class Ui
{
    private static readonly SolidColorBrush Good = new(ColorHelper.FromArgb(255, 0x2E, 0x9E, 0x5B));
    private static readonly SolidColorBrush Fair = new(ColorHelper.FromArgb(255, 0xC9, 0x8A, 0x00));
    private static readonly SolidColorBrush Poor = new(ColorHelper.FromArgb(255, 0xD1, 0x34, 0x38));

    /// <summary>延迟着色：好 / 一般 / 差；未测时用次要文字色。</summary>
    public static Brush QualityBrush(Quality q) => q switch
    {
        Quality.Good => Good,
        Quality.Fair => Fair,
        Quality.Poor => Poor,
        _ => (Brush)Application.Current.Resources["TextFillColorSecondaryBrush"],
    };

    public static Visibility Show(bool v) => v ? Visibility.Visible : Visibility.Collapsed;
    public static Visibility ShowIf(string? s) => string.IsNullOrEmpty(s) ? Visibility.Collapsed : Visibility.Visible;

    public static void Copy(string text)
    {
        var p = new DataPackage();
        p.SetText(text);
        Clipboard.SetContent(p);
    }

    public static void OpenFolder(string path)
    {
        Directory.CreateDirectory(path);
        Process.Start(new ProcessStartInfo("explorer.exe", $"\"{path}\"") { UseShellExecute = true });
    }

    public static ElementTheme Theme(AppearancePref p) => p switch
    {
        AppearancePref.Light => ElementTheme.Light,
        AppearancePref.Dark => ElementTheme.Dark,
        _ => ElementTheme.Default,
    };
}

/// <summary>开机自动启动：写当前用户的 Run 键（不需要管理员），启动时带 --hidden 只在通知区域运行。</summary>
public static class Startup
{
    public const string HiddenArg = "--hidden";
    private const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string Name = "Caral";

    private static string Command => $"\"{Environment.ProcessPath}\" {HiddenArg}";

    public static bool Enabled
    {
        get
        {
            using var k = Registry.CurrentUser.OpenSubKey(RunKey);
            return k?.GetValue(Name) is string v && v == Command;
        }
        set
        {
            using var k = Registry.CurrentUser.CreateSubKey(RunKey);
            if (value) k.SetValue(Name, Command);
            else k.DeleteValue(Name, throwOnMissingValue: false);
        }
    }
}
