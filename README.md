# WindowSill

A fast, native Windows 11 desktop shell replacement written in Rust and [Rune](https://github.com/anomalyco/rune) — combining a composable floating Neutral Acrylic pill taskbar with a resizable Start menu inspired by Windows Phone / Metro live tiles.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/hero-light.png">
    <img alt="WindowSill — floating Neutral Acrylic taskbar and Metro live-tile Start menu" src="docs/images/hero-dark.png" width="100%">
  </picture>
</p>

- **No Explorer patching, no DLL injection, no admin rights.** WindowSill uses canonical Win32, DWM, UI Automation, and WinRT APIs.
- **Safe desktop recovery.** Shell replacement starts only after a detached `--restore-guard` recovery process is armed; exiting or crashing restores Windows' native taskbar and original auto-hide state automatically.

---

## Screenshots

| Light Mode | Dark Mode |
|---|---|
| ![WindowSill Light Mode](docs/images/hero-light.png) | ![WindowSill Dark Mode](docs/images/hero-dark.png) |

| Native Fluent AI Usage Flyout | Composable Taskbar Settings |
|---|---|
| ![AI Usage Flyout](docs/images/ai-usage-dark.png) | ![Taskbar Settings](docs/images/settings-dark.png) |

| Grouped Notifications (Swipe to Dismiss) | Calendar & Agenda |
|---|---|
| ![Notifications Flyout](docs/images/notifications-dark.png) | ![Calendar Flyout](docs/images/calendar-dark.png) |

---

## Features

### Floating Neutral Acrylic Taskbar
- **True Windows 11 Neutral Acrylic**: DWM blurs whatever is behind every pill and flyout, tinted like WinUI's own flyouts, with native rounded corners, your accent color and Light/Dark theme sync.
- **Explorer's own right-click menus** on Start, network, sound and the clock, including the full **Win+X** menu.
- **Composable multi-pill layout**: drag modules in **Edit taskbar** mode or rearrange & group/split pills in **Taskbar settings** across Left, Center, and Right zones, with per-monitor visibility filters.
- **Normal (54 DIP) & Compact (44 DIP) modes** across multi-monitor setups, with automatic AppBar work-area self-healing when displays are connected, disconnected, or re-enabled.
- **Canonical Windows taskbar grouping & live badges**: groups windows by `PKEY_AppUserModel_ID` (keeping separate browser profiles and PWAs separate, matching Windows 11), mirrors `ITaskbarList3::SetOverlayIcon` and WinRT notification counts, and displays live GPU-composited **DWM hover thumbnails** (including minimized windows) with media controls and Jump Lists.
- **Native or built-in system integrations**: choose between Native Windows or WindowSill flyouts for **Quick Settings**, **Systray overflow** (cloaked reveal so the native taskbar never slides out behind your pills), and **Input switcher**, plus built-in **Calendar**, **Notifications** (grouped by app with swipe-to-dismiss), **Weather**, **Now Playing**, **Phone Link**, and **AI Usage** gauges.

### Resizable Start Menu & Live Tiles
- **Edge & corner drag-resizing**: drag the top, left, right, or top corners of Start (or the outer edges of Phone Link) to resize height smoothly and snap width one Medium column at a time.
- **Metro / Windows Phone live tiles & folders**: Small (1×1), Medium (2×2), Wide (4×2), and Large (4×4) tiles with Icon Color, Accent, Transparent, and continuous Background Image styles, expandable tile folders, multi-select Edit Mode, undo (`Ctrl+Z`), and Windows Phone 8.1-style notification counts.
- **Built-in live adapters**: Weather (Open-Meteo, no API key), Photos (local Pictures folder), Spotify (SMTC playback controls + optional OAuth library save), Outlook Mail & Calendar (Microsoft Graph OAuth), To-Do summaries, and Phone Link companion card.

---

## Start search

Press `Win+S` to search apps, files, Windows Settings, and commands. Settings search accepts English and terms from the Windows display language. For example, on a Czech desktop, `nastaveni zvuku` and `sound` both find Sound settings.

Type `pwsh` to find the PowerShell app when its Windows execution alias is registered. Add arguments such as `pwsh -NoProfile` to run the command directly. You can also enter a local path or a calculation.

## Building from Source

### Prerequisites
- Windows 10/11 x64
- Rust **1.98.1** (`rustup toolchain install 1.98.1`)
- Visual Studio Build Tools (MSVC C++20 toolchain + Windows SDK)
- Git

### Clone & Build

```powershell
git clone --recursive https://github.com/jan-bures/WindowSill.git
cd WindowSill

# Build release binary and run release tests (fetches pinned Rune commit if needed)
.\Build.ps1 -FetchSources
```

Or directly with Cargo once `third_party/rune` is checked out:

```powershell
cargo +1.98.1 build --release --locked
cargo +1.98.1 test --locked
```

The built executable is at `target\release\window-sill.exe` (packaged for distribution as `WindowSill.exe` alongside the MSVC runtime DLLs).

---

## Running & Recovery

| Command | Behavior |
|---|---|
| `WindowSill.exe` | Default mode: replaces Windows taskbar & Start (hides Explorer bars, reserves AppBar work area, arms `--restore-guard`). |
| `WindowSill.exe --no-replace` | Side-by-side mode alongside Explorer without changing saved preferences or reserving screen space. |
| `WindowSill.exe --start-only` | Standalone resizable Start menu window. |
| `WindowSill.exe --import-start` | Exports your current Windows Start pins into WindowSill's board (backs up existing `state.json` first). |
| `WindowSill.exe --restore-taskbar` | Emergency recovery if both `WindowSill.exe` and `--restore-guard` were force-killed: restores Explorer taskbars and clears auto-hide. |

### Keyboard Shortcuts (when replacement is active)
- `Win` — Toggle Start menu on the monitor under the pointer
- `Win+S` — Open Start menu with search focused
- `Win+N` — Open Notifications flyout
- `Win+1` .. `Win+9` — Switch to or launch pinned/running taskbar apps in order
- `Ctrl+E` (in Start) — Toggle tile Edit Mode (`Ctrl+Z` to undo)
- `Ctrl+Shift+Enter` or `Ctrl+Shift+click` — Request administrator privileges for a supported app or command in Start or search.

---

## Local Configuration & OAuth Setup (Agent-Friendly)

WindowSill intentionally ships with **no embedded private OAuth client IDs or secrets**. Weather, Photos, local Spotify playback controls, Phone Link, DWM previews, Jump Lists, and OS notification badges work out of the box with zero configuration.

To enable **Outlook Mail / Calendar** (Microsoft Graph) or **Spotify Library Save** (heart button), configure public OAuth 2.0 PKCE client IDs in a local, non-committed file:

**`%LOCALAPPDATA%\WindowSill\oauth.json`** (or `oauth.json` beside `WindowSill.exe` for portable installs):

```json
{
  "microsoft_client_id": "00000000-0000-0000-0000-000000000000",
  "spotify_client_id": "0123456789abcdef0123456789abcdef"
}
```

Environment variable overrides are also supported:
- `WINDOWSILL_MS_CLIENT_ID`
- `WINDOWSILL_SPOTIFY_CLIENT_ID`

All flows use **OAuth 2.0 Authorization Code + PKCE (S256)** over loopback (`127.0.0.1`) with **no client secret**. Refresh/access tokens are stored locally using Windows DPAPI (`%LOCALAPPDATA%\WindowSill\grants.bin`).

### 1. Microsoft Entra ID (Azure) Setup — Outlook Mail & Calendar

An AI agent with `az` CLI logged in (`az login`) can provision this autonomously in one script:

```powershell
# 1. Create a public-client Entra ID app registration (personal + org accounts, loopback redirect)
$appJson = az ad app create `
  --display-name "WindowSill" `
  --sign-in-audience "AzureADandPersonalMicrosoftAccount" `
  --is-fallback-public-client true `
  --public-client-redirect-uris "http://127.0.0.1/callback" `
  --required-resource-accesses '[{
    "resourceAppId": "00000003-0000-0000-c000-000000000000",
    "resourceAccess": [
      { "id": "37f7f235-527c-4136-accd-4a02d197296e", "type": "Scope" },
      { "id": "7427e0e9-2fba-42fe-b0c0-848c9e6a8182", "type": "Scope" },
      { "id": "e2a3a72e-5f79-4c64-b1b1-878b674786c9", "type": "Scope" },
      { "id": "465a38f9-76ea-45b9-9f34-9e8b0d4b0b42", "type": "Scope" }
    ]
  }]' | ConvertFrom-Json

