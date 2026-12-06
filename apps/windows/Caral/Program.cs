using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.Windows.AppLifecycle;

namespace Caral;

public static class Program
{
    /// <summary>
    /// 单实例：同一用户再次启动 Caral 时，把激活转交给已在运行的那个（它会打开主窗口），自己直接退出。
    /// 两个实例同时管理内核和系统代理会互相打架。
    /// </summary>
    [STAThread]
    private static int Main(string[] args)
    {
        WinRT.ComWrappersSupport.InitializeComWrappers();
        var key = AppInstance.FindOrRegisterForKey("Caral.Main");
        if (!key.IsCurrent)
        {
            var activation = AppInstance.GetCurrent().GetActivatedEventArgs();
            // 在线程池上等待转交完成，避免在 STA 线程上阻塞异步调用
            Task.Run(() => key.RedirectActivationToAsync(activation).AsTask()).Wait();
            return 0;
        }
        key.Activated += (_, _) => App.Instance?.ShowFromOtherInstance();

        Application.Start(_ =>
        {
            var ctx = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
            SynchronizationContext.SetSynchronizationContext(ctx);
            _ = new App(args);
        });
        return 0;
    }
}
