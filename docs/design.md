# Mestlauch — Design Standards

## Iconography

### Colored icons for built-in surfaces

Built-in commands, actions, and panels use multi-color, Windows 11-style SVG icons. They are not tinted monochrome glyphs; each icon carries its own palette and gradients.

Colored icons are used for:

- **Built-in commands and results** — Settings, Applications, Clipboard History, Clipboard Settings, About Mestlauch, Refresh Applications, Quit Mestlauch, system actions (Windows Settings, Task Manager, File Explorer, Terminal, Lock Screen), calculator results, and web search results.
- **Settings panel** — sidebar navigation items, section headings, launcher and settings-file rows, and kind switches.
- **Clipboard panel** — clipboard type icons (text, link, email, image, files), empty states, and file preview rows.
- **Results section headers** — Favorites, Suggestions, Applications, Commands, System Actions, and Results.

### Monochrome icons

Monochrome app chrome has two sources, resolved through `ui::mono_icon(Icon)`:

1. **Rune's built-in glyphs first.** `rune_kit::glyphs` covers generic UI chrome: `LOCK`, `FOLDER` / `FOLDER_OPEN`, `STAR`, `KEYBOARD`, `INFO`, `SEARCH`, `SPARKLE`, `EYE` / `EYE_OFF`, `COPY`, `WARNING`, `CHECK`, `CLOSE`, `FILE` / `FILE_TEXT` / `FILE_IMAGE`, `CLOCK`, and `CHEVRON_DOWN` / `CHEVRON_LEFT` / `CHEVRON_RIGHT`. `src/ui/icons.rs::rune_glyph` maps core `Icon` variants to these. Never redraw an icon that Rune already provides.
2. **Mestlauch's local catalog for everything else.** Icons without a Rune glyph live in `src/ui/icons.rs` as static `rune::Icon` values. They use Mestlauch's existing outline style: a `24×24` grid, `fill="none"`, `stroke="currentColor"`, `stroke-width="2"`, round line caps and joins, and a `mestlauch-` name prefix. `ui::mono_icon` falls back to `icons::custom(Icon)` for those variants.

Usage:

- Search, chevrons, close/check/menu, favorite indicators, footer hints, and button icons use the monochrome resolver.
- **Action panel (more actions menu)** — action rows use `ACTION_ICON_SIZE` (`14`) monochrome icons and Rune Kit list rows; the entry title is a muted label and actions render as one flat list without section dividers. Dangerous actions use the red title and red monochrome icon; row height, padding, text size, icon size, and selection/hover backgrounds match regular actions.
- Application icons extracted from executables (or the monochrome fallback tile when no icon is available) stay separate from the mono catalog.

### Assets and rendering

- Colored icons live in `assets/icons/color/*.svg`.
- Each colored SVG uses a `64x64` viewBox with `128x128` intrinsic dimensions so it rasterizes crisply at 16–24 logical pixels.
- Colored icons use rounded shapes, gradients, and the Windows 11 palette (blue, green, gold, orange, red, purple, pink, and neutral grays). Avoid filters and masks; use simple shapes, gradients, and `clipPath` where needed.
- `src/ui/color_icons.rs` defines `ColorIcon`, embeds each SVG with `include_str!`, and exposes a static Rune `Icon` per variant (`ColorIcon::icon()`).
- `src/ui/mod.rs` maps core `Icon` variants to `ColorIcon` via `color_icon_for`; `entry_color_icon` returns `None` for `EntryKind::Application` so application icons keep their own artwork.
- `src/ui/icons.rs` is the mono catalog: static `rune::Icon` definitions for icons Rune has no glyph for, `rune_glyph(Icon)` for the built-in glyph mapping, and `custom(Icon)` for the local fallback. `ui::mono_icon` resolves glyph first, then catalog.
- There is no bundled third-party monochrome icon pack (no `assets/icons/mono/` directory or Lucide dependency). To add an icon:
  - If Rune's glyphs include it, add the variant mapping to `rune_glyph` in `src/ui/icons.rs`.
  - Otherwise add a `stroke_icon!` entry in `src/ui/icons.rs` in the 24×24 rounded-stroke style and wire it through `custom`.
