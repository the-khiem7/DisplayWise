# DisplayWise design system

Status: reviewed for v0.2.0. This file is the single source of the visual language. Code (a `tokens` module), HTML sketches (CSS custom properties) and tests read the same names from the tables below. A value changes here first, then in `tokens.json`, then in code and sketches.

## Files

| File | What it holds |
|---|---|
| `design-system.md` | This file: every token, its use, the states, the icons and the components |
| `tokens.json` | The token values in machine form: both themes, the contrast theme, the accent sources and the contrast pairs |
| `tokens.css` | CSS custom properties generated from `tokens.json` for sketches and pages; never edited by hand |
| `icons/*.svg` | The icon set, one file per icon and variant |
| `icons/index.html` | The icon contact sheet in the light and the dark theme, generated |
| `tools/build_tokens.py` | Writes `tokens.css`; `--check` fails when it is stale or when the token names here and in `tokens.json` differ |
| `tools/build_tokens_rs.py` | Writes the Rust module `crates/displaywise-platform/src/tokens.rs` from `tokens.json`; `--check` fails when it is stale |
| `tools/check_contrast.py` | Checks every listed colour pair against WCAG 2.2 AA and fails below it |
| `tools/build_icon_sheet.py` | Checks the icon rules and writes the contact sheet; `--check` fails when an icon breaks a rule or the table below and the files differ |

The tools use the Python standard library only. Run them from `docs/design/tools`.

## Settled choices

- Accent: follows the Windows accent colour; the brand teal is the fallback and a setting (`appearance.accent = brand`).
- Drag panel: keeps the approved brand teal whatever the accent setting is (`color.brand.*`).
- Backdrop: the system backdrop (Mica) is used on the settings window only; floating panels stay opaque with their own shadow.
- Quick panel: shows the current display mode as the selected segment, read with a query only; when the query fails no segment is selected.
- The leftover overlay hotkey (`hotkeys.overlay_toggle`) is not shown and not validated; it stays in the configuration file so older files load.

## Principles

- Feel at home on Windows 11: layered neutral surfaces, the system font, the system accent colour, rounded corners, soft depth, quiet motion.
- Show state, not words: an on/off action is a tile with an icon and a lit state, not a label that says `on` or `off`.
- One accent. Everything else is neutral grey. Colour carries meaning only for the accent (selected, on, primary) and for status (success, warning, error).
- Short text. A setting has a title and at most one line of description; longer help sits behind an info link or a details row.
- Every size is in points at 100 percent and scales with the DPI of the display that shows it. Hit targets are at least 32 points for the mouse in dense windows and 40 points on the panels, which are also used by touch.
- Light, dark and high contrast are first-class. Each colour token has a light and a dark value and a high contrast mapping.

## Token names

A token name is a dotted path, for example `color.surface.card`. The same name is used in three places:

| Place | Form | Example |
|---|---|---|
| This file and `tokens.json` | dotted | `color.surface.card` |
| CSS (sketches, landing page) | custom property, dots become dashes | `--color-surface-card` |
| Rust (`displaywise-platform::tokens`) | module path and upper snake case; colours are `Palette` fields; `type` is `typography`, a leading `2x` or `3x` is `xx` or `xxx` | `tokens::size::ICON_SM`, `tokens::space::XXL`, `theme.palette.surface_card` |

Colours resolve per theme (`light`, `dark`, `contrast`). Sizes are points; code multiplies them by `dpi / 96` and rounds each size on its own to whole pixels, as the drag panel model already does. In CSS one point is one pixel at 100 percent, and the 115 percent sketches use page zoom.

In `tokens.css` a theme is chosen with `data-theme="light"`, `"dark"` or `"contrast"` on any element; without it the page follows the system colour scheme, and forced colours mode turns on the contrast mapping. `data-accent="system-sample"` on the same element as `data-theme` shows a sample system accent instead of the brand teal. `data-motion="reduced"` or the system setting sets every duration to zero.

## Typography

Font: `Segoe UI Variable` (the system font of Windows 11), loaded at run time from the system fonts folder; it is never bundled. The text optical size axis follows the size (`Text` up to 14 points, `Display` from 28 points). Fallback order: `Segoe UI` (static files, regular and semibold), then the built-in font of the UI library.

| Token | Value | Use |
|---|---|---|
| `type.family.text` | `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif` | Every text up to 20 points |
| `type.family.display` | `"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif` | Page titles (28 points) |

