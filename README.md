# MaxTokens

> See your limits before you hit them.

MaxTokens is a cross-platform system-tray app (Rust) that shows how much of each AI coding-plan quota is left and when it resets — the 5-hour, weekly and monthly windows, the shared allowance pools, and the pace you are burning through them — in one glance from its window or the tray.

Windows first; macOS and Linux are planned. Providers at launch: z.ai GLM Coding Plan (international site, `api.z.ai`) and OpenCode Go, with more adapters to follow.

## Status

Installable on Windows via the one-liner below once a release is tagged (`vX.Y.Z` → `maxtokens-<version>-win64.zip`), and the tray app checks for newer releases itself. `cargo test` covers the parsers, the scheduler, the key storage and the tray text; CI builds and lints the tray app on Windows. Notifications and autostart are planned, not built.

## The window

MaxTokens opens a small, resizable window with the native title bar: one card per provider — each quota window as a labelled bar with what is left and a reset countdown, errors inline, a marker when a reading is stale — or, before any key is set, a one-click **Add API key**. It remembers where you left it and how big you made it. Closing the window only hides it to the tray (the app keeps polling; the tray menu's **Quit** is what ends it); a left-click on the tray icon shows or hides it, and the tray tooltip and menu carry the same numbers. Dark or light follows Windows.
## Install (Windows, no admin)

In PowerShell 7:

```powershell
irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 | iex
```

Downloads the latest release, verifies its SHA-256 against `SHA256SUMS.txt`, installs to `%LOCALAPPDATA%\MaxTokens`, adds a Start Menu shortcut and starts MaxTokens — its window opens, and the tray icon is there too. Nothing is written outside your profile.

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

Then add your API keys — in the app: open MaxTokens (tray icon → **Open MaxTokens**), click the gear and paste a key under **Settings → API keys** (**Test** checks it with one request, **Save** keeps it). Saved keys live in Windows Credential Manager (service `maxtokens`), never in a file. Environment variables still work and take precedence when set: `setx ZAI_API_KEY <key>` and/or `setx OPENCODE_GO_API_KEY <key>`, then start MaxTokens from a new terminal.
## Design notes

- Rust core with one provider adapter per service, each parser tested from saved JSON fixtures — the part that rots when providers change their APIs is the part that is cheapest to test.
- Tauri 2 shell: tray + a real window that closes to the tray; notifications and autostart are planned, not built. Updates: a `releases/latest` check and the official installer as the upgrader, from the tray menu or Settings → Updates (see [AGENTS.md](AGENTS.md)).
- Vite + React + TypeScript + Tailwind UI, talking to Rust through typed commands (`ui/src/ipc.ts`): `get_usage` on load, then `maxtokens:usage` / `maxtokens:update` events.
- A CLI (`maxtokens-cli --json` / `--watch`) exposes the same data for terminals and automations.

## From source

See [AGENTS.md](AGENTS.md) for the playbook. The short version:

```bash
# Rust core + CLI (Linux, macOS, WSL)
cargo test --workspace --exclude maxtokens
cargo run -p usage-cli -- --json             # maxtokens-cli: Usage[] for every provider whose key variable is set

# Panel UI
cd ui && npm ci && npm test && npm run build   # outputs ui/dist
MAXTOKENS_DEMO=1 npm run dev                  # panel alone with demo data (#empty, #settings in the URL)

# Tray app (Windows; on Linux only the cross-target check works)
cargo check --target x86_64-pc-windows-gnu -p maxtokens
npm ci && cd ui && npm ci && cd .. && npm run app:dev   # tray app with a live-reloading window
npx tauri build --no-bundle             # target/release/maxtokens.exe — what the release zip holds (not a plain
                                        # cargo build: that leaves the app in dev mode, loading localhost:5173)
```

Providers: `opencode-go`, `zai` (api.z.ai; `ZAI_API_BASE` overrides the host). Keys come from the app's settings (Windows Credential Manager) or from the `OPENCODE_GO_API_KEY` / `ZAI_API_KEY` environment variables; the CLI reads the environment only.

## License

MIT
