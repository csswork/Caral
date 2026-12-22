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
  <a href="#features">Features</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="docs/windows-port.md">Windows notes</a> ·
  <a href="docs/android-port.md">Android notes</a>
</p>

---

> The name comes from the caracal, a small, quick wild cat.

Paste a subscription link and you are connected. Caral hides ports, cores and rule syntax behind sensible defaults, while still giving power users rule testing, custom rules, a connection log, hosts profiles and more — all in a truly native app on each platform.

## Highlights

- **Native on every platform** — SwiftUI on macOS, WinUI 3 on Windows, Jetpack Compose on Android. No Electron, no web view, small memory footprint.
- **One Rust core** — subscription parsing, config generation, core management, rules, LAN sync and AI judgment live in a shared Rust library exposed through UniFFI, so all platforms behave the same.
- **Official mihomo core** — the stable upstream build, pinned to a version and verified by SHA-256 at build time. No forks, no mystery binaries.
- **Secrets stay secret** — subscription links and API keys live in a private file only you can read on macOS (no repeated Keychain prompts after updates; older Keychain entries are moved over once), Windows Credential Manager (DPAPI) or Android Keystore, and are never written to logs. Plain `http://` subscription links are refused.
- **No admin rights by default** — Caral starts with the system proxy. TUN mode is opt-in, through a small privileged helper that only forwards an allow-listed set of requests, and only for you.
- **Understand every request** — see which rule each connection hit and which node it used, test any domain against the live core, and add a rule in one click.
- **AI-assisted routing (optional)** — ask any OpenAI-compatible model whether a domain should go direct, through the proxy or be rejected. Only the domain, port and current route are sent, you confirm every request, and answers are cached locally.
- **Serverless LAN sync** — pair devices with a one-time 6-digit code and sync subscriptions, rules and settings end-to-end encrypted over your local network. Nothing goes through a server.
- **Bilingual and extensible** — English and Simplified Chinese built in; drop a JSON language pack into the data folder to add another language without rebuilding.

## Features

### Connect

- One-tap connect / disconnect; the last node and mode are remembered.
- Three proxy modes: **Smart** (rule-based, domestic sites go direct), **Global** and **Direct** (proxy paused, app keeps running).
- Three ways to capture traffic:
  - **System proxy** — browsers and most apps just work, no admin rights.
  - **TUN** — a virtual network adapter captures everything, terminal and games included (one-time helper install on macOS; `VpnService` on Android).
  - **Local port only** — changes nothing system-wide; point apps at `127.0.0.1:<port>` yourself.
- Live dashboard: upload / download speed, traffic chart, session totals, uptime, active connections, core version and memory.
- **Exit IP** card with location, ISP, ASN, organization and time zone.
- **Site test** — measure the real time to reach your favorite sites through the current rules.
- Connect on launch, launch at login, and run quietly from the menu bar / notification area.

### Subscriptions

- Works with Clash / Clash Meta YAML subscriptions and node share links.
- Shows node count, data used / remaining and expiry date; auto-updates on a schedule or on demand.
- **One-step import from Clash Verge** — nodes and links come over, Clash Verge is left untouched.
- References in the subscription are validated and the runtime config is generated safely; oversized or malformed subscriptions are rejected with a clear error.

### Smart routing

- **Auto-select**: switches when the current node slows down or another stays clearly faster, optionally within one country or region.
- **Failover**: moves to a backup node within seconds when a node stops working, without cutting downloads in progress. Stays put when your own connection is down.
- **Find the fastest node**: compares real download speed and lets you switch in one click.
- **Parallel nodes**: chosen download sites use 2–3 nodes at once for faster multi-connection downloads.
- **Remembers each network**: keeps the fastest node for home, office and mobile data separately. Wi-Fi names are never read.
- 24-hour timeline and switch history. Every feature has its own switch, and the master switch is off by default.

### Routes

- Nodes grouped by country or region; filter to one with a click.
- Grouped node list with country flags, protocol and color-coded latency.
- List or grid layout with adjustable card size, search, sort by latency.
- Test one node or the whole group; quick node switching from the menu bar.

