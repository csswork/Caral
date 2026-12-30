using Caral.Ffi;
using CommunityToolkit.Mvvm.ComponentModel;

namespace Caral.Core;

/// <summary>剪贴板或界面里要发送的内容：文字，或一组文件（Image 表示这是一张图片内容而不是图片文件）。</summary>
public sealed record ShareContent(string? Text, IReadOnlyList<string> Paths, bool Image = false)
{
    public static ShareContent OfText(string text) => new(text, []);
    public static ShareContent OfFiles(IReadOnlyList<string> paths, bool image = false) => new(null, paths, image);
}

/// <summary>互传记录的一行：显示用的文字都在这里算好。</summary>
public sealed record ShareRow(ShareItemInfo Info, string Title, string Summary, bool Active, double Fraction, string Progress, string Error)
{
    public string Id => Info.Id;
}

/// <summary>局域网互传：在已配对的设备之间直接传文字、图片和文件，以及同步剪贴板。</summary>
public sealed partial class AppModel
{
    private ulong? _shareGeneration;

    [ObservableProperty]
    [NotifyPropertyChangedFor(nameof(ShareRows), nameof(ClipboardSyncOn))]
    public partial ShareInfo? Share { get; private set; }

    /// <summary>互传页显示「记录」子标签（否则是「传送」）。</summary>
    [ObservableProperty] public partial bool ShareHistoryShown { get; set; }

    /// <summary>发给哪台设备；null 表示所有在线的已配对设备。</summary>
    [ObservableProperty] public partial string? ShareTarget { get; set; }

    /// <summary>其他设备复制的内容，应写入本机剪贴板（在界面线程上触发）。</summary>
    public event Action<ShareItemInfo>? ClipboardArrived;

    /// <summary>收到其他设备主动发来的内容，应弹出提醒（在界面线程上触发）。</summary>
    public event Action<ShareItemInfo>? ShareArrived;

    /// <summary>在线的已配对设备（可以发送的目标）。</summary>
    public IReadOnlyList<LanDeviceInfo> ShareDevices => (LanInfo?.Devices ?? []).Where(d => d.Paired && d.Online).ToList();

    public bool HasPairedDevice => LanInfo is { Enabled: true } i && i.Devices.Any(d => d.Paired);

    public bool ClipboardSyncOn => LanInfo?.Enabled == true && Share is { Clipboard: true };

    public IReadOnlyList<ShareRow> ShareRows => (Share?.Items ?? []).Select(RowOf).ToList();

    private static ShareRow RowOf(ShareItemInfo i)
    {
        var who = L.T(i.Incoming ? "share.from" : "share.sent_to", string.Join("、", i.Transfers.Select(t => t.DeviceName)));
        var summary = i.Kind == ShareKind.Text ? $"{who} · {Fmt.Relative(i.CreatedAt)}" : $"{who} · {Fmt.Bytes(i.Size)} · {Fmt.Relative(i.CreatedAt)}";
        var active = i.Transfers.Where(t => t.State == ShareState.Active).ToList();
        // 同时发给几台设备时显示最慢的那台
        var fraction = active.Count == 0 || i.Size == 0 ? 0 : Math.Clamp(active.Min(t => t.Bytes) / (double)i.Size, 0, 1);
        var errors = i.Transfers.Where(t => t.State == ShareState.Failed).Select(t =>
        {
            var key = $"error.{t.ErrorCode}";
            return L.T("share.failed", t.DeviceName, Localizer.Shared.Has(key) ? L.T(key, t.ErrorDetail) : t.ErrorDetail);
        });
        return new ShareRow(i, TitleOf(i), summary, active.Count > 0, fraction,
            active.Count == 0 ? "" : L.T(i.Incoming ? "share.receiving" : "share.sending", (int)(fraction * 100)), string.Join("\n", errors));
    }

    public static string TitleOf(ShareItemInfo i) => i.Kind switch
    {
        ShareKind.Text => (i.Text.Length > 600 ? i.Text[..600] : i.Text).Trim(), // 全文可能有几 MB，这里只用来预览
        ShareKind.Image => L.T("share.image"),
        _ => i.Names.Length > 1 ? L.T("share.files_more", i.Names[0], i.Names.Length) : i.Names.FirstOrDefault() ?? "",
    };

