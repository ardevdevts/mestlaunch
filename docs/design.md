# Mestlauch — Design Standards

## Iconography

### Color icons for built-in surfaces

Built-in commands, actions, and panels use multi-color, Windows 11-style SVG icons. They are not tinted monochrome glyphs; each icon carries its own palette and gradients.

Color icons are used for:

- **Built-in commands and results** — Settings, Applications, Clipboard History, Clipboard Settings, About Mestlauch, Refresh Applications, Quit Mestlauch, system actions (Windows Settings, Task Manager, File Explorer, Terminal, Lock Screen), calculator results, and web search results.
- **Action panel** — action rows and section headers (Actions, Configure, Manage). Dangerous actions keep the red title and `danger_soft` tile behind the color icon.
- **Settings panel** — tabs, section headings, launcher and settings-file rows, kind switches, and modals (hotkey recorder, alias, rename).
- **Clipboard panel** — clipboard type icons (text, link, email, image, files), empty states, and file preview rows.
- **Results section headers** — Favorites, Suggestions, Applications, Commands, System Actions, and Results.

### Monochrome icons for app chrome

Normal app chrome stays monochrome and continues to use the bundled Lucide `IconName` set:

- Search, chevrons, close/check/menu, favorite indicators, footer hints, and button icons.
- Application icons extracted from executables (or the monochrome fallback tile when no icon is available).

### Assets and rendering

- Color icons live in `assets/icons/color/*.svg`.
- Each SVG uses a `64x64` viewBox with `128x128` intrinsic dimensions so it rasterizes crisply at 16–24 logical pixels.
- Icons use rounded shapes, gradients, and the Windows 11 palette (blue, green, gold, orange, red, purple, pink, and neutral grays). Avoid filters and masks; use simple shapes, gradients, and `clipPath` where needed.
- `src/ui/color_icons.rs` defines `ColorIcon`, embeds each SVG with `include_bytes!`, and caches an `Arc<Image>` per icon.
- `src/ui/mod.rs` maps core `Icon` variants to `ColorIcon` via `color_icon_for`; `entry_color_icon` returns `None` for `EntryKind::Application` so application icons keep their own artwork.
- `src/palette/render/widgets.rs` renders color icons through GPUI's SVG image path (`img(Image::from_bytes(ImageFormat::Svg, ...))`) and provides the shared helpers:
  - `color_icon` — render a `ColorIcon` at a given size.
  - `color_or_inline_core_icon` — color icon for panel headings and tabs, with a monochrome fallback.
  - `panel_icon` — color icon for panel rows and modals, with a monochrome tile fallback.
  - `action_icon` — color icon for action rows; dangerous actions get a `danger_soft` tile.
  - `section_header_icon` — color icon for results section headers, with a monochrome fallback.
- Adding a new color icon requires the SVG asset, a `ColorIcon` variant, its `svg()` arm, and a `color_icon_for` mapping when it represents a core `Icon`.
- `cargo test` includes `ui::color_icons::tests::every_color_icon_renders_with_multiple_colors`, which rasterizes every color icon and asserts it renders with more than two opaque colors.
