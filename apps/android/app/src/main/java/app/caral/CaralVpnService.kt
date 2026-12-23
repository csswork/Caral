package app.caral

import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import java.util.concurrent.Executors

/**
 * 建立虚拟网卡并把它交给 mihomo 内核。
 *
 * 防回环：本应用（以及同 UID 的内核子进程）被排除在 VPN 之外，内核的出站连接直接走物理网络。
 */
class CaralVpnService : VpnService() {
    private val engine get() = (application as CaralApp).engine

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                worker.execute { stopVpn() }
                return START_NOT_STICKY
            }
            // 显式的连接请求，或系统「始终开启的 VPN」直接拉起服务（intent 为 null 或不带动作）
            else -> {
                goForeground()
                worker.execute { startVpn() }
            }
        }
        return START_STICKY
    }

    private fun startVpn() {
        if (engine.status().connected) return
        _error.value = null
        try {
            GeoData.ensure(this)
            OwnerServer.start(this)
            // 预检在建立虚拟网卡之前完成：出错时手机网络不受影响
            val p = engine.tunParams()
            val pfd = Builder()
                .setSession("Caral")
                .addAddress(p.address, p.prefix.toInt())
                .addRoute("0.0.0.0", 0)
                .addDnsServer(p.dns)
                .setMtu(p.mtu.toInt())
                .addDisallowedApplication(packageName)
                .setBlocking(false)
                .apply { if (Build.VERSION.SDK_INT >= 29) setMetered(false) }
                .establish() ?: throw IllegalStateException("未获得 VPN 授权")
            // fd 的所有权交给 Rust：内核启动后由引擎关闭自己那份
            engine.connectTunFd(pfd.detachFd())
            Log.i(TAG, "connected via tun ${p.address}/${p.prefix}, dns ${p.dns}, mtu ${p.mtu}")
        } catch (e: Exception) {
            Log.e(TAG, "connect failed", e)
            val msg = AppModel.describe(e)
            _error.value = msg
            mainHandler.post { AppModel.onVpnResult(msg) }
            stopVpn()
        }
    }

    private fun stopVpn() {
        runCatching { engine.disconnect() }
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** 用户在系统设置里断开，或被其他 VPN 抢占。 */
    override fun onRevoke() {
        worker.execute { stopVpn() }
    }

    private fun goForeground() {
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
        )
        val stop = PendingIntent.getService(
            this, 1, Intent(this, CaralVpnService::class.java).setAction(ACTION_STOP), PendingIntent.FLAG_IMMUTABLE
        )
        val n = Notification.Builder(this, CaralApp.CHANNEL_VPN)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(app.caral.ui.L("android.notif_connected"))
            .setContentIntent(open)
            .addAction(Notification.Action.Builder(null, app.caral.ui.L("android.notif_disconnect"), stop).build())
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SYSTEM_EXEMPTED)
        } else {
            startForeground(NOTIFICATION_ID, n)
        }
    }

    companion object {
        private const val TAG = "CaralVpn"
        private const val NOTIFICATION_ID = 1
        const val ACTION_STOP = "app.caral.STOP"

        /** 连接 / 断开都在这一个线程上排队执行，引擎的方法是同步阻塞的。 */
        private val worker = Executors.newSingleThreadExecutor()
        private val mainHandler = android.os.Handler(android.os.Looper.getMainLooper())

        private val _error = MutableStateFlow<String?>(null)
        val error: StateFlow<String?> = _error

        fun start(ctx: Context) = ctx.startForegroundService(Intent(ctx, CaralVpnService::class.java))
        fun stop(ctx: Context) = ctx.startService(Intent(ctx, CaralVpnService::class.java).setAction(ACTION_STOP))
    }
}
