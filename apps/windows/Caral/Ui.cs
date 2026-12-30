using System.Diagnostics;
using Caral.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Microsoft.Win32;
using Windows.ApplicationModel.DataTransfer;

namespace Caral;

/// <summary>XAML 里 x:Bind 调用的小函数与 Windows 集成。</summary>
public static class Ui
{
    /// <summary>主窗口当前的实际主题（浅色 / 深色），切换时由主窗口更新并重新加载页面。</summary>
    public static ElementTheme ActualTheme { get; set; } = ElementTheme.Light;

    /// <summary>按当前主题取 Theme/Colors.xaml 里的 Caral* 画刷（代码里着色用，不写颜色值）。</summary>
    public static Brush Brush(string key) =>
        Find(Application.Current.Resources, key, ActualTheme == ElementTheme.Dark ? "Default" : "Light") as Brush
        ?? (Brush)Application.Current.Resources[key];

    /// <summary>取 Theme/Styles.xaml 里的样式。</summary>
    public static Style Style(string key) => (Style)(Find(Application.Current.Resources, key, null) ?? Application.Current.Resources[key]);

    private static object? Find(ResourceDictionary d, string key, string? theme)
    {
        if (theme is not null && d.ThemeDictionaries.TryGetValue(theme, out var t) && t is ResourceDictionary td && td.TryGetValue(key, out var v))
            return v;
        if (theme is null && d.TryGetValue(key, out var direct))
            return direct;
        foreach (var m in d.MergedDictionaries)
            if (Find(m, key, theme) is { } r) return r;
        return null;
    }

    /// <summary>延迟着色：好（薄荷）/ 一般（蜜桃）/ 差（玫瑰）；未测时用次要文字色。</summary>
    public static Brush QualityBrush(Quality q) => Brush(q switch
    {
        Quality.Good => "CaralMint",
        Quality.Fair => "CaralAmber",
        Quality.Poor => "CaralRed",
        _ => "CaralText3",
    });

    /// <summary>延迟徽标的底色。</summary>
    public static Brush QualitySoft(Quality q) => Brush(q switch
    {
        Quality.Good => "CaralMintSoft",
        Quality.Fair => "CaralAmberSoft",
        Quality.Poor => "CaralRedSoft",
        _ => "CaralInset",
    });

    /// <summary>延迟条、状态点的填充色。</summary>
    public static Brush QualityFill(Quality q) => Brush(q switch
    {
        Quality.Good => "CaralMintFill",
        Quality.Fair => "CaralAmberFill",
        Quality.Poor => "CaralRed",
        _ => "CaralStrokeStrong",
    });

    public static Visibility Show(bool v) => v ? Visibility.Visible : Visibility.Collapsed;
    public static Visibility ShowIf(string? s) => string.IsNullOrEmpty(s) ? Visibility.Collapsed : Visibility.Visible;

    public static void Copy(string text)
    {
        var p = new DataPackage();
        p.SetText(text);
        Clipboard.SetContent(p);
    }

    /// <summary>用户的「下载」文件夹（可能被移到别的磁盘）。</summary>
    public static string DownloadsFolder()
    {
        try
        {
            if (Windows.Storage.UserDataPaths.GetDefault().Downloads is { Length: > 0 } p) return p;
        }
        catch (Exception)
        {
            // 取不到时用默认位置
        }
        return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads");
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