$msClientId = $appJson.appId
Write-Output "Created Microsoft Client ID: $msClientId"

# 2. Write (or merge) into %LOCALAPPDATA%\WindowSill\oauth.json
$dir = Join-Path $env:LOCALAPPDATA "WindowSill"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$cfgPath = Join-Path $dir "oauth.json"
$cfg = if (Test-Path $cfgPath) { Get-Content $cfgPath -Raw | ConvertFrom-Json -AsHashtable } else { @{} }
$cfg["microsoft_client_id"] = $msClientId
$cfg | ConvertTo-Json | Set-Content -Path $cfgPath -Encoding UTF8
```

> **Note:** The four Microsoft Graph delegated scope GUIDs above are:
> - `openid` (`37f7f235-527c-4136-accd-4a02d197296e`)
> - `offline_access` (`7427e0e9-2fba-42fe-b0c0-848c9e6a8182`)
> - `Mail.ReadBasic` (`e2a3a72e-5f79-4c64-b1b1-878b674786c9`)
> - `Calendars.Read` (`465a38f9-76ea-45b9-9f34-9e8b0d4b0b42`)
>
> **Manual Portal equivalent:** Entra ID → *App registrations* → *New registration* → *Accounts in any organizational directory and personal Microsoft accounts* → Redirect URI: **Public client/native (mobile & desktop)** = `http://127.0.0.1/callback` → *API permissions* → add the 4 delegated Microsoft Graph scopes above → copy **Application (client) ID** into `oauth.json`.

