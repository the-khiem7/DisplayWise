# DisplayWise design system

Status: draft for v0.2.0. This file is the single source of the visual language. Code (a `tokens` module), HTML sketches (CSS custom properties) and tests read the same names from the tables below. A value changes here first, then in code and sketches.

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
| This file | dotted | `color.surface.card` |
| CSS (sketches, landing page) | custom property, dots and camel case become dashes | `--color-surface-card` |
| Rust (`displaywise-platform::tokens`) | module path and snake case | `tokens::color::SURFACE_CARD` (a `Theme` field for colours) |

Colours resolve per theme (`light`, `dark`, `contrast`). Sizes are points; code multiplies them by `dpi / 96` and rounds each size on its own to whole pixels, as the drag panel model already does.

## Typography

Font: `Segoe UI Variable` (the system font of Windows 11), loaded at run time from the system fonts folder; it is never bundled. The text optical size axis follows the size (`Text` up to 14 points, `Display` from 28 points). Fallback order: `Segoe UI` (static files, regular and semibold), then the built-in font of the UI library. CSS sketches use `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`.

| Token | Size / line height (pt) | Weight | Use |
|---|---|---|---|
| `type.caption` | 12 / 16 | 400 | Secondary lines, hotkey hints, badges in lists |
| `type.body` | 14 / 20 | 400 | Default text, setting descriptions |
| `type.body-strong` | 14 / 20 | 600 | Setting titles, tile labels, list row titles |
| `type.body-large` | 18 / 24 | 400 | First run intro text |
| `type.subtitle` | 20 / 28 | 600 | Section titles inside a page, dialog titles |
| `type.title` | 28 / 36 | 600 | Page title in settings |
| `type.panel-label` | 20 / 24 | 700 | Display buttons of the drag panel (approved look) |
| `type.badge` | per badge height | 700 | Number badge of the drag panel |

Numbers that change in place (timers, counts) use tabular figures where the font has them; the static `Segoe UI` digits are tabular.

## Spacing

Base unit 4 points.

| Token | pt | Typical use |
|---|---|---|
| `space.2xs` | 2 | Icon to its focus ring |
| `space.xs` | 4 | Between the two drag panel cards, icon to label in a compact tile |
| `space.sm` | 8 | Inside a control, between controls in a row, between tiles |
| `space.md` | 12 | Card padding (compact), panel outer margin, list row horizontal padding |
| `space.lg` | 16 | Card padding, gap between cards in a page |
| `space.xl` | 24 | Page side margin, gap between page sections |
| `space.2xl` | 32 | Top margin of a page title |
| `space.3xl` | 48 | First run hero spacing |

Component sizes:

| Token | pt | Use |
|---|---|---|
| `size.control` | 32 | Button, text box, hotkey box, combo box height |
| `size.control-compact` | 24 | Small subtle buttons in list rows |
| `size.row` | 48 | Settings row (single line), list row |
| `size.row-tall` | 64 | Settings row with a description line |
| `size.nav-item` | 36 | Left navigation item |
| `size.nav-width` | 240 | Left navigation pane (collapses to 48 under 640 points of window width) |
| `size.tile` | 72 | Quick panel tile height |
| `size.icon` | 20 | Default icon |
| `size.icon-sm` | 16 | Icons in list rows, captions, menus |
| `size.icon-lg` | 24 | Quick panel tile icons, empty state icon (48 for the large variant) |
| `size.toggle` | 40 x 20 | Toggle switch track |
| `size.focus-ring` | 2 | Outer focus ring width |

## Corner radius

| Token | pt | Use |
|---|---|---|
| `radius.sm` | 4 | Focus ring inner offset shapes, small chips, keycaps |
| `radius.md` | 6 | Buttons, text boxes, segmented control, combo boxes |
| `radius.lg` | 10 | Cards, settings rows grouped in a card, quick panel tiles |
| `radius.xl` | 16 | Floating panels: quick panel window, drag panel cards, toasts, dialogs |
| `radius.pill` | 999 | Toggle track, status pills |
| `radius.panel-button` | 11 | Drag panel display button (approved look) |
| `radius.panel-box` | 8 | Drag panel layout box (approved look) |

