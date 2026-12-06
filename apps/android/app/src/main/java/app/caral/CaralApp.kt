package app.caral

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import uniffi.caral_ffi.CaralEngine

/** 进程内唯一的 Rust 引擎。界面与 VPN 服务共用同一个实例。 */
class CaralApp : Application() {
    val engine: CaralEngine by lazy {
        // 数据目录用应用私有目录；资源目录用原生库目录（libmihomo.so 在这里，只有这里的文件允许执行）；
        // 订阅链接等凭据用 Android Keystore 加密保存
        CaralEngine.withSecretBackend(filesDir.absolutePath, applicationInfo.nativeLibraryDir, KeystoreSecrets(this))
    }

    override fun onCreate() {
        super.onCreate()
        instance = this
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL_VPN, "连接状态", NotificationManager.IMPORTANCE_LOW)
        )
    }

    companion object {
        const val CHANNEL_VPN = "vpn"
        lateinit var instance: CaralApp
            private set
    }
}
