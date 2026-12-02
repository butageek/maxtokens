# MaxTokens

> See your limits before you hit them.

MaxTokens is a cross-platform system-tray app (Rust) that shows how much of each AI coding-plan quota is left and when it resets — the 5-hour, weekly and monthly windows, the shared allowance pools, and the pace you are burning through them — in one glance from the tray.

Windows first; macOS and Linux are planned. Providers at launch: z.ai GLM Coding Plan (international and China sites) and OpenCode Go, with more adapters to follow.

## Status

Project scaffold in progress. Nothing to install yet.

## Design notes

- Rust core with one provider adapter per service, each parser tested from saved JSON fixtures — the part that rots when providers change their APIs is the part that is cheapest to test.
- Tauri 2 shell: tray, popover panel, notifications, autostart, updater.
- Vite + React + TypeScript + Tailwind UI, client-only.
- Secrets live in the OS credential store (Windows Credential Manager; Keychain and libsecret later), never in plain files.
- A CLI (`maxtokens --json` / `--watch`) exposes the same data for terminals and automations.

## License

MIT
