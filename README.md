# MaxTokens

> See your limits before you hit them.

MaxTokens is a **pure-Rust Windows tray app** that shows how much of each AI coding-plan quota is left (or used) and when it resets — the 5-hour, weekly, and monthly windows and shared allowance pools — in one glance from its tray flyout or tooltip. It supports **System**, **Light**, and **Dark** themes, **Detailed** and **Compact** flyout layouts, and a **Left / Used** percentage toggle.

The desktop shell is GPUI (`gpui-kit`) plus native Win32 for the tray and flyout: no Tauri, no WebView2, no Node/npm runtime. Providers at launch: z.ai GLM Coding Plan (international site, `api.z.ai`), OpenCode Go, OpenAI Codex (ChatGPT subscription), and Google Antigravity (via the official `agy` CLI). Windows first; macOS and Linux are planned, not built.

## Status

Installable on Windows via the one-liner below once a release is tagged (`vX.Y.Z` → `maxtokens-<version>-win64.zip`), and the tray app checks for newer releases itself. `cargo test` covers the provider parsers, scheduler, key storage, preferences, formatting, updater and the flyout's rules/placement on Linux/WSL; CI lints and tests the GPUI/Win32 app on Windows. Notifications and autostart are planned, not built.

## The flyout

MaxTokens lives in the tray. Hover over the tray icon and a borderless flyout opens just above it without stealing focus, closing automatically when you move away; left-click to pin it until you dismiss it (Esc, clicking outside, clicking the icon again, or right-clicking the icon). It never takes a taskbar slot, and clicking inside focuses it.

- **Header controls:** Refresh with a spinner, a **Left / Used** quota percentage toggle, a Settings button, and a **Detailed | Compact** layout switcher.
- **Detailed view (default):** Hairline-separated provider sections showing the provider mark, plan, freshness, an inline error bar when a fetch fails, and full quota rows (label, reset countdown, rounded-pill progress bar in emerald/amber/red, percentage, inline call counters when available, and an inline hover detail with both used/left percentages and exact reset time).
- **Compact view:** One summary row per provider with the tightest window's reset countdown, mini bar, and percentage. Clicking a provider drills into a focused detail view with a back button.
- **First run & updates:** When no key is configured, the flyout opens once on launch with **Add API key**. When a newer release is available, a docked footer offers **Install update**. The tray right-click menu stays minimal (Open, Settings, Check for updates, Install update when available, Releases page, Quit), and the tray tooltip carries the latest usage summary.

The flyout is **pre-warmed**: one hidden window is created at startup, sized to its rendered content (clamped to the work area), then shown over the icon with a layered alpha fade so there is no white flash. It is placed with the tray icon's monitor's work area and scale factor, including mixed-DPI setups.

## Settings window

The gear button — or **Settings** in the tray menu — opens a resizable window with a navigation sidebar (**Providers**, **Appearance**, **About**) that remembers its size and position:

- **Providers:** Manage keys per plan (masked input with show/hide, **Test** with one request without saving, **Save**, **Remove**). Saved keys are stored in Windows Credential Manager (service `maxtokens`), and providers configured via environment variables are marked accordingly (the field disappears because the variable wins). OpenAI Codex and Google Antigravity have no key field: they use local logins through their official tools (see below), offer **Recheck**, and have a **Login location** selector (**Windows** / **WSL**) that auto-detects the login folder for the chosen environment.
- **Appearance:** Choose **System**, **Light**, or **Dark** theme with live preview swatches (applied immediately to the flyout, Settings and the native Windows title bar), and set the default **Flyout layout** (**Detailed** / **Compact**) and **Quota percentage** (**Left** / **Used**). All display preferences persist in `%APPDATA%\MaxTokens\settings.json` and live-sync between Settings and the flyout.
- **About:** Current version, **Check for updates**, **Install update**, and a link to GitHub Releases.

## Install (Windows, no admin)

In PowerShell 7:

```powershell
irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 | iex
```

