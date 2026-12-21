using System.ComponentModel;
using System.Runtime.InteropServices;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Dispatching;

namespace Caral;

/// <summary>
/// 通知区域图标：左键打开主窗口，右键菜单里连接/断开、切换模式、智能选路、退出（对应 macOS 版的菜单栏）。
/// 直接调用 Win32 的 Shell_NotifyIcon 与系统原生弹出菜单，不依赖第三方库（Native AOT 下可用，也不会把
/// Windows App SDK 总包带进来）。消息由一个不显示的隐藏窗口接收；它和界面在同一个线程上，
/// WinUI 的消息循环会一并分发它的消息。
/// </summary>
public sealed unsafe partial class TrayIcon : IDisposable
{
    private const uint IconId = 1;
    private const uint CallbackMessage = WM_APP + 1;
    private const string ClassName = "Caral.TrayIcon";

    // 同一进程只有一个托盘图标；窗口过程是静态函数，通过它找回实例
    private static TrayIcon? s_current;
    private static bool s_classRegistered;
    private static uint s_taskbarCreated;

    private readonly AppModel _model;
    private readonly Action _show;
    private readonly Action _quit;
    private readonly DispatcherQueue _ui;
    private readonly nint _hwnd;
    private readonly nint _hicon;
    private bool _disposed;

    public TrayIcon(AppModel model, Action show, Action quit)
    {
        _model = model;
        _show = show;
        _quit = quit;
        _ui = DispatcherQueue.GetForCurrentThread();
        s_current = this;

        var hinst = GetModuleHandleW(0);
        if (!s_classRegistered)
        {
            fixed (char* name = ClassName)
            {
                var wc = new WndClassEx
                {
                    cbSize = (uint)sizeof(WndClassEx),
                    lpfnWndProc = (nint)(delegate* unmanaged<nint, uint, nint, nint, nint>)&WndProc,
                    hInstance = hinst,
                    lpszClassName = (nint)name,
                };
                RegisterClassExW(&wc);
            }
            s_taskbarCreated = RegisterWindowMessageW("TaskbarCreated");
            s_classRegistered = true;
        }
        // 普通的隐藏顶层窗口（不是 HWND_MESSAGE）：只有这样才能收到资源管理器重启时广播的 TaskbarCreated
        _hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, ClassName, "Caral", WS_POPUP, 0, 0, 0, 0, 0, 0, hinst, 0);

        var size = GetSystemMetrics(SM_CXSMICON);
        _hicon = LoadImageW(0, Path.Combine(AppContext.BaseDirectory, "Assets", "Caral.ico"), IMAGE_ICON, size, size, LR_LOADFROMFILE);
        if (_hicon == 0) _hicon = LoadIconW(0, IDI_APPLICATION);