| Token | Size / line height (pt) | Weight | Use |
|---|---|---|---|
| `type.caption` | 12 / 16 | 400 | Secondary lines, hotkey hints, badges in lists |
| `type.keycap` | 12 / 16 | 600 | Keys inside a keycap of the hotkey capture |
| `type.body` | 14 / 20 | 400 | Default text, setting descriptions |
| `type.body-strong` | 14 / 20 | 600 | Setting titles, tile labels, list row titles |
| `type.body-large` | 18 / 24 | 400 | First run intro text |
| `type.subtitle` | 20 / 28 | 600 | Section titles inside a page, dialog titles |
| `type.title` | 28 / 36 | 600 | Page title in settings |
| `type.panel-label` | 20 / 24 | 700 | Display buttons of the drag panel (approved look) |

The number badge of the drag panel keeps its own size, taken from the badge height in the drag panel model. Numbers that change in place (timers, counts) use tabular figures where the font has them; the static `Segoe UI` digits are tabular.

## Spacing

Base unit 4 points.

| Token | pt | Typical use |
|---|---|---|
| `space.2xs` | 2 | Icon to its focus ring |
| `space.xs` | 4 | Icon to label in a compact tile |
| `space.sm` | 8 | Inside a control, between controls in a row, between tiles |
| `space.md` | 12 | Card padding (compact), panel outer margin, list row horizontal padding |
| `space.lg` | 16 | Card padding, gap between cards in a page |
| `space.xl` | 24 | Page side margin, gap between page sections |
| `space.2xl` | 32 | Top margin of a page title |
| `space.3xl` | 48 | First run hero spacing |
| `space.panel-card` | 6 | Drag panel card padding (approved look) |
| `space.panel-gap` | 4 | Gap between the two drag panel cards (approved look) |

## Sizes

| Token | pt | Use |
|---|---|---|
| `size.control` | 32 | Button, text box, hotkey box, combo box height |
| `size.control-panel` | 40 | Segmented control and buttons on the quick panel (touch) |
| `size.control-compact` | 24 | Small subtle buttons in list rows |
| `size.button-min-width` | 96 | Minimum width of a primary or secondary button |
| `size.row` | 48 | Settings row (single line), list row |
| `size.row-tall` | 64 | Settings row with a description line |
| `size.nav-item` | 36 | Left navigation item |
| `size.nav-width` | 240 | Left navigation pane |
| `size.nav-width-compact` | 48 | Navigation pane below `size.narrow-breakpoint` of window width (icons only) |
| `size.narrow-breakpoint` | 640 | Window width below which the navigation collapses |
| `size.nav-pill-width` | 3 | Selection pill of a nav item |
| `size.nav-pill-height` | 16 | Selection pill of a nav item |
| `size.tile` | 72 | Quick panel tile height |
| `size.icon-sm` | 16 | Icons in list rows, captions, menus |
| `size.icon` | 20 | Default icon |
| `size.icon-lg` | 24 | Quick panel tile icons, empty state icon |
| `size.icon-xl` | 48 | Large empty state and first run icons |
| `size.toggle-width` | 40 | Toggle switch track |
| `size.toggle-height` | 20 | Toggle switch track |
| `size.toggle-thumb-off` | 12 | Toggle thumb, off |
| `size.toggle-thumb-on` | 14 | Toggle thumb, on |
| `size.slider-track` | 4 | Slider track height |
| `size.slider-thumb` | 20 | Slider thumb diameter |
| `size.progress-sm` | 16 | Progress ring in a control |
| `size.progress-lg` | 24 | Progress ring in a card |
| `size.keycap` | 22 | Keycap height in the hotkey capture |
| `size.focus-ring` | 2 | Outer focus ring width |
| `size.focus-ring-inner` | 1 | Inner focus ring width |
| `size.stroke` | 1 | Card, control and divider lines |
| `size.stroke-icon` | 1.5 | Icon line width at 24 points; drag panel lines |
| `size.tooltip-max` | 320 | Tooltip maximum width |
| `size.toast-width` | 360 | Toast width |
| `size.panel-width` | 360 | Quick panel width |
| `size.panel-dock` | 12 | Quick panel distance from the corner of the work area |
| `size.dialog-width` | 440 | Dialog width |
| `size.dialog-width-wide` | 560 | Group editor dialog width |
| `size.page-max` | 720 | Maximum width of the page column in settings |
| `size.window-width` | 880 | Settings window default width |
| `size.window-height` | 640 | Settings window default height |
| `size.window-min-width` | 640 | Settings window minimum width |
| `size.window-min-height` | 480 | Settings window minimum height |
| `size.display-picker-height` | 120 | Height the display picker scales the arrangement into |
| `size.panel-button-width` | 106 | Drag panel display button (approved look) |
| `size.panel-button-height` | 54 | Drag panel display button (approved look) |
| `size.panel-box-width` | 90 | Drag panel layout box (approved look) |
| `size.panel-box-height` | 54 | Drag panel layout box (approved look) |
| `size.panel-icon-width` | 22 | Monitor icon beside the number of a drag panel display button (approved look); `space.sm` to the label |
| `size.panel-icon-height` | 15 | Same icon |