Downloads the latest release, verifies its SHA-256 against `SHA256SUMS.txt`, installs to `%LOCALAPPDATA%\MaxTokens`, adds a Start Menu shortcut and starts MaxTokens — its tray icon appears and the flyout opens with **Add API key** (the first run only). Nothing is written outside your profile.

**Upgrade: the same command.** It replaces the exe in place, asking the running MaxTokens to quit first (`maxtokens.exe --quit`). The tray menu also offers **Install update vX.Y.Z** when a newer release exists; that runs the same installer.

**Uninstall:**

```powershell
irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/uninstall.ps1 | iex
```

Installed with `-InstallDir`? Pass the same `-InstallDir` to the uninstaller; it only acts on a folder that holds `maxtokens.exe`. A shared custom folder is safe to use: the installer records the files it placed there (`.maxtokens-install.json`) and never overwrites or deletes an unrelated `LICENSE`/`README.md`/`update.log`, nor a PATH entry that predates the install — uninstall removes only what the install added.

Windows PowerShell 5.1 cannot `iex` a script with a parameter block. There, save the script and run it as a file (the same form works for `uninstall.ps1`):

```powershell
powershell -c "irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 -OutFile $env:TEMP\maxtokens-install.ps1; powershell -ExecutionPolicy Bypass -File $env:TEMP\maxtokens-install.ps1"
```

Options — `-Version X.Y.Z`, `-DownloadUrl <https url>`, `-InstallDir <dir>`, `-AddToPath`, `-Force`, `-NoLaunch`, `-SkipChecksum` — are documented at the top of [`tools/install.ps1`](tools/install.ps1).

Then add your API keys — in the app: open the flyout (hover or left-click the tray icon), click the gear and paste a key under **Providers** (**Test** checks it with one request, **Save** keeps it). Saved keys live in Windows Credential Manager (service `maxtokens`), never in a file. Environment variables still work and take precedence when set: `setx ZAI_API_KEY <key>` and/or `setx OPENCODE_GO_API_KEY <key>`, then start MaxTokens from a new terminal.

## OpenAI Codex

Codex (ChatGPT Plus/Pro/Business/Team/Enterprise/Go/…) quotas come from the **Codex CLI's own login**, not from a pasted API key: MaxTokens reads `<codex_home>/auth.json` — in Settings → Providers → Codex choose **Windows** or **WSL** and MaxTokens auto-detects that environment's config folder (saved as `login_paths.codex` in `settings.json`); without a saved selection it falls back to `$CODEX_HOME` when set, else `~/.codex` — **read-only, on every poll**. Windows detection uses `CODEX_HOME` when it is a local path, then `%USERPROFILE%\.codex`; WSL detection queries `wsl.exe`, prefers a distro with an `auth.json`, and resolves to `\\wsl.localhost\<distro>\home\<user>\.codex`. It never redeems the refresh token, never calls the OAuth token endpoint and never writes the file, so the CLI's session stays valid and its token refreshes are picked up automatically. Run `codex login` with a ChatGPT account if the card says **not signed in** (an API-key-only Codex CLI login has no subscription quota to show). The usage endpoint is `https://chatgpt.com/backend-api/wham/usage` by default; `CODEX_API_BASE` overrides the host (as does `chatgpt_base_url` in `<codex_home>/config.toml`). The CLI discovers Codex the same way, and `--provider codex` always reports the precise reason when no usable login is present.

## Google Antigravity

Antigravity quotas (Gemini Models and Claude/GPT Models, each with weekly and 5-hour remaining fractions) are obtained **only through the official Antigravity CLI**: MaxTokens runs `agy usage --json` (CLI 1.5.22+) and parses its reported groups. MaxTokens never reads an Antigravity OAuth token and never calls Google's quota API itself — the official CLI owns login, token refresh and its request identity, and its output is used read-only. In Settings → Providers → Antigravity choose **Windows** or **WSL**: Windows checks for the `%USERPROFILE%\.gemini` folder and an installed `agy` (or a login file’s existence) without querying Google credentials in Credential Manager; WSL queries `wsl.exe`, prefers a distro with an Antigravity login, and resolves `~/.gemini` to `\\wsl.localhost\<distro>\home\<user>\.gemini`, running `agy usage --json` inside that distro. If Antigravity is signed in only in the Windows desktop app, install the Antigravity CLI (`agy`, which shares that login) or use the WSL CLI. The connected badge requires a successful quota reading.

