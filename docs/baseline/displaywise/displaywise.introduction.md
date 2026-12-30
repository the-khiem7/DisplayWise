---
baseline_schema: "3.1.0"
pack: "displaywise"
document: "introduction"
status: "active"
updated: "2026-12-31"
code_ref: "659b2bd"
---

# DisplayWise - Introduction

## Scope

DisplayWise is a lightweight desktop app that makes working across several displays fast on any Windows machine: moving and splitting windows between displays, reopening a whole set of apps in one action, a quick control panel placed on any display, and cursor tools. It is built by an indie maker for their own daily use first, then published on GitHub as open source.

## Pain points

| Pain point | Today |
|---|---|
| Moving a window to another display and placing it (half, quarter) | Manual drag and resize, or keyboard shortcuts that are hard to remember |
| Reopening the same set of apps for a task (coding, meetings) | Open each app by hand and arrange it again every time |
| Common actions (show desktop, mute mic, projection mode, screenshot, screen recording) | Spread across tray icons, shortcuts and settings pages |
| Cursor escapes to another display during games or presentations | No simple built-in lock |
| Losing the cursor on a large multi-display desk | No quick locate gesture across displays |

## Example situation

1. The user plugs a laptop into an external display and drags a code editor window. A small panel appears under the cursor with one button per display and a row of layout boxes, and a light preview shows where the window will go; dropping the window on button "2" moves it to display 2 and maximizes it there, and dropping it on the "left half" box places it in the left half of the target display (see "Window Switcher interaction").
2. The user clicks the "Code" app group: the editor, a terminal and a browser open together, each at its saved position and display.
3. During a game or presentation the user locks the cursor to one display; when the cursor is lost, shaking the mouse highlights it.

## Target (MVP v0.1)

| Feature | Behaviour |
|---|---|
| Window Switcher | Small panel under the cursor while dragging a window: a button per display to maximize it there, layout boxes to place it as quarter or half, a target preview and a number badge on every display (see "Window Switcher interaction") |
| App Groups | Capture open apps and their positions as a named group; relaunch and place the whole group; no group limit |
| Quick Panel | Small touch-friendly panel docked on any chosen display: show desktop, mic mute toggle, projection mode, screenshot, screen recording |
| Cursor tools | Lock cursor to one display; shake to locate |
| Tray and settings | Tray icon, settings window, start with Windows, TOML config |

Planned for v0.3, after the v0.2.0 UI and UX overhaul: swap apps between two displays, synced brightness across displays (DDC/CI for external, WMI for built-in), multi-finger touch gestures, per-display wallpaper.

## Window Switcher interaction

Decided on 2026-12-18 and built in Phase 8 (`displaywise.hallucination.md` DW-D14, DW-D16, DW-D17, DW-D18, DW-D19). This replaces the earlier full-screen grid.

In plain words: when a window has moved a few pixels, a small panel appears under the cursor. Dropping the window on a box of the panel places it in that layout; dropping it on a display button maximizes it on that display. While the cursor is over a box or a button, a light preview on the display shows where the window will go. Nothing else covers the displays, the panel takes no focus and lets every click through, and when no drag is active it does not exist.

Sketch with one display (not to scale). The panel is drawn once, when the window has moved 4 pixels, and stays where it is:

```
 display 1 (work area)
 +-------------------------------------------------------------------+
 | +----------------------------+                                    |
 | | preview of the left half   |   +--------------------------+     |
 | | (light fill, accent edge,  |   | dragged window     *     |     |
 | |  12 points inside)         |   +------------------|-------+     |
 | |                            |                      | 48 points  |
 | |                            |           +----------+--+          |
 | |                            |           |  [##1##]    |  display card
 | |                            |           +-------------+          |
 | |                            |                    4 points gap     |
 | |                            |    +------------------------+      |
 | |                            |    | [+|+]  [#| ]  [ - ]    |  layout row
 | |                            |    +------------------------+      |
 | +----------------------------+                                    |
 |  +-----+                                                          |
 |  |  1  |  number badge, lower left, lit for the target display    |
 |  +-----+                                                          |
 +-------------------------------------------------------------------+
   * = cursor; the cursor is over the left part of the second box
```

With two or more displays the display card has a button per display and every display shows its badge.

| Part | Content | Effect when the window is dropped on it |
|---|---|---|
| Display card (upper card) | One button per display, labelled with its display number; the target display is lit | The window moves to that display and is maximized there. Hovering a button also makes that display the target of the layout row and previews its whole work area |
| Layout row (lower card) | Three boxes drawn as small screens: four quarters, left and right halves, top and bottom halves. Eight regions in all, no full-screen region | The window gets that part of the work area of the target display |
| Target preview | A translucent rounded rectangle with an accent border, 12 points inside the target position | None (click-through) |
| Number badge | A large numeral in a rounded card at the lower left of each display's work area, shown only while a window is dragged | None. The badge of the target display is lit |