## Corner radius

| Token | pt | Use |
|---|---|---|
| `radius.sm` | 4 | Small chips, keycaps |
| `radius.md` | 6 | Buttons, text boxes, segmented control, combo boxes, info bars, tooltips |
| `radius.panel-icon` | 3.5 | Monitor icon of a drag panel display button (approved look) |
| `radius.panel-box` | 8 | Drag panel layout box (approved look) |
| `radius.lg` | 10 | Cards, settings rows grouped in a card, quick panel tiles |
| `radius.panel-button` | 11 | Drag panel display button (approved look) |
| `radius.xl` | 16 | Floating panels: quick panel window, drag panel cards, toasts, dialogs |
| `radius.pill` | 999 | Toggle track, status pills |

A focus ring uses the radius of its control plus 2 points. The settings window keeps the rounded corners Windows 11 gives framed windows (DWM corner preference `round`).

## Elevation

Depth comes from layering surfaces first and shadows second. A shadow is x / y / blur / colour; light and dark differ, and the contrast theme has no shadows. The `elevation.3` values are the ones the approved drag panel draws.

| Token | Light | Dark | Use |
|---|---|---|---|
| `elevation.0` | none | none | Page background, nav pane |
| `elevation.1` | 0 / 1 / 2 `#14161a` at 4 percent, plus a `color.stroke.card` border | `color.stroke.card` border only | Cards and settings rows |
| `elevation.2` | 0 / 4 / 12 `#14161a` at 14 percent | 0 / 4 / 12 black at 40 percent | Tooltip, combo box flyout, menus drawn by the app |
| `elevation.3` | 0 / 1 / 4 `#14161a` at 8 percent plus 0 / 13 / 34 `#14161a` at 18 percent | 0 / 1 / 4 black at 27 percent plus 0 / 13 / 34 black at 47 percent | Quick panel, drag panel, toasts |
| `elevation.4` | 0 / 16 / 40 `#14161a` at 24 percent | 0 / 16 / 40 black at 65 percent | Dialogs, with `color.scrim` behind them |

## Colour

Colours with alpha are written `#rrggbbaa` in `tokens.json`. In the contrast theme each colour maps to a Windows system colour (see High contrast).

### Surfaces and backdrop

The settings window asks Windows for the main window backdrop material (Mica, `DWMSBT_MAINWINDOW`) when Windows offers it and the transparency effects option is on. The window background is then not painted, and the content pane uses `color.surface.layer-alpha` over the backdrop. When the backdrop is not available (Windows 10, transparency effects off, a renderer that cannot be transparent, or high contrast), the same layout is painted opaque with `color.surface.base` and `color.surface.layer`, so the look degrades to flat neutral layers and nothing else changes. Floating panels (quick panel, drag panel, toasts) are always opaque layered windows with their own shadow.

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.surface.base` | `#f2f3f6` | `#111317` | Window background; opaque fallback of the backdrop |
| `color.surface.layer` | `#f9fafb` | `#181b20` | Content pane right of the navigation, opaque |
| `color.surface.layer-alpha` | `#ffffff` at 50 percent | `#ffffff` at 4 percent | Content pane over the system backdrop |
| `color.surface.card` | `#ffffff` | `#1b1e23` | Cards, settings rows, floating panels, drag panel cards |
| `color.surface.card-hover` | `#f9fafb` | `#20242a` | Clickable card or row under the pointer |
| `color.surface.card-pressed` | `#f5f6f8` | `#1d2025` | Clickable card or row pressed |
| `color.surface.soft` | `#f5f6f8` | `#16181c` | Recessed areas, keycaps, drag panel display button at rest |
| `color.surface.flyout` | `#ffffff` | `#22262c` | Tooltips, combo box lists, menus drawn by the app |
| `color.scrim` | `#14161a` at 30 percent | black at 50 percent | Behind dialogs |

