# AGENTS.md — MaxTokens playbook

Notes for humans *and* AI coding agents. Same conventions as
[pound](https://github.com/butageek/pound) and
[linkport](https://github.com/butageek/linkport) (same author): Windows-first,
direct to `main`, no PRs. Keep it an MVP.

## What this is

A system-tray app (Rust, Tauri 2) showing how much of each AI coding-plan
quota is left and when it resets — OpenCode Go and z.ai GLM Coding Plan
(`api.z.ai`, international only) at launch — in a tray flyout and its tooltip,
plus a CLI (`maxtokens-cli --json`) with the same data. Windows first;
macOS/Linux later.

| Layer | Where | Rule |
|---|---|---|
| Core | `crates/usage-core/src/` | `model.rs` (`Provider`, `QuotaWindow`, `Usage` — the serde JSON is the contract the CLI prints and the UI renders), `provider.rs` (`trait Provider { id; usage }`; an `Unconfigured` slot fails with the "set <VAR>" hint, no network), `providers/` (one adapter per service; parsers are free functions tested from `fixtures/*.json`), `http.rs` (ureq, `User-Agent: maxtokens/<version>`; `testing::MockHttp` for tests), `keys.rs` (env vars), `keystore.rs` (`trait KeyStore`; env-first `resolve`; `MemoryStore` for tests; `CredentialStore` = the `keyring` crate behind the `keyring` feature, which only the app crate enables), `scheduler.rs` (one thread per provider, last good reading kept). |
| CLI | `crates/usage-cli/` | Binary `maxtokens-cli`: `--json`, `--watch [--interval N]`, `--provider ID`. Exit 0 all answered · 1 a provider failed · 2 no key variable set. Env keys only. |
| App | `src-tauri/` | Crate `maxtokens`. `host.rs` (keys → scheduler, rebuilt when a key changes; one-off key tests; tooltip/menu text; no Tauri types), `update.rs` (GitHub `releases/latest` check + in-place upgrade through `tools/install.ps1`; pure parts unit-tested), `commands.rs` (the pages' typed commands; blocking OS/network work runs via `spawn_blocking`), `flyout.rs` (the flyout's rules — hover-open, leave-close through a cursor watchdog, click toggle, focus — its placement over the tray icon and the watchdog's gate; no Tauri types, unit-tested) and `app.rs` (tray via `tray_by_id("main")`, the flyout window, the watchdog thread, the settings window — built async on first use, its place remembered, native title-bar theme synced — events to the pages, updater wiring). |
| UI | `ui/` | Vite + React + TypeScript + Tailwind v4. shadcn/ui copy-in components on Radix primitives, Microsoft Fluent headless SVG icons, and a flat paper Light / matte Dark token set with emerald/amber/red quota bars — see "UI stack". One bundle, two routes (`?view=settings` is the settings page). Typed IPC in `src/ipc.ts`: `get_usage` on load, then `maxtokens:usage`, `maxtokens:update`, and `maxtokens:panel-visible` events; `src/data/flyout.ts` handles flyout sizing, blur, and Esc; `src/data/theme.ts` and `src/data/prefs.ts` persist and cross-window-sync Theme (`system`/`light`/`dark`), Flyout layout (`detailed`/`compact`), and Quota percentage (`left`/`used`). 13 px base, 12 px secondary, 1 px hairlines, 12 px flyout shell, 8 px containers, and 6 px controls. `npm run build` → `ui/dist`. |

## Keys

Two sources, one order — environment first, then the OS credential store
(`keystore.rs`):

- Environment variables: `OPENCODE_GO_API_KEY` (opencode.go) and `ZAI_API_KEY`
  (api.z.ai; `ZAI_API_BASE` overrides the host). The China site
  (`open.bigmodel.cn`) is out of scope — international only. Windows:
  `setx ZAI_API_KEY <key>` then a new terminal. **The CLI reads these only.**
- The settings window (the flyout's gear, the tray's Settings, the empty
  state's **Add API key**; `create: false` in `tauri.conf.json`, built by
  `open_settings` the first time): under **Providers**, paste a key, **Test**
  (one request, nothing saved), **Save** → the OS credential store through the
  `keyring` crate (Windows Credential Manager; service `maxtokens`, account =
  provider id). `set_key` / `remove_key` rebuild the scheduler's jobs, so the
  new key is polled right away. A provider whose variable is set shows
  an "environment" tag with the field gone, and `set_key` refuses it: the
  variable wins.

The store is `usage-core`'s `keyring` feature — off by default (the CLI and
the Linux gates never compile it), on in `src-tauri/Cargo.toml`. Tests use
`MemoryStore`; nothing in `cargo test` touches a real credential store. Had
`keyring` broken the Windows build or the gnu-target check, the fallback was
a `%APPDATA%\maxtokens\config.toml` — it did not (only `advapi32.dll`, on the
release gate's allowlist).

## Flyout rules

The panel is a **flyout anchored to the tray icon**, not a window
(`tauri.conf.json`: `decorations: false`, `transparent: true`, `shadow: true`,
`alwaysOnTop`, `skipTaskbar`, not `resizable`, hidden on launch, 356 px wide,
matching `flyout::WIDTH`).
The page draws the rounded surface (12 px `rounded-xl` on `.flyout`, a 1 px
hairline, 13 px type). `src-tauri/src/flyout.rs` holds the rules as a state
machine with no Tauri type, and `app.rs` performs them:

- **Hover** over the icon opens it after 250 ms *without focus*: shown while
  `set_focusable(false)` (so `show()` cannot activate it), focusable again
  right after, so a click inside focuses it. `set_focus()` is only ever
  called for a click — tao forces the foreground there.
- **Leaving** both the icon and the panel closes it after 400 ms — unless it
  has the foreground (the user clicked inside; then it stays until Esc, a
  click outside — `Focused(false)` or `panel_blur` from WebView2's
  `window.blur`, verified against `GetForegroundWindow`, unless the cursor is
  on the icon, i.e. the click that took the focus is the icon's own toggle —
  or the icon is clicked again) or a text field has focus (`panel_editing`; on
  window blur the page releases the field so nothing stale holds a later
  hover-open up — no view has a field today, the bridge in `data/flyout.ts`
  still reports it). Right-clicking the tray icon also dismisses any open
  flyout.
- **The watchdog** decides "left": one thread (`app.rs` `start_watchdog`)
  parks in `flyout::Gate` while the flyout is hidden and, shown, polls every
  150 ms on the main thread — `GetCursorPos` against the panel's *outer*
  rect (the hidden frame included: the page cannot see it, the hand can)
  and the icon's, plus `GetForegroundWindow == hwnd` — into
  `flyout::Flyout::poll`, the flyout's only clock (`left_at`, 400 ms). The
  window's own signals have gaps the poll covers: a no-activate flyout never
  has focus, so no blur ever says "clicked elsewhere"; the tray only
  notices a leave after a *second* move on the icon (tray-icon arms its
  leave timer on `Move`, not `Enter`), so a pointer that leaves after one
  move was never announced — 0.3.0's flyout that stayed up; and tao's
  `is_focused()` is the top-level HWND's Win32 focus, false the moment the
  WebView2 child takes it, so it is not the focus truth. Esc, a click,
  `panel_blur`, and a focus loss still close at once (earlier than the poll).
  The page no longer reports its pointer.
- **Visibility event**: showing/hiding the flyout emits
  `maxtokens:panel-visible` (`bool`) to the panel so the React 1-second
  countdown timer pauses while hidden (and is disabled entirely on the
  settings page).
- **Left-click toggles**: hidden → shown with focus; shown → hidden, however
  it was opened. Esc closes (`close_panel`); Alt+F4 hides to the tray
  (`CloseRequested`, one-line comment at the handler).
- **Placement** (`flyout::place`, physical pixels): the icon's rect
  (`TrayIcon::rect()`) picks the monitor (`monitor_from_point`, else the
  primary), whose `work_area` the panel is clamped into — centred on the
  icon, bottom 4 px above it; a left/right/top taskbar needs nothing more
  since the work area stops at its edge. The hidden frame Windows keeps
  around an undecorated window with a shadow (`outer − inner`) is
  compensated; without a rect (overflow area, Explorer restarting) the panel
  goes to the work area's bottom-right corner.
- **Height fits the content**: the page measures itself (ResizeObserver,
  `data/flyout.ts`: the content, plus the surface's own hairline border) and
  calls `set_panel_height` (CSS px, deduplicated on both sides; no-op deltas
  `<= 0.01` px and hidden-panel updates skip Win32 `layout`); the shell clamps
  it to `[96, work area − 16]` on the icon's monitor, asks for
  `flyout::physical` = `ceil(css × scale)` px (a fractional scale never
  leaves the page a third of a pixel short — a scrollbar), and reads the
  client area back once (`set_client_size`), asking for any difference the
  window library did not account for. Scrollbars are hidden in CSS
  (`scrollbar-width: none`): a scrollbar is a sizing bug, not a feature —
  0.3.0's was the un-counted 2 px border. Only a work area too small clips
  the content; the view still scrolls by wheel. Headless check:
  `scrollHeight == clientHeight` of the flyout at the reported height, light
  and dark. The settings window scrolls normally with thin scrollbars.
- **Mixed-DPI monitors**: `layout` moves first (Windows resizes the window
  on `WM_DPICHANGED`, tao keeping its logical size), then sizes in physical
  px for the icon monitor's scale, then re-measures the DPI-dependent frame
  and places exactly.
- **First run** (no key anywhere) opens it once, 700 ms after the tray is up
  (the empty state's **Add API key** opens the settings window — which
  dismisses the flyout). The tray menu's Open, a second launch and the Start
  menu open it with focus.
- **Tray icon & menu**: tray updates (`rebuild_menu`, `set_tooltip`) run on
  the main thread through `app.tray_by_id("main")` (no separate tray mutex,
  avoiding AB-BA deadlocks with the UI loop). Menu items: Open · Settings ·
  Check for updates · Install update vX (when pending) · a status line only
  while checking/installing/after a failure · Releases page · Quit. No usage
  items — the flyout and the tooltip carry them.

The window-state plugin does not touch the flyout (denylisted): it has
nothing to remember, the shell places it every time. The popover-era
blur-hide is gone too (focus loss closes a pinned flyout; hover-opened ones
follow the pointer).

## Settings window

A second window, `settings` in `tauri.conf.json`: decorated, resizable (min
500×460, default 620×580), centred the first time, title "MaxTokens settings",
loading the same bundle through `index.html?view=settings`
(`src/data/routes.ts`: `?view=settings` is the settings page, anything else is
the flyout). Two-pane layout: left navigation sidebar (**Providers**,
**Appearance**, **About**) paired with a scrollable main content pane.

It is **not created at startup** (`"create": false`): `open_settings` (the
flyout's gear and empty state, the tray's Settings) dismisses the flyout,
builds the window asynchronously off the main thread (`spawn_blocking` around
`WebviewWindowBuilder::from_config`, preventing WebView2 main-thread deadlocks
on Windows) guarded by `Shell::settings_opening` (`AtomicBool`) against
concurrent opens, and while it exists only unminimizes, shows, and focuses it.
Closing it destroys it — no tray interplay — so one exists at a time. It is
built **hidden** with the stored `Shell::theme` applied to its native title
bar, and the page's `settings_ready` (sent after its first paint) shows and
focuses it so the webview's default white never flashes in dark mode (with a
1000 ms visibility fallback `SETTINGS_SHOW_FALLBACK` in case WebView2 delays
or skips the handshake). `tauri-plugin-window-state` restores its position,
size and maximized state (flags `SIZE | POSITION | MAXIMIZED`; `VISIBLE` is
left out, it would show a window that has not painted), from
`%APPDATA%\com.butageek.maxtokens` (the uninstaller's `-PurgeData` removes
it). Scrollbars are hidden **only** in the flyout: the route is
`html[data-view]`, and the CSS keys off it (the flyout paints nothing — its
window is transparent — while `:root[data-view="settings"]` paints its surface
and scrolls `<main>` with thin scrollbars).

## Environment

- Dev on Linux/WSL, ship Windows. The Tauri crate needs webkit2gtk on Linux, so
  the Linux gates exclude it and the Windows code is checked through the gnu
  target (check only — never release from it):
  ```bash
  rustup target add x86_64-pc-windows-gnu   # once
  cd ui && npm run build && cd ..           # the app crate embeds ui/dist
  cargo check --target x86_64-pc-windows-gnu -p maxtokens
  ```
- Node 24. Two npm projects on purpose: the repo root holds only
  `@tauri-apps/cli` (it must run from the root, where `src-tauri/` lives);
  `ui/` is the panel. Rust stable (1.92+).

## Commands

```bash
cargo fmt --all && cargo clippy --workspace --exclude maxtokens --all-targets -- -D warnings
cargo test --workspace --exclude maxtokens
python3 -m unittest discover -s tools/tests   # the release gate's own tests
cd ui && npm ci && npm test && npm run build && cd ..
cargo clippy --target x86_64-pc-windows-gnu -p maxtokens --all-targets -- -D warnings
cargo clippy --release --target x86_64-pc-windows-gnu -p maxtokens --all-targets -- -D warnings   # CI lints the release profile too
cargo run -p usage-cli -- --json                   # maxtokens-cli, reads the *_API_KEY variables
npm ci && cd ui && npm ci && cd .. && npm run app:dev      # tray app (Windows)
```

No host smoke test: the first real run happens on a Windows machine with a
CI-built artifact. Everything below the shell is unit-tested.

The app crate's own tests (`cargo test -p maxtokens`: the flyout's state
machine — hover-open, the watchdog's poll and gate — and placement, tray
text, updater state machine, version compare, the reconfiguring host and its
key tests over a fake transport) need the Windows job in CI — or a Linux box
with webkit2gtk. On Linux they still run in a **scratch crate**: a
throwaway package whose `lib.rs` pulls `flyout.rs`, `host.rs` and
`update.rs` in with `#[path = "<repo>/src-tauri/src/…"]`, depending on
`usage-core` (the `keyring` feature), `chrono`, `serde` and `serde_json`;
the host tests read `../crates/usage-core/fixtures` relative to the crate
(`src-tauri/..` is the repo root), so mirror the layout
(`<scratch>/crates/usage-core` copied in, the package at
`<scratch>/src-tauri`, a `[workspace.package]` for the inherited fields). The PowerShell scripts have no runtime on the dev box
either; on Linux they can be syntax-checked and dry-run with a portable
`pwsh` (pass `-InstallDir` so everything stays in one folder). CI's Windows
job parses both scripts (`Parser::ParseFile`, fail on errors) and lints the
app crate in the release profile too — the single-instance/`--quit` path
only exists under `not(debug_assertions)`.

## Rust → UI bridge

Typed both ways (`ui/src/ipc.ts` ↔ `src-tauri/src/commands.rs`). Each page
starts with `get_usage` (a `Snapshot`: the `Usage[]` plus the startup error;
skipped by the settings page via `useApp({ tick: false, loadUsage: false })`)
and `get_keys` / `get_update_state`; after that the shell emits
`maxtokens:usage` (a `Snapshot`, whenever the readings move),
`maxtokens:update` (the updater state), and `maxtokens:panel-visible` (`bool`,
to pause/resume the flyout's 1 s countdown tick) as Tauri events. The other
commands: `refresh`, `set_key`, `remove_key`, `test_key` (one request on a
blocking thread; a rejected key is an answer, not a failed command),
`open_releases_page`, `check_for_updates`, `install_update`,
`open_settings` (async; bring the settings window up), `settings_ready` (its
page has painted), `set_theme` (sync `system` / `light` / `dark` to the native
settings title bar), and the flyout's four — `panel_editing` (a text field
focused), `panel_blur` (WebView2 `window.blur` dismissal), `set_panel_height`
(content height, CSS px), `close_panel` (Esc) — which `data/flyout.ts` drives.
Blocking OS/network commands (`get_keys`, `set_key`, `remove_key`, `test_key`,
`open_releases_page`, `install_update`) run off the UI thread via
`spawn_blocking`. Where the pointer is, the shell's watchdog reads for itself.
Keys travel one way: a page only ever learns *whether* one is saved (`KeyInfo`).

Outside the shell the page invents nothing: plain `vite dev` says it runs
inside MaxTokens; `MAXTOKENS_DEMO=1 npm run dev` (in `ui/`) adds the mock
(`src/data/demo.ts`: `/?view=settings` is the settings page; `#empty`,
`#env`, `#update`, `#failed` in the hash are the variants) for laying the panel
out — a production build tree-shakes it away.

## UI stack

shadcn/ui components on Radix primitives, Microsoft Fluent headless SVG icons,
and a flat paper Light / matte Dark token set with emerald/amber/red quota
bars.

- `ui/src/components/ui/` — shadcn's component sources, copied in and
  adapted (each file says so: MIT), on Radix primitives (`radix-ui`, imported
  per primitive: `radix-ui/tooltip`), with `class-variance-authority` for the
  variants and `cn` (`clsx` + `tailwind-merge`, `src/lib/utils.ts`) for the
  classes: Button (`primary` / `outline` / `subtle` / `transparent` / `link`;
  `sm` 24 px, `md` 32 px, `icon-sm`, `icon-md`), Input, Label, Badge (20 px
  pill: `tint`, `outline`, `subtle`, `success`, `caution`, `danger`),
  Separator, Progress, Tooltip (400 ms rest, `shadow-16`).
- `ui/src/components/fluent/` — custom primitives and icon exports:
  `brand-mark` (the gauge+spark SVG mark in `tile` and `glyph` variants),
  `message-bar` (inline message bar with tinted surface, 1 px border, and
  intent icon), `presence-badge` (status dot), `hint` (tooltip wrapper when
  text is present), and `icons.ts` — **the only file that imports
  `@fluentui/react-icons`**, through the package's headless entry
  (`headless/svg/<glyph>`; base rules come from `headless/styles.css`,
  imported in `main.tsx`). Add an icon's export there, import it from there.
- `ui/src/index.css` — the tokens: flat paper Light in `:root` (`--surface`
  `#ffffff`, warm stone sidebar `--shell` `#f7f7f5`) and matte Dark under
  `:root[data-resolved-theme="dark"]` (`--surface` `#191919`, `--shell`
  `#202020`), plus a pre-JS `@media (prefers-color-scheme: dark)` fallback so
  initial paint never flashes. Named both ways — shadcn's (`--background`,
  `--foreground`, `--primary`, `--muted-foreground`, `--border`, `--input`,
  `--ring`) and custom tokens (`--shell`, `--surface`, `--surface-card`,
  `--surface-muted`, `--segment-active`, `--text-primary`/`-secondary`/
  `-tertiary`, `--stroke`, `--stroke-strong`, `--brand-tint`, `--link`,
  `--bar-ok`, `--bar-neutral`, `--success`/`-fg`/`-bg`/`-border`,
  `--caution…`, `--danger…`, `--track`, `--elevation-16`…) — mapped into
  Tailwind in `@theme inline`. Type ramp: `text-xs` 12/16, `text-sm` 13/18
  (the base), `text-base` 14/20, `text-lg` 16/22, `text-xl` 20/28, `text-2xl`
  24/32. Radius: 12 px flyout shell (`rounded-xl`), 8 px containers
  (`rounded-lg`), 6 px controls (`rounded-md`), 4 px `rounded-sm`. Motion:
  `animate-fade-in` / `-out`; no `tw-animate-css`.
- **Theme & display preferences**:
  - `ui/src/data/theme.ts`: `initTheme()` runs in `main.tsx` before React
    mounts, setting `data-theme` and `data-resolved-theme` (`light` | `dark`)
    on `<html>`. `useTheme()` persists `maxtokens:theme` (`system` | `light` |
    `dark`) in `localStorage`, syncs live across both windows via the browser
    `storage` event, and calls `set_theme` to sync the native Windows title bar.
  - `ui/src/data/prefs.ts`: `useDisplayPrefs()` persists
    `maxtokens:flyout-mode` (`detailed` | `compact`) and
    `maxtokens:quota-metric` (`left` | `used`) in `localStorage` and syncs live
    between the flyout and Settings via `storage`.
- Views: `components/flyout/` (`AppBar` with Refresh, Left/Used toggle,
  Settings, and Detailed/Compact tabs; `ProviderList` with `DetailedSection`,
  `CompactRow`, and `ProviderDetail` drill-in; `ProviderIcon`; `EmptyState`;
  `UpdatePrompt`; `NotInApp`) and `components/settings/` (`SettingsPage`,
  `Providers`, `KeyEditor`, `Appearance`, `About`). Colours come from tokens
  only — no `dark:` pairs to keep in sync.
- **Icons**: `tools/gen_icon.py` (Python stdlib only) generates
  `assets/icon.png` (dark charcoal rounded tile with blue capacity gauge,
  amber limit dot, and 4-point spark) and `assets/tray.png` (unboxed
  full-bleed tray silhouette embedded in `src-tauri/src/app.rs`). Platform
  icons under `src-tauri/icons/` are regenerated via
  `npx tauri icon assets/icon.png -o src-tauri/icons`.

**Adding a component:** `cd ui && npx shadcn@latest add <name>` (it reads
`components.json`; no `init`) writes `src/components/ui/<name>.tsx`. Then
make it ours: replace its `import { cn } from "cn"` (a package the CLI adds —
`npm uninstall cn`) with `@/lib/utils`; any `lucide-react` icon with one from
`@/components/fluent/icons`; its sizes, radii and focus with the ones
`button.tsx` / `input.tsx` use; and, where it animates, `tw-animate-css`'s
`animate-in` with `motion-safe:animate-fade-in` here. Take only what a view
uses — the Radix tooltip (popper, dismissable layer) is ~48 kB of the
bundle, the icons ~6 kB.

## Distribution & updates

Same pattern as linkport and pound (same author): **the portable exe is the
install unit and the official installer is the upgrader**; the tray app's
"update" action just runs it.

- **Release flow:** bump `[workspace.package] version` in `Cargo.toml`,
  commit to `main`, `git tag -a vX.Y.Z -m "<notes>"` (the tag body becomes the
  release notes; annotated tags only — `release.yml` re-fetches the tag object
  and fails on a lightweight tag or a message under 80 bytes),
  `git push origin vX.Y.Z`. `.github/workflows/release.yml`
  builds on `windows-latest` **MSVC** with the static CRT
  (`RUSTFLAGS=-C target-feature=+crt-static`: user machines may lack the VC++
  redistributable), refuses an exe that imports a DLL we do not ship
  (`tools/check_dll_imports.py` — an allowlist of Windows system DLLs, exact
  names, plus `api-ms-win-*`/`ext-ms-*` API sets; VCRUNTIME140/MSVCP140,
  WebView2Loader from a mingw build or any third-party DLL fails the job;
  its parser and allowlist are unit-tested on synthetic PEs, stdlib
  `unittest`, `python3 -m unittest discover -s tools/tests`, run in ci.yml),
  packages with `tools/package.py` (Python's `zipfile`; the
  `tar` on a Windows runner under `shell: bash` is GNU tar and does not make
  zips; the archive is read back with `testzip()`), and publishes
  `maxtokens-<version>-win64.zip` (the exe + LICENSE + README),
  `SHA256SUMS.txt` and the notes. It fails when the tag does not equal the
  workspace version, and is idempotent on a re-pushed tag. No NSIS, no
  `tauri-action`: the exe is built with `npx tauri build --no-bundle`
  (root `npm ci` first) — **never a plain `cargo build`**, which leaves
  the `tauri` crate in dev mode so the panel loads `localhost:5173` instead
  of the embedded `ui/dist` (v0.1.0's "localhost refused to connect"); the
  job greps the exe for the UI's hashed asset name to catch a repeat.
- **Release notes style:** the annotated tag message is published directly as
  the GitHub release notes. Keep it strictly factual and user-facing, using
  standard sections (`## Added`, `## Changed`, `## Fixed`, `## Removed`) as
  applicable. Do **not** include reasons why a choice was made, root-cause
  post-mortems, design-inspiration or internal labels, rough-edge disclaimers,
  or install/upgrade one-liners (already in `README.md`).
- **Install / upgrade** (PowerShell 7, no admin, `%LOCALAPPDATA%\MaxTokens`,
  Start Menu shortcut, starts the app):
  `irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 | iex`
  — the same command upgrades in place (the new exe is copied beside the old
  one and renamed over it). **Uninstall:** the same with `uninstall.ps1`; it
  only acts on a folder that holds `maxtokens.exe`, so an install made with
  `-InstallDir` needs the same `-InstallDir` again and an explicit folder
  without the exe is reported and left alone. Windows PowerShell 5.1 cannot
  `iex` a script with a `param()` block: the README carries the file form for
  it. Options: `-Version`, `-DownloadUrl` (https only), `-InstallDir`,
  `-Force`, `-AddToPath`, `-NoLaunch`, `-SkipChecksum` (header of
  `tools/install.ps1`). `GITHUB_TOKEN` is only ever sent to GitHub hosts.
- **The asset name `maxtokens-<version>-win64.zip` and `SHA256SUMS.txt` are a
  contract** between `release.yml`, the installer and the README: change all
  three together. The installer refuses a zip whose SHA-256 is not in the
  release's `SHA256SUMS.txt`.
- **In-app update** (`src-tauri/src/update.rs`): on startup (constant
  `CHECK_UPDATES`, 3 s after the tray is up) and from the tray's "Check for
  updates", `GET api.github.com/repos/butageek/maxtokens/releases/latest`
  (the existing `ureq` agent, `User-Agent: maxtokens/<version>`) → `tag_name`.
  `is_newer` is strict: exactly three numeric parts, `v` optional, anything
  else (garbage, a prerelease suffix) is "not newer" — a bad tag is never
  installed. A newer tag adds **Install update vX.Y.Z** to the tray menu;
  clicking it spawns `pwsh -NoProfile -NonInteractive -ExecutionPolicy
  Bypass -Command <download tools/install.ps1 with irm -UseBasicParsing, run
  it as a file>` (`pwsh` from PATH or `%ProgramFiles%\PowerShell\7`, else the
  absolute Windows PowerShell 5.1 — always an absolute path, never a bare
  name), stdout+stderr appended to `%LOCALAPPDATA%\MaxTokens\update.log`. The
  installer stops this process at its replace step and relaunches it; **if the
  installer exits while we are still alive it gave up** (download failed, …),
  or it could not be spawned at all: either way the state becomes
  `InstallFailed`, the item stays (retry) and the status line points at the
  log, which carries the reason. Installing is never automatic. "Releases
  page" opens the browser (`tauri-plugin-opener`).
- **Clean stop of a tray app:** `CloseMainWindow` cannot reach one (the only
  window is a hidden flyout, and hides again on close), and a force-killed
  tray app leaves a ghost icon. So release builds register `tauri-plugin-single-instance`
  (debug builds do not, so a running installed MaxTokens never swallows
  `npm run app:dev`): a second launch hands its argv to the running instance
  and exits — `maxtokens.exe --quit` makes it quit like the tray's Quit, anything
  else (Start menu) opens the flyout. The installer and uninstaller send
  `--quit` first, terminate after a 5 s grace period (`-Force` skips the wait).
- **Script gotchas** (linkport's, still true here): GUI-subsystem exes need
  `Start-Process`, not the call operator; `Write-Host` lands on stdout when
  redirected (that is what `update.log` captures) — never *pipe* the installer's
  output, this process is gone before it finishes; profiles with dots in the
  name get 8.3 short-form TEMP/LOCALAPPDATA (canonicalize with
  `Resolve-Path`/`GetFolderPath`, use `-LiteralPath`, guard cleanup with
  try/catch); the user PATH is read/written through the registry API so its
  REG_EXPAND_SZ kind and `%VAR%` entries survive.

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

When a provider changes its API: write the new shape as a **synthetic**
fixture first, make the parser test fail, then fix the parser. Fixtures are
hand-written — no captured responses, no account ids. Nothing in `cargo test`
opens a socket (mock transport) or reads a key variable.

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
items only — no rationale, post-mortems, or install commands; details under
"Distribution & updates").

**Never windows-gnu/mingw**: mingw cannot link the static WebView2Loader;
the exe dies at startup with STATUS_DLL_NOT_FOUND on user machines (pound's
lesson). The gnu target on the dev box is for `cargo check`/`clippy` only —
never a release from it. The tag must equal `[workspace.package] version`.

Releasing is the owner's call: an agent never tags, never publishes.