The settings window keeps the rounded corners Windows 11 gives framed windows (DWM corner preference `round`).

## Elevation

Depth comes from layering surfaces first and shadows second. Shadows are given as offset y / blur / colour; light and dark differ.

| Token | Light | Dark | Use |
|---|---|---|---|
| `elevation.0` | none | none | Page background, nav pane |
| `elevation.1` | 1px `color.stroke.card`, 0 / 2 / `#14161a` at 4 percent | 1px `color.stroke.card`, no shadow | Cards and settings rows |
| `elevation.2` | 0 / 4 / 12 `#14161a` at 14 percent | 0 / 4 / 12 black at 40 percent | Tooltip, combo box flyout, tray-style menus drawn by the app |
| `elevation.3` | 0 / 1 / 2 at 8 percent plus 0 / 12 / 30 at 18 percent (`#14161a`) | 0 / 1 / 2 black at 50 percent plus 0 / 14 / 34 black at 60 percent | Quick panel, drag panel, toasts (approved drag panel shadow) |
| `elevation.4` | 0 / 16 / 40 `#14161a` at 24 percent | 0 / 16 / 40 black at 65 percent | Dialogs, with a scrim of `color.scrim` behind them |

## Colour

### Surfaces and backdrop

The settings window asks Windows for the main window backdrop material (Mica, `DWMSBT_MAINWINDOW`) when Windows offers it and the transparency effects option is on. The surface tokens then paint the content layer over it with the alpha given below. When the backdrop is not available (Windows 10, transparency effects off, a renderer that cannot be transparent, or high contrast), the same layout is painted opaque with `color.surface.base`, so the look degrades to flat neutral layers and nothing else changes. Floating panels (quick panel, drag panel, toasts) are always opaque layered windows with their own shadow.

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.surface.base` | `#f2f3f6` | `#111317` | Window background; opaque fallback of the backdrop |
| `color.surface.backdrop-tint` | `#f2f3f6` at 0 percent | `#111317` at 0 percent | Over the system backdrop the base is not painted |
| `color.surface.layer` | `#ffffff` at 50 percent (opaque fallback `#f9fafb`) | `#ffffff` at 4 percent (fallback `#181b20`) | Content pane right of the navigation |
| `color.surface.card` | `#ffffff` | `#1b1e23` | Cards, settings rows, floating panels, drag panel cards |
| `color.surface.card-hover` | `#f9fafb` | `#20242a` | Clickable card or row under the pointer |
| `color.surface.card-pressed` | `#f5f6f8` | `#1d2025` | Clickable card or row pressed |
| `color.surface.soft` | `#f5f6f8` | `#16181c` | Recessed areas, drag panel display button at rest |
| `color.surface.flyout` | `#ffffff` | `#22262c` | Tooltips, combo box lists, menus drawn by the app |
| `color.scrim` | `#14161a` at 30 percent | black at 50 percent | Behind dialogs |

### Controls

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.control.fill` | `#ffffff` | `#262a31` | Secondary button, text box, hotkey box, combo box at rest |
| `color.control.fill-hover` | `#f5f6f8` | `#2c3038` | Same, under the pointer |
| `color.control.fill-pressed` | `#eceef2` | `#23262d` | Same, pressed |
| `color.control.fill-disabled` | `#f5f6f8` | `#1f2227` | Same, disabled |
| `color.control.subtle-hover` | `#14161a` at 6 percent | `#ffffff` at 6 percent | Subtle button, nav item, list row under the pointer |
| `color.control.subtle-pressed` | `#14161a` at 4 percent | `#ffffff` at 4 percent | Same, pressed |
| `color.control.toggle-off` | `#5b6370` (thumb and 1px track border) | `#a0a7b2` | Toggle off |
| `color.box.fill` | `#eef0f4` | `#262a31` | Drag panel layout box (approved look), layout icons |
| `color.box.line` | `#b9c0cc` | `#4a505b` | Drag panel layout box rules |

