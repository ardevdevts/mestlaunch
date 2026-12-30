# Mestlauch — Design Standards

## Iconography

### Color icons for built-in surfaces

Built-in commands, actions, and panels use multi-color, Windows 11-style SVG icons. They are not tinted monochrome glyphs; each icon carries its own palette and gradients.

Color icons are used for:

- **Built-in commands and results** — Settings, Applications, Clipboard History, Clipboard Settings, About Mestlauch, Refresh Applications, Quit Mestlauch, system actions (Windows Settings, Task Manager, File Explorer, Terminal, Lock Screen), calculator results, and web search results.
- **Settings panel** — sidebar navigation items, section headings, launcher and settings-file rows, kind switches, and modals (hotkey recorder, alias, rename).
- **Clipboard panel** — clipboard type icons (text, link, email, image, files), empty states, and file preview rows.
- **Results section headers** — Favorites, Suggestions, Applications, Commands, System Actions, and Results.

### Monochrome icons for app chrome

Normal app chrome stays monochrome and continues to use the bundled Lucide `IconName` set:

- Search, chevrons, close/check/menu, favorite indicators, footer hints, and button icons.
- **Action panel (more actions menu)** — action rows use `ACTION_ICON_SIZE` (`14`) monochrome icons and `text_xs` titles; the entry title is a muted label and actions render as one flat list without section dividers. Dangerous actions use the red title and red monochrome icon; row height, padding, text size, icon size, and selection/hover backgrounds match regular actions.
- Application icons extracted from executables (or the monochrome fallback tile when no icon is available).

### Assets and rendering

- Color icons live in `assets/icons/color/*.svg`.
- Each SVG uses a `64x64` viewBox with `128x128` intrinsic dimensions so it rasterizes crisply at 16–24 logical pixels.
- Icons use rounded shapes, gradients, and the Windows 11 palette (blue, green, gold, orange, red, purple, pink, and neutral grays). Avoid filters and masks; use simple shapes, gradients, and `clipPath` where needed.
- `src/ui/color_icons.rs` defines `ColorIcon`, embeds each SVG with `include_bytes!`, and caches an `Arc<Image>` per icon.
- `src/ui/mod.rs` maps core `Icon` variants to `ColorIcon` via `color_icon_for`; `entry_color_icon` returns `None` for `EntryKind::Application` so application icons keep their own artwork.
- `src/palette/render/widgets.rs` renders color icons through GPUI's SVG image path (`img(Image::from_bytes(ImageFormat::Svg, ...))`) and provides the shared helpers:
  - `color_icon` — render a `ColorIcon` at a given size.
  - `color_or_inline_core_icon` — color icon for panel headings and settings sidebar navigation items, with a monochrome fallback.
  - `mono_core_icon` — monochrome `IconName` glyph for app chrome such as the action panel.
  - `panel_icon` — color icon for panel rows and modals, with a monochrome tile fallback.
  - `action_icon` — monochrome icon for action rows; dangerous actions get a `danger_soft` tile.
  - `kbd_symbol_chip` — compact `16`-pixel symbol keycap for shortcut tips; `shortcut_symbol` maps modifiers and named keys (`⌃`, `⌥`, `⇧`, `⊞`, `↵`, `⎋`, `⇥`, `⌫`, `⌦`, `␣`, arrows). Multi-key shortcuts render one chip per key.
  - `section_header_icon` — color icon for results section headers, with a monochrome fallback.
- Adding a new color icon requires the SVG asset, a `ColorIcon` variant, its `svg()` arm, and a `color_icon_for` mapping when it represents a core `Icon`.
- `cargo test` includes `ui::color_icons::tests::every_color_icon_renders_with_multiple_colors`, which rasterizes every color icon and asserts it renders with more than two opaque colors.

## Design tokens

Keep the UI on a small, fixed token set instead of introducing one-off values.

### Corner radii and window decorations

