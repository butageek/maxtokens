# MaxTokens

> See your limits before you hit them.

MaxTokens is a cross-platform system-tray app (Rust) that shows how much of each AI coding-plan quota is left and when it resets — the 5-hour, weekly and monthly windows, the shared allowance pools, and the pace you are burning through them — in one glance from the tray.

Windows first; macOS and Linux are planned. Providers at launch: z.ai GLM Coding Plan (international and China sites) and OpenCode Go, with more adapters to follow.

## Status

Scaffolded: a Cargo workspace with the `usage-core` library (provider adapters, scheduler, config, OS-keyring secrets), the `maxtokens` CLI, a Tauri 2 tray app crate and a Vite + React panel. `cargo test -p usage-core` passes; the tray app type-checks for the Windows target. No installable build yet — the first release appears under [Releases](https://github.com/butageek/maxtokens/releases) once a `v*` tag is pushed.

## Design notes

- Rust core with one provider adapter per service, each parser tested from saved JSON fixtures — the part that rots when providers change their APIs is the part that is cheapest to test.
- Tauri 2 shell: tray, popover panel, notifications, autostart, updater.
- Vite + React + TypeScript + Tailwind UI, client-only.
- Secrets live in the OS credential store (Windows Credential Manager; Keychain and libsecret later), never in plain files.
- A CLI (`maxtokens --json` / `--watch`) exposes the same data for terminals and automations.

## Development

See [AGENTS.md](AGENTS.md) for the playbook. The short version:

```bash
# Rust core + CLI (Linux, macOS, WSL)
cargo test --workspace --exclude maxtokens
cargo run -p usage-cli -- --help
cargo run -p usage-cli -- login zai          # store a key in the OS credential store, then:
cargo run -p usage-cli -- --json             # the normalized Usage[] for every configured provider

# Panel UI
cd ui && npm ci && npm run build             # outputs ui/dist

# Tray app (Windows; on Linux only the cross-target check works)
cargo check --target x86_64-pc-windows-gnu -p maxtokens
npm ci && npm run app:build                  # on Windows: installer under target/release/bundle/nsis
```

Providers: `opencode-go`, `zai` (api.z.ai), `zai-cn` (open.bigmodel.cn). Keys are never written to files: `maxtokens login <provider>` reads the key from stdin and stores it with the service name `maxtokens`.

## License

MIT
