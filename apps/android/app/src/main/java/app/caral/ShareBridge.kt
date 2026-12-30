package app.caral

import android.app.DownloadManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.provider.Settings
import android.webkit.MimeTypeMap
import android.widget.Toast
import androidx.core.content.FileProvider
import app.caral.ui.L
import uniffi.caral_ffi.CaralEngine
import uniffi.caral_ffi.ShareItemInfo
import uniffi.caral_ffi.ShareKind
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** 剪贴板、其他应用分享来的内容。文件已复制到暂存目录，不再依赖对方授予的临时读取权限。 */
sealed interface ShareContent {
    data class Text(val text: String) : ShareContent
    data class Files(val paths: List<String>, val image: Boolean = false) : ShareContent {
        val names get() = paths.map { File(it).name }
    }
}

/** 互传与安卓系统的衔接：剪贴板、分享菜单、下载目录、通知。 */
object ShareBridge {
    /** 写入同步来的内容时带上的标记，看到它就知道不是用户在本机复制的，不再发回去 */
    private const val MARKER = "app.caral.synced"
    /** 密码管理器等标记的敏感内容（ClipDescription.EXTRA_IS_SENSITIVE，安卓 13 起，旧系统上应用也可能写） */
    private const val SENSITIVE = "android.content.extra.IS_SENSITIVE"
    /** 只自动发送刚复制的内容：隔了很久才打开 Caral 时，不把旧内容盖到其他设备上 */
    private const val FRESH_MS = 10 * 60_000L
    private const val CHANNEL = "share-received"

    private fun clipboard(c: Context) = c.getSystemService(ClipboardManager::class.java)
    private fun prefs(c: Context) = c.getSharedPreferences("ui", Context.MODE_PRIVATE)

    // ---------- 剪贴板 ----------

    /**
     * 本机新复制的内容，没有就返回 null。只有 Caral 在前台并获得焦点时系统才允许读取，在主线程调用。
     * 先看描述再读内容：读内容时系统会弹出「Caral 已粘贴」的提示，没有新内容时不应该出现。
     */
    fun freshClip(c: Context): ClipData? {
        val d = clipboard(c).primaryClipDescription ?: return null
        val at = d.timestamp
        if (at == prefs(c).getLong("clipSeen", 0)) return null
        prefs(c).edit().putLong("clipSeen", at).apply()
        if (System.currentTimeMillis() - at > FRESH_MS || isPrivate(d)) return null
        return clipboard(c).primaryClip
    }

    fun currentClip(c: Context): ClipData? = clipboard(c).primaryClip

    /** 忽略目前已有的内容：刚打开同步时，不把之前复制的东西发出去。 */
    fun markSeen(c: Context) {
        clipboard(c).primaryClipDescription?.let { prefs(c).edit().putLong("clipSeen", it.timestamp).apply() }
    }

    private fun isPrivate(d: ClipDescription): Boolean {
        val e = d.extras ?: return false
        return e.getBoolean(MARKER) || e.getBoolean(SENSITIVE)
    }

