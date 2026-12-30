# DisplayWise v0.2.0 screen inventory

Status: reviewed for v0.2.0. Each candidate screen or concern was looked at against the v0.1.0 code and gets one decision: **build** (part of v0.2.0), **later** (kept for a later release), or **skip** (not planned). The visual rules are in `design-system.md`.

## What v0.1.0 shows today

- Quick panel (`displaywise-platform::panel_host`, `panel_layout`): an opaque dark grey window drawn with GDI, 360 by about 330 points, square GDI rounded buttons without anti-aliasing and no icons. Rows: `Show desktop`, `Mic: on`, `Screenshot`, `Record screen`, `Cursor lock: off`; a `Display mode` caption and four text buttons (`PC only`, `Duplicate`, `Extend`, `Second only`); an `App groups` caption with up to six group buttons, or the text `App groups: none saved yet`; a status line. State is written in the label (`Mic: muted`). Dark only, it does not follow the Windows app mode. Only Esc works from the keyboard and screen readers see one unnamed window.
- Settings window (`displaywise::app`, `groups_ui`): one egui page, 560 by 620 points, that scrolls. Headings, checkboxes, a long explanation paragraph about the Windows snap bar, a combo box for the dock display, free text fields for hotkeys that validate on every key, the app group list as collapsible headers with inline rename, delete confirmation and capture list, the full configuration file path (which contains the Windows user name), and a summary line of hotkeys that still names the `overlay` hotkey of the removed full-screen grid. Errors are drawn in light red, which is hard to read on the light theme.
- Tray menu (`tray-icon`): `Quick panel`, `Lock cursor to this display` (check item), `Launch group` sub menu, `Settings`, `Quit`; native Windows menu.
- Drag panel, badges and preview (`switcher_panel`, `panel_render`, `raster`): the approved look of v0.1.0 with its own colour table, already close to the tokens.
- Nothing is shown at the first start: the app goes straight to the tray.

## Decisions

| Screen or concern | Decision | Reason |
|---|---|---|
| First run and onboarding | build | The app starts hidden in the tray, so a new user sees nothing; one welcome window on the first start (no config file yet) shows the three features, their hotkeys, the start with Windows switch and `Open settings`, then never again |
| Tray menu | build (small) | Keep the native Windows menu, which already looks like the system; add icons to entries, separators between action groups, the lock state in the label (`Release cursor` when locked), `About` and a disabled `No app groups yet` entry instead of a hidden sub menu |
| Quick panel | build | The main daily surface and the worst gap: tiles with icons and on/off states, a display mode segmented control, a group list with an empty state, light and dark themes, keyboard navigation and accessible names |
| Settings: shell with left navigation | build | One long page has no structure; a left navigation with one page per area gives grouping, short pages and room for help text |
| Settings: General | build | Start with Windows, theme (follow Windows, light, dark), accent (Windows accent or the brand teal), the configuration folder with `Open folder` (shown without the user name), reset to defaults |
| Settings: Window switcher | build | The on/off switch, a small picture of the drag panel, the note about the Windows snap bar as a compact info bar with `Open Windows settings` |
| Settings: Cursor | build | Lock on/off, `Lock now`, current state, shake ring on/off and sensitivity slider; the lock hotkey moves to Hotkeys and is linked from here |
| Settings: Hotkeys | build | One list of every hotkey with the hotkey capture control, conflict and refusal errors per row; replaces the free text fields and the summary line |
| Settings: Quick panel | build | Not in the requested list but a section in v0.1.0: on/off, dock display (display picker), screenshot folder with `Choose...` and `Open`, `Open the panel now` |
| Settings: App groups | build | Group list as cards with launch, edit and delete; launch results shown in the card; `New group` opens the group editor |
| Settings: About | build | Version, licence, source link, `Check for updates` link that opens the releases page in the browser (the app itself makes no network call) |
| Drag layout panel, badges and preview | build (tokens only) | Approved look stays; its colour table is replaced by the shared tokens so a theme or accent change reaches it; sizes and behaviour stay as DW-D19 |
| App group editor | build | A dialog for new and existing groups: name, window picker with app icons and titles, entry list with display picker per entry, remove, and the wait time; replaces the inline capture list |
| Hotkey capture | build | Typing `Ctrl+Alt+P` by hand is error prone; a capture control records the keys and shows conflicts at once |
| About and update check | build About; update check later | About is cheap and expected. An automatic update check needs a network call, which the product does not make; it would only come as an opt-in setting that is off by default and asked for separately |
| Empty states | build | No groups (settings and quick panel), no capturable windows in the editor, no microphone, a saved display that is not connected |
| Toasts and inline feedback | build | Actions started from the tray or a hotkey (launch group, cursor lock, screenshot) give no feedback today; one native toast style for those, info bars and inline lines inside windows |
| Error states | build | Every failure path already has a message string; give each a place (field error line, info bar, toast) and the error colour token |
| Accessibility: keyboard | build | Settings: tab order, arrow keys in nav, segmented control and lists, Esc closes dialogs. Quick panel: Tab and arrow keys between tiles, Enter and Space press, Esc closes |
| Accessibility: screen reader names | build | Settings get names from the UI library's accessibility tree (on by default). The quick panel, drawn natively, needs its own tree: expose it through the same accessibility library on its window handle |
| Accessibility: contrast | build | All text pairs at 4.5:1 and non-text state at 3:1, checked by a unit test over the token tables |
| Accessibility: high contrast | build | Map tokens to system colours when high contrast is on (`design-system.md`, High contrast) |
| DPI 100 to 200 percent | build (test) | Every surface scales from points already; v0.2.0 adds light and dark screenshots at 100 and 115 percent as evidence and model tests at 100, 125, 150, 175 and 200 percent |