- Target display: the display that holds the window when the panel appears. Hovering another display button makes that display the target; it stays the target until another button is hovered.
- Highlight: the region under the cursor is filled with the accent and the preview shows the result before the drop.
- Placement of the panel: centred under the cursor, its top 48 points below it; flipped above the cursor (its bottom 24 points above it) when there is no room below; always at least 16 points inside every edge of the work area of the display that holds the cursor. All sizes scale with the display DPI.
- Lifetime: it appears only after the window has moved 4 pixels (not on a click, not on a resize) and disappears at the drop, when the move is cancelled with Esc, or when the move ends without a change of position. A drop outside the panel leaves the window where it was dropped.
- Look: white card, soft shadow, rounded corners, teal accent (`#0a7f70` light, `#2dd4bf` dark), follows the Windows app mode, system font. Two cards with 6 points of padding and a 4 point gap between them; buttons are 106 by 54 points and boxes 90 by 54, scaled by the display DPI (DW-D19).
- Display numbers are the numbers Windows uses, taken from the display device name (`\\.\DISPLAY2` is display 2). Duplicate mode counts as one display.
## Constraints

- Windows first; platform-specific code sits behind a platform layer so Linux and macOS can be added later (`displaywise.hallucination.md` DW-D1).
- Stack: Rust with eframe/egui for UI, windows-rs for Win32 APIs (DW-D5).
- License: AGPL-3.0 (DW-D3).
- Product identity is original. The project, its docs, README, brand assets and commits never name another vendor's product as a source, model or inspiration, in any form (DW-D6).
- Use only features any Windows PC offers; no vendor-specific hardware or drivers.
- Indie, non-commercial project: no pricing, accounts, telemetry or cloud services.
- Nothing is pushed or published to GitHub without an explicit go.

## Using app groups

1. Open the apps you want in a group and arrange them on your displays.
2. Open the settings window from the tray icon, choose `New group from open windows...`, tick the windows, name the group and create it.
3. Start the group from its `Launch` button in the settings window, or from the tray menu under `Launch group`. Each app is started, its window is waited for (15 seconds by default, adjustable) and placed where it was saved. The settings window lists the result of every app: placed, placed on the primary display because the saved display is missing, timed out, or launch failed.
4. Rename or delete a group, remove an app from it, or move an app to another display in the same section. The number of groups is not limited.

Apps that run as administrator, and packaged apps shown through the application frame host, cannot be saved. When an app's arguments cannot be read, only its path is saved.

## Current truth

- The Window Switcher is the drag panel described above (Phase 8). The full-screen 3x3 grid of Phase 2 and rc.2 is gone. Verified on one display with real mouse input; the display buttons, the badges, a display left of or above the primary one and mixed scales are covered by unit tests only and have not been seen on a real second display (docs/spikes/switcher-panel-e2e.md).
- Phase 1 (scaffold) is done: tray icon, settings window, TOML config, autostart. Phase 2 (Window Switcher) built drag detection and placement on drop; its tile overlay is replaced by the panel of Phase 8.
- Phase 3 (App Groups) is done: open windows can be saved as a named group (executable, arguments, display, rectangle, normal or maximized), and a group starts its apps again and places each window, from the settings window or from the tray menu. An end-to-end test with its own test windows passes on one display; the two-display cases wait for a two-display machine (`docs/spikes/app-groups-e2e.md`).
- Phase 4 (Quick Panel) is done; Phase 5 (Cursor tools) is done: lock the cursor to its display and a ring that shows where the cursor is after a shake. Both run end to end on one display (`docs/spikes/cursor-tools-e2e.md`); the second display, the real lock screen and display change, the real hotkey press and the tray tooltip stay on the waiting list.
- Branding, README and landing page are not started; they are produced in the execution flow (`displaywise.roadmap.md` Phase 6).

## Using the quick panel

1. Open the panel from the tray menu entry `Quick panel`, with the hotkey (default `Ctrl+Alt+P`), or with `Open the panel now` in the settings window. It appears in the bottom right corner of the dock display, which is the primary display unless the settings name another one (a display that is not connected falls back to the primary display).
2. Press a button: `Show desktop` minimizes the windows or brings them back; `Mic` mutes or unmutes the default microphone and shows its state; `Screenshot` saves the display the panel sits on as a PNG named `DisplayWise-<date>_<time>.png` in the screenshot folder (default: `DisplayWise` in the pictures folder) and shows the file name; `Record screen` opens the system screen recording tool, where you start and stop the recording; `Display mode` buttons switch between PC only, duplicate, extend and second only; an app group button starts that group and shows how many windows were placed.
3. Close the panel with Esc, by clicking outside it, or with the hotkey or tray entry again. Pressing `Display mode` or `Record screen` also closes it, because another program takes the foreground.
4. Change the dock display, the hotkey (it must differ from the other hotkeys) and the screenshot folder, or turn the panel off, in the `Quick panel` section of the settings window.

## Using the cursor tools

1. Lock the cursor to its display with the hotkey (default `Ctrl+Alt+L`), the `Cursor lock` button on the quick panel, the `Lock cursor to this display` entry of the tray menu, or `Lock or release now` in the settings window. The cursor then cannot leave the display it was on when you started the lock, taskbar included. Do the same again to release.
2. The lock also ends when the Windows session is locked or unlocked, when the display is removed from the system, when you turn the lock off in the settings, and when DisplayWise quits. The tray tooltip names the locked display.
3. Shake the mouse quickly side to side (or up and down) to see a ring close in on the cursor on its display. Slow movement, straight lines and circles do not trigger it; after a ring there is a short pause before the next one.
4. In the `Cursor tools` section of the settings window: turn the lock on or off, change the lock hotkey (it must differ from the other hotkeys), turn the shake ring on or off and set its sensitivity from 1 (hard to trigger) to 10 (easy).
