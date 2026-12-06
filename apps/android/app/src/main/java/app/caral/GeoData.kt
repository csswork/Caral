package app.caral

import android.content.Context
import java.io.File

/**
 * 把随 APK 附带的 geo 数据（assets/geo，来自 scripts/fetch-geo.sh）放进内核工作目录。
 *
 * 不随包的话，内核要在启动时直连 GitHub 下载，国内常常超时失败。
 * App 每次安装或更新后重新放一次（以安装时间为准），平时直接跳过。
 */
object GeoData {
    private const val ASSET_DIR = "geo"
    private const val MARK = ".geo-installed"

    fun ensure(context: Context) {
        val run = File(context.filesDir, "run").apply { mkdirs() }
        val stamp = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime.toString()
        val mark = File(run, MARK)
        if (mark.isFile && mark.readText() == stamp) return

        val names = context.assets.list(ASSET_DIR).orEmpty().filter { it != "VERSION" }
        for (name in names) {
            // 内核找 geo 文件不区分大小写：先删掉同名不同大小写的旧文件（比如下载到一半的 GeoSite.dat），
            // 否则内核可能读到坏文件
            run.listFiles()?.filter { it.name.equals(name, ignoreCase = true) }?.forEach { it.delete() }
            val tmp = File(run, ".$name.part")
            context.assets.open("$ASSET_DIR/$name").use { input -> tmp.outputStream().use { input.copyTo(it) } }
            check(tmp.renameTo(File(run, name))) { "无法写入 geo 数据 $name" }
        }
        mark.writeText(stamp)
    }
}