### Rules

- Browse all subscription rules, filter by Direct / Proxy / Reject, and search by content, type or policy.
- View and update rule sets (rule providers).
- **Rule tester** — enter a domain or URL to see the exact rule the core matches (GEOSITE and rule sets included), the route taken and connect time.
- **Custom rules** — exact domain, domain suffix, keyword, IP / CIDR or process, routed to Proxy, Direct, Reject or a specific group. They take priority over subscription rules, survive subscription updates, and can be reordered or toggled.
- **Fallback domains** — a local history of domains that matched no specific rule. Let AI triage them in bulk and add the ones you pick as custom rules.

### Connections

- Every request recorded: target, process, matched rule, node, traffic and time.
- Filter by active / closed / failed, search by domain, process, rule or node.
- Close one or all connections, copy a domain, or add a rule for it straight from the log.

### AI judgment (optional)

- Identify the service behind a domain and get a routing suggestion with a confidence score.
- Works with any OpenAI-compatible endpoint; API key stored in a private file only you can read.
- Privacy first: only the domain, port, current route and matched rule type are sent — never IPs, nodes, groups or subscription details. You confirm every request; results are cached locally for 30 days.

### Hosts (macOS)

- Keep several hosts profiles, switch them on and off, and apply them system-wide.
- Table or plain-text editing, per-line toggles, conflict detection and line-level validation.
- The original system hosts is never modified; Caral manages its own section.
- **Import from SwitchHosts**, including which profiles are on.
- Domains in enabled hosts profiles can bypass the proxy automatically so hosts take effect.

### LAN sync

- Discover other Caral devices on the same network and pair with a one-time 6-digit code.
- Sync subscriptions, custom rules and settings between Mac, Windows and Android.
- End-to-end encrypted, device identity pinned after pairing, no server involved. Syncing the AI API key is a separate opt-in.

### System integration (macOS)

- Menu bar extra with connect switch, mode, quick nodes and “copy terminal proxy command”.
- System proxy exclusions: local / LAN addresses, custom domains, IPs and CIDR ranges.
- **System proxy guard** restores the proxy if another app changes it.
- Allow LAN devices — let phones and TVs use your Mac as a proxy.
- Light, dark or follow system; interface scaling with ⌘= / ⌘− / ⌘0.

## Platform support

| Platform | UI | Status | Notes |
|---|---|---|---|
| macOS 14+ (Apple Silicon) | SwiftUI | ✅ Full feature set | Main window + menu bar, TUN via privileged helper, hosts profiles |
| Windows 10 2004+ (x64 / ARM64) | WinUI 3 | 🟡 Preview | No admin needed, portable; TUN, hosts and AI screens coming later |
| Android 8.0+ (arm64) | Jetpack Compose | 🟡 Preview | TUN via `VpnService`; AI judgment UI and hosts coming later |

See [docs/windows-port.md](docs/windows-port.md) and [docs/android-port.md](docs/android-port.md) for detailed progress.

## Install

Grab the latest build from [Releases](https://github.com/csswork/Caral/releases/latest).

- **macOS** — unzip and drag `Caral.app` to `/Applications`. The app is not notarized yet, so on first launch right-click it and choose **Open**, or run:

  ```bash
  xattr -dr com.apple.quarantine /Applications/Caral.app
  ```

- **Windows** — unzip `Caral-win-x64.zip` or `Caral-win-arm64.zip` anywhere and run `Caral.exe`. No installer and no admin rights required. Caral uses the shared Microsoft Windows App Runtime; if it is missing, Caral offers to download the official installer on first launch (once per computer).
- **Android** — install the APK and allow the VPN permission when you first connect.

## Security & privacy

- Subscription links and API keys are stored only in the OS credential store and never logged.
- Only `https://` subscription links are accepted; downloads are size-limited.
- The bundled mihomo core is pinned and verified by SHA-256.
- The macOS TUN helper runs the core as root but only forwards an allow-listed set of control requests from the current user; remove it any time in Settings.
- Fallback-domain history and AI cache stay in the local data folder (readable only by you).
- No telemetry, no accounts, no servers of our own.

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