Windows use custom client-side decorations (`WindowDecorations::Client`) with a
`1`-pixel hairline border in `theme.window_border` and rounded corners at
`WINDOW_RADIUS` (`16`, Apple's modern macOS titled-window curve). Follow Apple's
HIG concentricity principle: surfaces inset `4`, `8`, and `10` logical pixels
from the window edge use `RADIUS_LG` (`12`), `RADIUS_MD` (`8`), and `RADIUS_SM`
(`6`) respectively, so their curves nest inside the window's curve.
`BORDER_WIDTH` (`1`), `WINDOW_RADIUS`, and `WINDOW_SURFACE_RADIUS` live in
`src/ui/mod.rs` with the rest of the design tokens; `src/ui/decorations.rs` owns
the frame, the root-surface corner clipping, and synchronization with
gpui-component's client border theme. On Windows the native DWM border is
disabled so only the custom hairline shows.

- `RADIUS_SM` (`6`) — chips, icon tiles, small rows, sidebar nav items, and compact controls.
- `RADIUS_MD` (`8`) — cards, list rows, search boxes, dropdowns, and preview surfaces.
- `RADIUS_LG` (`12`) — floating panels, action panel, and modals (concentric with the `16` window at 4px inset).
- `WINDOW_RADIUS` (`16`) — the window frame only.
- `rounded_full()` — only for genuinely circular or pill-shaped elements (color swatches, round icon buttons, footer pill, toast).

Structural hairline borders and dividers use `1` logical pixel and a theme
token (`window_border` for structure, `search_border` for input surfaces,
`pill_border` for pills); full-width dividers near window corners are inset so
they never cross the rounded corner curve. Do not use raw `sp(...)` radii,
`border_2()`, or additional radius values.

### Text sizes

- `text_xs()` — captions, metadata, section headers, chips, and keyboard hints.
- `text_sm()` — body text, row titles, labels, descriptions, and controls.
- `text_lg()` — page titles, modal titles, hero titles, and large display values.

Do not use `text_base()`, `text_xl()`, or larger sizes in the UI.

### Font weights

- `font_medium()` — sidebar navigation items and lightweight labels.
- `font_semibold()` — section headers, titles, emphasis, and display values.

### Icons and row heights

- `ICON_SIZE` (`24`) — panel icons and entry icons.
- `ACTION_ICON_SIZE` (`14`) — action panel action row icons and chevrons.
- `INLINE_ICON_SIZE` (`16`) — inline icons, section header icons, and chrome.
- `10` logical pixels — micro icon inside a `16`-pixel tile.
- `ROW_HEIGHT` (`40`) — clipboard rows and settings list rows.
- `RESULT_ROW_HEIGHT` (`34`) — launcher result rows.
- `ACTION_ROW_HEIGHT` (`30`) — action panel rows.
- `SETTINGS_ROW_HEIGHT` (`56`) — settings form rows.
- `HEADER_HEIGHT` (`56`) — launcher and clipboard headers.
- `FOOTER_HEIGHT` (`64`) — launcher footer and the results list's bottom scroll clearance.
- `ACTION_PANEL_BOTTOM` (`52`) — bottom offset of the floating action panel above the footer pill.

### Spacing

Use the shared spacing steps rather than arbitrary values:

- Gaps: `gap_1` (`4`), `gap_2` (`8`), `gap_3` (`12`).
- Horizontal padding: `px_2` (`8`), `px_3` (`12`), `px_4` (`16`).
- Vertical padding: `py_1` (`4`), `py_2` (`8`), `py_3` (`12`).
- Top padding: `pt_2` (`8`), `pt_3` (`12`), `pt_4` (`16`).
- Bottom padding: `pb_2` (`8`), `pb_4` (`16`), `pb_6` (`24`).
- Overall padding: `p_1` (`4`), `p_4` (`16`).

## Launcher action panel and footer

- **Window sizing** — requested palette width and height describe the visible frame; the client-decorated window adds gpui-component's transparent shadow gutter on Linux so the compact bar still gets the full `HEADER_HEIGHT` and the results view keeps its configured size. Compact ↔ extended height changes ease over `180` ms instead of jumping. The launcher and clipboard headers are draggable (`OpenHand` cursor; interactive controls keep their own pointer handling), and the last window origin is persisted in `settings.json` and restored when it is still on a visible display.
- **Action panel** — floating card with a solid `action_panel_bg` (`0x1C1C1E`, opaque) anchored `right_4` and `bottom(sp(ACTION_PANEL_BOTTOM))` inside the palette and painted above the footer. Width adapts to the palette: `clamp(window_width * 0.4, 200, 280)` logical pixels. Max height adapts to the palette: `window_height - HEADER_HEIGHT - ACTION_PANEL_BOTTOM - 8` (minimum `120`). The header shows the entry title only as a muted `text_xs` semibold label (`px_4`, `pt_2`, `pb_2`). Rows use `ACTION_ROW_HEIGHT` (`30`), `px_2`, `gap_1`, `ACTION_ICON_SIZE` (`14`) monochrome icons, and `text_xs` titles; shortcut tips use `kbd_symbol_chip` (`16`-pixel symbol keycaps) instead of text chips; actions render as one flat list with no section dividers. The bottom search bar is a slim top-bordered strip (`px_2`, `py_1`) with a borderless `xsmall` `Input` and the placeholder `Search for actions…`; there is no footer hint row because the launcher footer pill carries the `Run` / `Back` hints.
- **Footer** — `FOOTER_HEIGHT` (`64`) with `px_4`, `pb_3`. The menu button is `32` logical pixels. The floating pill has `p_0p5` and contains compact rounded buttons (`px_2`, `py_1`, `gap_1`, `rounded_full`) with compact symbol keycaps per key (`↵`, `⎋`, `⌃` + `K`).
- **Clipboard split button** — uses the same compact button padding (`px_2`, `py_1`) and a `14`-pixel divider so the action panel clears it.

## Settings window

The settings window is a Windows 11-style settings surface, not a launcher panel with tabs. It opens at `900x680` logical pixels (minimum `720x520`), is resizable, and uses the same Mica/Acrylic backdrop and `PaletteTheme::dark()` palette as the launcher.

### Layout

- **Sidebar** — fixed `220` logical pixels (`sp(220.0)`), `theme.panel_bg` background, right border in `theme.window_border`. The top shows the app icon and a `Settings` heading. Navigation items use the section's color icon, `SettingsTab::nav_title()` (for example `Shortcuts` while the page title remains `Commands & Shortcuts`), a `36`-pixel row height, `theme.row_selected` when active, `theme.row_hover` on hover, and a `3`-pixel `theme.accent` bar on the left edge of the active item.
- **Page header** — `SettingsTab::title()` in `text_lg` semibold with `SettingsTab::description()` below in `text_sm` muted. The header is fixed above the scrolling body.
- **Body** — scrollable, `px_4` horizontal padding, content capped at `760` logical pixels wide. Sections are separated by `gap_3`.
- **Footer** — slim `36`-pixel status bar with a top border. The left side reads `Changes are saved automatically` in `theme.subtle`; the right side shows keyboard hints (`Open` + `Enter` on list tabs, `Close` + `Esc` everywhere). Do not use the launcher's floating gradient pill in the settings window.

### Sections and cards

- Use `settings_section(icon, title, card, theme)` for each section: a color icon + semibold heading above the card.
- Use `settings_card_rows(rows, theme)` to build a card. Cards use `theme.tile_bg`, a `1`-pixel `theme.window_border`, `RADIUS_MD`, and `overflow_hidden`. Rows are separated by `settings_divider` (`1`-pixel `theme.window_border`, `mx_4`).
- Use `settings_row(theme)` for a standard row: `px_4`, `py_3`, `min_h(sp(SETTINGS_ROW_HEIGHT))`, `gap_3`, label/description on the left and the control on the right.
- Use `settings_row_text(title, description, theme)` for the left column and `settings_row_item(title, description, control, theme)` for simple label/description/control rows.
- Rows with an icon (launcher hotkey, search visibility, settings file) place `panel_icon` before the text block. Keep the control `flex_shrink_0` so long descriptions truncate or wrap instead of squeezing the control.

### Controls

- **Enumerated settings use `Select`**, not pill/chip groups. `src/palette/settings_controls.rs` defines `Choice<T>`, `ChoiceDelegate<T>`, `ChoiceSelect<T>`, and `SettingsSelects`. `SettingsSelects` owns the `SelectState` entities for interface scale, font size, font weight, background material, background opacity, decimal separator, clipboard retention, clipboard max items, and clipboard primary action.
- Create `SettingsSelects` in `SettingsView::new` with the settings window, not in `PaletteView::new`. `SelectState` registers focus/blur observers against the window it is created in, so creating it with the palette window would break dropdown dismissal in the settings window.
- Subscribe to `SelectEvent::Confirm` in `SettingsView::new` and forward the selected value to the matching `PaletteView` setter. Ignore `Confirm(None)`; selects are not cleanable.
- Use `settings_select(state, width, label)` or `settings_select_with_disabled(state, width, label, disabled)`. Selects are `180` logical pixels wide (`200` for clipboard primary action), use `.small()`, set an accessibility label, and get a stable test-support ID of the form `settings-select-<slug>`.
- Preserve non-preset values: when the current setting is not in the preset list, append it as an option with a formatted label so the trigger never shows a blank selection.
- Disable background opacity when `background_material` is `BackgroundMaterial::None`.
- **Booleans use `Switch`** in a standard row, with the label/description on the left and the switch on the right.
- **Free-form text uses `Input`**:
  - Font family is a single input plus an `Apply` button. `Apply` is disabled until the trimmed value differs from the saved family; `Enter` also applies. The input has ID `font-family-input` and an accessible label.
  - Ignored apps is an input plus `Add`; `Enter` also adds. The input has ID `clipboard-ignore-input`. Existing ignored apps render as rows with a danger-colored ghost remove button, and an empty state reads `No ignored apps yet`.
- **Buttons** in settings rows use `.small().outline()` for secondary actions (Record, Apply, Refresh, Show in Folder, Add, Clear History). Remove/clear icon buttons use `.ghost()`. Avoid primary-filled buttons except for selected-state toggles such as the favorite star.
- Do not reintroduce `option_chip` or pill-based selection controls for settings.

### Lists and About

- **Commands & Shortcuts** and **Applications** use a search box above a card-wrapped scroll list (`settings-list` and `app-settings-list`). Rows keep `settings-entry-{index}` / `app-settings-row-{index}` IDs, show the entry icon, name, optional subtitle, alias/hotkey controls, favorite button, and enable switch. Empty states show a search icon and muted text.
- **About** uses a centered hero (app icon, name, version, description) followed by a `Details` card with the launcher hotkey and settings file path.

### State and test support

- `PaletteView` owns the settings values and the shared inputs (`font_family_input`, `clipboard_ignore_input`, `settings_search_input`). `SettingsView` owns the select states and the subscriptions that translate input/select events into `PaletteView` setters.
- Keep the existing driver selectors: `settings-tab-{index}`, `settings-general`, `settings-clipboard`, `settings-list`, `settings-entry-{index}`, `app-settings-list`, `app-settings-row-{index}`, `kind-switch-{slug}`, `clipboard-enabled`, `record-launcher-hotkey`, `refresh-currency-rates`, `clipboard-add-ignored`, and `clipboard-clear-history`.
- New controls use stable IDs: `settings-select-<slug>`, `font-family-input`, `clipboard-ignore-input`, `reveal-settings-file`, and `clipboard-reveal-history`.
