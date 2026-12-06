package app.caral.ui

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONObject
import java.util.Locale

/**
 * 多语言，与 macOS 版 L10n.swift 同一套规则和语言包：
 * - 语言包：assets/i18n 下的 json（构建时从 macOS 版复制，两端共用）
 * - 安卓改写：assets/i18n-android 下的 json 覆盖少数平台相关的文案（钥匙串、菜单栏等）
 * - 缺失的键依次回退到 English、简体中文，最后显示键名；数量参数为 1 时优先 `<键>#one`
 */
object Localizer {
    const val SYSTEM = "system"
    private const val PREFS = "ui"

    data class Language(val code: String, val name: String)

    private lateinit var app: Context
    private val tables = HashMap<String, Map<String, String>>()
    var languages: List<Language> = emptyList()
        private set

    /** 当前生效的语言代码；是 Compose 状态，切换后界面自动刷新。 */
    var code by mutableStateOf("zh-Hans")
        private set
    private var table by mutableStateOf<Map<String, String>>(emptyMap())

    var preference: String = SYSTEM
        set(value) {
            field = value
            app.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString("language", value).apply()
            apply()
        }

    fun init(context: Context) {
        app = context.applicationContext
        for (dir in listOf("i18n", "i18n-android")) {
            for (file in app.assets.list(dir).orEmpty().filter { it.endsWith(".json") }) {
                val json = JSONObject(app.assets.open("$dir/$file").bufferedReader().readText())
                val map = HashMap<String, String>()
                json.keys().forEach { k -> map[k] = json.getString(k) }
                val c = file.removeSuffix(".json")
                tables[c] = (tables[c].orEmpty()) + map
            }
        }
        val order = mapOf("zh-Hans" to 0, "en" to 1)
        languages = tables.map { (c, t) -> Language(c, t["_meta.name"] ?: c) }
            .sortedWith(compareBy({ order[it.code] ?: 9 }, { it.name }))
        preference = app.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("language", SYSTEM) ?: SYSTEM
    }

    private fun resolve(): String {
        if (preference != SYSTEM && tables.containsKey(preference)) return preference
        val locales = android.content.res.Resources.getSystem().configuration.locales
        for (i in 0 until locales.size()) {
            val l: Locale = locales[i]
            if (l.language == "zh" && tables.containsKey("zh-Hans")) return "zh-Hans"
            tables.keys.firstOrNull { it == l.toLanguageTag() || it.startsWith(l.language) }?.let { return it }
        }
        return "en"
    }

    private fun apply() {
        code = resolve()
        table = tables[code].orEmpty()
    }

    fun text(key: String, args: List<String>): String {
        val t = table
        val k = if (args.firstOrNull() == "1" && t.containsKey("$key#one")) "$key#one" else key
        var s = t[k] ?: tables["en"]?.get(k) ?: tables["zh-Hans"]?.get(k) ?: key
        args.forEachIndexed { i, a -> s = s.replace("{$i}", a) }
        return s
    }

    fun has(key: String) = table.containsKey(key) || tables["en"]?.containsKey(key) == true || tables["zh-Hans"]?.containsKey(key) == true
}

/** 取当前语言的文案：`L("nav.home")`、`L("subs.nodes", 161)`。 */
fun L(key: String, vararg args: Any?): String = Localizer.text(key, args.map { "$it" })
