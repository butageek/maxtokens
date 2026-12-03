# MaxTokens

> See your limits before you hit them.

MaxTokens is a cross-platform system-tray app (Rust) that shows how much of each AI coding-plan quota is left and when it resets — the 5-hour, weekly and monthly windows, the shared allowance pools, and the pace you are burning through them — in one glance from its tray flyout or tooltip. The interface is Fluent 2: shadcn/ui-style components over Microsoft's design tokens, with Fluent icons.

Windows first; macOS and Linux are planned. Providers at launch: z.ai GLM Coding Plan (international site, `api.z.ai`) and OpenCode Go, with more adapters to follow.

## Status

Installable on Windows via the one-liner below once a release is tagged (`vX.Y.Z` → `maxtokens-<version>-win64.zip`), and the tray app checks for newer releases itself. `cargo test` covers the parsers, the scheduler, the key storage, the tray text and the flyout's rules and placement; CI builds and lints the tray app on Windows. Notifications and autostart are planned, not built.

## The flyout

MaxTokens lives in the tray. Rest the pointer on the icon and a slim flyout opens just above it — one line per quota window (label, thin bar, % left, when it resets; the counters and the exact reset time rest in a tooltip), a provider per block with its status dot, plan and how fresh the reading is, a failed fetch as an inline message bar — and closes by itself once you move away; a left-click pins it until you dismiss it (Esc, a click outside, or the icon again). It never takes a taskbar slot, and a hover-open never steals focus from what you were doing: clicking inside the flyout focuses it. The bar along the top carries the wordmark, one status dot per provider, refresh, and the gear that opens the settings window; when a newer release exists a prompt at the foot offers **Install update**. The tray menu stays minimal (Open, Settings, updates, Releases page, Quit) and the tooltip carries the same numbers. Before any key is set the flyout opens once on launch with a one-click **Add API key**.

## Settings window

The gear — or **Settings** in the tray menu — opens a small window of its own: the flyout is too narrow for a form, and it closes the moment it loses focus. **Providers** has a block per plan: where to get a key, paste it (with show / hide), **Test** (one request, nothing saved), **Save**, **Remove**; a provider whose environment variable is set says so, since the variable wins. **About** has the version, **Check for updates**, **Install update** and the releases page. It is an ordinary window — resizable, scrollbars when it needs them, remembering where you put it — and it opens on the API keys. Dark or light follows Windows, flyout and window alike.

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
- Vite + React + TypeScript + Tailwind v4 UI, built from shadcn/ui's components (copied in, on Radix primitives) styled with a Fluent 2 token set and Microsoft's Fluent icons — `ui/src/components/ui` is the library, `ui/src/index.css` the tokens; one bundle serves the flyout (`/`) and the settings page (`/?view=settings`). It talks to Rust through typed commands (`ui/src/ipc.ts`): `get_usage` on load, then `maxtokens:usage` / `maxtokens:update` events.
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