`ANTIGRAVITY_HOME` overrides the folder used for discovery. The CLI chooses the account in its own environment. MaxTokens looks for `agy` in the user’s `.local/bin` and on PATH. To select a specific installation, set `ANTIGRAVITY_CLI_PATH` to the absolute path of the official executable in that environment.

## Design notes

- **`crates/usage-core` / `crates/usage-cli`** are unchanged from the previous shell: one adapter per provider, parsers tested from synthetic JSON fixtures, a scheduler that keeps the last good reading, the env-first credential store, and the `maxtokens-cli` binary. That is the part that rots when providers change their APIs, and the part that is cheapest to test on any OS.
- **`crates/maxtokens-logic`** holds the Tauri-free application logic: the `Host` (keys → jobs → scheduler + tray text), the flyout state machine and placement maths, `%APPDATA%` preferences with atomic writes, the React UI's formatting helpers ported one-for-one, and the GitHub update check/installer command. It is unit-tested on Linux/WSL.
- **`src-gpui`** is the desktop shell: GPUI (`gpui-kit`) for rendering and input, and direct Win32 for the tray icon, context menu, taskbar recovery, the pre-warmed flyout window (`WS_EX_LAYERED`, `WS_EX_TOOLWINDOW`, `WM_MOUSEACTIVATE → MA_NOACTIVATE` while hover-opened), DWM rounded corners and immersive dark title bar, mixed-DPI placement, the 25 ms hover/leave watchdog, and the single-instance/`--quit` handover. There is no IPC layer, no WebView and no 1 s background repaint while the flyout is hidden.
- Updates: a `releases/latest` check and the official installer as the upgrader, from the tray menu, the flyout's footer or Settings → About. Release artifacts keep the same contract: `maxtokens-<version>-win64.zip` + `SHA256SUMS.txt`, one static-CRT MSVC exe, and no non-system DLL imports.

## From source

See [AGENTS.md](AGENTS.md) for the full playbook, including the Windows smoke test. The short version:

```bash
# Logic (Linux/WSL): core, CLI, app logic, preferences and formatting
cargo fmt --all --check
cargo clippy --workspace --exclude maxtokens --all-targets -- -D warnings
cargo test --workspace --exclude maxtokens
python3 -m unittest discover -s tools/tests

cargo run -p usage-cli -- --json               # maxtokens-cli: Usage[] for every provider whose key variable is set

# The Windows app crate: cross-check without a Windows box
rustup target add x86_64-pc-windows-gnu
cargo check --target x86_64-pc-windows-gnu -p maxtokens
cargo clippy --target x86_64-pc-windows-gnu -p maxtokens --all-targets -- -D warnings

# On Windows (MSVC), the release build the installer ships
$env:RUSTFLAGS="-C target-feature=+crt-static"
cargo build --release -p maxtokens
python tools/check_dll_imports.py target/release/maxtokens.exe
```

The debug-profile Windows cross-check works on WSL. A **release** cross-build from Linux does not: GPUI's D3D11 backend compiles its HLSL with `fxc.exe` from the Windows SDK in release mode (and in debug mode on Windows), so the MSVC build and the smoke test must run on Windows. CI does exactly that.

Providers: `opencode-go`, `zai` (api.z.ai; `ZAI_API_BASE` overrides the host), `codex` (Codex CLI login in `~/.codex/auth.json` or `$CODEX_HOME`, read-only; `CODEX_API_BASE` overrides the host), `antigravity` (official `agy usage --json`, CLI 1.5.22+, login in `~/.gemini`; `ANTIGRAVITY_HOME` / `ANTIGRAVITY_CLI_PATH` overrides). Keys come from the app's settings (Windows Credential Manager) or from the `OPENCODE_GO_API_KEY` / `ZAI_API_KEY` environment variables; the CLI reads the environment for keys and discovers local logins from the local machine.

## License

MIT
