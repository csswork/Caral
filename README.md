<p align="center">
  <img src="apps/macos/Assets/AppIcon.png" width="128" alt="Caral icon">
</p>

<h1 align="center">Caral</h1>

<p align="center">
  A light, secure, native proxy client for Clash / Clash Meta subscriptions.<br>
  macOS · Windows · Android — Rust core, native UI, official mihomo inside.
</p>

<p align="center">
  <b>English</b> · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://github.com/csswork/Caral/releases/latest">Download</a> ·
  <a href="#smart-routing">Smart routing</a> ·
  <a href="#features">Features</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="docs/windows-port.md">Windows notes</a> ·
  <a href="docs/android-port.md">Android notes</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/home-dark.webp">
    <img src="docs/screenshots/en/home-light.webp" width="860" alt="Caral Connect page with the current node, proxy mode, traffic chart, site test and exit IP">
  </picture>
</p>

Paste a subscription link and you are connected. Ports, the core and rule syntax have sensible defaults. When you want more control, you can choose a line for each app, stay within one country, test a rule or inspect any connection.

> The name comes from the caracal, a small, quick wild cat. Nodes, IPs, devices and usage in the screenshots are sample data.

## Highlights

- **[Smart routing](#smart-routing)**: moves to a better node when yours slows down or fails, within one country if you like, and records every switch.
- **Routing by app**: choose “Netflix through Singapore” or “AI services through Japan” without writing rules.
- **Just pick a country**: Caral uses its fastest node, and moves to the next one in the same country if that node fails.
- **Several subscriptions at once**: their nodes are combined, while rules and groups come from your main subscription.
- **Native on every platform**: SwiftUI on macOS, WinUI 3 on Windows and Jetpack Compose on Android. No web views.
- **Official mihomo core**: pinned to one version and verified by SHA-256 at build time.
- **No accounts, telemetry or servers**: subscription links and API keys stay on your device and out of the logs. Devices sync directly over your local network, encrypted.

## Smart routing

**When a node slows down or fails, Caral moves to a better one for you.**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/smart-dark.webp">
    <img src="docs/screenshots/en/smart-light.webp" width="860" alt="Caral Smart routing page with auto-select, network memory, failover and parallel nodes">
  </picture>
</p>

| What happens | What Caral does |
|---|---|
| A node suddenly stops working | Tests to confirm, then moves to the fastest backup. Never cuts off downloads that are still transferring |
| Downloads keep getting slower | Compares real downloads and switches only if another node is truly faster |
| Another node stays faster | Switches after it is clearly faster several rounds in a row, so it doesn't jump back and forth |
| Your own connection drops | Recognizes that the problem is local and stays put |
| You move from home to work | Goes straight to the node that was fastest on that network, without reading Wi-Fi names |
| You download large files from chosen sites | Uses 2–3 nodes at once, which helps multi-connection downloads |

- **Stay in one country**: Caral switches only within the country or region you choose, which limits the trouble caused by exit IP changes.
- **Real speed, not just latency**: Find fastest compares actual downloads and uses up to 40 MB each time.
- **Every switch is recorded**: a 24-hour timeline shows the nodes used, and the history gives the reason for each switch.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/smart-history-dark.webp">
    <img src="docs/screenshots/en/smart-history-light.webp" width="860" alt="Lower half of the Smart routing page with the 24-hour timeline, measured download speeds and switch history">
  </picture>
</p>

Smart routing is off by default. Turn it on under **Routes → Smart routing**, where each part has its own switch. It is available on macOS, Windows and Android.

📖 **[Read the smart routing guide](docs/guide/smart-routing.md)** to see when it switches, how much data it uses and how to pin a node.

## Features

### Connect

- Connect in one click. Caral remembers your last node and mode.
- Three proxy modes: **Smart** (follows the rules, domestic sites go direct), **Global** and **Direct**.
- Three ways to capture traffic:
  - **System proxy**: works for browsers and most apps, with no admin rights.
  - **TUN**: captures everything, including terminals and games. macOS needs a one-time helper install; Android uses the system VPN.
  - **Local port only**: changes no system settings; point apps at `127.0.0.1:<port>` yourself.
- **FakeIP**: appears on the home page when TUN is on, and is off by default. It answers DNS queries with temporary addresses so proxied sites open faster. You can exclude domains that don't work with it.
- The home page shows live speed, a traffic chart, active connections, your exit IP and the real time it takes to open your usual sites.

### Routing

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/routing-dark.webp">
    <img src="docs/screenshots/en/routing-light.webp" width="860" alt="Caral Routing page with the line used by each app, newly found apps and advanced options">
  </picture>
</p>

- **A line for each app**: follow the main line, use the fastest node in a country, pick one node, go direct or reject. More than 120 common apps and categories are built in, and you can create your own from domains or IP ranges.
- **Automatic node changes**: when you choose a country, Caral tests all of its nodes and uses the fastest. If that node fails, it switches to the next within seconds. This works even with Smart routing off.
- **Newly found**: lists apps you used recently but haven't set up. Set them one by one, or keep them all as they are.
- **Bulk changes and undo**: select several apps to change them together, and undo a mistake.
- **Domain exceptions**: open an app to see its recent domains and change just one. On a computer, you can also send the whole program through the same line.
- **Advanced**: test which rule and line a URL uses, paste many manual rules at once, and view the full rule table and rule sets.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/routing-app-dark.webp">
    <img src="docs/screenshots/en/routing-app-light.webp" width="860" alt="Routing settings for Telegram: line, whole program and recent domains">
  </picture>
</p>

### Routes

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/nodes-dark.webp">
    <img src="docs/screenshots/en/nodes-light.webp" width="860" alt="Caral node list with country filters, protocol and latency">
  </picture>
</p>

- Filter by country or region, search, sort by latency, and choose a list or grid.
- Test one node or all of them. On macOS you can also switch nodes from the menu bar.

### Subscriptions

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/subscriptions-dark.webp">
    <img src="docs/screenshots/en/subscriptions-light.webp" width="860" alt="Caral Subscriptions page with two subscriptions in use, data usage and expiry dates">
  </picture>
</p>

- Works with Clash / Clash Meta YAML subscriptions and node share links. Subscription addresses must use `https://`.
- Use several subscriptions together, or switch to just one at any time.
- See node count, data used and expiry date. Update on a schedule or on demand.
- Import from Clash Verge on macOS and Windows, leaving its own configuration untouched.

### Connections

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/connections-dark.webp">
    <img src="docs/screenshots/en/connections-light.webp" width="860" alt="Caral connection log with target, program, matched rule, line, traffic and time">
  </picture>
</p>

- See which program made each request, which rule it matched, which node it used and how much data it moved.
- Filter by active, closed or failed, search, close connections, or add a rule for a domain from the log.

### Hosts (macOS)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/hosts-dark.webp">
    <img src="docs/screenshots/en/hosts-light.webp" width="860" alt="Caral Hosts page with several profiles and a table editor">
  </picture>
</p>

- Keep several hosts profiles, switch them on and off, and edit them as a table or plain text.
- Caral manages only its own section and leaves existing entries alone. You can import from SwitchHosts.

### AI judgment (optional, macOS)

- Identifies the service behind a domain and suggests direct, proxy or reject. Unrecognized domains can be checked in bulk.
- Works with any OpenAI-compatible endpoint.
- Sends only the domain, port, current route and matched rule type, never IPs, nodes, groups or subscription details. You confirm every request, and results are cached on your device for 30 days.

### Share

Connects your own Mac, Windows and Android devices directly on the same network. Everything is encrypted and no server is involved.

- **Automatic pairing**: click Pair Devices on the Share page of both devices and they connect within seconds, no code needed. Pairing lasts 5 minutes and only connects devices that are also pairing, so do it on a network you trust.
- **Send and receive**: text, images and files of any size, plus whole folders on desktop. A pop-up lets you copy text, or save files and open their folder; files also go to Downloads, and everything stays in History.
- **Clipboard sync**: copy on one device, paste on another. Works for text, images and files up to 100 MB. It is off by default and must be on for every device. Items marked confidential by password managers are never synced.
- **Settings sync**: keeps subscriptions, manual rules, node choices, proxy mode and AI settings the same. The AI API key syncs only if both devices turn it on. Per-app settings from the Routing page do not sync yet.

Each feature has its own switch. Android does not let apps read the clipboard in the background, so open Caral once after copying on the phone, or use Share → Caral from any app.

### macOS integration

<table>
  <tr>
    <td width="42%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/menubar-dark.webp"><img src="docs/screenshots/en/menubar-light.webp" alt="Caral menu bar panel with the connection switch, proxy mode and quick nodes"></picture></td>
    <td valign="top">
      <ul>
        <li>Connect, change mode or node, and copy the terminal proxy command from the menu bar.</li>
        <li>Restore the system proxy when another app changes it, and exclude chosen domains and IP ranges.</li>
        <li>Let phones and TVs go online through your Mac.</li>
        <li>Launch at login, connect on launch, and reopen the window where you left it.</li>
        <li>Light, dark or system appearance, with adjustable interface size.</li>
      </ul>
    </td>
  </tr>
</table>

<details>
<summary><b>See the Settings page</b></summary>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/settings-dark.webp">
    <img src="docs/screenshots/en/settings-light.webp" width="860" alt="Caral Settings page with appearance, language, interface size and traffic capture">
  </picture>
</p>

</details>

## Android

<table>
  <tr>
    <td align="center" valign="top" width="25%"><b>Connect</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-home-dark.webp"><img src="docs/screenshots/en/android-home-light.webp" alt="Connect page on Android"></picture></td>
    <td align="center" valign="top" width="25%"><b>Smart routing</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-smart-dark.webp"><img src="docs/screenshots/en/android-smart-light.webp" alt="Smart routing page on Android"></picture></td>
    <td align="center" valign="top" width="25%"><b>Timeline and history</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-smart-history-dark.webp"><img src="docs/screenshots/en/android-smart-history-light.webp" alt="Smart routing timeline and switch history on Android"></picture></td>
    <td align="center" valign="top" width="25%"><b>Routing</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-routing-dark.webp"><img src="docs/screenshots/en/android-routing-light.webp" alt="Routing page on Android"></picture></td>
  </tr>
  <tr>
    <td align="center" valign="top" width="25%"><b>Routes</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-nodes-dark.webp"><img src="docs/screenshots/en/android-nodes-light.webp" alt="Node list on Android"></picture></td>
    <td align="center" valign="top" width="25%"><b>Connections</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-connections-dark.webp"><img src="docs/screenshots/en/android-connections-light.webp" alt="Connections page on Android"></picture></td>
    <td align="center" valign="top" width="25%"><b>Subscriptions</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-subscriptions-dark.webp"><img src="docs/screenshots/en/android-subscriptions-light.webp" alt="Subscriptions page on Android"></picture></td>
    <td align="center" valign="top" width="25%"><b>Settings</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/en/android-settings-dark.webp"><img src="docs/screenshots/en/android-settings-light.webp" alt="Settings page on Android"></picture></td>
  </tr>
</table>

## Platform support

| Platform | UI | Status | Notes |
|---|---|---|---|
| macOS 14+ (Apple Silicon) | SwiftUI | ✅ Full feature set | Main window and menu bar, with every feature |
| Windows 10 2004+ (x64 / ARM64) | WinUI 3 | 🟡 Preview | No installer; no TUN, FakeIP, Hosts or AI judgment yet |
| Android 8.0+ (arm64) | Jetpack Compose | 🟡 Preview | Captures traffic through the system VPN; no Hosts or AI judgment yet, and no routing by program |

Smart routing and Routing work on all three platforms. For detailed progress, see the [Windows notes](docs/windows-port.md) and [Android notes](docs/android-port.md) (in Chinese).

## Install

Download the file for your platform from [Releases](https://github.com/csswork/Caral/releases/latest). Use `SHA256SUMS` to check that the download is intact.

| Platform | File | How to install |
|---|---|---|
| macOS | `Caral-mac-arm64.zip` | Unzip and drag `Caral.app` to Applications |
| Windows | `Caral-win-x64.zip` or `Caral-win-arm64.zip` | Unzip anywhere and run `Caral.exe` |
| Android | `Caral-android-arm64.apk` | Install the APK and allow the VPN permission when you first connect |

**First launch on macOS**: Caral is not notarized yet, so macOS may block it. Choose to open it anyway in System Settings → Privacy & Security, or run:

```bash
xattr -dr com.apple.quarantine /Applications/Caral.app
```

**Windows**: the package is self-contained. Unzip it and run `Caral.exe`; nothing else needs to be installed.

## Security & privacy

- Subscription links and API keys are kept in a file only you can read on macOS, in Credential Manager on Windows, and encrypted with Keystore on Android. They are never written to logs.
- Subscriptions must use `https://`, downloads are size-limited, and content is validated before the runtime config is generated.
- The macOS TUN helper runs the core as root and forwards only an allow-listed set of requests from the current user. You can remove it in Settings at any time.
- Connection history, unrecognized domains and the AI cache stay on your device.
- Exit IP, site tests and speed tests contact third-party sites, such as ipinfo.io and Cloudflare.

## Documentation

| Document | What it covers |
|---|---|
| [Smart routing guide](docs/guide/smart-routing.md) | Turning it on, when it switches, data use and pinning a node |
| [Smart routing design](docs/smart-routing.md) (Chinese) | Implementation, thresholds and test results |
| [Windows notes](docs/windows-port.md) (Chinese) | Architecture, toolchain and progress |
| [Android notes](docs/android-port.md) (Chinese) | Architecture, core build and progress |

## Build from source

Requirements: Rust (stable), Xcode for macOS, .NET 10 for Windows, Android SDK / NDK for Android.

```bash
scripts/fetch-mihomo.sh          # download the pinned core into vendor/ (first time)
cargo test                       # unit tests + subscription compatibility tests
cargo test -p caral-core --test e2e -- --ignored --nocapture   # end-to-end tests with a real core
scripts/build-macos.sh --run     # build and open build/Caral.app
```

`build-macos.sh` signs with a self-signed certificate named “Caral Local Signing” from your keychain if present (or set `CARAL_SIGN_IDENTITY`). Secrets are kept in private files in the data directory rather than the Keychain, since the Keychain asks again after every rebuild for apps without a Team ID.

Use a separate data folder while debugging so your daily setup stays untouched:

```bash
open -n --env CARAL_DATA_DIR=/tmp/caral-dev build/Caral.app
```

### Windows

The Rust core, C# bindings and logic layer cross-compile and test on a Mac; the WinUI UI compiles on Windows (a VM works):

```bash
scripts/build-windows.sh                                               # Mac: caral_ffi.dll (x64/ARM64), C# bindings, core, unit tests
powershell -ExecutionPolicy Bypass -File scripts\build-windows.ps1 -Run # Windows: build and launch
```

Pushing to GitHub runs `.github/workflows/windows.yml`, which builds x64 and ARM64 on Windows runners and uploads a runnable `Caral.exe`. Toolchain setup is in [docs/windows-port.md](docs/windows-port.md) §6.

### Android

```bash
scripts/build-android.sh         # builds the cmfa-flavored mihomo, Rust core, Kotlin bindings and the APK
```

### Updating the screenshots

Scripts generate the screenshots from sample data and never read your subscriptions:

```bash
scripts/build-macos.sh && scripts/screenshots.sh                         # macOS
scripts/build-android.sh && scripts/screenshots-android.sh emulator-5554 # Android; start an emulator first
```

Images go to `tmp/screenshots/` first, in Chinese and English, light and dark. Once they look right, convert them to WebP in `docs/screenshots/`:

```bash
scripts/screenshots-publish.sh   # needs cwebp: brew install webp
```

## Project layout

| Path | Contents |
|---|---|
| `crates/caral-profile` | Subscription download and parsing (Clash YAML / node links), reference validation, safe runtime config generation |
| `crates/caral-core` | Subscription storage (links in the OS credential store), mihomo process and controller, system proxy, rules, LAN sync, AI; the `Engine` facade |
| `crates/caral-ffi` | UniFFI exports for the native UIs (errors returned as “code + arguments” for easy localization) |
| `crates/caral-helper` | Privileged TUN helper: runs the core as root and forwards only allow-listed control requests |
| `apps/macos` | SwiftUI main window + menu bar; language packs in `Sources/Caral/i18n/*.json` |
| `apps/windows` | WinUI 3 UI (`Caral`) + a WinUI-free logic layer (`Caral.Core`, testable on a Mac) |
| `apps/android` | Jetpack Compose UI, `VpnService`, Keystore-backed secrets |
| `scripts/` | `fetch-mihomo.sh` / `fetch-geo.sh` (pinned versions + SHA-256), platform build scripts, icon generators |

## Localization

Each language is a flat JSON file (`key → text`, `{0}` for arguments, `<key>#one` for the singular form).
To add a language, copy `apps/macos/Sources/Caral/i18n/en.json` to `<language-code>.json` and translate it. Ship it in the source folder, or drop it into `~/Library/Application Support/Caral/i18n/` to use it immediately.

Pull requests with new translations are welcome.

## Acknowledgements

- [mihomo](https://github.com/MetaCubeX/mihomo) — the proxy core
- [meta-rules-dat](https://github.com/MetaCubeX/meta-rules-dat) — GeoSite / GeoIP data
- [UniFFI](https://github.com/mozilla/uniffi-rs) — Rust ↔ Swift / Kotlin / C# bindings
- [Twemoji Mozilla](https://github.com/mozilla/twemoji-colr) — flag emoji on Windows

## License

Caral's own code is released under the [MIT License](LICENSE).

Third-party components keep their own licenses. Release packages include the [mihomo](https://github.com/MetaCubeX/mihomo/tree/v1.19.34) core, which runs as a separate program, and data from [meta-rules-dat](https://github.com/MetaCubeX/meta-rules-dat); both are GPL-3.0, with source available at those links.
