#if CARAL_SHARED_RUNTIME
using System.Diagnostics;
using System.Globalization;
using System.Runtime.InteropServices;
using Microsoft.Windows.ApplicationModel.DynamicDependency;
using Release = Microsoft.WindowsAppSDK.Release;
using RuntimeVersion = Microsoft.WindowsAppSDK.Runtime.Version;

namespace Caral;

/// <summary>
/// 连接系统里共享的 Windows App Runtime（WinUI 3 等界面运行时）。
/// 发布包不再自带这套约 130MB 的运行时（见 Caral.csproj 的 CaralSharedRuntime），所以必须在用到任何
/// WinRT / WinUI 类型之前调用 <see cref="Initialize"/>。
/// 缺少运行时时不用 SDK 自带的英文对话框（它只会打开一个文档页），而是按系统语言说明情况，
/// 点「是」直接用浏览器下载微软官方安装包（与当前编译的 SDK 版本、处理器架构对应）。
/// </summary>
internal static partial class WindowsAppRuntime
{
    public static bool Initialize()
    {
        if (Bootstrap.TryInitialize(
                Release.MajorMinor,
                Release.VersionTag,
                new PackageVersion(RuntimeVersion.UInt64),
                Bootstrap.InitializeOptions.None,
                out _))
        {
            return true;
        }
        PromptInstall();
        return false;
    }

    private static void PromptInstall()
    {
        var version = $"{Release.Major}.{Release.Minor}";
        var arch = RuntimeInformation.ProcessArchitecture == Architecture.Arm64 ? "arm64" : "x64";
        var url = $"https://aka.ms/windowsappsdk/{version}/latest/windowsappruntimeinstall-{arch}.exe";
        var zh = CultureInfo.CurrentUICulture.Name.StartsWith("zh", StringComparison.OrdinalIgnoreCase);
        var text = zh
            ? $"Caral 需要微软的 Windows App Runtime {version} 才能显示界面。\n\n" +
              "这是 Windows 的系统组件，只需安装一次，其他应用也能共用。\n" +
              "点「是」会用浏览器下载微软官方安装包（约 120MB），运行安装完成后，重新打开 Caral 即可。"
            : $"Caral needs Microsoft Windows App Runtime {version} to show its window.\n\n" +
              "It is a Windows system component: install it once and other apps can share it.\n" +
              "Click Yes to download the official Microsoft installer (about 120 MB) in your browser. " +
              "Run it, then open Caral again.";
        if (MessageBoxW(0, text, "Caral", MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND) != IDYES) return;
        try
        {
            Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
        }
        catch (Exception)
        {
            // 没有默认浏览器等极少见的情况：把地址显示出来，让用户手动下载
            MessageBoxW(0, url, "Caral", MB_OK | MB_ICONINFORMATION);
        }
    }

    private const uint MB_OK = 0x0;
    private const uint MB_YESNO = 0x4;
    private const uint MB_ICONINFORMATION = 0x40;
    private const uint MB_SETFOREGROUND = 0x10000;
    private const int IDYES = 6;

    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int MessageBoxW(nint hWnd, string text, string caption, uint type);
}
#endif
