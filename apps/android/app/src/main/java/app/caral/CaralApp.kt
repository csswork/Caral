package app.caral

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.Settings
import uniffi.caral_ffi.CaralEngine
import uniffi.caral_ffi.LanSyncInfo

/** 进程内唯一的 Rust 引擎。界面与 VPN 服务共用同一个实例。 */
class CaralApp : Application() {
    val engine: CaralEngine by lazy {
        // 数据目录用应用私有目录；资源目录用原生库目录（libmihomo.so 在这里，只有这里的文件允许执行）；
        // 订阅链接等凭据用 Android Keystore 加密保存
        CaralEngine.withSecretBackend(filesDir.absolutePath, applicationInfo.nativeLibraryDir, KeystoreSecrets(this))
    }

    /** 安卓默认丢弃组播包；局域网同步开着时持有这把锁，mDNS 才能发现其他设备。 */
    private val multicast by lazy {
        getSystemService(WifiManager::class.java).createMulticastLock("caral-lan").apply { setReferenceCounted(false) }
    }

    /** 本机在其他设备上显示的名字：系统设置里的设备名，没有就用型号。 */
    val deviceName: String
        get() = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() }
            ?: "${Build.MANUFACTURER} ${Build.MODEL}"

    /** 开关局域网同步，并同步持有 / 释放组播锁。 */
    fun setLanEnabled(on: Boolean): LanSyncInfo {
        if (on) multicast.acquire()
        val info = engine.lanSetEnabled(on, deviceName)
        if (!info.enabled && multicast.isHeld) multicast.release()
        return info
    }

    override fun onCreate() {
        super.onCreate()
        instance = this
        app.caral.ui.Localizer.init(this)
        AppModel.init(this)
        NetworkWatcher(this) { engine.setNetwork(it) }.start()
        // 上次开着局域网同步时，引擎启动后会自动恢复，这里补上组播锁
        Thread { if (engine.lanInfo().enabled) multicast.acquire() }.start()
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL_VPN, app.caral.ui.L("home.connected"), NotificationManager.IMPORTANCE_LOW)
        )
    }

    companion object {
        const val CHANNEL_VPN = "vpn"
        lateinit var instance: CaralApp
            private set
    }
}