### Strokes

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.stroke.card` | `#e4e7ec` | `#2a2e35` | Card and panel borders, dividers |
| `color.stroke.control` | `#d5d9e0` | `#3a3f48` | Control borders at rest |
| `color.stroke.control-strong` | `#8b93a0` | `#7c8491` | Text box bottom edge, toggle off border |
| `color.stroke.divider` | `#e4e7ec` | `#2a2e35` | Lines between list rows |

### Text

| Token | Light | Dark | Use |
|---|---|---|---|
| `color.text.primary` | `#14161a` | `#f3f4f6` | Titles and body |
| `color.text.secondary` | `#5b6370` | `#a0a7b2` | Descriptions, captions, hotkey hints |
| `color.text.disabled` | `#9aa1ac` | `#5d636d` | Disabled labels |
| `color.text.on-accent` | `#ffffff` or `#14161a`, see below | `#0e1013` or `#ffffff` | Text and icons on accent fills |
| `color.text.link` | `color.accent.text` | `color.accent.text` | Links and link buttons |

### Accent

The accent comes from the Windows accent colour, read at start and when Windows reports a change (`UISettings` accent colour values, read only). The brand teal is the default when the system value cannot be read and when the setting `appearance.accent` is `brand`. Windows gives the accent with three lighter and three darker shades; DisplayWise takes them in this order:

| Token | Light theme | Dark theme | Brand default (light / dark) |
|---|---|---|---|
| `color.accent.default` | system accent dark 1 | system accent light 2 | `#0a7f70` / `#2dd4bf` |
| `color.accent.hover` | system accent dark 2 | system accent light 1 | `#08695d` / `#5eead4` |
| `color.accent.pressed` | system accent | system accent light 3 at 80 percent | `#0c8f7e` / `#26b8a5` |
| `color.accent.soft` | `color.accent.default` at 16 percent | `color.accent.default` at 24 percent | `#0a7f70` at 16 percent / `#2dd4bf` at 24 percent |
| `color.accent.text` | system accent dark 2 | system accent light 2 | `#0a7f70` / `#2dd4bf` |
| `color.accent.disabled` | `#14161a` at 22 percent | `#ffffff` at 16 percent | same |

`color.text.on-accent` is chosen per accent value: the text colour with the higher contrast against `color.accent.default` (white or `#14161a` in light, `#0e1013` or white in dark). Any accent pair must reach 4.5:1 for text and 3:1 for icons and the selected state against `color.surface.card`; when a system accent fails that, the next darker (light theme) or lighter (dark theme) shade is used. The brand teal passes: `#0a7f70` on white is about 4.9:1 and `#2dd4bf` on `#1b1e23` about 9:1.

The drag panel and its badges use the same accent tokens, so with `appearance.accent = brand` they look exactly like the approved v0.1 panel.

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

Error text is never `light red on white`: it uses `color.status.error`, which reaches 4.5:1 on cards in both themes.

### Focus

Keyboard focus shows a two-ring outline outside the control, with the control's own radius plus 2 points:

| Token | Light | Dark |
|---|---|---|
| `color.focus.outer` (2 pt) | `#14161a` | `#ffffff` |
| `color.focus.inner` (1 pt, inside the outer ring) | `#ffffff` | `#000000` |

The focus ring appears only after keyboard navigation, never on a mouse press.

### High contrast

When Windows high contrast is on (`SPI_GETHIGHCONTRAST`), the backdrop, shadows, soft fills and the accent tokens are dropped and every token maps to a system colour:

| Tokens | System colour |
|---|---|
| `color.surface.*`, `color.control.fill*` | `Window` (`COLOR_WINDOW`) |
| `color.text.primary`, `color.text.secondary`, all strokes | `WindowText` |
| `color.accent.default`, selected and on states, focus outer | `Highlight` |
| `color.text.on-accent` | `HighlightText` |
| `color.text.disabled`, `color.accent.disabled` | `GrayText` |
| `color.text.link` | `HotTrack` |
| Buttons | `ButtonFace` fill, `ButtonText` text, `WindowText` border |

