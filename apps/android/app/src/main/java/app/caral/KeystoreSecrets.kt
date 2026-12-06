package app.caral

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import uniffi.caral_ffi.CaralException
import uniffi.caral_ffi.SecretBackend
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * 订阅链接、AI 密钥、局域网同步密钥的存储（相当于 macOS 的钥匙串）。
 *
 * 用 Android Keystore 里的 AES-256 密钥做 GCM 加密，密文存在应用私有的 SharedPreferences 里。
 * 密钥不可导出，App 被卸载时随之删除；allowBackup=false，密文不会进入云备份。
 * 条目名作为附加认证数据，密文不能被挪到别的条目下使用。
 */
class KeystoreSecrets(context: Context) : SecretBackend {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private val lock = Any()

    override fun set(service: String, key: String, value: String) = guarded("保存") {
        val name = entry(service, key)
        val cipher = Cipher.getInstance(TRANSFORM).apply { init(Cipher.ENCRYPT_MODE, secretKey()) }
        cipher.updateAAD(name.toByteArray())
        val sealed = cipher.iv + cipher.doFinal(value.toByteArray())
        if (!prefs.edit().putString(name, Base64.encodeToString(sealed, Base64.NO_WRAP)).commit()) {
            error("写入失败")
        }
    }

    override fun get(service: String, key: String): String? = guarded("读取") {
        val name = entry(service, key)
        val sealed = prefs.getString(name, null)?.let { Base64.decode(it, Base64.NO_WRAP) } ?: return@guarded null
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
        cipher.updateAAD(name.toByteArray())
        String(cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES))
    }

    override fun delete(service: String, key: String) = guarded("删除") {
        if (!prefs.edit().remove(entry(service, key)).commit()) error("写入失败")
    }

    private fun secretKey(): SecretKey {
        val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).apply {
            init(
                KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build()
            )
        }.generateKey()
    }

    /** 加解密与读写在同一把锁下进行；失败统一转成引擎能识别的错误（不含明文）。 */
    private fun <T> guarded(action: String, block: () -> T): T = synchronized(lock) {
        try {
            block()
        } catch (e: Exception) {
            val detail = "${action}凭据失败：${e.javaClass.simpleName}"
            throw CaralException.Failed("secret", detail, detail)
        }
    }

    private companion object {
        const val PREFS = "caral_secrets"
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "caral.secrets.v1"
        const val TRANSFORM = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
        const val TAG_BITS = 128

        /** 服务名与键之间用单元分隔符，两者都不会包含它。 */
        fun entry(service: String, key: String) = "$service\u001F$key"
    }
}
