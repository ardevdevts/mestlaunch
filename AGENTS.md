# Agent Guide

Mestlauch is a Windows-first keyboard launcher built with [Rune](https://github.com/anomalyco/rune) (Rust). This file explains how coding agents can build, run, and inspect the app without touching the user's real profile, hotkeys, clipboard, focus, or system state.

## Do not run or drive the app

Do not launch the app or drive its UI (`--agent`, Rune `--snap` / `--tree` / `--script`, screenshots, synthetic clicks or keys) unless the user explicitly asks you to. Verify changes with `cargo check` and `cargo test` only. Rune headless tests under `src/palette/tests.rs` render the real views and exercise keyboard, clipboard, modal, and settings-window flows through `cargo test`. The run and tooling recipes below are reference documentation for when the user asks for them.

## Safe run recipe

Always run the app in agent mode with an isolated profile:

```powershell
cargo build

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
- Creates the palette window hidden and unfocused.
- Dry-runs platform effects: opening apps/URLs, revealing paths, system actions (including Lock Screen), clipboard writes, and paste-to-window are logged as `mestlauch[agent]: skipped ...` instead of executed.
- Refuses to start if the data dir resolves to the real `%APPDATA%\Mestlauch` profile.
- Takes a per-profile single-instance lock; a second instance for the same data dir exits with an error.

Never run the app without `--agent` while the user is working, and never point `--data-dir` at `%APPDATA%\Mestlauch`.

## Rune headless tooling

Rune's headless commands work in debug builds and render the same views without a display server or a visible window:

```powershell
target\debug\mestlauch.exe --agent --snap out.png --settle
target\debug\mestlauch.exe --agent --tree tree.json
target\debug\mestlauch.exe --agent --script steps.json
```

Useful element keys (Rune element `.key(...)`) include:

- `search-input` — root search / clipboard search field (focused on launch).
- `results-list`, `entry-row-0`, `entry-row-1`, ... — root search results.
- `action-search-input`, `action-list`, `action-row-0`, ... — action panel (`Ctrl+K`).
- `menu-button` — opens Settings.
- `settings-root`, `settings-tab-0`, `settings-tab-1`, ... — Settings window and tabs.
- `settings-list`, `settings-entry-0`, ... — Commands & Shortcuts list.
- `app-settings-list`, `app-settings-row-0`, ... — Applications list.
- `clipboard-header`, `clipboard-list`, `clipboard-row-0`, ... — Clipboard History.
- `clipboard-back`, `clipboard-filter-button`, `clipboard-primary-action` — Clipboard controls.

The palette window stays hidden in agent mode. Do not enable network, tray, or shortcut work in agent or headless runs.

## Build and repo hygiene

- Work in a git worktree, not the user's dirty checkout, and use a separate `CARGO_TARGET_DIR` per worktree/agent so builds do not collide with the user's.
- A running `target\debug\mestlauch.exe` locks the exe on Windows. Copy the binary to a scratch directory before launching it if you need to rebuild while it runs.
- `cargo test` runs the pure core tests plus Rune headless view tests and needs no app launch.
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

Single-context layout: `GLOSSARY.md` at the repo root is the canonical vocabulary. No ADRs or spec files in the codebase — architectural decisions and specs live in Linear (see Issue tracker above). See `docs/agents/domain.md`.