State is then shown by fill and border changes only, never by a soft tint.

## States

| State | Visual rule |
|---|---|
| Rest | Token at rest (`color.control.fill`, `color.surface.card`) |
| Hover | Next fill step (`*-hover`), no size change; pointer cursor stays the arrow |
| Pressed | `*-pressed` fill; content keeps its place (no shrink), text goes to `color.text.secondary` on secondary buttons |
| Focus (keyboard) | Two-ring focus outline (`color.focus.*`) |
| On / selected | Accent fill with `color.text.on-accent` (tiles, primary button, toggle track, selected segment, lit drag panel button); a nav item shows a 3 x 16 point accent pill on its left edge and `color.control.subtle-hover` fill |
| Off | Neutral fill, icon in the outline variant, secondary caption shows the state in words for screen readers and for clarity |
| Disabled | `*-disabled` fill and `color.text.disabled`; no hover; tooltip says why when the reason is not obvious |
| Busy | Label kept, a 16 point progress ring replaces the icon; the control is disabled |
| Error | `color.status.error` border on the field and an error line under it with the error icon; panels show an error toast or info bar |
| Unavailable (no device, display not connected) | Disabled look plus a caption with the reason, for example `No microphone` |

## Icons

The icons are drawn for this project on a 20 by 20 point grid (16 by 16 for the small size) with a 1.5 point stroke, round caps and joins, 2 points of padding, and the same line language as the drag panel (small screens with regions). Each icon has an outline variant; on/off actions also have a filled variant for the on state. The sources are SVG files under `assets/icons/`, one file per icon and variant, named `<name>.svg` and `<name>-filled.svg`, licensed AGPL-3.0 with the rest of the repository. The settings window and the native panels render the same files, so an icon looks the same in every window.

No icon is taken from another set. If one ever is, its row below must name the set, the file, the licence (open licences only: MIT, ISC, Apache-2.0, CC0 or CC-BY with credit) and the credit line, and the licence text goes into `assets/icons/LICENSES.md`.

| Icon | Use | Filled variant | Source | Licence |
|---|---|---|---|---|
| `mark` | App mark in the nav header, first run, about, toasts | no (it is the mark) | drawn here (same shape as the tray icon) | AGPL-3.0 |
| `show-desktop` | Quick panel tile | no | drawn here | AGPL-3.0 |
| `mic` | Quick panel tile, mic live | yes | drawn here | AGPL-3.0 |
| `mic-off` | Quick panel tile, mic muted | yes | drawn here | AGPL-3.0 |
| `screenshot` | Quick panel tile, screenshot toast | no | drawn here | AGPL-3.0 |
| `record` | Quick panel tile, opens the recording tool | yes | drawn here | AGPL-3.0 |
| `cursor-lock` | Quick panel tile, tray menu, toast | yes | drawn here | AGPL-3.0 |
| `cursor-free` | Cursor lock off | no | drawn here | AGPL-3.0 |
| `cursor-shake` | Shake to locate setting | no | drawn here | AGPL-3.0 |
| `mode-pc-only` | Display mode segment | yes (selected) | drawn here | AGPL-3.0 |
| `mode-duplicate` | Display mode segment | yes | drawn here | AGPL-3.0 |
| `mode-extend` | Display mode segment | yes | drawn here | AGPL-3.0 |
| `mode-second-only` | Display mode segment | yes | drawn here | AGPL-3.0 |
| `layout` | Window switcher nav item and setting | no | drawn here (a screen with a quarter lit) | AGPL-3.0 |
| `app-group` | App groups nav item, group rows, quick panel group rows | no | drawn here | AGPL-3.0 |
| `launch` | Launch a group | no | drawn here | AGPL-3.0 |
| `display` | Display picker, identify displays | no | drawn here | AGPL-3.0 |
| `general` | General nav item | no | drawn here | AGPL-3.0 |
| `keyboard` | Hotkeys nav item, hotkey capture | no | drawn here | AGPL-3.0 |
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