        Add();
        _model.PropertyChanged += OnModelChanged;
        Localizer.Shared.Changed += UpdateTip;
    }

    private void OnModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(AppModel.Status) or nameof(AppModel.Busy)) UpdateTip();
    }

    private void Add()
    {
        var data = NewData(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        Shell_NotifyIconW(NIM_ADD, &data);
        data.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }

    private void UpdateTip()
    {
        if (_disposed) return;
        var data = NewData(NIF_TIP | NIF_SHOWTIP);
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }

    private NotifyIconData NewData(uint flags)
    {
        var data = new NotifyIconData
        {
            cbSize = (uint)sizeof(NotifyIconData),
            hWnd = _hwnd,
            uID = IconId,
            uFlags = flags,
            uCallbackMessage = CallbackMessage,
            hIcon = _hicon,
        };
        var tip = L.T("windows.tray_tooltip", _model.StatusTitle);
        var n = Math.Min(tip.Length, 127); // szTip 最多 128 个字符（含结尾的 0）
        for (var i = 0; i < n; i++) data.szTip[i] = tip[i];
        data.szTip[n] = '\0';
        return data;
    }

    /// <summary>右键菜单：每次弹出时按当前状态现建，是系统原生菜单。</summary>
    private void ShowMenu(int x, int y)
    {
        var menu = CreatePopupMenu();
        if (menu == 0) return;
        var actions = new List<Action>();
        void Item(string text, Action run, bool enabled = true, bool check = false)
        {
            actions.Add(run);
            AppendMenuW(menu, MF_STRING | (enabled ? 0 : MF_GRAYED) | (check ? MF_CHECKED : 0), (nuint)actions.Count, text);
        }
        void Separator() => AppendMenuW(menu, MF_SEPARATOR, 0, null);

        Item(L.T(_model.Connected ? "home.tap_disconnect" : "home.tap_connect"),
            () => _ = _model.ToggleConnect(), enabled: !_model.Busy && _model.HasProfiles);
        Separator();
        foreach (var (mode, key) in new[] { (ProxyMode.Rule, "mode.rule"), (ProxyMode.Global, "mode.global"), (ProxyMode.Direct, "mode.direct") })
        {
            Item(L.T(key), () => _ = _model.SetMode(mode), check: _model.Mode == mode);
        }
        Separator();
        Item(L.T("smart.title"), () => _ = _model.SaveSmart(_model.Smart with { Enabled = !_model.Smart.Enabled }), check: _model.Smart.Enabled);
        Separator();
        Item(L.T("menu.open_main"), _show);
        Item(L.T("menu.quit"), _quit);

        // 先把隐藏窗口设为前台，否则点菜单外面时菜单不会自动关闭（Win32 托盘菜单的惯例写法）
        SetForegroundWindow(_hwnd);
        var align = GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 ? TPM_RIGHTALIGN : TPM_LEFTALIGN;
        var id = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | align, x, y, _hwnd, 0);
        PostMessageW(_hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        // 选中的操作放到窗口过程之外执行（「退出」会销毁这个窗口）
        if (id > 0 && id <= actions.Count) _ui.TryEnqueue(() => actions[id - 1]());
    }

    private nint Handle(uint msg, nint wParam, nint lParam)
    {
        if (msg == CallbackMessage)
        {
            // NOTIFYICON_VERSION_4：lParam 低位是事件，wParam 是屏幕坐标
            switch ((uint)(lParam & 0xFFFF))
            {
                case WM_LBUTTONUP:
                case NIN_KEYSELECT:
                    _ui.TryEnqueue(() => _show());
                    break;
                case WM_CONTEXTMENU:
                    ShowMenu((short)(wParam & 0xFFFF), (short)((wParam >> 16) & 0xFFFF));
                    break;
            }
            return 0;
        }
        if (msg == s_taskbarCreated && s_taskbarCreated != 0)
        {
            Add(); // 资源管理器重启后图标会消失，重新添加
            return 0;
        }
        return DefWindowProcW(_hwnd, msg, wParam, lParam);
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wParam, nint lParam)
    {
        try
        {
            if (s_current is { _disposed: false } t && t._hwnd == hwnd) return t.Handle(msg, wParam, lParam);
        }
        catch (Exception)
        {
            // 异常不能穿过原生回调，否则进程直接终止；托盘操作失败不影响主程序
        }
        return DefWindowProcW(hwnd, msg, wParam, lParam);
    }

    public void Dispose()
    {
        if (_disposed) return;
        _model.PropertyChanged -= OnModelChanged;
        Localizer.Shared.Changed -= UpdateTip;
        var data = new NotifyIconData { cbSize = (uint)sizeof(NotifyIconData), hWnd = _hwnd, uID = IconId };
        Shell_NotifyIconW(NIM_DELETE, &data);
        _disposed = true;
        if (_hwnd != 0) DestroyWindow(_hwnd);
        if (_hicon != 0) DestroyIcon(_hicon);
        if (s_current == this) s_current = null;
    }

    // ---------- Win32 ----------

    private const uint WM_NULL = 0x0000;
    private const uint WM_CONTEXTMENU = 0x007B;
    private const uint WM_LBUTTONUP = 0x0202;
    private const uint WM_APP = 0x8000;
    private const uint NIN_KEYSELECT = 0x0401;

    private const uint NIM_ADD = 0, NIM_MODIFY = 1, NIM_DELETE = 2, NIM_SETVERSION = 4;
    private const uint NIF_MESSAGE = 0x1, NIF_ICON = 0x2, NIF_TIP = 0x4, NIF_SHOWTIP = 0x80;
    private const uint NOTIFYICON_VERSION_4 = 4;

    private const uint WS_POPUP = 0x80000000;
    private const uint WS_EX_TOOLWINDOW = 0x00000080;
    private const uint IMAGE_ICON = 1;
    private const uint LR_LOADFROMFILE = 0x10;
    private const nint IDI_APPLICATION = 32512;
    private const int SM_CXSMICON = 49;
    private const int SM_MENUDROPALIGNMENT = 40;

    private const uint MF_STRING = 0x0, MF_GRAYED = 0x1, MF_CHECKED = 0x8, MF_SEPARATOR = 0x800;
    private const uint TPM_LEFTALIGN = 0x0, TPM_RIGHTBUTTON = 0x2, TPM_RIGHTALIGN = 0x8, TPM_BOTTOMALIGN = 0x20;
    private const uint TPM_NONOTIFY = 0x80, TPM_RETURNCMD = 0x100;

    [StructLayout(LayoutKind.Sequential)]
    private struct WndClassEx
    {
        public uint cbSize;
        public uint style;
        public nint lpfnWndProc;
        public int cbClsExtra;
        public int cbWndExtra;
        public nint hInstance;
        public nint hIcon;
        public nint hCursor;
        public nint hbrBackground;
        public nint lpszMenuName;
        public nint lpszClassName;
        public nint hIconSm;
    }

    /// <summary>NOTIFYICONDATAW（Vista 及以后的完整版本）。</summary>
    [StructLayout(LayoutKind.Sequential)]
    private struct NotifyIconData
    {
        public uint cbSize;
        public nint hWnd;
        public uint uID;
        public uint uFlags;
        public uint uCallbackMessage;
        public nint hIcon;
        public fixed char szTip[128];
        public uint dwState;
        public uint dwStateMask;
        public fixed char szInfo[256];
        public uint uVersion; // 与 uTimeout 共用
        public fixed char szInfoTitle[64];
        public uint dwInfoFlags;
        public Guid guidItem;
        public nint hBalloonIcon;
    }

    [LibraryImport("kernel32.dll")]
    private static partial nint GetModuleHandleW(nint moduleName);

    [LibraryImport("user32.dll")]
    private static partial ushort RegisterClassExW(WndClassEx* wc);

    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial uint RegisterWindowMessageW(string name);

    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint CreateWindowExW(uint exStyle, string className, string windowName, uint style,
        int x, int y, int width, int height, nint parent, nint menu, nint instance, nint param);

    [LibraryImport("user32.dll")]
    private static partial nint DefWindowProcW(nint hwnd, uint msg, nint wParam, nint lParam);

    [LibraryImport("user32.dll")]
    private static partial int DestroyWindow(nint hwnd);

    [LibraryImport("shell32.dll")]
    private static partial int Shell_NotifyIconW(uint message, NotifyIconData* data);

    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint LoadImageW(nint instance, string name, uint type, int cx, int cy, uint load);

    [LibraryImport("user32.dll")]
    private static partial nint LoadIconW(nint instance, nint name);

    [LibraryImport("user32.dll")]
    private static partial int DestroyIcon(nint icon);

    [LibraryImport("user32.dll")]
    private static partial int GetSystemMetrics(int index);

    [LibraryImport("user32.dll")]
    private static partial nint CreatePopupMenu();

    [LibraryImport("user32.dll", StringMarshalling = StringMarshalling.Utf16)]
    private static partial int AppendMenuW(nint menu, uint flags, nuint id, string? text);

    [LibraryImport("user32.dll")]
    private static partial int TrackPopupMenuEx(nint menu, uint flags, int x, int y, nint hwnd, nint tpm);

    [LibraryImport("user32.dll")]
    private static partial int DestroyMenu(nint menu);

    [LibraryImport("user32.dll")]
    private static partial int SetForegroundWindow(nint hwnd);

    [LibraryImport("user32.dll")]
    private static partial int PostMessageW(nint hwnd, uint msg, nint wParam, nint lParam);
}
