# AgyToolkit · Local-First Companion for Antigravity

<p align="center">
  <a href="./README.md">简体中文</a> | <strong>English</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6?logo=windows" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/Built%20with-Tauri%202%20%2B%20Rust%20%2B%20React-24C8DB?logo=tauri" alt="Tauri 2 + Rust + React" />
  <a href="https://github.com/echo6369/agy-toolkit/releases"><img src="https://img.shields.io/github/v/release/echo6369/agy-toolkit?include_prereleases&label=Release" alt="Latest Release" /></a>
  <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-green" alt="MIT License" /></a>
</p>

> A local-first Windows desktop companion for **Antigravity (AGY)**, built with Tauri 2 + Rust + React. Connects strictly to the local CDP debug port (`127.0.0.1`) to deliver full Chinese UI localization, incremental English thinking translation, a live bottom-bar metrics capsule, composer quick phrases, file context menu ("Open With" / File Explorer), read-only local usage analytics, Windows DPAPI multi-account switching, no-TUN local proxy launching, bilingual UI (`中文` / `English`), an optional anti-stall Watchdog, and an optional **Codex Collaboration** companion panel.

## Security & Privacy Boundaries

- **Never Patches Official Binaries**: All UI enhancements are injected dynamically through the local `127.0.0.1` CDP debug port. Disabling any toggle restores the original state losslessly without modifying `Antigravity.exe`.
- **No API Proxy / No Cloud Quota Probing**: Never uses your Google OAuth token to query cloud quotas or run warmup polls. Always launches the unmodified official Antigravity client.
- **Local DPAPI Credential Vault**: Multi-account credential snapshots are encrypted locally via Windows native `CredReadW` / `CredWriteW` and `DPAPI`. Only the current Windows user can decrypt them; nothing is ever uploaded.
- **Transparent Network Access**: Outbound requests occur only when **"Auto-Translate Thinking Process to Chinese"** is enabled (sending only the active thinking paragraph to a public translation endpoint without any credentials). Turning off that toggle guarantees zero outbound traffic.

## Key Features

### 1. Local Enhancement Injection (CDP Engine)
- **Bottom Bar Live Metrics Capsule (On by default)**: Displays real-time generation speed (TPS), session cache hit rate, and context window usage right next to the model selector.
- **Full Chinese UI Localization (Off by default)**: Built-in 4,500+ Antigravity UI dictionary covering settings, sidebar, menus, and dialogs. Toggle off to restore English losslessly.
- **Auto-Translate Thinking Process to Chinese (Off by default)**: Incrementally translates English thinking paragraphs without flicker, protects inline code identifiers, and lets you toggle the original text with one click.
- **Composer Quick Phrases (Off by default)**: Injects a customizable quick-phrase menu into the AGY composer toolbar with custom entries and ordering.
- **File Context Menu (Off by default)**: Right-click file pills, artifact cards, diffs, and paths to reveal in File Explorer, open with auto-detected IDEs/terminals (plus custom executables & argument templates), copy contents, or Save As.
- **Minimize to System Tray on Close (Off by default)**: Opt-in tray persistence to keep background CDP sync, translation bridge, and file actions running quietly, with quick tray actions to toggle Watchdog or exit completely.
- **Auto-Recovery Watchdog (Off by default)**: Opt-in guardian capsule with multi-session monitoring, command-run detection (no false positives while tools run), cancellable recovery countdown, and a per-task retry circuit breaker.
- **No-TUN Local Proxy Launcher (Off by default)**: Auto-follows your Windows system proxy or uses a custom local proxy URL (with common port presets and local TCP reachability testing). When AgyToolkit restarts or switches accounts, it injects standard proxy environment variables and Chromium flags (optionally `--disable-quic`) into the entire Antigravity + Language Server process tree while bypassing `127.0.0.1` loopback—no system-wide TUN adapter required.

### 2. Local Usage Statistics
- Reads `~/.gemini/antigravity/conversations/*.db` strictly in read-only mode (`SQLITE_OPEN_READ_ONLY`), with optional silent auto-refresh.
- Visualizes estimated cost, total requests, input/output/cache tokens, cache hit rate, 24-hour distribution chart, plus per-request TPS and TTFT.
- Supports time-range filtering (Today / 7d / 30d / All), model filtering, and customizable local reference pricing.

### 3. Local Multi-Account Manager
- Saves encrypted credential snapshots using Windows `DPAPI` and automatically writes back the latest token before switching accounts.
- Supports custom labels, color tags, and local "retry after" countdown reminders with Windows tray notifications.

### 4. Codex Collaboration Panel (Optional Companion UI)
- Visual settings, history viewer, and one-click environment health check for the standalone [`agy-codex-bridge`](https://github.com/echo6369/agy-codex-bridge) AGY plugin: configure default model, custom Responses-compatible API endpoint (API key encrypted locally via Windows `DPAPI`), plan/diff/execution reasoning efforts, execution sandbox & network policy, and collaboration history.
- **Installed Separately**: AgyToolkit only bundles the management UI—it does **not** include the plugin runtime or Codex CLI. To use Codex collaboration inside AGY, install `agy-codex-bridge` (into `~/.gemini/config/plugins/agy-codex-bridge`) along with Node.js and Codex CLI.
- **Auto-Detect Navigation**: Defaults to auto-detect, showing the **Codex Collaboration** tab only when `agy-codex-bridge` or `~/.agy-codex-bridge/config.json` is detected on your machine (or override to always show / hide in Enhancements).

### 5. Status & Recovery Diagnostics
- Inspects official Antigravity install path, version, active processes, CDP port status, usage database freshness, and live background session monitor.
- One-click safe restart of the current Antigravity instance.

### 6. Bilingual Interface (`中文` / `English`)
- Built-in Chinese and English UI switch right in the sidebar, automatically defaulting to your system language and remembering your choice.

## Prerequisites

1. **OS**: Windows 10 / 11 (64-bit) with the official Antigravity client installed (and Windows WebView2 Runtime).
2. **Local CDP Port**: Launch Antigravity with `--remote-debugging-port=0`, or simply click **"Safely Restart AGY Instance"** inside AgyToolkit to relaunch the official client with local debugging enabled.

## Download & Installation

Download the latest Windows installer from [GitHub Releases](https://github.com/echo6369/agy-toolkit/releases):

- **Recommended**: `AgyToolkit_x.x.x_x64-setup.exe` (NSIS installer, smaller download)
- **Optional**: `AgyToolkit_x.x.x_x64_en-US.msi` (Windows MSI installer)

> **Windows SmartScreen Notice**: Because this is an independent open-source release without a commercial code-signing certificate, Windows SmartScreen may show a warning on first launch. Click **More info → Run anyway**, or build from source below.

## Development & Build

Requirements: [Node.js](https://nodejs.org/) 18+, [Rust](https://www.rust-lang.org/) (stable), and Windows WebView2 Runtime.

```bash
# Install frontend dependencies
npm install

# Run in development mode
npm run tauri dev

# Build Windows installers (output in src-tauri/target/release/bundle/)
npm run tauri build
```

## License

Licensed under the [MIT License](./LICENSE).

## Disclaimer

AgyToolkit is an independent open-source local utility and is not affiliated with or endorsed by Google or Antigravity. Use at your own discretion in compliance with applicable terms of service.