| Token | Duration | Easing | Use |
|---|---|---|---|
| `motion.fast` | 90 ms | `motion.ease.standard` | Hover and press fills, focus ring in |
| `motion.normal` | 160 ms | `motion.ease.standard` | Toggle thumb, segmented control indicator, tile on/off, nav pill move |
| `motion.enter` | 220 ms | `motion.ease.decelerate` | Quick panel and toast in: fade from 0 and slide 8 points from the docked edge; dialog in: fade and scale from 0.96 |
| `motion.exit` | 120 ms | `motion.ease.accelerate` | Quick panel, toast and dialog out: fade |
| `motion.page` | 160 ms | `motion.ease.decelerate` | Settings page change: content fades in and rises 12 points |
| `motion.ease.standard` | - | cubic-bezier(0.3, 0, 0.2, 1) | |
| `motion.ease.decelerate` | - | cubic-bezier(0.1, 0.9, 0.2, 1) | |
| `motion.ease.accelerate` | - | cubic-bezier(0.7, 0, 1, 0.5) | |

The drag panel keeps its v0.1 behaviour: it appears and disappears without animation, because it must follow the drag with no delay.

Reduced motion: when the Windows option for animation effects is off (`SPI_GETCLIENTAREAANIMATION` false), every duration above is 0 and only colour changes remain, applied at once. The shake ring keeps its shrink, because the ring is the feature itself; its length is the only motion left.

## Components

Each component lists its parts, sizes, states and what a screen reader hears (role and name). Sizes are tokens from above.

