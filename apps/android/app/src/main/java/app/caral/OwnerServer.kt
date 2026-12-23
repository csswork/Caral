package app.caral

import android.content.Context
import android.net.ConnectivityManager
import android.net.LocalServerSocket
import android.net.LocalSocket
import android.net.LocalSocketAddress
import android.os.Build
import android.os.Process
import android.system.OsConstants
import android.util.Log
import java.io.File
import java.net.InetAddress
import java.net.InetSocketAddress
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

/**
 * 回答内核「这条连接是哪个应用发起的」（内核一侧见 scripts/mihomo-android/owner_android.go）。
 *
 * 系统只允许正在运行的 VPN 应用查询，而且要安卓 10 以上；更早的版本不启动，内核按「未知应用」处理。
 * 一问一答，每行一条：`tcp 源地址 目标地址` → 包名，查不到时为空行。
 */
object OwnerServer {
    private const val TAG = "CaralOwner"

    /** 没有桌面图标、看不到名字的系统组件，合并成一个 */
    const val SYSTEM = "android"

    /** 必须一直持有：被回收时会关闭底层描述符，accept 随之出错 */
    private var bound: LocalSocket? = null
    private var server: LocalServerSocket? = null

    /** uid → 包名。应用重装后 uid 会变，不会认错 */
    private val names = ConcurrentHashMap<Int, String>()

    @Synchronized
    fun start(ctx: Context) {
        if (Build.VERSION.SDK_INT < 29 || server != null) return
        try {
            val f = File(ctx.filesDir, "run/owner.sock").apply { parentFile?.mkdirs(); delete() }
            val s = LocalSocket().apply { bind(LocalSocketAddress(f.path, LocalSocketAddress.Namespace.FILESYSTEM)) }
            bound = s
            server = LocalServerSocket(s.fileDescriptor)
        } catch (e: Exception) {
            Log.w(TAG, "start failed", e) // 只影响按应用统计，不影响连接
            stop()
            return
        }
        val app = ctx.applicationContext
        thread(name = "owner-accept", isDaemon = true) { accept(app, server!!) }
    }

    @Synchronized
    private fun stop() {
        runCatching { server?.close() }
        runCatching { bound?.close() }
        server = null
        bound = null
    }

    private fun accept(ctx: Context, server: LocalServerSocket) {
        val cm = ctx.getSystemService(ConnectivityManager::class.java)
        while (true) {
            val s = try {
                server.accept()
            } catch (e: Exception) {
                Log.w(TAG, "accept failed", e)
                stop() // 下次连接时重新启动
                return
            }
            thread(name = "owner", isDaemon = true) {
                // 只回答自己的内核进程
                s.use { if (runCatching { s.peerCredentials.uid == Process.myUid() }.getOrDefault(false)) runCatching { serve(ctx, cm, s) } }
            }
        }
    }

    private fun serve(ctx: Context, cm: ConnectivityManager, s: LocalSocket) {
        val r = s.inputStream.bufferedReader()
        while (true) {
            val q = r.readLine() ?: return
            val a = runCatching { answer(ctx, cm, q) }.getOrDefault("")
            s.outputStream.write("$a\n".toByteArray())
        }
    }

    private fun answer(ctx: Context, cm: ConnectivityManager, q: String): String {
        if (Build.VERSION.SDK_INT < 29) return ""
        val (net, src, dst) = q.split(' ')
        val uid = cm.getConnectionOwnerUid(if (net == "udp") OsConstants.IPPROTO_UDP else OsConstants.IPPROTO_TCP, addr(src), addr(dst))
        // 连接已经关闭时系统返回 0（root）或 INVALID_UID，都是不清楚
        if (uid == Process.INVALID_UID || uid == 0) return ""
        return names.getOrPut(uid) { packageOf(ctx, uid) }
    }

    private fun packageOf(ctx: Context, uid: Int): String {
        // 应用双开、工作资料里的应用在另一个用户下，换算成本用户里的同一个应用
        val local = uid % 100_000 + Process.myUid() / 100_000 * 100_000
        val list = runCatching { ctx.packageManager.getPackagesForUid(local) }.getOrNull().orEmpty().sorted()
        // 几个包共用一个身份时，取有桌面图标的那个；都没有就固定取第一个
        return list.firstOrNull { ctx.packageManager.getLaunchIntentForPackage(it) != null } ?: list.firstOrNull() ?: SYSTEM
    }

    private fun addr(s: String): InetSocketAddress {
        val i = s.lastIndexOf(':')
        return InetSocketAddress(InetAddress.getByName(s.substring(0, i).trim('[', ']')), s.substring(i + 1).toInt())
    }
}