### 2. Spotify Developer App Setup — Optional Library Save (Heart)

Basic Spotify live tile artwork, track info, play/pause/next/prev, and seek bar work **without** OAuth via Windows SMTC (`GlobalSystemMediaTransportControls`). To also enable the Save/Unsave heart button:

1. Go to the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) → **Create app**.
2. Set **Redirect URIs** (add both so fallback port binding works):
   - `http://127.0.0.1:43821/callback`
   - `http://127.0.0.1:43822/callback`
3. Select **Web API** under APIs used and save.
4. Copy the **Client ID** (no client secret is needed — WindowSill uses PKCE) into `%LOCALAPPDATA%\WindowSill\oauth.json`:

```powershell
$dir = Join-Path $env:LOCALAPPDATA "WindowSill"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$cfgPath = Join-Path $dir "oauth.json"
$cfg = if (Test-Path $cfgPath) { Get-Content $cfgPath -Raw | ConvertFrom-Json -AsHashtable } else { @{} }
$cfg["spotify_client_id"] = "<YOUR_SPOTIFY_CLIENT_ID>"
$cfg | ConvertTo-Json | Set-Content -Path $cfgPath -Encoding UTF8
```

Scopes requested: `user-read-currently-playing user-library-read user-library-modify`.

---

## Integrating Live Tile Data for Custom Apps

There are **three ways** to integrate live tile data and badges with WindowSill — ordered from zero-code to full custom tiles.

### Option A: Zero-Code OS Notification Badges (Any App)
WindowSill automatically reads Windows' canonical taskbar & notification badge APIs and mirrors them on both the taskbar icon and Start menu tiles (including Windows Phone 8.1-style counts on Small tiles and Metro footer counts on live tiles):
- **Win32 / Electron / Rust apps**: call `ITaskbarList3::SetOverlayIcon` (with an accessible description like `"3 unread notifications"`) or send standard Windows toast notifications.
- **Packaged / WinRT apps**: use `Windows.UI.Notifications.BadgeUpdateManager` (`BadgeNumericNotificationContent` / `BadgeGlyphNotificationContent`).

### Option B: Zero-Code Local JSON Summary Export (Task / List Apps)
Any external desktop app or background script can feed a **To-Do / List Live Tile** without modifying WindowSill by writing a small local JSON file atomically (write to `.tmp` and rename on a fixed drive, no symlinks/reparse points):

- **Schema:** `windowsill.todo-summary.v1`
- **Freshness TTL:** `generated_at` (Unix epoch seconds) must be within 15 minutes of current time; WindowSill refreshes every 60 seconds and on manual refresh.
- **Auto-discovery** (or choose any file via right-click tile → *Live tile* → *Choose summary file…*):

```json
{
  "schema": "windowsill.todo-summary.v1",
  "generated_at": 1765950000,
  "views": [
    {
      "id": "my_day",
      "label": "My Day",
      "open_count": 4,
      "overdue_count": 1,
      "upcoming": [
        {
          "title": "Ship release notes",
          "due_label": "2026-12-17",
          "overdue": false
        },
        {
          "title": "Review PR #42",
          "due_label": "2026-12-16",
          "overdue": true
        }
      ]
    }
  ]
}
```

