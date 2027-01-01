# Mestlauch

Mestlauch is a keyboard-first desktop launcher (Windows first, with Linux support) for searching and running built-in capabilities from one palette. Every capability ships in-tree as a built-in **Feature**; there is no runtime plugin system.

## Launcher

**Palette**:
The launcher window, toggled by the **Launcher Hotkey**, hidden when not in use.
_Avoid_: main window, home screen

**Root Search**:
The default **Palette** view: one search bar over one sectioned **Entry** list, the home surface of the launcher.
_Avoid_: home, main menu

**Entry**:
A single selectable result in **Root Search** — an application, a **Command**, a **System Action**, a **Query Result**, or a **Calculator** answer.
_Avoid_: result item, row (a row is only how an entry is rendered)

**Entry Kind**:
The category of an **Entry**. The five kinds are Application, Command, System Action, Query Result, and Calculator; the kind alone determines the entry's label, section title, open verb, visibility in search, and rank priority.
_Avoid_: category, quicklink (opening a URL is a Query Result, not its own kind)

**Section**:
A group of entries under a kind header in **Root Search**. Headers are not selectable; the visible order of entries defines the selection order.
_Avoid_: group, category header

**Command**:
The unit of functionality contributed by a **Feature**, with an id, title, subtitle, keywords, and icon, and either a **Command View** it opens or an **Action** it runs. Running a command from **Root Search** uses its primary action.
_Avoid_: feature, builtin (the Feature contributes the command)

**Feature**:
An inline, compile-time-registered built-in capability that plugs into the shared core and contributes **Commands**, **Entries**, and **Actions** following the same conventions. The shipped features are Applications, System Actions, Calculator, Web Search, Settings, Clipboard, Emoji, and Files.
_Avoid_: plugin, extension (there is no runtime loading or extension store)

**Command View**:
A destination a **Command** opens: Settings (at a chosen tab), Clipboard History, Files, or the Emoji Picker. There is no generic List, Detail, Form, or Grid view beyond these built-in destinations.
_Avoid_: page, screen, view stack (the palette swaps views; features do not push arbitrary views)

**Action**:
A selectable operation an **Entry** or **Command** exposes, with a title, a section, an optional in-app shortcut hint, optional child actions (submenus), and a dangerous flag for destructive operations.
_Avoid_: menu item, button

**Primary Action**:
The first **Action** of an entry — the one `Enter` runs. Every selectable entry has exactly one.
_Avoid_: default action, open action

**Action Panel**:
The filterable panel opened with `Ctrl+K` for the selected entry, listing its **Actions** and submenus.
_Avoid_: context menu, more-actions menu

## Search and ranking

**Search Profile**:
The normalized search-facing text built once for an **Entry**: its name, plus alternate titles, keywords, subtitle, and owner as lower-weighted aliases. Matching runs against the profile, never against the rendered row.
_Avoid_: search index (entries are matched in memory; nothing is indexed on disk)

**Alias**:
A user-assigned strict name for one entry (by **Preference Key**) that prioritizes that entry in **Root Search** on exact or prefix match. An alias is not a **Hotkey** and is not one of the entry's built-in alternate titles or keywords.
_Avoid_: nickname, shortcut

**Frecency**:
A per-entry usage score that decays over time (halving every 10 days, never below 1) and is boosted by recent search terms that led to opening the entry. It breaks ties in ranking; it never outranks an alias or a strong title match.
_Avoid_: popularity, frequency

**Preference Key**:
The stable identity personalization attaches to — favorites, disabled state, aliases, hotkeys, and **Frecency** — distinct from an **Entry**'s instance id. Copies of the same application share one preference key (by application name).
_Avoid_: id, entry id

**Favorite**:
An entry the user has starred by **Preference Key**; favorites are surfaced ahead of ordinary results.
_Avoid_: pinned (pinned belongs to **Clipboard Items**)

