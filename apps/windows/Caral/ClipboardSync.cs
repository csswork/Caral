using System.Runtime.InteropServices.WindowsRuntime;
using Caral.Core;
using Caral.Ffi;
using Microsoft.UI.Dispatching;
using Windows.ApplicationModel.DataTransfer;
using Windows.Graphics.Imaging;
using Windows.Storage;
using Windows.Storage.Streams;

namespace Caral;

/// <summary>
/// 系统剪贴板的读写：发现本机复制的新内容发给其他设备，把其他设备复制的内容写进来。
/// 只在界面线程上使用。
/// </summary>
public sealed class ClipboardSync
{
    /// <summary>写入同步来的内容时带上的标记，看到它就知道不是用户在本机复制的，不再发回去。</summary>
    private const string Marker = "app.caral.synced";

    /// <summary>密码管理器等声明「不要监视、不要记录」的约定格式。</summary>
    private static readonly string[] PrivateFormats = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];

    /// <summary>值为 0 表示不允许进入剪贴板历史 / 云剪贴板，同样当作保密内容。</summary>
    private static readonly string[] ConsentFormats = ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"];

    private readonly AppModel _model;
    private readonly DispatcherQueue _ui = DispatcherQueue.GetForCurrentThread();
    private int _version;

    public ClipboardSync(AppModel model)
    {
        _model = model;
        Clipboard.ContentChanged += (_, _) => _ui.TryEnqueue(() => _ = OnChanged());
        model.ClipboardArrived += item => _ = Write(item.Kind, item.Text, item.Paths);
    }

    private async Task OnChanged()
    {
        if (!_model.ClipboardSyncOn) return;
        // 一次复制常常分几步写入剪贴板，会连续触发几次：等它写完，只处理最后一次
        var version = ++_version;
        await Task.Delay(200);
        if (version != _version) return;
        try
        {
            var view = await Retry(() => Task.FromResult(Clipboard.GetContent()));
            if (await IsPrivate(view)) return;
            if (await Read(view) is { } content) await _model.SyncClipboard(content);
        }
        catch (Exception)
        {
            // 剪贴板被其他程序占用，或内容的提供方已退出：跳过这一次
        }
    }

    private static async Task<bool> IsPrivate(DataPackageView view)
    {
        var formats = view.AvailableFormats;
        if (formats.Contains(Marker) || PrivateFormats.Any(formats.Contains)) return true;
        foreach (var f in ConsentFormats.Where(formats.Contains))
        {
            if (await view.GetDataAsync(f) is not IRandomAccessStream s) continue;
            var buffer = await s.GetInputStreamAt(0).ReadAsync(new Windows.Storage.Streams.Buffer(4), 4, InputStreamOptions.None);
            if (buffer.Length > 0 && buffer.ToArray().All(b => b == 0)) return true;
        }
        return false;
    }

    /// <summary>读取剪贴板当前的内容，没有可发送的内容时返回 null（「发送剪贴板」按钮用）。</summary>
    public async Task<ShareContent?> ReadCurrent()
    {
        try
        {
            return await Read(await Retry(() => Task.FromResult(Clipboard.GetContent())));
        }
        catch (Exception)
        {
            return null;
        }
    }

    /// <summary>文件优先，其次文字，最后图片（从表格、文档里复制时会同时带一张图，以文字为准）。</summary>
    private async Task<ShareContent?> Read(DataPackageView view)
    {
        if (view.Contains(StandardDataFormats.StorageItems))
        {
            var paths = (await view.GetStorageItemsAsync()).Select(i => i.Path).Where(p => p.Length > 0).ToList();
            if (paths.Count > 0) return ShareContent.OfFiles(paths);
        }
        if (view.Contains(StandardDataFormats.Text))
        {
            var text = await view.GetTextAsync();
            if (text.Length > 0) return ShareContent.OfText(text);
        }
        if (view.Contains(StandardDataFormats.Bitmap))
        {
            using var stream = await (await view.GetBitmapAsync()).OpenReadAsync();
            if (await SavePng(stream) is { } path) return ShareContent.OfFiles([path], image: true);
        }
        return null;
    }

    /// <summary>剪贴板图片（多为 BMP）转成 PNG 存进暂存目录。</summary>
    private async Task<string?> SavePng(IRandomAccessStream source)
    {
        if (_model.StageDir() is not { } dir) return null;
        var decoder = await BitmapDecoder.CreateAsync(source);
        using var bitmap = await decoder.GetSoftwareBitmapAsync();
        using var memory = new InMemoryRandomAccessStream();
        var encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, memory);
        encoder.SetSoftwareBitmap(bitmap);
        await encoder.FlushAsync();
        var path = Path.Combine(dir, L.T("share.image_name", DateTime.Now.ToString("yyyy-MM-dd HH.mm.ss")));
        memory.Seek(0);
        await using var file = File.Create(path);
        await memory.AsStreamForRead().CopyToAsync(file);
        return path;
    }

    /// <summary>写入一条记录的内容。返回是否写入（文件可能已经不在了）。</summary>
    public static async Task<bool> Write(ShareKind kind, string text, IReadOnlyList<string> paths)
    {
        try
        {
            var data = new DataPackage { RequestedOperation = DataPackageOperation.Copy };
            switch (kind)
            {
                case ShareKind.Text:
                    // Windows 的老程序只认 \r\n
                    data.SetText(text.ReplaceLineEndings("\r\n"));
                    break;
                case ShareKind.Image:
                    data.SetBitmap(RandomAccessStreamReference.CreateFromFile(await StorageFile.GetFileFromPathAsync(paths[0])));
                    break;
                default:
                    var items = new List<IStorageItem>();
                    foreach (var p in paths)
                    {
                        if (Directory.Exists(p)) items.Add(await StorageFolder.GetFolderFromPathAsync(p));
                        else if (File.Exists(p)) items.Add(await StorageFile.GetFileFromPathAsync(p));
                    }
                    if (items.Count == 0) return false;
                    data.SetStorageItems(items, readOnly: true);
                    break;
            }
            data.SetData(Marker, "1");
            await Retry(() =>
            {
                // 不再上传到微软的云剪贴板：内容已经由 Caral 送到各台设备
                Clipboard.SetContentWithOptions(data, new ClipboardContentOptions { IsAllowedInHistory = true, IsRoamable = false });
                return Task.FromResult(true);
            });
            try { Clipboard.Flush(); } // Caral 退出后仍能粘贴
            catch (Exception) { }
            return true;
        }
        catch (Exception)
        {
            return false;
        }
    }

    /// <summary>剪贴板同一时间只能由一个程序打开，被占用时稍后再试。</summary>
    private static async Task<T> Retry<T>(Func<Task<T>> run)
    {
        for (var i = 0; ; i++)
        {
            try { return await run(); }
            catch (Exception) when (i < 5) { await Task.Delay(60); }
        }
    }
}