- `src/palette/render/widgets.rs` renders icon sets through Rune `icon(...)` and provides shared helpers:
  - `color_icon` — render a `ColorIcon` at a given size.
  - `color_or_inline_core_icon` — color icon for panel headings and settings sidebar navigation items, with a monochrome fallback.
  - `mono_core_icon` — monochrome icon for app chrome such as the action panel.
  - `panel_icon` — color icon for panel rows and modals, with a monochrome tile fallback.
  - `action_icon` — monochrome icon for action rows; dangerous actions get the danger ink.
  - `kbd_chip` / `kbd_symbol_chip` — Rune Kit `Keybind` keycaps; `shortcut_symbol` maps modifiers and named keys (`⌃`, `⌥`, `⇧`, `⊞`, `↵`, `⎋`, `⇥`, `⌫`, `⌦`, `␣`, arrows).
  - `section_header_icon` — color icon for results section headers, with a monochrome fallback.
- Adding a new color icon requires the SVG asset, a `ColorIcon` variant, its `svg()` arm, and a `color_icon_for` mapping when it represents a core `Icon`.
- `cargo test` includes `ui::color_icons::tests::every_color_icon_carries_multiple_colors`, which checks that every color icon SVG carries multiple colors and a non-empty Rune icon body.

## Design tokens and Rune UI Kit

The interface is built with `rune-kit` components and semantic `Kit` tokens rather than a bespoke widget set.

- `PaletteView` owns the active `Kit`, built from the dark OpenCode theme (`rune_theme_opencode::kit(true)`) in `kit_for_settings`: interface scale and font size apply through `with_text_scale`, and the configured font family/weight are applied to the kit's type styles.
- Use `k.c.*` for colors, `k.ty.*` / `k.caption()` for typography, `k.radius.*` for radii, `k.elevation.*` / `k.elevate(...)` for shadows, and `k.motion.*` for transitions. Do not add a parallel palette or one-off color values.
- `kit_for_settings` sets shared hover and press curves on `k.motion`. Custom surfaces opt into motion explicitly: the action panel and nested action levels, clipboard view and preview swaps, and settings tab bodies use `Transition` paired with `k.motion.control` / `k.motion.overlay`. Motion is limited to surfaces and overlays rather than keystroke navigation, and Rune reduces it under system Reduce Motion.
- Launcher-specific layout surfaces use `ui::sp(...)` for dimensions that follow the interface scale. Fixed window geometry constants live in `src/ui/mod.rs` (`WINDOW_RADIUS`, `BORDER_WIDTH`, `HEADER_HEIGHT`, `FOOTER_HEIGHT`, `ACTION_PANEL_BOTTOM`, icon sizes). Rune Kit component heights come from its `ControlSize` tiers.
- Window decoration: the palette is a borderless, transparent Rune window whose root surface paints `k.c.page` through `window_opacity` with a hairline border (`k.c.border_base`) clipped to the configured `window_radius` (default `16`, clamped `0`–`32`). A `window_blur_sigma` backdrop blur (`El::backdrop_blur`, plus `El::system_material_with(SystemMaterial::Backdrop, ...)` on non-Windows so the blur region follows the rounded corners) sits behind the surface; Windows requests `WindowBackdrop::Acrylic` when the sigma is above zero, while Linux uses per-element shaping with `WindowBackdrop::None`. The opacity also drives native window opacity where supported. On Linux, the palette panel is inset by the transparent `WINDOW_SHADOW_GUTTER` margin and casts an outer `El::shadow` clipped to its rounded shape; window sizing helpers add twice the gutter to the visible panel size. Windows uses `undecorated_shadow(true)` for a native drop shadow. The Settings window is a standard opaque decorated window and does not use the palette's backdrop blur, opacity, rounded corners, or custom shadow.
- Follow the shared spacing scale: gaps `4 / 8 / 12`, horizontal padding `8 / 12 / 16`, vertical padding `4 / 8 / 12`, and page padding up to `24`.
- Use Rune Kit components:
  - Controls: `Button`, `IconButton`, `Switch`, `Select`, `TextInput`, `Field`, `Badge`, `Keybind`, `Divider`, `Callout`.
  - Containers: `ListRow`, `Sidebar` / `SidebarRow`, `Card`-style grouped sections, `ScrollBar`.
  - Overlays: `Dialog` for modals, `Toast` / `ToastRegion` for toasts, `Select` popups for dropdowns. Overlays mount through `rune_kit::root(base, layer)` so they escape clipped surfaces.

