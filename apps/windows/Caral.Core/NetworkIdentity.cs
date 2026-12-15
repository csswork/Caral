using System.Net.NetworkInformation;
using System.Net.Sockets;

namespace Caral.Core;

/// <summary>
/// 识别这台电脑当前连的是哪个网络，供智能选路分别记住各网络里最快的节点。
/// 不读取 Wi-Fi 名称，用网关、DNS 等区分。
/// </summary>
public static class NetworkIdentity
{
    /// <summary>没有网络时为空。</summary>
    public static string Current()
    {
        try
        {
            // 有默认网关的网卡；虚拟网卡通常没有。同时连着有线和无线时取接口序号最小的，结果稳定
            var best = NetworkInterface.GetAllNetworkInterfaces()
                .Where(n => n.OperationalStatus == OperationalStatus.Up
                    && n.NetworkInterfaceType is not (NetworkInterfaceType.Loopback or NetworkInterfaceType.Tunnel))
                .Select(n => (Nic: n, Ip: n.GetIPProperties()))
                .Select(x => (x.Nic, x.Ip, Gateways: V4(x.Ip.GatewayAddresses.Select(g => g.Address))))
                .Where(x => x.Gateways.Length > 0)
                .OrderBy(x => x.Nic.Id, StringComparer.Ordinal)
                .FirstOrDefault();
            if (best.Nic is null) return "";
            var kind = best.Nic.NetworkInterfaceType == NetworkInterfaceType.Wireless80211 ? "wifi" : "lan";
            return string.Join('|', [kind, .. best.Gateways, .. V4(best.Ip.DnsAddresses), best.Ip.DnsSuffix]);
        }
        catch (Exception e) when (e is NetworkInformationException or PlatformNotSupportedException)
        {
            return "";
        }
    }

    private static string[] V4(IEnumerable<System.Net.IPAddress> list) => list
        .Where(a => a.AddressFamily == AddressFamily.InterNetwork && !a.Equals(System.Net.IPAddress.Any))
        .Select(a => a.ToString())
        .ToArray();
}