    /** 读出剪贴板或分享来的内容。会读写文件，在后台线程调用。 */
    fun read(c: Context, e: CaralEngine, clip: ClipData): ShareContent? {
        val uris = (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri }
        if (uris.isNotEmpty()) {
            val image = uris.size == 1 && c.contentResolver.getType(uris[0])?.startsWith("image/") == true
            stage(c, e, uris)?.let { return it.copy(image = image) }
        }
        val text = (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).coerceToText(c)?.toString() }.joinToString("\n")
        return if (text.isEmpty()) null else ShareContent.Text(text)
    }

    /** 把内容提供方给的数据流存进暂存目录。全部读取失败时返回 null。 */
    fun stage(c: Context, e: CaralEngine, uris: List<Uri>): ShareContent.Files? {
        val dir = File(e.shareStage())
        val paths = uris.mapNotNull { uri ->
            runCatching {
                val f = unused(dir, displayName(c, uri))
                c.contentResolver.openInputStream(uri)!!.use { input -> f.outputStream().use { input.copyTo(it, 1 shl 18) } }
                f.path
            }.getOrNull()
        }
        if (paths.isEmpty()) dir.deleteRecursively()
        return if (paths.isEmpty()) null else ShareContent.Files(paths)
    }

    private fun unused(dir: File, name: String): File {
        val f = File(dir, name)
        if (!f.exists()) return f
        return generateSequence(2) { it + 1 }.map { File(dir, "${f.nameWithoutExtension} ($it)" + if (f.extension.isEmpty()) "" else ".${f.extension}") }.first { !it.exists() }
    }

    /** 文件名由其他应用提供，去掉路径分隔符，避免写到暂存目录之外。 */
    private fun displayName(c: Context, uri: Uri): String {
        val given = runCatching {
            c.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        }.getOrNull() ?: uri.lastPathSegment
        val clean = given.orEmpty().replace('/', '_').replace('\\', '_').replace("\u0000", "").trim().trimStart('.')
        if (clean.isNotEmpty() && '.' in clean) return clean.takeLast(120)
        val ext = c.contentResolver.getType(uri)?.let { MimeTypeMap.getSingleton().getExtensionFromMimeType(it) }
        val base = clean.takeLast(120).ifEmpty { "Caral " + SimpleDateFormat("yyyy-MM-dd HH.mm.ss", Locale.US).format(Date()) }
        return if (ext == null) base else "$base.$ext"
    }

    /** 放进系统剪贴板；文件以 content:// 提供，粘贴的应用会得到临时读取权限。返回是否成功。 */
    fun write(c: Context, item: ShareItemInfo, text: String): Boolean {
        val clip = if (item.kind == ShareKind.TEXT) {
            ClipData.newPlainText("Caral", text)
        } else {
            val uris = files(item).mapNotNull { uriFor(c, it) }
            if (uris.isEmpty()) return false
            ClipData.newUri(c.contentResolver, item.names.firstOrNull() ?: "Caral", uris[0]).apply {
                uris.drop(1).forEach { addItem(ClipData.Item(it)) }
            }
        }
        clip.description.extras = PersistableBundle().apply { putBoolean(MARKER, true) }
        return runCatching { clipboard(c).setPrimaryClip(clip) }.isSuccess
    }

    // ---------- 文件 ----------

    private fun files(item: ShareItemInfo): List<File> = item.paths.flatMap { p -> File(p).walkTopDown().filter { it.isFile } }

    private fun uriFor(c: Context, f: File): Uri? =
        if (!f.exists()) null else runCatching { FileProvider.getUriForFile(c, "${c.packageName}.files", f) }.getOrNull()

    private fun mime(f: File) = MimeTypeMap.getSingleton().getMimeTypeFromExtension(f.extension.lowercase()) ?: "application/octet-stream"

    /** 用其他应用打开；多个文件时交给系统分享菜单。返回是否成功。 */
    fun open(c: Context, item: ShareItemInfo): Boolean {
        val list = files(item)
        val uris = list.mapNotNull { uriFor(c, it) }
        if (uris.isEmpty()) return false
        val intent = if (uris.size == 1) {
            Intent(Intent.ACTION_VIEW).setDataAndType(uris[0], mime(list[0]))
        } else {
            Intent.createChooser(Intent(Intent.ACTION_SEND_MULTIPLE).setType("*/*").putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(uris)), null)
        }
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        return runCatching { c.startActivity(intent) }.isSuccess
    }

    /** 在文件管理器里打开「下载/Caral」；系统的文件管理器不支持直接定位时，打开「下载」。 */
    fun openFolder(c: Context): Boolean {
        val dir = DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "primary:${Environment.DIRECTORY_DOWNLOADS}/Caral")
        return listOf(
            Intent(Intent.ACTION_VIEW).setDataAndType(dir, DocumentsContract.Document.MIME_TYPE_DIR).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
            Intent(DownloadManager.ACTION_VIEW_DOWNLOADS),
        ).any { runCatching { c.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }.isSuccess }
    }

    /** 收到的文件另存到系统的「下载/Caral」。安卓 10 以下没有免权限的写入方式，存到应用自己的外部目录。 */
    fun saveToDownloads(c: Context, item: ShareItemInfo) {
        item.paths.map(::File).forEach { root ->
            val parent = root.parentFile ?: return@forEach
            root.walkTopDown().filter { it.isFile }.forEach { f ->
                val sub = f.parentFile!!.relativeTo(parent).path
                if (Build.VERSION.SDK_INT >= 29) {
                    val r = c.contentResolver
                    val v = ContentValues().apply {
                        put(MediaStore.Downloads.DISPLAY_NAME, f.name)
                        put(MediaStore.Downloads.MIME_TYPE, mime(f))
                        put(MediaStore.Downloads.RELATIVE_PATH, listOf(Environment.DIRECTORY_DOWNLOADS, "Caral", sub).filter { it.isNotEmpty() }.joinToString("/"))
                        put(MediaStore.Downloads.IS_PENDING, 1)
                    }
                    val uri = r.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v) ?: error("MediaStore")
                    try {
                        r.openOutputStream(uri)!!.use { out -> f.inputStream().use { it.copyTo(out, 1 shl 18) } }
                        r.update(uri, ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }, null, null)
                    } catch (e: Exception) {
                        r.delete(uri, null, null)
                        throw e
                    }
                } else {
                    val dir = File(c.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), sub).apply { mkdirs() }
                    f.copyTo(unused(dir, f.name))
                }
            }
        }
    }

    /** 只有一段文字或一个文件：另存为时直接选文件名；否则选一个目录。 */
    fun isSingle(item: ShareItemInfo) = item.kind == ShareKind.TEXT || (item.paths.size == 1 && File(item.paths[0]).isFile)

    /** 另存为单个文件：写到用户选好的位置。 */
    fun saveTo(c: Context, item: ShareItemInfo, text: String, uri: Uri) {
        c.contentResolver.openOutputStream(uri, "wt")!!.use { out ->
            if (item.kind == ShareKind.TEXT) out.write(text.toByteArray()) else File(item.paths[0]).inputStream().use { it.copyTo(out, 1 shl 18) }
        }
    }

    /** 另存为多个文件或文件夹：在用户选好的目录里照原来的结构新建。 */
    fun saveInto(c: Context, item: ShareItemInfo, tree: Uri) {
        val root = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        fun put(f: File, parent: Uri) {
            val type = if (f.isDirectory) DocumentsContract.Document.MIME_TYPE_DIR else mime(f)
            val uri = DocumentsContract.createDocument(c.contentResolver, parent, type, f.name) ?: error(f.name)
            if (f.isDirectory) f.listFiles().orEmpty().forEach { put(it, uri) }
            else c.contentResolver.openOutputStream(uri)!!.use { out -> f.inputStream().use { it.copyTo(out, 1 shl 18) } }
        }
        item.paths.map(::File).filter { it.exists() }.forEach { put(it, root) }
    }

    // ---------- 通知 ----------

    /** Caral 不在前台时收到主动发来的内容：横幅通知，文字可以直接复制，文件和图片可以另存为或打开所在目录，点开回到互传的记录。 */
    fun notify(c: Context, item: ShareItemInfo, title: String, text: String) {
        val nm = c.getSystemService(NotificationManager::class.java)
        // 重要性「高」才会从屏幕顶部弹出来
        nm.createNotificationChannel(NotificationChannel(CHANNEL, L("share.title"), NotificationManager.IMPORTANCE_HIGH))
        val n = item.id.hashCode()
        fun page(action: String) = PendingIntent.getActivity(
            c, n, Intent(c, MainActivity::class.java).setAction(action).putExtra(EXTRA_ID, item.id), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val copy = PendingIntent.getBroadcast(c, n, Intent(c, ShareCopyReceiver::class.java).putExtra(EXTRA_ID, item.id), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val b = Notification.Builder(c, CHANNEL)
            .setSmallIcon(R.drawable.ic_notification).setContentTitle(title).setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(page(ACTION_OPEN)).setAutoCancel(true)
        fun action(key: String, intent: PendingIntent) = b.addAction(Notification.Action.Builder(null, L(key), intent).build())
        if (item.kind == ShareKind.TEXT) {
            action("common.copy", copy)
        } else {
            action("share.save_as", page(ACTION_SAVE))
            action("share.open_folder", page(ACTION_FOLDER))
        }
        nm.notify(n, b.build())
    }

    /** 系统是否允许 Caral 弹出收到内容的通知（应用或这一类通知都可能被关掉）。 */
    fun canNotify(c: Context): Boolean {
        val nm = c.getSystemService(NotificationManager::class.java)
        return nm.areNotificationsEnabled() && nm.getNotificationChannel(CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
    }

    fun openNotificationSettings(c: Context) {
        c.startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, c.packageName).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    fun cancelNotification(c: Context, id: String) = c.getSystemService(NotificationManager::class.java).cancel(id.hashCode())

    const val ACTION_OPEN = "app.caral.OPEN_SHARE"
    const val ACTION_FOLDER = "app.caral.OPEN_SHARE_FOLDER"
    const val ACTION_SAVE = "app.caral.SAVE_SHARE"
    const val EXTRA_ID = "share"
}

/** 通知上的「复制」。 */
class ShareCopyReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val id = intent.getStringExtra(ShareBridge.EXTRA_ID) ?: return
        val app = CaralApp.instance
        val pending = goAsync()
        Thread {
            val item = runCatching { app.engine.shareInfo().items.firstOrNull { it.id == id } }.getOrNull()
            val text = if (item == null) "" else app.engine.shareText(id)
            Handler(Looper.getMainLooper()).post {
                val ok = item != null && ShareBridge.write(app, item, text)
                Toast.makeText(app, L(if (ok) "share.copied" else "share.file_missing"), Toast.LENGTH_SHORT).show()
                ShareBridge.cancelNotification(app, id)
                pending.finish()
            }
        }.start()
    }
}
