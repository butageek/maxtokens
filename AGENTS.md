# AGENTS.md — MaxTokens playbook

Notes for humans *and* AI coding agents. Same conventions as
[pound](https://github.com/butageek/pound) and
[linkport](https://github.com/butageek/linkport) (same author): Windows-first,
direct to `main`, no PRs. Keep it an MVP.

## What this is

A system-tray app (Rust, Tauri 2) showing how much of each AI coding-plan
quota is left and when it resets — OpenCode Go and z.ai GLM Coding Plan
(`api.z.ai`, international only) at launch — plus a CLI (`maxtokens-cli --json`)
with the same data. Windows first; macOS/Linux later.

| Layer | Where | Rule |
|---|---|---|
| Core | `crates/usage-core/src/` | `model.rs` (`Provider`, `QuotaWindow`, `Usage` — the serde JSON is the contract the CLI prints and the UI renders), `provider.rs` (`trait Provider { id; usage }`; an `Unconfigured` slot fails with the "set <VAR>" hint, no network), `providers/` (one adapter per service; parsers are free functions tested from `fixtures/*.json`), `http.rs` (ureq, `User-Agent: maxtokens/<version>`; `testing::MockHttp` for tests), `keys.rs` (env vars), `scheduler.rs` (one thread per provider, last good reading kept). |
| CLI | `crates/usage-cli/` | Binary `maxtokens-cli`: `--json`, `--watch [--interval N]`, `--provider ID`. Exit 0 all answered · 1 a provider failed · 2 no key variable set. |
| App | `src-tauri/` | Crate `maxtokens`. `host.rs` (env keys → scheduler, tooltip/menu text; no Tauri types) and `app.rs` (tray, hidden panel toggled by click, UI thread). |
| UI | `ui/` | Vite + React + TypeScript + Tailwind v4, `react`/`react-dom` only. Reads `window.__MAXTOKENS__` (injected by the app) or a mock. `npm run build` → `ui/dist`. |

## Keys

Environment variables only — no config file, no credential store:
`OPENCODE_GO_API_KEY` (opencode.go) and `ZAI_API_KEY` (api.z.ai;
`ZAI_API_BASE` overrides the host). The China site (`open.bigmodel.cn`) is out
of scope — international only. A provider is queried when its variable is set.
Windows: `setx ZAI_API_KEY <key>` then a new terminal.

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
cd ui && npm ci && npm test && npm run build && cd ..
cargo clippy --target x86_64-pc-windows-gnu -p maxtokens --all-targets -- -D warnings
cargo run -p usage-cli -- --json                   # maxtokens-cli, reads the *_API_KEY variables
npm ci && cd ui && npm ci && cd .. && npm run app:dev      # tray app (Windows)
```

No host smoke test: the first real run happens on a Windows machine with a
CI-built artifact. Everything below the shell is unit-tested.

## Rust → UI bridge

The UI thread evaluates `window.__MAXTOKENS__ = <Usage[]>;
window.dispatchEvent(new Event('maxtokens:usage'))` whenever the readings
change; `ui/src/data/source.ts` listens and falls back to demo data, so
`npm run dev` in `ui/` shows the panel without Rust.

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
- Keys live in environment variables only; never in files, args or logs.

## Release

Deferred: CI only until there is an installable build. When a release
workflow returns it must build on `windows-latest` **MSVC** with
`tauri-apps/tauri-action` — never windows-gnu (mingw cannot link the static
WebView2Loader; STATUS_DLL_NOT_FOUND on user machines — pound's lesson) — and
the tag must equal `[workspace.package] version`.