### Controls

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.control.fill` | `#ffffff` | `#262a31` | Secondary button, text box, hotkey box, combo box, tile at rest |
| `color.control.fill-hover` | `#f5f6f8` | `#2c3038` | Same, under the pointer |
| `color.control.fill-pressed` | `#eceef2` | `#23262d` | Same, pressed |
| `color.control.fill-disabled` | `#f5f6f8` | `#1f2227` | Same, disabled |
| `color.control.text` | `color.text.primary` | `color.text.primary` | Label on a control fill (`ButtonText` in high contrast) |
| `color.control.subtle-hover` | `#14161a` at 6 percent | `#ffffff` at 6 percent | Subtle button, nav item, list row under the pointer |
| `color.control.subtle-pressed` | `#14161a` at 4 percent | `#ffffff` at 4 percent | Same, pressed |
| `color.control.toggle-off` | `#5b6370` | `#a0a7b2` | Toggle off: thumb and 1 point track border |
| `color.box.fill` | `#eef0f4` | `#262a31` | Drag panel layout box (approved look), layout icons |
| `color.box.line` | `#b9c0cc` | `#4a505b` | Drag panel layout box rules |
| `color.badge.fill` | `#ffffff` at 82 percent | `#14161b` at 82 percent | Drag panel number badge |
| `color.badge.text` | `#14161a` | `#f3f4f6` | Drag panel number badge numeral |

### Strokes

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.stroke.card` | `#e4e7ec` | `#2a2e35` | Card and panel borders |
| `color.stroke.control` | `#d5d9e0` | `#3a3f48` | Control borders at rest |
| `color.stroke.control-strong` | `#7d8592` | `#7c8491` | Text box bottom edge, unfilled slider track |
| `color.stroke.divider` | `#e4e7ec` | `#2a2e35` | Lines between list rows |

### Text

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.text.primary` | `#14161a` | `#f3f4f6` | Titles and body |
| `color.text.secondary` | `#5b6370` | `#a0a7b2` | Descriptions, captions, hotkey hints |
| `color.text.disabled` | `#9aa1ac` | `#5d636d` | Disabled labels |
| `color.text.on-accent` | per accent, see below | per accent | Text and icons on accent fills |
| `color.text.link` | `color.accent.text` | `color.accent.text` | Links and link buttons |

### Accent