## Launcher action panel and footer

- **Window sizing** — the palette is sized directly in logical points; compact empty state sizes the panel to `HEADER_HEIGHT`. When results appear (or the query clears), the panel grows downward from the search input and collapses back on the `k.motion.overlay` spring, with the window and clipped content surface stepped together on the frame clock so the results are revealed from the top instead of flashing in full-height first. The window stays top-left anchored while animating; Reduce Motion lands the state change immediately. The palette has no open/close animation: Windows turns off DWM transitions, X11 marks it as a utility window with KDE's skip-close-animation hint, and KDE Wayland uses its Plasma shell surface's non-animated panel role for the map and hide while restoring the normal role for dragging (with keyboard focus kept and taskbar/switcher skipped). The palette hides on focus loss and opens on the virtual desktop the user is currently on (KWin scripting on KDE Wayland, `_NET_WM_DESKTOP` on X11, and `IVirtualDesktopManager` on Windows). The launcher and clipboard headers are draggable with Rune `.window_drag_thresholded()`; interactive controls keep their own pointer handling. The last palette origin is persisted in `settings.json` and restored on launch and when the launcher is shown again while it still lies on a connected display.
- **Header** — uses a borderless Rune Kit `TextInput` with the kit search glyph; the root search box is keyed `search-input`.
- **Results** — rows are Rune Kit `ListRow` components keyed `entry-row-{index}`, with leading app/command icons, title, and trailing accessory badges/keycaps. Section headings remain launcher-specific rows with colored section icons.
- **Action panel** — floating card pinned `right_16` and `bottom(sp(ACTION_PANEL_BOTTOM))`, width `clamp(window_width * 0.4, 200, 280)`, max height `window_height - HEADER_HEIGHT - ACTION_PANEL_BOTTOM - 8` (minimum `120`). It uses `ListRow` action rows with monochrome icons, optional `Keybind` shortcut hints, and chevrons for nested levels; the search field is a borderless Rune `TextInput` keyed `action-search-input`.
- **Footer** — `FOOTER_HEIGHT` (`64`) region with two floating pill-shaped islands (`k.c.layer_01`, `k.c.border_base`, capsule radius, floating elevation, no full-width bar): the Settings `IconButton` (`Ghost`) keyed `menu-button` in the left island, and a pill of capsule-rounded `Button`s using `GhostMuted` variants with leading mono icons and trailing `Keybind` keycaps in the right island.
- **Clipboard preview actions** — primary action and the overflow chevron are Rune Kit `Button` / `IconButton` components, not a custom split button.

## Settings window

The settings window is a Windows 11-style settings surface, not a launcher panel with tabs. It opens at `900x680` logical pixels (minimum `720x520`), is resizable, and uses the same `Kit` as the launcher without its window effects.

### Layout

- **Sidebar** — Rune Kit `Sidebar` / `SidebarRow`, fixed `220` logical pixels wide, with `k.c.bg_base` fill and a right border in `k.c.border_base`. The header shows the app icon and `Settings`; items use the section's icon, `SettingsTab::nav_title()` (`Shortcuts` while the page title remains `Commands & Shortcuts`), selected handling, and hover from Rune Kit.
- **Page header** — `SettingsTab::title()` in `k.ty.body_medium` with `SettingsTab::description()` below in muted `k.ty.ui`. The header stays fixed above the scrolling body.
- **Body** — scrollable, `px` of `16`, content capped at `760` logical pixels wide. Sections are separated by `gap` of `12`.
- **Footer** — slim `36`-pixel status bar with a top border. The left side reads `Changes are saved automatically`; the right side shows `Open` + `Enter` (`Open`/`Enter` on list tabs) and `Close` + `Esc` using `Keybind`.

### Sections and cards

- Use `settings_section(icon, title, card, k)` for each section: colored icon + medium heading above the card.
- Use `settings_card_rows(rows, k)` to build a card from `k.c.layer_01`, a `k.c.border_base` hairline, `k.radius.md`, and clipped corners. Rows are separated by Rune Kit `Divider::horizontal()`.
- Use `settings_row_item(title, description, control, k)` for standard label/description/control rows (backed by `ListRow`). Use `settings_row_with_leading` when a row also has a leading icon and/or several trailing controls.
- Rows with an icon (launcher hotkey, search visibility, settings file) place `panel_icon` in the leading slot. Keep control widths bounded so long descriptions truncate or wrap.

