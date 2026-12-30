# Mestlauch — Project Spec (Overview)

A fast, keyboard-first desktop launcher built with GPUI Kit (Rust), inspired by Raycast and
Tinycast. Everything ships in-tree: there is no runtime plugin system, but every capability is
written as an **inline plugin** that plugs into one shared core and follows the same UI, action,
and hotkey conventions.

**Platform:** Windows-first with Linux support. OS effects sit behind platform modules so other
platforms can be added later; Windows and Linux implementations are built today.

## 1. Product model

- **Root Search** — one search bar and one result list. Results come from commands, applications,
  and features that contribute inline results. Results are grouped into sections by entry kind.
- **Commands** — the unit of functionality. Each command has an id, title, subtitle, icon,
  keywords, optional alias, optional default hotkey, optional arguments, and either a headless
  handler or a view.
- **Views** — commands render with shared palette views (List, Detail, Form; Grid later) on a
  navigation stack with push / pop / pop-to-root.
- **Actions** — every selectable item exposes contextual actions grouped into sections. The
  first action is the primary action (`Enter`). `Ctrl+K` opens the Action Panel, typing filters
  actions, actions can open submenus, and shortcuts are shown and dispatchable.
- **Hotkeys & aliases** — one global launcher hotkey, per-command global hotkeys, in-app
  shortcuts, an inline recorder with conflict detection, and aliases that prioritize commands
  in Root Search.
- **Settings** — a dedicated Settings UI (General, Commands & Shortcuts, Applications, About)
  backed by a persisted settings file.
- **Personalization** — favorites, disable command/app, reset ranking, and persisted settings.
- **Clipboard History** — a dedicated command and layout that records copied text, links, emails,
  colors, images, and files; supports search, type filters, previews, pinning, renaming, pasting
  (including plain text), copying, deleting by time window, clearing, and saving to a file. History
  is persisted with configurable retention, item limit, ignored apps, confidential-content
  filtering, and a primary action preference.

## 2. Results & entries (Tinycast standards)

- **Entry kinds are the single source of truth.** Every result is an `Entry` with a `Kind`
  (application, command, system action, quicklink, …). The kind carries a descriptor: label,
  section title, open verb, whether it can be hidden from search, and rank priority. Nothing
  re-derives a category by sniffing an id.
- **Sections follow kinds.** Root Search groups rows under section headers; headers never consume
  a selection index. The flat selection index always matches the visible row order.
- **Search profiles are built once per index change**, not per keystroke: name, alternate titles,
  subtitle, keywords, and owner. Matching uses folded fuzzy tiers (exact, prefix, word start,
  substring, subsequence) with name vs. owner weighting.
- **Ranking priority:** exact alias → alias prefix → fuzzy title score → subtitle/keyword match →
  frecency. Aliases use strict prefix matching, not fuzzy matching.
- **Frecency** is a decaying score: each open adds weight, the score halves every 10 days and
  never drops below 1. Recent search terms (bounded count and age) steer ranking for the queries
  that opened an entry.
- **Applications:** the app index scans Windows Start Menu / desktop app locations and keeps
  distinct executable paths. Copies sharing an identity share aliases, visibility, ranking,
  favorites, and hotkeys; the representative appears in Favorites/Suggestions while other copies
  stay in ordinary results. Version/path subtitles distinguish copies. `Enter` opens the selected
  path. App-wide operations act on the shared identity.
- **Visibility is a master switch per kind**, gating both results and hotkeys. Disabled entries
  disappear from Root Search and their hotkeys stop firing.
- **Hotkeys share one binding model** across launcher, commands, and apps: persistence, conflict
  lookup, dispatch, recorder, and keycap rendering all read and write the same binding type.

## 3. Architecture

Four layers, inspired by Tinycast's separation of decisions, effects, state, and views:

1. **Pure core** — entry/command/action/feature models, fuzzy matching, ranking, frecency,
   hotkey parsing and conflict detection, settings schema. No GPUI or OS I/O; unit-testable.
2. **Services** — all OS effects behind traits: global hotkey registration, launching apps/files,
   clipboard, storage, clock, app scanning. Windows implementations live in `platform/windows/`.
3. **State** — GPUI entities and stores owned by a single composition root (`AppCore`), which
   wires registries, services, and the palette controller.
4. **Views** — thin GPUI Kit components. The shared palette shell and design system own the
   chrome; features supply data and actions, not bespoke UI.

## 4. Proposed layout

```
src/
  main.rs          app entry, window setup, init
  app/             AppCore composition root, lifecycle, settings
  core/            Entry, Kind, Command, Feature, Action, view models (pure)
  search/          query parsing, fuzzy match, ranking, frecency
  hotkeys/         keybinding model, global manager, recorder, conflicts
  actions/         action registry, panel model, dispatch
  palette/         palette window, search input, result list, action panel, navigation
  settings/        Settings UI (General, Commands & Shortcuts, Applications, About)
  features/        inline plugins, one folder each (applications/, calculator/, ...)
  platform/        OS shims (hotkeys, launch, clipboard, storage, app scan)
  storage/         JSON persistence
  ui/              shared design system (rows, keycaps, icons, theme)
```

## 5. Inline plugin contract

Each feature is a module implementing a `Feature` trait:

- `id()` and metadata
- `commands() -> Vec<Command>` — commands contributed to Root Search and to hotkey/alias config
- `entries(query, ctx) -> Vec<Entry>` — optional inline results in Root Search
- `actions_for(entry, ctx) -> Vec<Action>` — optional contextual actions
- `render(command, ctx) -> View` — optional custom command view

The core owns everything cross-cutting: palette shell, search input, list rendering, action
panel, hotkey registration, navigation, toasts, persistence, and ranking. Features declare
commands, entries, actions, and views using shared primitives. Registration is compile-time in
`AppCore` — no dynamic loading and no scripting runtime.

## 6. Key flows

- **Open palette:** global hotkey shows/focuses the window on Root Search.
- **Search:** query → entry index (commands, apps, feature providers) → rank → sections.
- **Run:** `Enter` runs the primary action (execute command, open view, launch app, or run item
  action).
- **Action Panel:** `Ctrl+K` opens actions for the selection; filter, choose, submenu, execute.
- **Command view:** pushed onto the navigation stack; `Esc` goes back; pop-to-root shortcut.
- **Configure:** Action Panel → Set Hotkey / Set Alias → recorder or input → persist → registries
  update immediately.
- **Settings:** dedicated Settings UI edits the same stores the palette reads.

## 7. MVP milestones

- **M1 — Shell:** palette window, search input, result list with sections, keyboard navigation,
  navigation stack, theme.
- **M2 — Entries & features:** entry/kind model, command registry, inline feature contract,
  applications index, and first built-in features (calculator, web search, open URL, system
  actions).
- **M3 — Actions:** action model, Action Panel with sections, search, submenus, shortcuts,
  primary/secondary actions.
- **M4 — Hotkeys & aliases:** global launcher hotkey, per-command hotkeys, recorder with
  conflict detection, alias editing, persistence.
- **M5 — Settings & ranking:** Settings UI, frecency, favorites, disable/reset, settings file,
  tests.
- **M6 — Clipboard History:** Windows clipboard listener, text/link/email/color/image/file capture,
  dedicated list + preview layout, search and type filters, action panel, pin/rename/delete/clear,
  paste and copy, persistence, and Clipboard settings.

## 8. Non-goals for now

Runtime plugins/extensions, an extension store, scripting, cloud sync, AI, file indexing,
window management, and mobile/web targets. These can arrive later as features without changing
the core contract.
