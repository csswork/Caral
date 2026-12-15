package app.caral

import android.content.Context
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.telephony.TelephonyManager
import java.net.Inet4Address
import java.net.InetAddress
import java.util.concurrent.Executors

/**
 * 识别手机当前连的是哪个网络，供智能选路分别记住各网络里最快的节点。
 * 不读取 Wi-Fi 名称（需要定位权限），用网关、DNS 等区分；移动网络用运营商代码。
 *
 * 不能用「默认网络」回调：VPN 连上后系统把 VPN 报成默认网络，之后换 Wi-Fi 不再通知。
 * 这里跟踪所有非 VPN 网络，按系统的优先顺序挑出正在用的那个。
 */
class NetworkWatcher(private val context: Context, private val onChange: (String) -> Unit) {
    private val cm = context.getSystemService(ConnectivityManager::class.java)
    private val worker = Executors.newSingleThreadExecutor()
    private val caps = HashMap<Network, NetworkCapabilities>()
    private val links = HashMap<Network, LinkProperties>()
    private var last: String? = null

    fun start() {
        // NetworkRequest 默认就排除 VPN
        val request = NetworkRequest.Builder().addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET).build()
        cm.registerNetworkCallback(request, object : ConnectivityManager.NetworkCallback() {
            override fun onCapabilitiesChanged(network: Network, c: NetworkCapabilities) {
                caps[network] = c
                report()
            }

            override fun onLinkPropertiesChanged(network: Network, l: LinkProperties) {
                links[network] = l
                report()
            }

            override fun onLost(network: Network) {
                caps.remove(network)
                links.remove(network)
                report()
            }
        })
    }

    private fun report() {
        // 系统优先用能上网的，其次有线、Wi-Fi、移动网络
        val best = caps.entries.maxByOrNull { (_, c) ->
            val kind = when {
                c.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET) -> 3
                c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) -> 2
                else -> 1
            }
            kind + if (c.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)) 10 else 0
        }
        if (best == null) {
            send("")
            return
        }
        if (best.value.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)) {
            send("cell|" + context.getSystemService(TelephonyManager::class.java).networkOperator.orEmpty())
            return
        }
        val l = links[best.key] ?: return // 特征还没到齐
        val v4 = { a: InetAddress? -> (a as? Inet4Address)?.hostAddress }
        val gateway = l.routes.filter { it.isDefaultRoute }.mapNotNull { v4(it.gateway) }
        if (gateway.isEmpty()) return // 地址还没分配好
        val kind = if (best.value.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) "wifi" else "lan"
        send((listOf(kind) + gateway + l.dnsServers.mapNotNull(v4) + listOfNotNull(l.domains)).joinToString("|"))
    }

    private fun send(id: String) {
        if (id == last) return
        last = id
        worker.execute { onChange(id) }
    }
}
