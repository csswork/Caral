package app.caral

import android.content.Context
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.graphics.drawable.toBitmap
import app.caral.ui.L
import java.util.concurrent.ConcurrentHashMap

/** 包名 → 应用的名字与图标。先在后台 [load]，界面再从缓存里取。 */
object AppNames {
    private class Entry(val label: String, val icon: ImageBitmap?)

    private val cache = ConcurrentHashMap<String, Entry>()

    fun load(ctx: Context, packages: Collection<String>) {
        val pm = ctx.packageManager
        for (p in packages) {
            if (p.isEmpty() || p == OwnerServer.SYSTEM || cache.containsKey(p)) continue
            // 已卸载、或没有桌面图标看不到的，直接显示包名
            cache[p] = runCatching {
                val info = pm.getApplicationInfo(p, 0)
                Entry(pm.getApplicationLabel(info).toString().ifBlank { p }, runCatching { pm.getApplicationIcon(info).toBitmap(96, 96).asImageBitmap() }.getOrNull())
            }.getOrElse { Entry(p, null) }
        }
    }

    fun label(pkg: String): String = when (pkg) {
        "" -> L("ads.unknown")
        OwnerServer.SYSTEM -> L("ads.system")
        else -> cache[pkg]?.label ?: pkg
    }

    fun icon(pkg: String): ImageBitmap? = cache[pkg]?.icon
}