Field validation rules (enforced in [src/adapters/todo.rs](src/adapters/todo.rs)):
- `views`: 1–32 entries, unique `id` (1–64 non-control chars), `label` (1–64 chars)
- `overdue_count <= open_count`, `upcoming.len() <= open_count` (max 32 items)
- `due_label`: optional `YYYY-MM-DD` (formatted as `Today` / `Tomorrow` / `Yesterday` / `Dec 17`) or short display string (up to 32 chars)
- Max file size: 256 KiB

### Option C: Adding a Custom Native Live Tile Adapter in Rust
To build a brand-new live tile type directly in WindowSill (great for coding agents adding a custom integration):

1. **Register the binding** in [src/board.rs](src/board.rs): add a variant to `AdapterBinding` (e.g., `MyApp(String)`), plus its serialization/parsing and `parts()` mapping.
2. **Add the payload & capability matching** in [src/adapters/mod.rs](src/adapters/mod.rs):
   - Add a `LivePayload::MyApp(...)` variant.
   - Update `supports(entry, provider)` to match the target app's canonical `PKEY_AppUserModel_ID` or resolved executable name.
   - Spawn your polling worker in `Live::subscribe()` returning `Update::Replace(TileSnapshot)`.
3. **Implement the adapter** in `src/adapters/my_app.rs`: fetch local or HTTPS data (using `adapters::http::HttpClient` for strict TLS/host allowlisting), set `TileSnapshot::expires_at`, and optionally publish attention counts to `Attention` ([src/attention.rs](src/attention.rs)).
4. **Render the tile faces** in [src/ui/tiles.rs](src/ui/tiles.rs) inside `live_tile(...)`: handle `Medium`, `Wide`, and `Large` layouts (and pass `app_mark` / `live_mark(...)` into `footer(...)` so OS notification counts still appear cleanly when your adapter doesn't display them elsewhere).
5. **Add unit tests** covering payload parsing, expiry/error fallback, and layout invariants, then run `cargo +1.98.1 test --locked`.

### AI Usage Widget (Built-In)
When the **AI Usage** taskbar module is enabled, WindowSill includes a built-in native Rust usage and pacing engine (zero external wrapper dependency) that queries your installed CLIs concurrently every 5 minutes and on manual refresh:

- **Claude** (`claude -p --no-session-persistence /usage`)
- **Codex** (`codex app-server --stdio` → `account/rateLimits/read`)
- **Antigravity** (`agy -p /usage --output-format json`)
- **OpenCode Go** (HTTPS GET to `https://opencode.ai/zen/go/v1/usage`, or the server saved with your OpenCode login, using OpenCode's local credentials, redirects disabled)
- **Devin** (pinned HTTPS POST to `https://server.codeium.com/exa.seat_management_pb.SeatManagementService/GetUserStatus` using Devin's local `credentials.toml`, redirects disabled)
- **Grok Build** (`grok usage --json`)

Sanitized percentage/reset observations are cached locally in `%LOCALAPPDATA%\WindowSill\usage_observations.json` to compute pacing (the flyout flags `Fast pace` and `Exhausted`). If you also want a standalone terminal CLI & agent skill, see [agent-usage](https://github.com/jan-bures/agent-usage).

---

## Local Data & Privacy

All user preferences and caches live strictly locally under **`%LOCALAPPDATA%\WindowSill\`** (automatically migrating from `%LOCALAPPDATA%\FluentMetro\` on first launch):

- `state.json` — Start board layout, groups, folders, taskbar pills, theme, and window dimensions.
- `grants.bin` — DPAPI-encrypted OAuth grants (machine/user-scoped).
- `oauth.json` — Optional local OAuth client IDs (never committed to git).
- `usage_observations.json` — Sanitized AI usage percentage/reset observations used for pacing estimates (no credentials or raw output).
- `cache/` — Local app catalog and scaled icon cache (safe to delete while closed to rebuild).

WindowSill never sends telemetry, never writes to the Windows registry, and stores no window preview snapshots on disk.

---

## License

WindowSill is licensed under the **[PolyForm Noncommercial License 1.0.0](LICENSE)** (`PolyForm-Noncommercial-1.0.0`). You are free to download, use, fork, modify, and share it for noncommercial purposes; commercial use or selling copies/forks is not permitted without separate permission.

Required Notice: Copyright Jan Bureš (https://github.com/jan-bures/WindowSill)
