# AGENTS.md — MaxTokens playbook

Notes for humans *and* AI coding agents. Same conventions as
[pound](https://github.com/butageek/pound) and
[linkport](https://github.com/butageek/linkport) (same author): Windows-first,
direct to `main`, no PRs. Keep it an MVP.

## What this is

A system-tray app (Rust, GPUI + native Win32) showing how much of each AI
coding-plan quota is left and when it resets — OpenCode Go, z.ai GLM Coding
Plan (`api.z.ai`, international only), OpenAI Codex (ChatGPT subscription, via
the local Codex CLI login), and Google Antigravity (Antigravity app / `agy`
CLI login) — in a tray flyout and its
tooltip, plus a CLI (`maxtokens-cli --json`) with the same data. Windows first;
macOS/Linux later.

There is **no Tauri, no WebView2, no Node/npm and no React** in the app. GPUI
(`gpui-kit`, pinned to `=0.13.0`, upstream `gpui-pre` backend) draws and
handles input; the tray, flyout window behavior, menus, placement and
single-instance handover are direct Win32. Idle RAM should stay in the tens of
MB, not the WebView2 hundreds.

| Layer | Where | Rule |
|---|---|---|
| Core | `crates/usage-core/src/` | `model.rs` (`Provider`, `QuotaWindow`, `Usage` — the serde JSON is the contract the CLI prints and the UI renders), `provider.rs`, `providers/` (one adapter per service; parsers tested from `fixtures/*.json`), `http.rs` (ureq, `User-Agent: maxtokens/<version>`; `testing::MockHttp`), `keys.rs`, `keystore.rs` (`KeyStore`; env-first `resolve`; `MemoryStore`; `CredentialStore` behind `keyring`), `scheduler.rs` (one thread per provider, last good reading kept). Untouched by the v0.7.0 shell refactor. |
| CLI | `crates/usage-cli/` | Binary `maxtokens-cli`: `--json`, `--watch [--interval N]`, `--provider ID`. Exit 0 all answered · 1 a provider failed · 2 nothing configured. Env keys, plus Codex/Antigravity local login discovery. |
| Logic | `crates/maxtokens-logic/src/` | Tauri- and GPUI-free: `host.rs` (keys → scheduler + tooltip/menu strings), `login.rs` (Windows/WSL login auto-detection), `flyout.rs` (state machine, placement maths, gate), `prefs.rs` (`%APPDATA%\MaxTokens\settings.json`), `format.rs` (the ported React formatting helpers), `update.rs` (GitHub check + installer command). All unit-tested on Linux/WSL. |
| App | `src-gpui/` | Crate `maxtokens`, binary `maxtokens`. `app.rs` (GPUI boot, `AppState`, 250 ms event/refresh tick), `theme.rs` (Notion paper/matte palettes + component theme), `main.rs` (DPI, release single-instance, `--quit`). `shell/` = native Windows (tray worker, flyout window, watchdog, DWM/monitor helpers, single-instance). `views/` = GPUI flyout and Settings. |
| UI | `src-gpui/src/views/` | `flyout_window.rs` (surface + tick), `app_bar.rs`, `provider_list.rs` (detailed + compact + drill-in), `empty_state.rs`, `update_prompt.rs`, `settings_window.rs` (Providers / Appearance / About), `key_editor.rs`. shadcn-like look with shared helpers over `gpui-component` (`Button`, `Tag`, `Input`) plus GPUI `div`; tokens in `theme.rs`, no `dark:` pairs. |

## Workspace layout

```text
Cargo.toml                     # members: usage-core, usage-cli, maxtokens-logic, src-gpui
crates/
  usage-core/                  # unchanged
  usage-cli/                   # unchanged
  maxtokens-logic/             # host, flyout, prefs, format, update
src-gpui/                      # binary: maxtokens
  build.rs                     # icon.ico + PerMonitorV2 manifest (Windows targets)
  src/{app,theme,main}.rs
  src/shell/{mod,tray,flyout,watchdog,single_instance}.rs
  src/views/*
assets/                        # icon.png, icon.ico (exe), tray.png, tray.ico (tray)
tools/                         # check_dll_imports.py, gen_icon.py, package.py, install.ps1, uninstall.ps1
.github/workflows/             # ci.yml (Ubuntu + Windows), release.yml (Windows MSVC)
```

## Keys

Two sources, one order — environment first, then the OS credential store
(`keystore.rs`):

- Environment variables: `OPENCODE_GO_API_KEY` (opencode.go) and `ZAI_API_KEY`
  (api.z.ai; `ZAI_API_BASE` overrides the host). The China site
  (`open.bigmodel.cn`) is out of scope — international only. Windows:
  `setx ZAI_API_KEY <key>` then a new terminal. **The CLI reads these only.**
- The settings window (the flyout's gear, the tray's Settings, the empty
  state's **Add API key**): under **Providers**, paste a key, **Test** (one
  request, nothing saved), **Save** → Windows Credential Manager through the
  `keyring` crate (service `maxtokens`, account = provider id). `set_key` /
  `remove_key` rebuild the scheduler's jobs, so the new key is polled right
  away. A provider whose variable is set shows an **environment** badge and no
  field: the variable wins, and saving is refused.
- OpenAI Codex has no key variable and nothing to paste: its ChatGPT
  subscription login lives in the Codex CLI's `auth.json`
  (`$CODEX_HOME/auth.json`, else `~/.codex/auth.json`). The adapter reads it
  **read-only on every poll** — it never redeems the refresh token, never
  calls the OAuth token endpoint and never writes the file (the CLI owns
  rotation; re-reading means its refresh is picked up on the next poll).
  The settings card shows **connected** / **not signed in**, **Recheck**,
  and a **Login location** selector (**Windows** / **WSL**):
  `maxtokens-logic::login::detect` auto-detects the chosen environment's
  Codex home (Windows: local `CODEX_HOME`, else `%USERPROFILE%\.codex`; WSL:
  `wsl.exe -l -q` then each distro's `${CODEX_HOME:-$HOME/.codex}`, preferring
  one with `auth.json`, mapped to `\\wsl.localhost\<distro>\…`), saves it as
  `login_paths.codex`, and applies it live via `Host::set_codex_home`.
  `CODEX_API_BASE` overrides the host (else
  `chatgpt_base_url` in `<codex_home>/config.toml`, else
  `https://chatgpt.com/backend-api`).
- Google Antigravity likewise has no key variable: MaxTokens **never reads an
  Antigravity OAuth token or calls Google's quota API itself**. It runs the
  official Antigravity CLI's `agy usage --json` (CLI 1.5.22+) and parses the
  reported groups; the official tool owns login, token refresh and request
  identity. On Windows the login root is `%USERPROFILE%\.gemini` (discovery checks file
  metadata and the installed CLI only, never Google credentials in the OS
  store). Only a successful usage call confirms the login. If WSL is selected, MaxTokens runs
  `wsl.exe -d <distro> … agy usage --json` inside the distro. Its settings
  card has the same **Windows** / **WSL** selector, saving
  `login_paths.antigravity` (the `.gemini` root). The command maps the Gemini
  and Claude/GPT groups' 5-hour/weekly `remaining_fraction`s to windows;
  `ANTIGRAVITY_HOME` overrides the folder and `ANTIGRAVITY_CLI_PATH` the
  absolute path to the official executable.

`usage-core`'s `keyring` feature stays off by default (CLI and Linux gates
never compile it), on in `src-gpui/Cargo.toml`. Tests use `MemoryStore`;
nothing in `cargo test` touches a real credential store or reads a key
variable.

## The flyout

The panel is a **pre-warmed hidden GPUI window** (`WindowKind::PopUp`,
`show: false`, `WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`), created
once at startup and never destroyed. Hiding/showing is `ShowWindow` /
`SetWindowPos`; there is no window construction on hover.

`src-gpui/src/shell/flyout.rs` owns the Win32 half:

- **Show:** `add_layered`, alpha `0`, `place_anchored` from
  `maxtokens_logic::flyout` (physical pixels, tray icon or the latched
  hidden-icons overflow popup rect → monitor work area, a DPI-scaled
  12 logical px gap off the taskbar edge so the panel is never flush with
  it, never covering any pixel of the overflow popup, hidden frame
  compensated), `SWP_SHOWWINDOW | SWP_NOACTIVATE`, then a
  ~120 ms alpha fade to 255 and `WS_EX_LAYERED` cleared. DWM
  `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND` rounds the surface.
- **Hover must not steal focus:** while passive (hover-opened) the window is
  subclassed with `SetWindowSubclass`; `WM_MOUSEACTIVATE` returns
  `MA_NOACTIVATE`. A click inside turns passive off (`Pin`) and brings it to
  the foreground. `SetForegroundWindow` is only used for click/tray-menu open.
- **Hover rules:** `shell/watchdog.rs` polls the cursor every 25 ms while
  shown (panel's *outer* rect, tray icon rect, `GetForegroundWindow`) and
  feeds `maxtokens_logic::flyout::Flyout`: 100 ms hover-open (`HOVER_OPEN`),
  150 ms leave grace (`LEAVE_CLOSE`, enough to cross the 12 px gap),
  left-click toggle, Esc, outside click, right-click-tray dismiss. Tray
  enter/leave/click wake it immediately; the
  poll covers the signals Windows does not send (no blur on a no-activate
  window; tray leave only after a second move).
- **Content height:** the surface's `on_prepaint` measures its rendered
  height; `FlyoutWindow::set_content_height` clamps it with `fit_height`
  (`[96, work area − 16]`, logical px), rounds up with `physical`, resizes the
  client area and re-places the outer rect. Scrollbars never appear unless the
  monitor work area clips the content (the root is `overflow_y_scroll`).
- **Mixed-DPI:** the icon's monitor supplies the work area and
  `GetDpiForMonitor` scale; placement is in physical pixels, the content stays
  312 logical px wide (`flyout::WIDTH`). The window is layered/topmost and
  never takes a taskbar slot.
- **First run** (no key anywhere) opens the flyout 700 ms after the tray comes
  up. The tray's Open, a second launch and the Start menu open it with focus.
- **Dismissal:** Esc (`FlyoutView` key handler, when focused), a click outside
  (foreground loss seen by the poll), the icon clicked again, right-clicking
  the tray, or the Settings gear (which dismisses the flyout before opening
  Settings).

The React UI's `maxtokens:panel-visible` pause is now structural: the flyout
view's tick only re-renders once per second while `AppState::flyout_visible` is
true; a hidden panel is not redrawn (the tooltip still updates every tick).

## Tray worker

`src-gpui/src/shell/tray.rs` runs two dedicated threads:

- **message thread** — hidden top-level window (class `MaxTokens.Tray.v1`,
  findable by `FindWindow` for the single-instance handover), owns
  `Shell_NotifyIconW` callbacks (`NOTIFYICON_VERSION_4`), tracks hover with
  `TrackMouseEvent`, shows the right-click menu, and re-adds the icon when
  Explorer restarts (`TaskbarCreated`).
- **icon thread** — latest-state coalescer (`Mutex` + `Condvar`): callers only
  publish the newest tooltip / re-add request; the icon thread makes the shell
  call. An `explorer.exe` stall cannot freeze the frame loop or the polling
  threads. Tooltip text comes from `host::tooltip`; menu text from
  `host::menu_lines(update_state)` at click time.

Menu: **Open** · **Settings** · **Check for updates…** · **Install update vX**
(when pending) · a status line only while checking/installing/after a failure
· **Releases page** · **Quit**. No usage items — the flyout and tooltip carry
them. Left-click toggles; right-click dismisses the flyout first.

## Settings window

Lazy-created on first use (`open_settings`) as a normal resizable GPUI window
(min 500×460, default 620×580), built **hidden** with the stored theme applied
to the native title bar, then shown after its first paint (60 ms handoff) so a
dark theme never flashes white. A `settings_opening` guard prevents two
windows. Closing destroys it; the `on_window_closed` observer clears the
stored handle. Last position/size persist in `prefs.rs` (up to twice a second
while moving). The window draws its own 40 px title bar and starts a native
drag (`WM_NCLBUTTONDOWN/HTCAPTION`) from the title area.

Two panes: a warm-sided navigation sidebar (**Providers**, **Appearance**,
**About**) and a scrollable main pane (thin scrollbars). Providers: Input from
`gpui-component` (masked, mask toggle), environment badge, Test on GPUI's
background executor, Save/Remove through `Host::keys()` +
`Host::reconfigure()`. Appearance: System/Light/Dark, flyout layout,
Left/Used, all persisted and applied live to the flyout (the flyout tick sees
the prefs revision) and the DWM title bar. About: version, update check/install
and the Releases link.

## Preferences

`crates/maxtokens-logic/src/prefs.rs`: `%APPDATA%\MaxTokens\settings.json`
(atomic temp-file + rename, `HOME/.config` fallback for a Linux smoke build).
Schema, all optional on read: `theme` (`system`/`light`/`dark`), `layout`
(`detailed`/`compact`), `metric` (`left`/`used`), `settings_bounds`
(`{x,y,width,height}`, logical px, omitted until Settings has been used),
`login_paths` (`{<provider id>: <detected folder>}`, omitted when empty;
`codex` and `antigravity`, written by the Windows/WSL login-location
selector).
Defaults: `System`, `Detailed`, `Left`. **No Chromium LevelDB / WebView2
`localStorage` migration** — v0.7.0 starts clean and writes this file.

## Single instance & clean stop

Release builds take `Local\MaxTokens.SingleInstance.v1` (`CreateMutexW`). A
second launch finds `MaxTokens.Tray.v1` with `FindWindowW` and posts:

- `WM_MAXTOKENS_OPEN` (plain second launch / Start menu) → open/focus the
  running flyout;
- `WM_MAXTOKENS_QUIT` (`maxtokens.exe --quit`) → the UI saves prefs and quits;
  `TrayRuntime::shutdown` removes the tray icon before exit.

Debug builds skip the guard so a running installed MaxTokens never swallows
`cargo run`; the code is still compiled and the release-profile CI job lints
it. The installer/uninstaller send `--quit`, wait 5 s, then force-terminate
(`-Force` skips the wait).

## Environment

- **Dev on Linux/WSL, ship Windows.** GPUI's Windows backend lives behind
  `[target.'cfg(windows)'.dependencies]`, so on Linux `src-gpui` builds as a
  tiny stub and the logic is what runs. The Linux gates exclude `maxtokens`.
- **Cross-check Windows from WSL:**
  ```bash
  rustup target add x86_64-pc-windows-gnu
  cargo check --target x86_64-pc-windows-gnu -p maxtokens
  cargo clippy --target x86_64-pc-windows-gnu -p maxtokens --all-targets -- -D warnings
  ```
  Debug builds use placeholder D3D11 shaders on non-Windows hosts. **Release
  cross-builds from Linux are impossible**: `gpui-pre-d3d11`'s build script
  needs `fxc.exe` from the Windows SDK in release profile (and uses it in
  debug on Windows). The release build runs on windows-latest/MSVC.
- **Rust** stable 1.100+ (`gpui-pre-macros` uses `trim_prefix_suffix`, stable
  in 1.100). Node 24 is no longer needed. Toolchain: `rustup update stable`.
- Windows release builds: **MSVC only**, static CRT
  (`RUSTFLAGS=-C target-feature=+crt-static`). Never mingw.

## Commands

```bash
# Linux/WSL gates (the ones CI runs on Ubuntu)
cargo fmt --all --check
cargo clippy --workspace --exclude maxtokens --all-targets -- -D warnings
cargo test --workspace --exclude maxtokens
python3 -m unittest discover -s tools/tests

# Windows app (CI windows-latest; or on a Windows box)
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --release --target x86_64-pc-windows-msvc -p maxtokens --all-targets -- -D warnings
cargo test --workspace

# WSL cross-check of the app
cargo check --target x86_64-pc-windows-gnu -p maxtokens
cargo clippy --target x86_64-pc-windows-gnu -p maxtokens --all-targets -- -D warnings

# Release (Windows, MSVC, static CRT)
$env:RUSTFLAGS="-C target-feature=+crt-static"
cargo build --release -p maxtokens
python tools/check_dll_imports.py target/release/maxtokens.exe
python tools/package.py target/release/maxtokens.exe <version> dist

cargo run -p usage-cli -- --json                   # maxtokens-cli, reads the *_API_KEY variables
```

The PowerShell scripts have no runtime on the dev box; CI parses both on
Windows (`Parser::ParseFile`, fail on errors) and they can be dry-run with a
portable `pwsh` (`-InstallDir` keeps everything in one folder). `tools/tests`
covers the DLL import gate on synthetic PEs with stdlib `unittest`.

## Distribution & updates

Same pattern as linkport and pound: **the portable exe is the install unit and
the official installer is the upgrader**; the app's update action runs it.

- **Release flow:** bump `[workspace.package] version` in `Cargo.toml`,
  commit to `main`, `git tag -a vX.Y.Z -m "<notes>"` (annotated tags only;
  `release.yml` re-fetches the tag object and fails on a lightweight tag or a
  message under 80 bytes), `git push origin vX.Y.Z`.
  `.github/workflows/release.yml` builds on `windows-latest` **MSVC** with
  `cargo build --release -p maxtokens` and the static CRT, refuses an exe that
  imports a DLL we do not ship (`tools/check_dll_imports.py`; allowlist covers
  Windows system + API-set DLLs, including GPUI's `dcomp.dll` and
  `d3dcompiler_47.dll`; the parser/allowlist are unit-tested with
  `python3 -m unittest discover -s tools/tests`), packages with
  `tools/package.py`, and publishes `maxtokens-<version>-win64.zip`, the exe
  + LICENSE + README, `SHA256SUMS.txt`, and the notes. It fails when the tag
  does not equal the workspace version and is idempotent on a re-pushed tag.
- **Release notes style:** the annotated tag message is published directly as
  the GitHub release notes. Keep it strictly factual and user-facing
  (`## Added`, `## Changed`, `## Fixed`, `## Removed` as applicable). No
  rationale, post-mortems, design inspiration, internal labels, rough-edge
  disclaimers, or install/upgrade one-liners (already in `README.md`).
- **Install / upgrade** (PowerShell 7, no admin, `%LOCALAPPDATA%\MaxTokens`,
  Start Menu shortcut, starts the app):
  `irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 | iex`
  — the same command upgrades in place. **Uninstall:** the same with
  `uninstall.ps1`; it only acts on a folder that holds `maxtokens.exe`.
  Windows PowerShell 5.1 cannot `iex` a script with a `param()` block: the
  README carries the file form. Options: `-Version`, `-DownloadUrl` (https
  only), `-InstallDir`, `-Force`, `-AddToPath`, `-NoLaunch`, `-SkipChecksum`.
  `GITHUB_TOKEN` is only ever sent to GitHub hosts.
- **The asset name `maxtokens-<version>-win64.zip` and `SHA256SUMS.txt` are a
  contract** between `release.yml`, the installer and the README: change all
  three together. The installer refuses a zip whose SHA-256 is not in the
  release's `SHA256SUMS.txt`.
- **In-app update** (`crates/maxtokens-logic/src/update.rs`): on startup
  (`CHECK_UPDATES`, 3 s after the tray is up) and from the tray/Settings,
  `GET api.github.com/repos/butageek/maxtokens/releases/latest` (existing
  ureq agent, `User-Agent: maxtokens/<version>`) → `tag_name`. `is_newer` is
  strict: exactly three numeric parts, `v` optional, anything else is "not
  newer". A newer tag adds **Install update vX.Y.Z** to the tray menu and the
  flyout footer; clicking spawns `pwsh … <download tools/install.ps1 with
  irm -UseBasicParsing, run it as a file>` (PowerShell 7 from PATH or
  `%ProgramFiles%\PowerShell\7`, else absolute Windows PowerShell 5.1), with
  stdout+stderr appended to `%LOCALAPPDATA%\MaxTokens\update.log`. The
  installer stops this process at its replace step and relaunches it; if it
  exits while we are alive (or could not be spawned), the state becomes
  `InstallFailed`, the item stays (retry), and the status points at the log.
  Installing is never automatic. "Releases page" opens the browser.
- **Script gotchas** (linkport's, still true): GUI-subsystem exes need
  `Start-Process`, not the call operator; `Write-Host` lands on stdout when
  redirected (that is what `update.log` captures) — never *pipe* the
  installer's output, this process is gone before it finishes; profiles with
  dots in the name get 8.3 short-form TEMP/LOCALAPPDATA (canonicalize with
  `Resolve-Path`/`GetFolderPath`, use `-LiteralPath`, guard cleanup with
  try/catch); the user PATH is read/written through the registry API so its
  REG_EXPAND_SZ kind and `%VAR%` entries survive. A custom `-InstallDir`
  may be shared: the installer records what it placed there (SHA-256 per
  file, plus whether it added the PATH entry) in `.maxtokens-install.json`
  and stages the exe under a GUID name; install/uninstall only overwrite
  or delete recorded, unmodified files with plain base names (receipt
  entries are untrusted - a malformed receipt counts as no receipt).
  `update.log` and staging files are only ever removed from the dedicated
  default dir (the old behaviour there covers pre-receipt installs).
  Covered by `tools/tests/test_install_scripts.ps1` (PATH stubbed; the
  real-registry end-to-end section is opt-in for disposable CI runners).

## Providers

- OpenCode Go: `GET https://opencode.ai/inference/go/v1/usage`, Bearer key,
  `{"usage":{"rolling"|"weekly"|"monthly":{"status","percent","resetsAt"}}}`.
- z.ai GLM Coding Plan (undocumented, used by z.ai's own plugins):
  `GET {base}/api/monitor/usage/quota/limit`, Bearer key,
  `{"code":200,"success":true,"data":{"level","limits":[{"type","unit","number","percentage","nextResetTime","usage","currentValue","remaining"}]}}`.
  Window = `number × unit` (1 day, 3 hour, 5 minute, 6 week): (3,5)/(5,300)
  = 5-hour pool, (6,1) = weekly, `CREDIT_LIMIT` is the newer name of the same
  pools, `TIME_LIMIT` (5,1) = monthly MCP/web-search allowance. No plan →
  `success:false, code:500`. Unit table per TokenBar (MIT).
- Google Antigravity — **official CLI only** (no direct Google API calls or token
  reads): runs `agy usage --json` (Antigravity CLI 1.5.22+), 90 s timeout,
  stdin closed, stdout/stderr not echoed (no account data in errors); on
  Windows with WSL selected, launched as `wsl.exe -d <distro> -e sh -c …` with
  `CREATE_NO_WINDOW`. Output `command.data.groups[].buckets[]` has `id`,
  `window` (`5h`/`weekly`), `remaining_fraction`, `reset_time`; top-level
  `data.buckets` become the `Other` group. Login roots live under `~/.gemini`.
- OpenAI Codex (ChatGPT subscription; local Codex CLI login, read-only —
  see **Keys**): `GET {base}/wham/usage` when the base contains
  `/backend-api` (default `https://chatgpt.com/backend-api/wham/usage`),
  else `GET {base}/api/codex/usage`; Bearer access token from `auth.json`
  plus `ChatGPT-Account-Id` when known. Response `RateLimitStatusPayload`:
  `plan_type` + `rate_limit{primary,secondary}_window` (`used_percent`,
  `limit_window_seconds`, `reset_after_seconds`/`reset_at`), optional
  `additional_rate_limits` and `code_review_rate_limit`. Windows normalize
  by duration (~18000 s = `five-hour`, ~604800 s = `weekly`; a lone weekly
  stays `weekly`), so the CLI's 5-HOUR/WEEKLY columns fill directly.

When a provider changes its API: write the new shape as a **synthetic**
fixture first, make the parser test fail, then fix the parser. Fixtures are
hand-written — no captured responses, no account ids. Nothing in `cargo test`
opens a socket (mock transport) or reads a key variable.

## Manual Windows smoke test (owner)

Not automatable on the Linux dev box; run after a CI artifact or a local MSVC
build:

1. **Upgrade a v0.6.0 install** with `tools/install.ps1` → the keys already in
   Windows Credential Manager are picked up; no re-entry. `--quit` closes the
   old process cleanly (no ghost tray icon).
2. **Idle RAM** in Task Manager: target **< 35 MB** (the WebView2 app was
   ~120 MB+). No `msedgewebview2.exe` child process.
3. **Hover** the tray icon: flyout appears after ~100 ms without taking focus
   from the active app; no white flash; rounded corners; leave → closes after
   ~150 ms.
4. **Click** the icon: opens with focus; clicking inside pins it; Esc,
   clicking outside, clicking the icon again, and right-clicking the tray all
   dismiss it.
5. **Mixed DPI:** move a monitor to 150 %, put the taskbar there, hover the
   icon: the panel is centred over it, bottom 12 logical px above the taskbar
   edge (never flush with it, and never over the hidden-icons overflow popup
   when the icon sits in it), no scrollbar at
   100 %/125 %/150 %/200 %. Content taller than the work area clips and
   scrolls by wheel only.
6. **Themes:** System follows the Windows light/dark switch live; Light/Dark
   change the flyout, Settings and the native title bar without a restart.
7. **Views:** Detailed ↔ Compact, Compact drill-in + Back, Left ↔ Used,
   freshness/error bars, hover detail with used/left + exact reset time.
8. **Keys:** Test (no save), Save (Credential Manager entry `maxtokens`),
   Remove; env-var providers show the **environment** badge and no field.
   Codex: after `codex login`, the card shows **connected** and the single
   **Recheck** action; `auth.json` is byte-identical afterwards (never refreshed
   or rewritten by MaxTokens), and a `codex` refresh is picked up on the
   next poll with no restart.
9. **Single instance:** launch `maxtokens.exe` again → the running flyout
   opens instead of a second icon. `maxtokens.exe --quit` exits and removes
   the icon. Right-click menu → Open / Settings / Check for updates / Install
   update / Releases page / Quit all work.
10. **Updater:** with an older version, Check for updates shows **Install
    update vX**; it runs the installer, which restarts the app; a failed
    install leaves the retry item and points at `update.log`.

## Known caveats

- Release-profile **cross-compilation from Linux** fails in
  `gpui-pre-d3d11`'s build script (`fxc.exe` is Windows-only). Debug-profile
  `cargo check`/`clippy` for `x86_64-pc-windows-gnu` work and are the WSL gate.
- The flyout uses `WS_EX_LAYERED` alpha for the fade, so `app.rs` sets
  `GPUI_DISABLE_DIRECT_COMPOSITION=1` before GPUI starts: GPUI's
  DirectComposition path adds `WS_EX_NOREDIRECTIONBITMAP`, which is not
  compatible with layered alpha. The classic DXGI swap chain is fine for a
  tray app. If a Windows build ignores the alpha (or shows black corners), the
  fallback is to drop the layered style and rely on DWM's rounded corners; the
  smoke test above says which.
- The inline hover detail grows the flyout and is re-measured on the next
  paint. It is deliberately inline (not a native popup) so it cannot be
  clipped off-window.
- Runtime UI behavior is compile-checked here, not exercised: the first real
  run is the Windows smoke test.

## Hygiene (public repo — owner's rule)

- No personal data in files, fixtures, logs or commit messages: no names,
  emails, `/home/<user>` paths, hostnames, IPs, tokens, cookies. Use `~`/`dirs`
  in code, synthetic fixtures, generic examples in docs.
- Commit with the repo-local identity only (`git config user.email` is the
  `noreply` address; never touch global git config).
- Code adapted from other MIT projects carries a one-line attribution comment.
- Keys live in the OS credential store or in environment variables — never in
  files, args, logs, screenshots or commits.

## Release

Tag `vX.Y.Z` on `main` → `release.yml` (windows-latest **MSVC**) → GitHub
Release with `maxtokens-<version>-win64.zip`, `SHA256SUMS.txt` and the
annotated tag's message as notes (factual `Added`/`Changed`/`Fixed`/`Removed`
items only). The tag must equal `[workspace.package] version`.

**Never windows-gnu/mingw**: it cannot link GPUI's D3D11/DirectComposition
stack the way MSVC can. The gnu target on the dev box is for
`cargo check`/`clippy` only — never a release from it.

Releasing is the owner's call: an agent never tags, never publishes.