## Missing screens found

| Screen | Decision | Reason |
|---|---|---|
| Identify displays | build | Group entries, the dock display and the drag panel all use display numbers; a button that shows the drag panel number badges on every display for 3 s, reusing the badge windows, lets a person match numbers to displays |
| Group launch progress and result | build | Today results are a text list inside the collapsed group; show a per-app result list in the group card and a toast with `2 of 3 placed` and `Show details` when started from the tray or the panel |
| Cursor lock indicator | build | The lock is invisible except in the tray tooltip; a toast at lock and release (`Cursor locked to display 1`, release hotkey shown) |
| Confirm delete | build | Replace the inline `Confirm delete / Keep` buttons by a small dialog that names the group |
| Settings window on another display or scale | build (test) | The window moves between displays of different scale; covered by the DPI tests |
| Hotkey refused by Windows | build | A refused registration is a common, silent failure today; shown as an error line on the Hotkeys row and a warning dot on the Hotkeys nav item |
| Settings search | skip | Six short pages do not need search |
| Quit confirmation | skip | Quitting is harmless and the lock is released on exit |
| Crash or diagnostics report window | later | Useful for bug reports; needs a privacy review of what it would collect |
| Per-display wallpaper, brightness and app swap screens | later | Features of the v0.3 backlog, not part of the look overhaul |
| Touch-first variant of the quick panel | later | No touch device to test with; tiles already keep 40 point targets |
| Windows system notifications instead of own toasts | skip | System notifications from an unpackaged app need an app identity registration (a shortcut with an application id), which writes outside the app's own folder; own toasts need none |

## Settled items

- The `overlay` hotkey (`hotkeys.overlay_toggle`, default `Ctrl+Alt+Space`) has no feature since the full-screen grid was removed. The Hotkeys page does not list it and it no longer blocks other hotkeys; it stays in the configuration file so older files load.
- The display mode segmented control shows the current mode, read with a read-only query of the display configuration (`QueryDisplayConfig`); when that fails no segment is selected.
- The accent follows the Windows accent with the brand teal as fallback and setting; the drag panel keeps the brand teal. See `design-system.md`, Settled choices.
- The per-display wallpaper, brightness and app swap screens belong to the v0.3 feature backlog.