    /// <summary>记录、设置或进度有变化时才重新读取。</summary>
    public Task RefreshShare()
    {
        var known = _shareGeneration;
        return Perform(e =>
        {
            var g = e.ShareGeneration();
            return g == known ? ((ulong, ShareInfo)?)null : (g, e.ShareInfo());
        }, r =>
        {
            if (r is not { } v) return;
            _shareGeneration = v.Item1;
            Share = v.Item2;
        });
    }

    /// <summary>
    /// 后台线程一直等着收新内容，收到后回到界面线程处理。在界面线程调用一次。
    /// <paramref name="downloads"/>：主动发来的文件存到哪里。
    /// </summary>
    public void StartShareReceiver(string? downloads)
    {
        if (_engine is not { } engine) return;
        engine.ShareSetDownloadDir(downloads);
        var ui = SynchronizationContext.Current;
        var t = new Thread(() =>
        {
            while (engine.ShareWait(60_000) is { } items)
            {
                foreach (var item in items)
                {
                    if (ui is null) OnReceived(item);
                    else ui.Post(_ => OnReceived(item), null);
                }
            }
        }) { IsBackground = true, Name = "caral-share" };
        t.Start();
    }

    private void OnReceived(ShareItemInfo item)
    {
        _ = RefreshShare();
        if (item.Clipboard)
        {
            ClipboardArrived?.Invoke(item);
            return;
        }
        ShareArrived?.Invoke(item);
    }

    /// <summary>执行一个操作，然后重新读取互传状态。</summary>
    private Task ChangeShare(Action<CaralEngine> work) => Perform(e =>
    {
        work(e);
        return true;
    }, done => _ = RefreshShare());

    public Task SetShareEnabled(bool on) => ChangeShare(e => e.ShareSetEnabled(on));
    public Task SetShareClipboard(bool on) => ChangeShare(e => e.ShareSetClipboard(on));

    /// <summary>新建暂存目录：把剪贴板图片写进去，再用其中的路径发送。</summary>
    public string? StageDir() => _engine?.ShareStage();

    /// <summary>主动发送。返回是否已开始发送；出错时显示原因。</summary>
    public async Task<bool> SendShare(ShareContent c)
    {
        var to = ShareTarget;
        var ok = false;
        await ChangeShare(e =>
        {
            if (c.Text is { } t) e.ShareSendText(t, to);
            else e.ShareSendFiles(c.Paths.ToArray(), c.Image, to);
            ok = true;
        });
        return ok;
    }

    /// <summary>本机剪贴板有了新内容：自动同步，失败不打扰用户（核心会记进日志）。</summary>
    public async Task<bool> SyncClipboard(ShareContent c)
    {
        if (_engine is not { } engine) return false;
        try
        {
            return await Task.Run(() => c.Text is { } t ? engine.ShareClipText(t) : engine.ShareClipFiles(c.Paths.ToArray(), c.Image));
        }
        catch (CaralException)
        {
            return false;
        }
    }

    public Task ResendShare(string id, string? device) => ChangeShare(e => e.ShareResend(id, device));
    public Task RemoveShare(string id) => ChangeShare(e => e.ShareRemove(id));
    public Task ClearShare() => ChangeShare(e => e.ShareClear());

    /// <summary>另存为：写到 dest，或把全部文件复制到目录 dest 里。返回是否已保存；出错时显示原因。</summary>
    public async Task<bool> SaveShare(string id, string dest, bool intoDir)
    {
        var ok = false;
        await ChangeShare(e =>
        {
            e.ShareSave(id, dest, intoDir);
            ok = true;
        });
        if (ok) Message = L.T("share.saved");
        return ok;
    }

    /// <summary>一条记录的完整文字（列表里只有开头一段）。</summary>
    public string ShareText(string id) => _engine?.ShareText(id) ?? "";
}
