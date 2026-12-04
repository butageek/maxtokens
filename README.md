# MaxTokens

> See your limits before you hit them.

MaxTokens is a cross-platform system-tray app (Rust) that shows how much of each AI coding-plan quota is left (or used) and when it resets — the 5-hour, weekly, and monthly windows and shared allowance pools — in one glance from its tray flyout or tooltip. It supports **System**, **Light**, and **Dark** themes, **Detailed** and **Compact** flyout layouts, and a **Left / Used** percentage toggle.

Windows first; macOS and Linux are planned. Providers at launch: z.ai GLM Coding Plan (international site, `api.z.ai`) and OpenCode Go, with more adapters to follow.

## Status

Installable on Windows via the one-liner below once a release is tagged (`vX.Y.Z` → `maxtokens-<version>-win64.zip`), and the tray app checks for newer releases itself. `cargo test` covers the parsers, the scheduler, the key storage, the tray text and the flyout's rules and placement; CI builds and lints the tray app on Windows. Notifications and autostart are planned, not built.

## The flyout

MaxTokens lives in the tray. Hover over the tray icon and a borderless flyout opens just above it without stealing focus, closing automatically when you move away; left-click to pin it until you dismiss it (Esc, clicking outside, clicking the icon again, or right-clicking the icon). It never takes a taskbar slot, and clicking inside focuses it.

- **Header controls:** Refresh, a **Left / Used** quota percentage toggle, a Settings button, and a **Detailed | Compact** layout switcher.
- **Detailed view (default):** Hairline-separated provider sections showing the provider icon, plan, freshness, inline error message bars when a fetch fails, and full quota rows (label, reset countdown, rounded-pill progress bar, percentage, inline call counters when available, and a tooltip with both used/left percentages and exact reset time).
- **Compact view:** One summary row per provider with the tightest window's reset countdown, mini bar, and percentage. Clicking a provider drills into a focused detail view with a back button and freshness subtitle.
- **First run & updates:** When no key is configured, the flyout opens once on launch with **Add API key**. When a newer release is available, a docked prompt at the bottom offers **Install update**. The tray right-click menu stays minimal (Open, Settings, Check for updates, Install update when available, Releases page, Quit), and the tray tooltip carries the latest usage summary.

## Settings window

The gear button — or **Settings** in the tray menu — opens a resizable window with a navigation sidebar (**Providers**, **Appearance**, **About**) that remembers its size and position:

- **Providers:** Manage keys per plan (show/hide input, **Test** with one request without saving, **Save**, **Remove**). Saved keys are stored in Windows Credential Manager (service `maxtokens`), and providers configured via environment variables are marked accordingly.
- **Appearance:** Choose **System**, **Light**, or **Dark** theme with live preview swatches (applied immediately to both the flyout and the Settings window, including the native Windows title bar), and set the default **Flyout layout** (**Detailed** / **Compact**) and **Quota percentage** (**Left** / **Used**). All display preferences persist and sync live between Settings and the flyout.
- **About:** Current version, **Check for updates**, **Install update**, and a link to GitHub Releases.

## Install (Windows, no admin)

In PowerShell 7:

```powershell
irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 | iex
```

Downloads the latest release, verifies its SHA-256 against `SHA256SUMS.txt`, installs to `%LOCALAPPDATA%\MaxTokens`, adds a Start Menu shortcut and starts MaxTokens — its tray icon appears and the flyout opens with **Add API key** (the first run only). Nothing is written outside your profile.

**Upgrade: the same command.** It replaces the exe in place, closing the running MaxTokens first. The tray menu also offers **Install update vX.Y.Z** when a newer release exists; that runs the same installer.

**Uninstall:**

```powershell
irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/uninstall.ps1 | iex
```

Installed with `-InstallDir`? Pass the same `-InstallDir` to the uninstaller; it only acts on a folder that holds `maxtokens.exe`.

Windows PowerShell 5.1 cannot `iex` a script with a parameter block. There, save the script and run it as a file (the same form works for `uninstall.ps1`):

```powershell
powershell -c "irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 -OutFile $env:TEMP\maxtokens-install.ps1; powershell -ExecutionPolicy Bypass -File $env:TEMP\maxtokens-install.ps1"
```

Options — `-Version X.Y.Z`, `-DownloadUrl <https url>`, `-InstallDir <dir>`, `-AddToPath`, `-Force`, `-NoLaunch`, `-SkipChecksum` — are documented at the top of [`tools/install.ps1`](tools/install.ps1).

Then add your API keys — in the app: open the flyout (hover or left-click the tray icon), click the gear and paste a key under **Providers** (**Test** checks it with one request, **Save** keeps it). Saved keys live in Windows Credential Manager (service `maxtokens`), never in a file. Environment variables still work and take precedence when set: `setx ZAI_API_KEY <key>` and/or `setx OPENCODE_GO_API_KEY <key>`, then start MaxTokens from a new terminal.

## Design notes

- Rust core with one provider adapter per service, each parser tested from saved JSON fixtures — the part that rots when providers change their APIs is the part that is cheapest to test.
- Tauri 2 shell: tray + a flyout anchored to the icon (hover to peek, click to pin; `src-tauri/src/flyout.rs` holds the rules and the placement maths, unit-tested), and a settings window created on first use (see [AGENTS.md](AGENTS.md)); notifications and autostart are planned, not built. Updates: a `releases/latest` check and the official installer as the upgrader, from the tray menu, the flyout's prompt or Settings → About.
- Vite + React + TypeScript + Tailwind v4 UI built from shadcn/ui copy-in components on Radix primitives, Microsoft Fluent headless SVG icons, and flat paper Light / matte Dark design tokens (`ui/src/index.css`). One bundle serves the flyout (`/`) and the settings window (`/?view=settings`), sharing theme and display preferences (`Detailed`/`Compact`, `Left`/`Used`) live via `localStorage`. It communicates with Rust through typed commands (`ui/src/ipc.ts`) and `maxtokens:usage`, `maxtokens:update`, and `maxtokens:panel-visible` events.
- A CLI (`maxtokens-cli --json` / `--watch`) exposes the same data for terminals and automations.

## From source

See [AGENTS.md](AGENTS.md) for the playbook. The short version:

```bash
# Rust core + CLI (Linux, macOS, WSL)
cargo test --workspace --exclude maxtokens
cargo run -p usage-cli -- --json             # maxtokens-cli: Usage[] for every provider whose key variable is set

# Panel UI
cd ui && npm ci && npm test && npm run build   # outputs ui/dist
MAXTOKENS_DEMO=1 npm run dev                  # panel alone with demo data: the flyout, or /?view=settings (#empty, #env, #update, #failed in the hash)

# Tray app (Windows; on Linux only the cross-target check works)
cargo check --target x86_64-pc-windows-gnu -p maxtokens
npm ci && cd ui && npm ci && cd .. && npm run app:dev   # tray app with a live-reloading flyout
npx tauri build --no-bundle             # target/release/maxtokens.exe — what the release zip holds (not a plain
                                        # cargo build: that leaves the app in dev mode, loading localhost:5173)
```

Providers: `opencode-go`, `zai` (api.z.ai; `ZAI_API_BASE` overrides the host). Keys come from the app's settings (Windows Credential Manager) or from the `OPENCODE_GO_API_KEY` / `ZAI_API_KEY` environment variables; the CLI reads the environment only.

## License

MIT
