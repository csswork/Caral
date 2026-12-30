using Caral.Core;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;

namespace Caral;

public partial class App : Application
{
    public static App? Instance { get; private set; }
    public static AppModel Model { get; private set; } = null!;

    private readonly string[] _args;
    private MainWindow? _window;
    private TrayIcon? _tray;
    private ShareToast? _toast;
    private DispatcherQueue? _ui;

    /// <summary>剪贴板同步；界面启动后才有。</summary>
    public ClipboardSync? Clipboard { get; private set; }

    /// <summary>真正退出（托盘「退出」）时为 true；否则关闭窗口只是隐藏到通知区域。</summary>
    public bool Quitting { get; private set; }

    public App(string[] args)
    {
        _args = args;
        Instance = this;
        InitializeComponent();
        UnhandledException += (_, e) =>
        {
            // 界面里没处理的异常：显示出来而不是直接闪退
            e.Handled = true;
            if (Model is not null) Model.Message = e.Exception.Message;
        };
    }

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        _ui = DispatcherQueue.GetForCurrentThread();

        // CARAL_DATA_DIR：开发调试时使用独立的数据目录，不影响日常使用
        var dataDir = Environment.GetEnvironmentVariable("CARAL_DATA_DIR");
        var root = string.IsNullOrEmpty(dataDir) ? AppModel.DefaultDataDir() : dataDir;
        var prefs = Prefs.Load(Path.Combine(root, "ui.json"));
        var baseDir = AppContext.BaseDirectory;
        Localizer.Load(
            [Path.Combine(baseDir, "i18n"), Path.Combine(baseDir, "i18n-windows"), Path.Combine(root, "i18n")],
            prefs.Language);

        Model = AppModel.Create(string.IsNullOrEmpty(dataDir) ? null : dataDir, baseDir, prefs);
        // 先读出订阅等状态再建窗口：已有订阅时不会先闪一下欢迎页
        await Model.ReloadAll();

        _window = new MainWindow();
        _tray = new TrayIcon(Model, ShowMainWindow, Quit);

        // 开机自启动时带 --hidden：只在通知区域运行，不弹出窗口
        if (!_args.Contains(Startup.HiddenArg)) _window.Activate();

        Clipboard = new ClipboardSync(Model);
        _toast = new ShareToast(Model);
        Model.ShareArrived += item =>
        {
            try
            {
                _toast.Show(item);
            }
            catch (Exception)
            {
                // 小窗口建不起来时至少用系统通知提示一下
                var from = item.Transfers.FirstOrDefault()?.DeviceName ?? "";
                _tray?.Notify($"{L.T(item.Kind == Ffi.ShareKind.Text ? "share.got_text" : "share.got_file", from)}\n{AppModel.TitleOf(item)}");
            }
        };
        Model.StartShareReceiver(Ui.DownloadsFolder());
        Model.StartTicking();
        _ = Model.AutoConnect();
    }

    public void ShowMainWindow()
    {
        _window?.ShowAndFocus();
    }

    public void Navigate(Tab tab) => _window?.Navigate(tab);

    /// <summary>打开主窗口并显示互传的记录（点了弹出的提醒）。</summary>
    public void ShowShareHistory()
    {
        Model.ShareHistoryShown = true;
        ShowMainWindow();
        Navigate(Tab.Share);
    }

    public void ApplyTheme() => _window?.ApplyTheme();

    /// <summary>另一个实例启动时转交过来的激活（不在界面线程上）。</summary>
    public void ShowFromOtherInstance() => _ui?.TryEnqueue(ShowMainWindow);

    /// <summary>退出：断开并恢复系统代理，然后结束进程（内核在 Job 对象里，随之结束）。</summary>
    public void Quit()
    {
        Quitting = true;
        Model.Shutdown();
        _toast?.Close();
        _tray?.Dispose();
        _window?.Close();
        Model.Dispose();
        Exit();
    }
}