**Disabled**:
An entry (by **Preference Key**) or a whole **Entry Kind** switched off in Settings: it disappears from **Root Search** and its hotkeys stop firing. Query-driven entries (Query Result, Calculator) can never be disabled.
_Avoid_: hidden (there is no separate hidden state; a kind-level opt-out is disabling the kind)

## Features

**Application**:
An installed app found by scanning the platform's app locations (Start Menu and Desktop on Windows, desktop entries on Linux), opened by path on `Enter`. Duplicate names collapse to one application sharing a **Preference Key**.
_Avoid_: app entry, program

**System Action**:
A built-in operating-system operation exposed as an entry — Open Settings, Open Task Manager (System Monitor on Linux), Open File Explorer (File Manager on Linux), Open Terminal, or Lock Screen.
_Avoid_: system command, OS action

**Calculator**:
The query-driven feature that evaluates the current query as arithmetic, unit or currency conversion, or a date/time or time-zone question, and yields a Calculator **Entry** whose primary action copies the answer. Its history and refreshed currency rates are its own persisted state, not **Settings**.
_Avoid_: calc (that is only the entry id prefix)

**Query Result**:
An **Entry** generated from the current query rather than from a pre-existing index — opening a detected URL or searching the web for the query — shown only while it matches. A query that evaluates as a **Calculator** expression yields no web Query Result.
_Avoid_: quicklink, suggestion

## Clipboard

**Clipboard Item**:
One captured copy, classified by **Clipboard Kind**, optionally pinned or renamed by the user. A Clipboard Item is not a palette **Entry**, even when it is shown beside entries in Clipboard History.
_Avoid_: clip, clipboard entry

**Clipboard Kind**:
The classification of a **Clipboard Item**: Text, Link, Email, Color, Image, or Files.
_Avoid_: type (reserved for entry and item classification generally)

**Emoji Picker**:
The command and view for browsing, searching, and using emoji. It searches names, keywords, and shortcodes across categories, applies the chosen **Skin Tone** to tone-capable emoji, surfaces recently used emoji, and pastes or copies the selected glyph. Recent emoji and skin tone are its own persisted state.

**Skin Tone**:
The user's persisted emoji skin-tone preference (Default, Light, Medium-Light, Medium, Medium-Dark, or Dark) applied to emoji that support Unicode skin-tone modifiers.

**Clipboard History**:
The command and view for browsing captured **Clipboard Items** with search and kind filters, preview, pin, rename, paste (or copy, per the user's primary-action preference), plain-text restore, delete-by-age, clear, and save-to-file. Capture honors retention, item limit, ignored apps, and confidential-content filtering from **Settings**.
_Avoid_: clipboard manager, clipboard panel (the panel is only its rendering)

## Hotkeys and settings

**Launcher Hotkey**:
The one global hotkey that toggles the **Palette** (default `Alt+Space`).
_Avoid_: main hotkey, global shortcut

**Hotkey Binding**:
The one binding model mapping a **Hotkey** to a target — toggle the launcher, run a **Command**, or open an **Entry** — shared by the launcher hotkey, per-command hotkeys, and per-application hotkeys, including conflict detection. A **Hotkey Binding** is global; the shortcut hint on an **Action** is in-app only and is not a binding.
_Avoid_: shortcut (for anything global), keybinding

**Hotkey Recorder**:
The in-palette recorder that captures a new **Hotkey** for a target and reports conflicts against existing bindings before saving.
_Avoid_: hotkey picker, shortcut editor

**Settings**:
The dedicated settings surface — five tabs: General, Clipboard, Commands & Shortcuts, Applications, and About — backed by the user's persisted settings, the same store the **Palette** reads.
_Avoid_: preferences page, config (Settings is the surface; the persisted file is its backing store)

**Agent Mode**:
The development run mode with an isolated profile (no real settings, clipboard, hotkeys, tray, or focus effects) in which platform effects are logged instead of executed. It exists so agents can build and drive the app without touching the user's machine state.
_Avoid_: test mode, dry run (dry-running is one of its effects, not the mode itself)