### Controls

- **Enumerated settings use Rune Kit `Select`** in `Field` appearance. `src/palette/settings_controls.rs` defines `SelectKind`, `SelectOptions`, and `options_for(settings)`. `PaletteView::open_select` holds the manually controlled open state; chosen values apply through the matching `PaletteView` setter in `settings_select_button`. Appearance includes `Blur backdrop` (`window_blur_sigma`, `Off` or a sigma in pixels), `Window opacity` (a typed percentage from `0` to `100`, applied with `Enter` or `Apply`), and `Window border radius` (`window_radius`, a radius in pixels from `0` to `32`).
- Select triggers are about `180` logical pixels wide (`200` for clipboard primary action), expose an accessibility label, and use keys of the form `settings-select-<slug>-trigger`; option rows are `settings-select-<slug>-option-<value>` and the popup is `settings-select-<slug>-content`.
- Preserve non-preset values: when the current setting is not in the preset list, append it as an option with a formatted label so the trigger never shows a blank selection.
- **Booleans use Rune Kit `Switch`** in a standard settings row, with the label/description on the left and the switch on the right.
- **Free-form text uses Rune Kit `TextInput`**:
  - Font family is a single input plus an `Apply` button. `Apply` is disabled until the trimmed value differs from the saved family; `Enter` also applies. The input has key `font-family-input` and an accessible label.
  - Window opacity is a percentage input plus an `Apply` button; valid values `0`–`100` (with optional `%`) apply on `Enter` or `Apply`, and `Apply` is disabled until the parsed value differs from the saved opacity. The input has key `window-opacity-input`.
  - Ignored apps is an input plus `Add`; `Enter` also adds. The input has key `clipboard-ignore-input`. Existing ignored apps render as `ListRow`s with a `GhostDanger` icon button, and an empty state reads `No ignored apps yet`.
- **Buttons** in settings rows use `outline_button` (Rune `Button` / `Outline`) for secondary actions (Record, Apply, Refresh, Show in Folder, Add, Clear History). Remove/clear icon buttons use `IconButton` with `GhostDanger`.
- **Modals** use Rune Kit `Dialog` with `TextInput` fields or action lists; toasts use `Toast` / `ToastRegion`; warnings use `Callout`.

### Lists and About

- **Commands & Shortcuts** and **Applications** use a search box above a card-wrapped scroll list (`settings-list` and `app-settings-list`). Rows are Rune Kit `ListRow`s keeping `settings-entry-{index}` / `app-settings-row-{index}` IDs, with entry icons, names, optional subtitles, trailing alias/hotkey/favorite/enable controls. Empty states show the search icon and muted text.
- **About** uses a centered hero (app icon, name, version, description) followed by a `Details` card with the launcher hotkey (`Keybind`) and settings file path.

### State and test support

- `PaletteView` is the shared Rune app state for both the palette and Settings windows. It owns the active `Kit`, settings values, `TextEdit` models (`search_input`, `action_search_input`, `alias_input`, `font_family_input`, `settings_search_input`, `clipboard_rename_input`, `clipboard_ignore_input`), clipboard UI state, modal state, and `open_select`. Settings opens as a Rune `SharedWindowSpec` keyed `settings`.
- Keep stable keys: `search-input`, `menu-button`, `primary-action`, `actions-button`, `settings-tab-{index}`, `settings-general`, `settings-clipboard`, `settings-list`, `settings-entry-{index}`, `app-settings-list`, `app-settings-row-{index}`, `kind-switch-{slug}`, `clipboard-enabled`, `record-launcher-hotkey`, `refresh-currency-rates`, `clipboard-add-ignored`, `clipboard-clear-history`, `settings-select-blur-backdrop-trigger`, `settings-select-window-border-radius-trigger`, `settings-select-<slug>-trigger`, `font-family-input`, `window-opacity-input`, `apply-window-opacity`, `clipboard-ignore-input`, `reveal-settings-file`, and `clipboard-reveal-history`.
- Headless Rune tests in `src/palette/tests.rs` render the palette and shared Settings window, exercise keyboard shortcuts, modal input focus, select popups, clipboard capture/filtering, and hotkey recording.