| Component | Anatomy and sizes | States | Accessibility |
|---|---|---|---|
| Nav item | `size.nav-item` high, `radius.md`, icon `size.icon` + `type.body` label, 12 points left padding, accent pill on the left when selected | rest, hover, pressed, selected, focus | Role tab (in a tab list); name is the label; selected state exposed |
| Card | `color.surface.card`, `elevation.1`, `radius.lg`, `space.lg` padding | rest; clickable cards add hover and pressed | Group with the card title as name |
| Settings row | Inside a card or as a stacked row group: icon (optional) + title (`type.body-strong`) + one description line (`type.caption`, secondary) on the left, the control on the right; `size.row` or `size.row-tall` high; rows in one card are split by `color.stroke.divider` | rest, hover when the whole row is clickable, disabled | The control's name is the row title; the description is its description |
| Tile (quick panel) | `size.tile` high, `radius.lg`, icon `size.icon-lg` top left, label `type.body-strong` and state caption `type.caption` below; off fill `color.control.fill` with `color.stroke.control`, on fill `color.accent.default` | rest, hover, pressed, on, off, disabled, busy, unavailable | Role toggle button for on/off tiles (pressed state exposed), button for actions; name is the label, the caption is the description |
| Toggle switch | Track `size.toggle`, `radius.pill`; thumb 12 points off, 14 points on, moves in `motion.normal`; label on the left in a settings row, `On` / `Off` text to the left of the track | off, on, hover, pressed (thumb widens 3 points), disabled, focus | Role switch (toggle) with on/off state; name is the row title |
| Segmented control | `size.control` high (40 on the quick panel), `radius.md` outer, segments of equal width, icon over or beside a short label, a selected indicator of `color.accent.default` that slides in `motion.normal` | segment rest, hover, pressed, selected, disabled, focus (arrow keys move the selection) | Role radio group; each segment is a radio button named by its label |
| List row | `size.row` high, 12 points horizontal padding, leading icon `size.icon-sm` or app icon, title and optional caption, trailing subtle buttons `size.control-compact` | rest, hover, pressed, selected, disabled | Role list item; trailing buttons have names like `Launch Code` |
| Empty state | Centred in its card: `size.icon-lg` x 2 icon in `color.text.secondary`, a `type.body-strong` line, a `type.caption` line, one primary or link button | - | The text is read as a group; the button is focusable |
| Info bar | Full width of its card, `radius.md`, soft status fill, status icon, title (`type.body-strong`) and message, optional action button and close | info, success, warning, error | Role status (polite) for info and success, alert for errors |
| Toast | Floating, `radius.xl`, `elevation.3`, `color.surface.card`, 360 points wide, icon + title + one line + optional action; in the bottom right of the work area above the taskbar, stacked up to 3; shows for 4 s (errors stay until closed) | enter, rest, hover (pauses the timer), exit | Announced as a polite notification with its title and line; never takes focus |
| Hotkey capture | `size.control` high box with keycaps (`radius.sm`, `color.surface.soft`) for the current combination, an `Edit` subtle button; in capture mode the box shows `Press a combination` and records the next key with modifiers; Esc cancels, Backspace clears | rest, capturing, valid, conflict (error line names the other feature), refused by Windows (error line), disabled | Role button `Change hotkey for <feature>`, current value as its description; capture mode announced |
| Button primary | `size.control` high, at least 96 points wide, `radius.md`, `color.accent.default` fill, `color.text.on-accent` label | rest, hover, pressed, disabled, focus, busy | Role button; name is the label |
| Button secondary | Same size, `color.control.fill`, 1 point `color.stroke.control` | rest, hover, pressed, disabled, focus, busy | Role button |
| Button subtle | Same size or `size.control-compact`, no fill at rest, `color.control.subtle-hover` on hover; icon-only variant is square | rest, hover, pressed, disabled, focus | Role button; icon-only buttons always have a name and a tooltip |
| Tooltip | `color.surface.flyout`, `elevation.2`, `radius.md`, `type.caption`, 8 x 6 points padding, max 320 points wide; after 500 ms hover or at once on keyboard focus | shown, hidden | Exposed as the control's description |
| Dialog | `radius.xl`, `elevation.4` over `color.scrim`, 440 points wide (560 for the group editor), title `type.subtitle`, body, a footer with the primary button on the left of the secondary one, both right aligned | open, busy | Role dialog with the title as name; focus moves in and is trapped; Esc is the secondary action |
| Combo box | `size.control` high, `radius.md`, `color.control.fill`, `chevron-down`; list in `color.surface.flyout` with `elevation.2` | rest, hover, pressed, open, disabled, focus | Role combo box with its row title as name |
| Text box | `size.control` high, `radius.md`, `color.control.fill`, 1 point `color.stroke.control` with a 1 point `color.stroke.control-strong` bottom edge that turns into a 2 point accent edge on focus | rest, hover, focus, invalid, disabled | Role edit with its row title as name |
| Slider | 4 point track, 20 point thumb, accent fill left of the thumb, value shown as caption | rest, hover, pressed, disabled, focus (arrow keys) | Role slider with name, value and range |
| Progress ring | 16 or 24 points, accent stroke 2 points | indeterminate, determinate | Role progress bar with a name |
| Display picker | A row of small display shapes in their real arrangement (scaled to fit 120 points high), each with its number; the chosen one in accent | rest, hover, selected, not connected | Radio group, each display named `Display 2, 2560 by 1440, primary` |

## Window anatomy

Settings window: 880 by 640 points by default, at least 640 by 480. The title bar keeps the system caption buttons and is drawn dark in the dark theme (`DWMWA_USE_IMMERSIVE_DARK_MODE`). Left: navigation pane (`size.nav-width`) with the mark and the app name on top, then nav items, then `About` at the bottom. Right: the page, with `type.title` page title and cards in a single column of at most 720 points wide, centred in the remaining width with `space.xl` margins; the page scrolls, the navigation does not.

Quick panel: 360 points wide, `radius.xl`, `elevation.3`, docked 12 points from the corner of the work area. Header row (mark, `DisplayWise`, settings button), a grid of tiles (two or three per row), the display mode segmented control, the app groups list, and an inline status line for the last result.

## Sketch rules

HTML sketches import one stylesheet generated from these tables (`tokens.css`) and show each screen at 100 and 115 percent, in light and dark. A sketch that needs a value that is not a token adds it here first.
