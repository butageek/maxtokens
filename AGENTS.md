# AGENTS.md — MaxTokens playbook

Notes for humans *and* AI coding agents. Same conventions as
[pound](https://github.com/butageek/pound) and
[linkport](https://github.com/butageek/linkport) (same author): Windows-first,
direct to `main`, no PRs. Keep it an MVP.

## What this is

A system-tray app (Rust, Tauri 2) showing how much of each AI coding-plan
quota is left and when it resets — OpenCode Go and z.ai GLM Coding Plan
(`api.z.ai`, international only) at launch — in a small window and the tray,
plus a CLI (`maxtokens-cli --json`) with the same data. Windows first;
macOS/Linux later.

| Layer | Where | Rule |
|---|---|---|
| Core | `crates/usage-core/src/` | `model.rs` (`Provider`, `QuotaWindow`, `Usage` — the serde JSON is the contract the CLI prints and the UI renders), `provider.rs` (`trait Provider { id; usage }`; an `Unconfigured` slot fails with the "set <VAR>" hint, no network), `providers/` (one adapter per service; parsers are free functions tested from `fixtures/*.json`), `http.rs` (ureq, `User-Agent: maxtokens/<version>`; `testing::MockHttp` for tests), `keys.rs` (env vars), `keystore.rs` (`trait KeyStore`; env-first `resolve`; `MemoryStore` for tests; `CredentialStore` = the `keyring` crate behind the `keyring` feature, which only the app crate enables), `scheduler.rs` (one thread per provider, last good reading kept). |
| CLI | `crates/usage-cli/` | Binary `maxtokens-cli`: `--json`, `--watch [--interval N]`, `--provider ID`. Exit 0 all answered · 1 a provider failed · 2 no key variable set. Env keys only. |
| App | `src-tauri/` | Crate `maxtokens`. `host.rs` (keys → scheduler, rebuilt when a key changes; one-off key tests; tooltip/menu text; no Tauri types), `update.rs` (GitHub `releases/latest` check + in-place upgrade through `tools/install.ps1`; pure parts unit-tested), `commands.rs` (the page's typed commands) and `app.rs` (tray, the window, events to the page, updater wiring). |
| UI | `ui/` | Vite + React + TypeScript + Tailwind v4, `react`/`react-dom`/`@tauri-apps/api` only. Typed IPC in `src/ipc.ts`: `get_usage` on load, then the `maxtokens:usage` / `maxtokens:update` events. `npm run build` → `ui/dist`. |

## Keys

Two sources, one order — environment first, then the OS credential store
(`keystore.rs`):

- Environment variables: `OPENCODE_GO_API_KEY` (opencode.go) and `ZAI_API_KEY`
  (api.z.ai; `ZAI_API_BASE` overrides the host). The China site
  (`open.bigmodel.cn`) is out of scope — international only. Windows:
  `setx ZAI_API_KEY <key>` then a new terminal. **The CLI reads these only.**
- The app's settings view (gear in the header): paste a key, **Test** (one
  request, nothing saved), **Save** → the OS credential store through the
  `keyring` crate (Windows Credential Manager; service `maxtokens`, account =
  provider id). `set_key` / `remove_key` rebuild the scheduler's jobs, so the
  new key is polled right away. A provider whose variable is set shows
  "environment" with the field disabled, and `set_key` refuses it: the
  variable wins.

The store is `usage-core`'s `keyring` feature — off by default (the CLI and
the Linux gates never compile it), on in `src-tauri/Cargo.toml`. Tests use
`MemoryStore`; nothing in `cargo test` touches a real credential store. Had
`keyring` broken the Windows build or the gnu-target check, the fallback was
a `%APPDATA%\maxtokens\config.toml` — it did not (only `advapi32.dll`, on the
release gate's allowlist).

## Window rules

`tauri.conf.json` makes the panel a real window: native title bar
(`decorations: true`, minimize + close, no maximize), `resizable`, 420×640
(min 340×420), centered the first time. `tauri-plugin-window-state`
(SIZE | POSITION only) restores where the user left it from
`%APPDATA%\com.butageek.maxtokens\.window-state.json` and saves it on exit.
It opens on every launch (the empty state's **Add API key** is the first-run
path); the close button **hides** it to the tray — the app keeps running, Quit
is only in the tray menu (one-line comment at the `CloseRequested` handler).
Tray left-click toggles it (hide only when it is the focused window, else
show); the tray menu's Open, a second launch and the Start menu always show.
The popover-era blur-hide is gone.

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

The app crate's own tests (`cargo test -p maxtokens`: tray text, updater
state machine, version compare, the reconfiguring host and its key tests over
a fake transport) need the Windows job in CI — or a Linux box with webkit2gtk. The PowerShell scripts have no runtime on the dev box
either; on Linux they can be syntax-checked and dry-run with a portable
`pwsh` (pass `-InstallDir` so everything stays in one folder). CI's Windows
job parses both scripts (`Parser::ParseFile`, fail on errors) and lints the
app crate in the release profile too — the single-instance/`--quit` path
only exists under `not(debug_assertions)`.

## Rust → UI bridge

Typed both ways (`ui/src/ipc.ts` ↔ `src-tauri/src/commands.rs`). The page
starts with `get_usage` (a `Snapshot`: the `Usage[]` plus the startup error)
and `get_keys` / `get_update_state`; after that the shell emits
`maxtokens:usage` (a `Snapshot`, whenever the readings move) and
`maxtokens:update` (the updater state) as Tauri events. The other commands:
`refresh`, `set_key`, `remove_key`, `test_key` (one request on a blocking
thread; a rejected key is an answer, not a failed command),
`open_releases_page`, `check_for_updates`, `install_update`. Keys travel one
way: the page only ever learns *whether* one is saved (`KeyInfo`).

Outside the shell the page invents nothing: plain `vite dev` says it runs
inside MaxTokens; `MAXTOKENS_DEMO=1 npm run dev` (in `ui/`) adds the mock
(`src/data/demo.ts`, with `#empty`, `#env`, `#update`, `#settings` URL flags)or laying the panel out — a production build tree-shakes it away.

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
  window is hidden, and hides again on close), and a force-killed tray app
  leaves a ghost icon. So release builds register `tauri-plugin-single-instance`
  (debug builds do not, so a running installed MaxTokens never swallows
  `npm run app:dev`): a second launch hands its argv to the running instance
  and exits — `maxtokens.exe --quit` makes it quit like the tray's Quit, anything
  else (Start menu) shows the panel. The installer and uninstaller send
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
annotated tag's message as notes. Details under "Distribution & updates".

**Never windows-gnu/mingw**: mingw cannot link the static WebView2Loader;
the exe dies at startup with STATUS_DLL_NOT_FOUND on user machines (pound's
lesson). The gnu target on the dev box is for `cargo check`/`clippy` only —
never a release from it. The tag must equal `[workspace.package] version`.

Releasing is the owner's call: an agent never tags, never publishes.