The accent comes from the Windows accent colour, read at start and when Windows reports a change (the accent palette of the current user's Windows personalization, read only: the `AccentPalette` value holds the accent and its six shades). The brand teal is used when the system value cannot be read and when the setting `appearance.accent` is `brand`. Windows gives the accent with three lighter and three darker shades; DisplayWise takes them in this order:

| Token | Light theme | Dark theme | Brand (light / dark) | System sample (light / dark) |
|---|---|---|---|---|
| `color.accent.default` | system accent dark 1 | system accent light 2 | `#0a7f70` / `#2dd4bf` | `#005a9e` / `#76b9ed` |
| `color.accent.hover` | system accent dark 2 | system accent light 1 | `#08695d` / `#5eead4` | `#004275` / `#429ce3` |
| `color.accent.pressed` | system accent | system accent light 3 at 80 percent | `#0b7466` / `#26b8a5` | `#0078d4` / `#a6d8ff` at 80 percent |
| `color.accent.soft` | `color.accent.default` at 16 percent | `color.accent.default` at 24 percent | same rule | same rule |
| `color.accent.text` | system accent dark 2 | system accent light 2 | `#08695d` / `#2dd4bf` | `#004275` / `#76b9ed` |
| `color.accent.disabled` | `#14161a` at 22 percent | `#ffffff` at 16 percent | same | same |
| `color.text.on-accent` | white or `#14161a` | `#0e1013` or white | `#ffffff` / `#0e1013` | `#ffffff` / `#0e1013` |

`color.text.on-accent` is chosen per accent value: the text colour with the higher contrast against `color.accent.default`. The system sample column is the Windows default accent; it shows the rule in sketches and in the contrast check, and at run time the real shades are read. Any accent pair must reach 4.5:1 for text and 3:1 for icons and the selected state against the surfaces listed in `tokens.json`; when a system accent fails that, the next darker (light theme) or lighter (dark theme) shade is used, down to dark 3 or up to light 3, and the brand teal is used when none passes.

Brand teal values that never follow the system accent, used by the drag panel, its badges and its previews:

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.brand.default` | `#0a7f70` | `#2dd4bf` | Lit drag panel button and region, preview edge |
| `color.brand.soft` | `#0a7f70` at 16 percent | `#2dd4bf` at 24 percent | Drag panel hover fill, preview fill |
| `color.brand.on` | `#ffffff` | `#0e1013` | Label on a lit drag panel button, lit badge numeral |

### Status

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.status.success` | `#0f7b3f` | `#6ccb8f` | Icon and text of a success message |
| `color.status.success-soft` | `#dff6e7` | `#1d3326` | Info bar background |
| `color.status.warning` | `#9a5b00` | `#f2b84b` | Icon and text of a warning |
| `color.status.warning-soft` | `#fff4ce` | `#3a2f15` | Info bar background |
| `color.status.error` | `#c42b1c` | `#ff99a4` | Icon and text of an error, invalid field border |
| `color.status.error-soft` | `#fde7e9` | `#442726` | Info bar background |
| `color.status.info` | `color.accent.text` | `color.accent.text` | Neutral info icon |
| `color.status.info-soft` | `#f5f6f8` | `#20242a` | Info bar background |

Error text is never light red on white: it uses `color.status.error`, which reaches 4.5:1 on cards, the content layer and its own soft fill in both themes.

### Focus

Keyboard focus shows a two-ring outline outside the control, with the control's own radius plus 2 points:

| Token | Light | Dark |
|---|---|---|
| `color.focus.outer` (2 pt) | `#14161a` | `#ffffff` |
| `color.focus.inner` (1 pt, inside the outer ring) | `#ffffff` | `#000000` |

The inner ring separates the outer ring from any control fill, so the outer ring reaches 3:1 against the surface and against the inner ring whatever the control colour is. The focus ring appears only after keyboard navigation, never on a mouse press.

### High contrast

When Windows high contrast is on (`SPI_GETHIGHCONTRAST`), the backdrop, shadows, soft fills and the accent are dropped and every token maps to a system colour. `tokens.json` holds the mapping per token; `tokens.css` writes it with the CSS system colour names (`Canvas`, `CanvasText`, `Highlight`, `HighlightText`, `GrayText`, `LinkText`, `ButtonFace`, `ButtonText`).

| Tokens | System colour |
|---|---|
| `color.surface.*`, soft status fills, `color.box.fill`, `color.badge.fill`, `color.focus.inner` | `Window` (`COLOR_WINDOW`) |
| `color.control.fill*` | `ButtonFace` |
| `color.control.text` | `ButtonText` |
| `color.text.primary`, `color.text.secondary`, status colours, all strokes, `color.box.line`, `color.badge.text`, `color.control.toggle-off` | `WindowText` |
| `color.accent.default`, hover and pressed, `color.brand.default`, `color.focus.outer` | `Highlight` |
| `color.text.on-accent`, `color.brand.on` | `HighlightText` |
| `color.text.disabled`, `color.accent.disabled` | `GrayText` |
| `color.text.link`, `color.accent.text` | `HotTrack` |
| `color.scrim`, `color.control.subtle-hover`, `color.control.subtle-pressed` | transparent |

State is then shown by fill and border changes only, never by a soft tint. The contrast check uses two samples of built-in Windows contrast themes, one dark and one light; at run time the system values are read.

### Contrast check

`tools/check_contrast.py` reads the pairs listed in `tokens.json` (`checks`) and computes the WCAG 2.2 contrast ratio of each in the light and the dark theme with the brand and the system sample accent, and in the two contrast theme samples. Text needs 4.5:1 (success criterion 1.4.3) and user interface parts and states 3:1 (1.4.11). Colours with alpha are composited over the surfaces they sit on. It exits with 1 when a pair fails.

Exempt and printed as skipped: `color.text.disabled` (inactive controls), `color.stroke.card` and `color.stroke.control` (decorative borders; fill, label and spacing identify the parts), `color.box.line` and `color.box.fill` (approved drag panel look; the lit region carries the state and is checked).

## States

| State | Visual rule |
|---|---|
| Rest | Token at rest (`color.control.fill`, `color.surface.card`) |
| Hover | Next fill step (`*-hover`), no size change; pointer cursor stays the arrow |
| Pressed | `*-pressed` fill; content keeps its place (no shrink), text goes to `color.text.secondary` on secondary buttons |
| Focus (keyboard) | Two-ring focus outline (`color.focus.outer`, `color.focus.inner`) |
| On / selected | Accent fill with `color.text.on-accent` (tiles, primary button, toggle track, selected segment); a nav item shows a `size.nav-pill-width` by `size.nav-pill-height` accent pill on its left edge and `color.control.subtle-hover` fill |
| Off | Neutral fill, icon in the outline variant, secondary caption shows the state in words for screen readers and for clarity |
| Disabled | `*-disabled` fill and `color.text.disabled`; no hover; tooltip says why when the reason is not obvious |
| Busy | Label kept, a `size.progress-sm` progress ring replaces the icon; the control is disabled |
| Error | `color.status.error` border on the field and an error line under it with the error icon; panels show an error toast or info bar |
| Unavailable (no device, display not connected) | Disabled look plus a caption with the reason, for example `No microphone` |

## Icons

The icons are drawn for this project on a 24 by 24 grid with a 1.5 stroke, round caps and joins, about 2 units of padding, and the same line language as the drag panel (small screens with regions). They use `currentColor` only, so one file serves every theme and state; a filled variant cuts its details out with a mask. They are drawn at 24 points and scaled to `size.icon` and `size.icon-sm`; the stroke scales with them. On/off actions and status icons also have a filled variant for the on state or the status message. The files are `icons/<name>.svg` and `icons/<name>-filled.svg`, licensed AGPL-3.0 with the rest of the repository. The settings window and the native panels render the same files, so an icon looks the same in every window. `tools/build_icon_sheet.py --check` keeps this table and the files in step.

No icon is taken from another set. If one ever is, its row below must name the set, the file, the licence (open licences only: MIT, ISC, Apache-2.0, CC0 or CC-BY with credit) and the credit line, and the licence text goes into `icons/LICENSES.md`.

| Icon | Use | Filled variant | Source | Licence |
|---|---|---|---|---|
| `mark` | App mark in the nav header, first run, about, toasts (one colour; the brand file `assets/mark.svg` keeps the teal) | no | drawn here (same shape as the tray icon) | AGPL-3.0 |
| `show-desktop` | Quick panel tile | no | drawn here | AGPL-3.0 |
| `mic` | Quick panel tile, mic live | yes | drawn here | AGPL-3.0 |
| `mic-off` | Quick panel tile, mic muted | yes | drawn here | AGPL-3.0 |
| `screenshot` | Quick panel tile, screenshot toast | no | drawn here | AGPL-3.0 |
| `record` | Quick panel tile, opens the recording tool | yes | drawn here | AGPL-3.0 |
| `cursor-lock` | Quick panel tile, tray menu, toast | yes | drawn here | AGPL-3.0 |
| `cursor-free` | Cursor lock off, release toast | no | drawn here | AGPL-3.0 |
| `cursor-shake` | Shake to locate setting | no | drawn here | AGPL-3.0 |
| `mode-pc-only` | Display mode segment | no (the selected segment is an accent fill) | drawn here | AGPL-3.0 |
| `mode-duplicate` | Display mode segment | no | drawn here | AGPL-3.0 |
| `mode-extend` | Display mode segment | no | drawn here | AGPL-3.0 |
| `mode-second-only` | Display mode segment | no | drawn here | AGPL-3.0 |
| `layout` | Window switcher nav item and setting | no | drawn here (a screen with a quarter lit) | AGPL-3.0 |
| `app-group` | App groups nav item, group rows, quick panel group rows | no | drawn here | AGPL-3.0 |
| `launch` | Launch a group | no | drawn here | AGPL-3.0 |
| `display` | Display picker, identify displays | no | drawn here | AGPL-3.0 |
| `window` | Window picker entry without an app icon | no | drawn here | AGPL-3.0 |
| `general` | General nav item | no | drawn here | AGPL-3.0 |
| `keyboard` | Hotkeys nav item, hotkey capture | no | drawn here | AGPL-3.0 |
| `clock` | Group wait time | no | drawn here | AGPL-3.0 |
| `info` | About nav item, info bar | yes | drawn here | AGPL-3.0 |
| `settings` | Quick panel header button (opens settings) | no | drawn here | AGPL-3.0 |
| `add` | New group, add apps | no | drawn here | AGPL-3.0 |
| `edit` | Rename, edit group | no | drawn here | AGPL-3.0 |
| `delete` | Delete group, remove app | no | drawn here | AGPL-3.0 |
| `folder` | Screenshot folder, open settings folder | no | drawn here | AGPL-3.0 |
| `open-external` | Opens a Windows settings page or a web page in the browser | no | drawn here | AGPL-3.0 |
| `check` | Success, selected list item | yes (success circle) | drawn here | AGPL-3.0 |
| `warning` | Warning info bar and toast | yes | drawn here | AGPL-3.0 |
| `error` | Error line, info bar and toast | yes | drawn here | AGPL-3.0 |
| `close` | Dialog and toast close | no | drawn here | AGPL-3.0 |
| `chevron-right` | Settings row that opens a sub page, nav back | no | drawn here | AGPL-3.0 |
| `chevron-down` | Expander, combo box | no | drawn here | AGPL-3.0 |

Icon colour is `color.text.primary` at rest, `color.text.secondary` for decorative icons in rows, `color.text.on-accent` on accent fills, and the status colour in status messages. An icon alone never carries meaning: a tile has a label, an icon-only button has a tooltip and an accessible name.

## Motion

Motion explains a change of state or place; it never delays an action. A press acts at once and the animation follows.

| Token | Value | Use |
|---|---|---|
| `motion.fast` | 90 ms, `motion.ease.standard` | Hover and press fills, focus ring in |
| `motion.normal` | 160 ms, `motion.ease.standard` | Toggle thumb, segmented control indicator, tile on/off, nav pill move |
| `motion.enter` | 220 ms, `motion.ease.decelerate` | Quick panel and toast in: fade from 0 and slide `motion.enter-offset` from the docked edge; dialog in: fade and scale from `motion.dialog-scale` |
| `motion.exit` | 120 ms, `motion.ease.accelerate` | Quick panel, toast and dialog out: fade |
| `motion.page` | 160 ms, `motion.ease.decelerate` | Settings page change: content fades in and rises `motion.page-offset` |
| `motion.enter-offset` | 8 pt | Slide distance of panels and toasts |
| `motion.page-offset` | 12 pt | Rise distance of a page |
| `motion.dialog-scale` | 0.96 | Start scale of a dialog |
| `motion.ease.standard` | cubic-bezier(0.3, 0, 0.2, 1) | |
| `motion.ease.decelerate` | cubic-bezier(0.1, 0.9, 0.2, 1) | |
| `motion.ease.accelerate` | cubic-bezier(0.7, 0, 1, 0.5) | |

The drag panel keeps its v0.1 behaviour: it appears and disappears without animation, because it must follow the drag with no delay.

Reduced motion: when the Windows option for animation effects is off (`SPI_GETCLIENTAREAANIMATION` false), every duration above is 0, the offsets are 0 and the scale is 1, and only colour changes remain, applied at once. The shake ring keeps its shrink, because the ring is the feature itself; its length is the only motion left.

## Components

Each component lists its parts, sizes, states and what a screen reader hears (role and name). Sizes are tokens from above.

| Component | Anatomy and sizes | States | Accessibility |
|---|---|---|---|
| Nav item | `size.nav-item` high, `radius.md`, icon `size.icon` + `type.body` label, `space.md` left padding, accent pill on the left when selected | rest, hover, pressed, selected, focus | Role tab (in a tab list); name is the label; selected state exposed |
| Card | `color.surface.card`, `elevation.1`, `radius.lg`, `space.lg` padding | rest; clickable cards add hover and pressed | Group with the card title as name |
| Settings row | Inside a card or as a stacked row group: icon (optional) + title (`type.body-strong`) + one description line (`type.caption`, secondary) on the left, the control on the right; `size.row` or `size.row-tall` high; rows in one card are split by `color.stroke.divider` | rest, hover when the whole row is clickable, disabled | The control's name is the row title; the description is its description |
| Tile (quick panel) | `size.tile` high, `radius.lg`, icon `size.icon-lg` top left, label `type.body-strong` and state caption `type.caption` below; off fill `color.control.fill` with `color.stroke.control`, on fill `color.accent.default` | rest, hover, pressed, on, off, disabled, busy, unavailable | Role toggle button for on/off tiles (pressed state exposed), button for actions; name is the label, the caption is the description |
| Toggle switch | Track `size.toggle-width` by `size.toggle-height`, `radius.pill`; thumb `size.toggle-thumb-off` off, `size.toggle-thumb-on` on, moves in `motion.normal`; label on the left in a settings row, `On` / `Off` text to the left of the track | off, on, hover, pressed (thumb widens 3 points), disabled, focus | Role switch (toggle) with on/off state; name is the row title |
| Segmented control | `size.control` high (`size.control-panel` on the quick panel), `radius.md` outer, segments of equal width, icon over or beside a short label, a selected indicator of `color.accent.default` that slides in `motion.normal` | segment rest, hover, pressed, selected, disabled, focus (arrow keys move the selection) | Role radio group; each segment is a radio button named by its label |
| List row | `size.row` high, `space.md` horizontal padding, leading icon `size.icon-sm` or app icon, title and optional caption, trailing subtle buttons `size.control-compact` | rest, hover, pressed, selected, disabled | Role list item; trailing buttons have names like `Launch Code` |
| Empty state | Centred in its card: `size.icon-xl` icon in `color.text.secondary`, a `type.body-strong` line, a `type.caption` line, one primary or link button | - | The text is read as a group; the button is focusable |
| Info bar | Full width of its card, `radius.md`, soft status fill, status icon, title (`type.body-strong`) and message, optional action button and close | info, success, warning, error | Role status (polite) for info and success, alert for errors |
| Toast | Floating, `radius.xl`, `elevation.3`, `color.surface.card`, `size.toast-width` wide, icon + title + one line + optional action; in the bottom right of the work area above the taskbar, stacked up to 3; shows for 4 s (errors stay until closed) | enter, rest, hover (pauses the timer), exit | Announced as a polite notification with its title and line; never takes focus |
| Hotkey capture | `size.control` high box with keycaps (`size.keycap` high, `radius.sm`, `color.surface.soft`, `type.keycap`) for the current combination, an `Edit` subtle button; in capture mode the box shows `Press a combination` and records the next key with modifiers; Esc cancels, Backspace clears | rest, capturing, valid, conflict (error line names the other feature), refused by Windows (error line), disabled | Role button `Change hotkey for <feature>`, current value as its description; capture mode announced |
| Button primary | `size.control` high, at least `size.button-min-width` wide, `radius.md`, `color.accent.default` fill, `color.text.on-accent` label | rest, hover, pressed, disabled, focus, busy | Role button; name is the label |
| Button secondary | Same size, `color.control.fill`, `color.control.text` label, `size.stroke` `color.stroke.control` border | rest, hover, pressed, disabled, focus, busy | Role button |
| Button subtle | Same size or `size.control-compact`, no fill at rest, `color.control.subtle-hover` on hover; icon-only variant is square | rest, hover, pressed, disabled, focus | Role button; icon-only buttons always have a name and a tooltip |
| Tooltip | `color.surface.flyout`, `elevation.2`, `radius.md`, `type.caption`, 8 by 6 points padding, at most `size.tooltip-max` wide; after 500 ms hover or at once on keyboard focus | shown, hidden | Exposed as the control's description |
| Dialog | `radius.xl`, `elevation.4` over `color.scrim`, `size.dialog-width` wide (`size.dialog-width-wide` for the group editor), title `type.subtitle`, body, a footer with the primary button on the left of the secondary one, both right aligned | open, busy | Role dialog with the title as name; focus moves in and is trapped; Esc is the secondary action |
| Combo box | `size.control` high, `radius.md`, `color.control.fill`, `chevron-down`; list in `color.surface.flyout` with `elevation.2` | rest, hover, pressed, open, disabled, focus | Role combo box with its row title as name |
| Text box | `size.control` high, `radius.md`, `color.control.fill`, `size.stroke` `color.stroke.control` with a `color.stroke.control-strong` bottom edge that turns into a 2 point accent edge on focus | rest, hover, focus, invalid, disabled | Role edit with its row title as name |
| Slider | `size.slider-track` track in `color.stroke.control-strong`, `size.slider-thumb` thumb, accent fill left of the thumb, value shown as caption | rest, hover, pressed, disabled, focus (arrow keys) | Role slider with name, value and range |
| Progress ring | `size.progress-sm` or `size.progress-lg`, accent stroke 2 points | indeterminate, determinate | Role progress bar with a name |
| Display picker | A row of small display shapes in their real arrangement (scaled to fit `size.display-picker-height`), each with its number, the same number its drag panel badge and the identify badge show (the number in the device name; a display without one takes the lowest free number); the chosen one in accent | rest, hover, selected, not connected | Radio group, each display named `Display 2, 2560 by 1440, primary` |

## Window anatomy

Settings window: `size.window-width` by `size.window-height` by default, at least `size.window-min-width` by `size.window-min-height`. The title bar keeps the system caption buttons and is drawn dark in the dark theme (`DWMWA_USE_IMMERSIVE_DARK_MODE`). Left: navigation pane (`size.nav-width`) with the mark and the app name on top, then nav items, then `About` at the bottom. Right: the page, with `type.title` page title and cards in a single column of at most `size.page-max` wide, centred in the remaining width with `space.xl` margins; the page scrolls, the navigation does not.

Quick panel: `size.panel-width` wide, `radius.xl`, `elevation.3`, docked `size.panel-dock` from the corner of the work area. Header row (mark, `DisplayWise`, settings button), a grid of tiles (two or three per row), the display mode segmented control with the current mode selected, the app groups list, and an inline status line for the last result.

## Sketch rules

HTML sketches import `tokens.css` and show each screen at 100 and 115 percent, in light and dark. A sketch that needs a value that is not a token adds it here and to `tokens.json` first, then rebuilds `tokens.css`.
