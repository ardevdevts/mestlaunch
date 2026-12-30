# Agent Guide

Mestlauch is a Windows-first keyboard launcher built with GPUI Kit (Rust). This file explains how coding agents can build, run, and drive the app without touching the user's real profile, hotkeys, clipboard, focus, or system state.

## Do not run or drive the app

Do not launch the app or use the GPUI Kit UI driver (`--agent`, `GPUI_KIT_DRIVER`, screenshots, synthetic clicks or keys) unless the user explicitly asks you to. Verify changes with `cargo check` and `cargo test` only. The run and driver recipes below are reference documentation for when the user asks for them.

## Safe run recipe

Always run the app in agent mode with an isolated profile:

```powershell
# Build a debug binary with the gpui-kit UI driver enabled.
cargo build --features agent-driver

# Run isolated. Defaults to %TEMP%\mestlauch-agent as the data dir.
target\debug\mestlauch.exe --agent

# Or pick a dedicated profile directory.
target\debug\mestlauch.exe --agent --data-dir C:\Users\me\AppData\Local\Temp\mestlauch-agent-1
```

`--agent` (or `MESTLAUCH_AGENT=1`) does all of the following:

- Uses an isolated profile: `settings.json`, `clipboard.json`, `clipboard/`, and `exports/` live under the data dir instead of `%APPDATA%\Mestlauch`.
- Does not register global hotkeys, so it cannot steal `alt+space` or rewrite the launcher hotkey.
- Does not add a system tray icon.
- Does not start the clipboard watcher or capture the current clipboard.
- Creates the palette window hidden and unfocused, and never calls `SetForegroundWindow`.
- Dry-runs platform effects: opening apps/URLs, revealing paths, system actions (including Lock Screen), clipboard writes, and paste-to-window are logged as `mestlauch[agent]: skipped ...` instead of executed.
- Refuses to start if the data dir resolves to the real `%APPDATA%\Mestlauch` profile.
- Takes a per-profile single-instance lock; a second instance for the same data dir exits with an error.

Never run the app without `--agent` while the user is working, and never point `--data-dir` at `%APPDATA%\Mestlauch`.

## Driving the UI

Debug builds compiled with `--features agent-driver` include the gpui-kit driver. Start it with `GPUI_KIT_DRIVER` set to `stdin` or to a named-pipe path:

```powershell
$env:GPUI_KIT_DRIVER = "socket:C:\Users\me\AppData\Local\Temp\mestlauch-agent.sock"
target\debug\mestlauch.exe --agent
```

On Windows `socket:<path>` listens on `\\.\pipe\<path with / for \>` and only the current user can open it. Commands are one per line; each gets a one-line JSON reply:

```text
windows
find id:results-list
type calc
find id:entry-row-0
click id:entry-row-0
key enter
screenshot C:\Users\me\AppData\Local\Temp\mestlauch-shot.png
quit
```

Useful selectors and IDs:

- `id:search-input` — search box container (the search input is focused on launch, so `type` works immediately).
- `id:results-list`, `id:entry-row-0`, `id:entry-row-1`, ... — root search results.
- `id:action-list`, `id:action-row-0`, ... — action panel (`Ctrl+K`).
- `id:menu-button` — opens Settings.
- `id:settings-tab-0`, `id:settings-tab-1`, ... — Settings tabs.
- `id:settings-list`, `id:settings-entry-0`, ... — Commands & Shortcuts list.
- `id:app-settings-list`, `id:app-settings-row-0`, ... — Applications list.
- `id:clipboard-list`, `id:clipboard-row-0`, ... — Clipboard History.
- `id:clipboard-back`, `id:clipboard-filter-button`, `id:clipboard-primary-action` — Clipboard controls.

The driver is debug-only unless the `driver-in-release` feature is enabled (do not enable it in release builds). It injects events in-process, so it does not move the system pointer or use `SendInput`. The palette window stays hidden in agent mode; screenshots come from GPUI's offscreen renderer.

## Build and repo hygiene

- Work in a git worktree, not the user's dirty checkout, and use a separate `CARGO_TARGET_DIR` per worktree/agent so builds do not collide with the user's.
- A running `target\debug\mestlauch.exe` locks the exe on Windows. Copy the binary to a scratch directory before launching it if you need to rebuild while it runs.
- `cargo test` runs the pure core tests and needs no app launch.
- Do not commit scratch profiles, screenshots, or logs.

## Long-running commands

On this device, Capy's `wait` tool can park a turn without waking until a user message arrives. Avoid `wait` for long-running commands:

- Run the command in the foreground with a generous timeout. If it finishes within the 60-second yield window, the tool returns directly.
- If the tool yields an operation id, keep the turn active and poll `tools.operation.get` with short server-side sleeps (for example `await sleep(15000)` inside `execute`) until it completes.
- Do not poll with foreground `sleep` commands: they block the device helper and delay the background command.

## Agent skills

### Issue tracker

Issues live in Linear (`linear.app/ardevdts`), operated with the T3 issue tools. See `docs/agents/issue-tracker.md`.

### Triage labels

Five default triage labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout: `GLOSSARY.md` at the repo root and `docs/adr/`. See `docs/agents/domain.md`.
