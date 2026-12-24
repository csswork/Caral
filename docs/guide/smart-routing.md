# Smart routing guide

**English** · [简体中文](smart-routing.zh-CN.md) · [Back to README](../../README.md)

Smart routing lets Caral watch your nodes for you. It switches when one slows down or stops working, and records where it switched and why.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../screenshots/en/smart-dark.webp">
    <img src="../screenshots/en/smart-light.webp" width="860" alt="The Smart routing page with the master switch, auto-select, network memory, failover and parallel nodes">
  </picture>
</p>

## Get started

1. Open **Routes → Smart routing** and turn on the switch at the top. The first time, Auto-select best node, Remember each network, Failover, Keep connections open and Flag slow direct sites turn on with it.
2. Under **Range**, choose the country or region Caral may use. The default is the current region, meaning the region of the node you picked.
3. Use your computer or phone as usual. An “Auto” tag next to the current node on the home page means Caral is choosing it.

Parallel nodes has no effect until you add a site. Smart routing works only in **Smart** proxy mode and is off by default. While it is off, Caral runs no speed tests and leaves the running config unchanged.

## When it switches

| Situation | How Caral decides | Result |
|---|---|---|
| **The node is down** | After several failed connections in a short time, it tests the current node and 3 backups together | Switches to the fastest backup only if the current node fails and a backup works |
| **You are offline** | The current node and all backups fail | Stays put until your connection returns |
| **The node slowed down** | A download from one site stays below 40% of the speed it had before, or of what the node just reached | Compares real downloads and switches only if a backup is at least 50% faster. If the site itself is slow, it stays put |
| **Another node is faster** | Compares every 10 minutes while in use; the same node must be clearly faster 3 rounds in a row | Confirms with a download that it is no slower, then switches |

To avoid jumping back and forth:

- One failure never causes a switch. Caral tests the node first.
- “Clearly faster” means latency at least 30% lower and at least 50 ms lower.
- After switching to a faster node, Caral waits at least 15 minutes before doing so again, and does it at most twice an hour.
- A node that failed is not used again for 10 minutes.

## What happens to open connections

- New requests use the new node right away. Requests still waiting are retried through it.
- After a failure or slowdown, downloads that are still transferring are kept. Only idle connections are closed, so apps reconnect.
- When switching to a faster node, no connections are closed.

Your exit IP changes after a switch, so a few sites may ask you to sign in again. Staying within one country makes this less likely. For sites that are sensitive to IP changes, pin a node.

## Auto or pinned

- **Auto**: Caral chooses a node within the range.
- **Pinned**: Caral keeps the node you picked. Selecting a node in the node list pins it.

If a pinned node fails, Failover moves to a backup temporarily and returns once the original has been stable for about 5 minutes. To go back to automatic, select the Automatic row at the top of the node list.

## Find the fastest node

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../screenshots/en/smart-history-dark.webp">
    <img src="../screenshots/en/smart-history-light.webp" width="860" alt="The lower half of the Smart routing page with the 24-hour timeline, measured download speeds and switch history">
  </picture>
</p>

Low latency does not always mean fast downloads. When you select **Test now**, Caral:

1. Checks the latency of every node in range and keeps the lowest few.
2. Downloads a few MB through each of them and the current node, and measures the speed near the end of the download.
3. If one looks clearly faster, tests it and the current node once more to rule out chance differences.
4. Shows each node's latency and download speed, and leaves the choice to you.

A “≥” before a speed means the node was still speeding up when the download ended, so its limit was not reached. If your current node shows this, it is not holding you back and there is no need to switch.

One test uses up to 40 MB. The default test address is provided by Cloudflare, which sees the node's exit IP. You can use your own address instead.

## Remember each network

The same node can perform very differently at home, at work and on mobile data. Caral remembers the fastest node for each network and goes straight to it next time.

- Wi-Fi names are never read. Only a salted hash of the network's characteristics is stored, on your device.
- Up to 30 networks are kept. Entries not confirmed for 30 days are ignored, and you can clear them at any time.

## Keep connections open

If you read a page for a while and then open the next one, an AnyTLS node often has to set up its connection again. With this on, Caral keeps finished connections for a few more minutes (5 on computers, 2 on Android) and reuses them. In a test on a US node, opening something after 5 idle minutes took about 180 ms instead of about 500 ms.

- It only affects AnyTLS nodes. The node list shows each node's protocol.
- Web pages and small files benefit most. Large downloads barely change.
- After you change networks or wake the computer, old connections are cleared automatically. Downloads in progress are not interrupted.

## Flag slow direct sites

Subscriptions set some overseas sites to connect directly, but on your network that can be very slow. When Caral notices a download that keeps crawling over a direct connection, it lists the site under this switch with its speed, and you decide whether to use the proxy.

- **Nothing changes by itself**: a site moves only when you select **Use proxy**, and you can go back to direct at any time.
- **No extra data**: it only watches your normal downloads and runs no speed tests.
- **You can see the effect**: after you download again through the proxy, the direct and proxy speeds are shown side by side.
- Sites in China are never listed, because the proxy would not make them faster.

Using the proxy counts toward your plan's data and changes your IP. Check your plan before moving very large downloads such as games. Downloads in progress will stop and need to be restarted.

## Parallel nodes

Chosen sites use 2–3 nodes at once, so multi-connection downloads can use their combined bandwidth. In a test with each node limited to 1 MB/s, 3 connections reached 3 MB/s in total.

- This helps only downloads that use several connections. A single connection gets no faster.
- The total cannot exceed your own bandwidth.
- These sites see several IPs, so **don't add sites you sign in to**.

## Timeline and switch history

- **Last 24 hours**: which node was used and when. Nodes switched in after a failure or slowdown are shown in orange.
- **Switch history**: the nodes involved, the reason and the time. You can clear it.

## Data use

| Activity | Data used |
|---|---|
| Routine latency checks | Very little; none while there is no traffic |
| Comparing downloads after a suspected slowdown | A few MB each time, up to 6 times an hour |
| Confirming a faster node | A few MB each time, only before a switch |
| Finding the fastest node yourself | Up to 40 MB each time |

## How this differs from choosing a country in Routing

- **Smart routing** manages the main line, which carries everything you haven't set separately. It considers latency, real speed and failures.
- In **Routing**, choosing a country for an app makes Caral use that country's lowest-latency node and move to the next if it fails. This works without Smart routing.

You can use both together.

## Platforms

Smart routing is available on macOS, Windows and Android. Each device keeps its own settings, which are not part of LAN sync, because the fastest node often differs from one network to another.

For implementation details, see the [design document](../smart-routing.md) (in Chinese).
