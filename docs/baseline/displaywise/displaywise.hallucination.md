---
baseline_schema: "3.1.0"
pack: "displaywise"
document: "hallucination"
status: "active"
updated: "2026-12-31"
code_ref: "2f239e3"
---

# DisplayWise - Decisions and open questions

## Entry index

| ID | About | Status | Related |
|---|---|---|---|
| DW-D1 | Target platform for the first release | closed | - |
| DW-D2 | Touch gestures release slot | closed, release slot moved to v0.3 by DW-D21 | DW-D21 |
| DW-D3 | License | closed | - |
| DW-D4 | Product name | closed | - |
| DW-D5 | UI and system stack | closed | DW-D8 |
| DW-D6 | Product identity and references to other products | closed | DW-D4 |
| DW-D7 | MVP v0.1 feature scope | closed, the post-MVP backlog moved to v0.3 by DW-D21 | DW-D2, DW-D21 |
| DW-D8 | Drag overlay window approach (was DW-Q1) | closed | DW-D5 |
| DW-D9 | App group storage and relaunch rules | closed | DW-D7 |
| DW-D10 | Quick panel window approach and docking | closed | DW-D5, DW-D8 |
| DW-D11 | How each quick panel action is carried out | closed | DW-D10 |
| DW-D12 | Cursor lock rectangle, release paths and shake detection | closed | DW-D11 |
| DW-D13 | Brand signature, assets and tray icon | closed | DW-D6 |
| DW-D14 | Window Switcher interaction: small panel next to the cursor | closed | DW-D7, DW-D8, DW-Q2 |
| DW-D15 | Lesson: interaction specs need a sketch approved before code | closed | DW-D14 |
| DW-D16 | Window Switcher: layout boxes are the core; the panel works with one and two displays | closed | DW-D14, DW-Q2 |
| DW-D17 | Window Switcher panel details | closed, (c), (d), (g) and (i) superseded by DW-D18 | DW-D14, DW-D16, DW-Q2 |
| DW-D18 | Window Switcher panel follows the cursor | closed, the stem of (C) and the sizes of (G) superseded by DW-D19 | DW-D16, DW-D17 |
| DW-D19 | Panel spacing: two cards, 6-point padding, larger content | closed | DW-D17, DW-D18 |
| DW-D20 | v0.2.0 UI toolkit for the settings window and the native panels | proposed, waiting for a decision | DW-D5, DW-D8, DW-D10, DW-D13 |
| DW-D21 | v0.2.0 design choices: accent, drag panel teal, overlay hotkey, backlog release, display mode, backdrop | closed | DW-D2, DW-D7, DW-D10, DW-D13, DW-D19 |
| DW-D22 | v0.2.0 sketch picks per screen | closed | DW-D15, DW-D20, DW-D21 |

## Closed decisions

### DW-D1: Ship Windows first, keep a platform layer for Linux and macOS

- Decision: the first releases target Windows only; all OS-specific calls go behind a platform trait/module so other platforms can be added later. Decided 2026-12-17.
- Why: the developer works on Windows daily and wants a path to other platforms without a rewrite [user].
- Rejected: Windows only with no platform layer - room for Linux and macOS was wanted [user]. Cross-platform from v0.1 - Windows first was chosen [user].

### DW-D2: Multi-finger touch gestures go to v0.2

- Decision: gestures are out of MVP v0.1 and planned for v0.2. Decided 2026-12-17.
- Why: they only apply to touch displays and are not needed for the core multi-display workflow [agent].
- Rejected: gestures in MVP - v0.2 was chosen [user].

### DW-D3: License the project under AGPL-3.0

- Decision: AGPL-3.0. Decided 2026-12-17.
- Why: it was chosen for the project [user].
- Rejected: MIT OR Apache-2.0 dual license - AGPL was chosen [user].

### DW-D4: Name the product DisplayWise

- Decision: product, repository and crate name is DisplayWise (`displaywise` crate). Decided 2026-12-17.
- Why: the project wanted a common-word name with the -wise suffix; `displaywise` was free on crates.io and had no matching GitHub repository on 2026-12-17 [user].
- Rejected: Twinpane, Paneo, Screenwright, Monidock, Panehub, Splitdeck, Helmdesk, ScreenSpan, DeskSpan, DualDesk, SpanWise, DeskWise, ScreenWise - DisplayWise was chosen and the earlier lists were found too niche [user].

### DW-D5: Build with Rust, eframe/egui and windows-rs

- Decision: Rust; eframe/egui (multi-viewport, one window per display) for panel, settings and overlay UI; windows-rs for Win32 (SetWinEventHook for drag detection, ClipCursor for cursor lock, EnumDisplayMonitors and SetWindowPos for placement, Core Audio for mic mute, dxva2 for DDC/CI brightness); serde + TOML for config; registry Run key for autostart. Rust + egui decided 2026-12-17; the API list was approved as part of the business analysis brief on 2026-12-17.
- Why: Rust and egui are the stated stack preference [user]; the listed Win32 APIs cover every MVP feature without vendor drivers [agent].
- What breaks if ignored: a non-Rust UI stack contradicts the stated stack preference.

### DW-D6: Keep the product identity original

- Decision: never name another vendor's product as source, model, inspiration or reimplementation target anywhere in the project (code, docs, README, brand, commit messages, issue text). Describe every feature as an answer to the pain points. Decided 2026-12-17.
- Why: minimise any legal link to other vendors; the product is built to solve pain points, not to mimic another app [user].
- What breaks if ignored: a single mention ties the public project to another vendor's product and trademark.
- Rejected: an "inspired by" note in the README - the user ruled out any mention in any form [user].

### DW-D7: Fix the MVP v0.1 scope

- Decision: MVP v0.1 = Window Switcher overlay, App Groups (no group limit), Quick Panel, cursor lock and shake-to-locate, tray + settings + autostart. v0.2 = app swap between displays, synced brightness, touch gestures, per-display wallpaper. Vendor-hardware features are out of scope. Decided with the approval of the business analysis brief, 2026-12-17.
- Why: covers the daily multi-display pain points with APIs available on any Windows PC [agent].

### DW-D8: Build the drag overlay as a native layered window

- Decision: the overlay is a native Win32 layered window (option b of the former open question DW-Q1), drawn without egui; egui stays for the panel and settings. Settled by a spike on 2026-12-17; reusable code is `displaywise-platform::overlay` and `displaywise-platform::geometry`. Confirmed by approving this pack.
- Why: on Windows 11 build 10.0.22631 (one 1920x1080 display at 114 percent scale, glow renderer, eframe 0.38.1), an eframe viewport with passthrough stayed click-through and topmost but rendered its empty area opaque black, carried WS_EX_APPWINDOW without WS_EX_NOACTIVATE or WS_EX_TOOLWINDOW, and could not make only tiles hittable. The native window passed every probe: rect equal to the monitor rect, 90/255 alpha tint over the desktop, HTTRANSPARENT when idle, foreground unchanged, no taskbar entry, above normal windows, and a 55 microsecond switch to tile hits [agent]. Evidence: `docs/spikes/overlay-approach.md`.
- Rejected: option (a), eframe viewport with Win32 extended styles - failed transparency and per-tile hit testing on the test machine [agent].
- Not covered: secondary and mixed-DPI displays (single display only) and the wgpu renderer for egui; mixed-DPI stays open in Phase 2; the end-to-end drag test (`docs/spikes/switcher-e2e.md`) confirmed the overlay and placement on one display only.

### DW-D9: Store app groups in the configuration file and relaunch them with fixed rules

- Decision: groups live in `config.toml` (layout version 2). An entry keeps the executable path, the arguments, the show state, the display identity (device name) and the rectangle in physical pixels relative to the work area of that display, with the DPI of the display at capture time. Window titles are not stored. A group starts every entry without a shell and without elevation, finds each window (started process, then a new window of the same executable, then after 3 s an already open window of that executable), and places it with the Phase 2 placement code. A missing display falls back to the primary display; the rectangle is scaled by the DPI ratio and clamped inside the work area; a maximized entry is placed on its display and then maximized. Each entry waits 15 s by default, configurable. Settled while building Phase 3 on 2026-12-17.
- Why: one file keeps groups next to the other settings and survives edits by hand [agent]. A device name is the only display identity `EnumDisplayMonitors` gives without extra queries [agent]. Physical pixels relative to the work area stay valid when the taskbar moves or the display origin changes [agent]. Titles change from moment to moment and can hold private text, so they are not saved [agent].
- Rejected: `ShellExecute` or a shell command line - arguments would be interpreted by a shell [agent]. WMI for command lines - slower and heavier than reading the process environment block, which works for processes of the same user [agent]. Matching by window title - titles change [agent].
- Not covered: two-display runs and relaunching third-party programs (see `docs/spikes/app-groups-e2e.md`).

### DW-D10: Build the quick panel as a native window docked in the corner of the chosen display

- Decision: the panel is a native Win32 popup window (module `displaywise-platform::panel_host`), drawn with GDI from a pure layout (`displaywise-platform::panel_layout`), on its own thread that also owns the global hotkey. It is top-most, has no taskbar entry, and takes the foreground when it opens. It closes on Esc, when another window becomes the foreground window, and on a mouse press outside it. It sits in the bottom right corner of the work area of the display chosen in the settings (device name; empty means the primary display; a display that is not connected falls back to the primary display), 12 px from the edges at 100 percent, laid out at the scale of that display. Buttons are 48 px high at 100 percent and scale with the display DPI; four buttons share a row at no less than 48 px each. Mouse messages and touch or pen pointer messages end in the same two functions and the same pure hit test. Settled while building Phase 4 on 2026-12-17.
- Why: DW-D8 found that an eframe viewport on the test machine carried the taskbar style, could not be made to skip it, and gave no per-region control of hit testing; the panel needs the same control of styles, an exact physical placement before it is shown on a display of any scale, and a close on focus loss, all of which are plain window calls [agent]. A pure layout makes the 48 px rule, the docking with negative coordinates and mixed scales, and the hit test unit-testable [agent]. The end-to-end test confirmed on one display that the window sits at the computed rectangle inside the work area, has the top-most and tool-window styles, is the foreground window after opening, and closes on Esc, on focus loss and on a click outside (`docs/spikes/quick-panel-e2e.md`) [agent].
- Rejected: an eframe viewport for the panel - not measured again for the panel; the DW-D8 findings on styles and hit testing were taken as sufficient [agent]. A panel that never takes focus - Esc and the close on focus loss need the window to be active [agent].
- Not covered: touch (no touch device was available, so the pointer path is unverified), displays other than one, and the wgpu renderer (not used here).

### DW-D11: Carry out each quick panel action with a system call that sends no key input

- Decision: every action is a method of the platform trait with a Windows implementation and a pure core, and the panel logic (`displaywise::panel::model`) is tested with a fake platform. Settled while building Phase 4 on 2026-12-17.
  - Show desktop: the shell automation object's toggle call (`IShellDispatch4::ToggleDesktop`), which minimizes the windows or brings them back; the panel keeps no list of windows. It keeps no state of its own, so a press after the user changed the windows by hand toggles whatever the shell holds.
  - Microphone: Core Audio, `IAudioEndpointVolume` of the default capture device (console role). The panel reads the state when it opens, flips it on a press, and reads it back to show what the system holds. No device shows `Mic: none` with a message; other errors show a message in the panel.
  - Display mode: the display switch program of the system folder with `/internal`, `/clone`, `/extend` or `/external`, started without a shell (`projection::command` builds the command and is the part that is unit-tested). Pressing it changes how the displays are used at once.
  - Screenshot: the whole display where the panel sits, copied with GDI (`BitBlt` with layered windows included), encoded as an RGB PNG, and written to the configured folder (default `DisplayWise` inside the pictures folder) as `DisplayWise-YYYY-MM-DD_HH-MM-SS.png`, with `-2`, `-3` after it when the name exists. The panel hides for 250 ms before the copy and shows the file name afterwards. Nothing goes to the clipboard.
  - Screen recording: there is no way found to start and stop a recording without an interface, and recording through the graphics capture API would need an own video encoder; the panel therefore opens the system's screen capture app, where the user starts and stops the recording. The panel cannot see or end that recording; its button shows `Recorder open` until the panel is opened again.
  - App groups: the panel lists up to six groups and starts one through the Phase 3 runner; it shows how many windows were placed and the first problem.
  - Hotkey: `RegisterHotKey` on the panel thread (text like `Ctrl+Alt+P`, parsed by the pure `hotkey` module; default `Ctrl+Alt+P`; it must differ from the other configured hotkeys and a refused registration is shown in the settings window). No hotkey crate is used.
  - Configuration: `[panel]` has `enabled`, `display` and `screenshot_dir`; the hotkey is `hotkeys.quick_panel`; layout version 3, older files load with these defaults.
- Why: each call works without key input, so the actions do not depend on which window has the keyboard [agent]. Core Audio is the documented way to mute a capture device without a driver [agent]. The display switch program is the system's own tool for the four modes [agent].
- Rejected: sending the show desktop key combination - the task rules out key input [agent]. Minimizing each window and saving its state - the shell call does the same without a window list and keeps the user's own order [agent]. A clipboard copy of the screenshot - ruled out for the panel [agent].
- Not covered: the real show desktop call, the real display mode change and the real opening of the capture app were not run by the tests, because each acts on other programs' windows or on the display mode.
### DW-D12: Hold the cursor on the full display rectangle, release it on every path, detect shakes from polled positions

- Decision: settled while building Phase 5 on 2026-12-17.
  - Rectangle: the cursor is clipped to the full rectangle of the display under it when the lock starts (`rcMonitor`), not the work area. The taskbar and its tray stay reachable on that display. The display is stored by device name; a display change (`WM_DISPLAYCHANGE`) clips the new rectangle of the same name, and releases when the name is gone.
  - Controls: a configurable hotkey (`hotkeys.lock_cursor`, default `Ctrl+Alt+L`, registered on its own window thread), a `Cursor lock` button on the quick panel that shows `on`, `off` or `disabled`, and a check item in the tray menu whose tooltip names the locked display. `[cursor] lock_enabled` turns the whole lock off and releases it.
  - Release: on session lock and unlock (`WTSRegisterSessionNotification`, `WM_WTSSESSION_CHANGE`), on a display change that removes the display, when the settings turn the lock off, when the cursor thread ends (tray Quit, window close), from a drop guard, and from a panic hook. Only a clip this process set is released.
  - State machine: `CursorLock` is pure: unlocked or locked(display name), with inputs toggle, session locked, session unlocked, display change and release, and the actions clip, release or nothing.
  - Shake: the cursor is read with `GetCursorPos` every 16 ms; no hook and no input is sent. The pure detector counts direction reversals per axis inside a 600 ms window with a minimum swing in logical pixels, rejects circular movement (both axes swing alike and are out of step), and waits 1.5 s after a detection. `[cursor] shake_enabled` (default on) and `shake_sensitivity` (1 to 10, default 5) are the settings.
  - Highlight: a layered, click-through, top-most, no-activate window with a colour key around the cursor, cut at the edges of the cursor's display, which draws a ring that shrinks from 90 to 18 logical pixels and fades over 600 ms and is then destroyed.
  - Configuration: `[cursor]` with `lock_enabled`, `shake_enabled`, `shake_sensitivity`; layout version 4, older files load with these defaults.
- Why: a clip to the work area would shut the cursor out of the taskbar of its own display, which people use all the time [agent]. Looking the display up by name survives a changed display list, where an index or a stored rectangle would not [agent]. The clip belongs to the whole desktop session and outlives a window, so a guard, a panic hook and an exit release are needed, and only the clip this process set may be removed [agent]. Polling at 16 ms needs no hook and no input injection, and the reversal count with a swing measured in logical pixels works the same on displays of any scale [agent]. The end-to-end runs on one display showed one ring for a real shake and none for slow movement, a line, a circle and a still cursor, and showed the real clip holding the cursor inside a display rectangle and being released on every path [agent].
- Rejected: clipping to the work area - cuts off the taskbar [agent]. A low level mouse hook for shake detection - needs a hook and raises the risk of input delay [agent]. Following the cursor to another display with the lock on - not asked for; the lock stays on the display it started on [agent].
- Not covered: a second display, the real session lock screen and a real display configuration change, the real hotkey press, and the tray tooltip refresh while the settings window is hidden.

### DW-D13: Clean, calm look with one teal accent and a split-screen mark

- Decision: settled while building Phase 6 on 2026-12-17; the images are built and not yet signed off.
  - Look: white space, neutral greys, one teal accent, soft rounded corners, very light shadows, the system font stack. No grid lines, no cut corners, no texture.
  - Scenes: a plain desktop drawn in HTML with the app's own overlay tiles, windows and panel; never a capture of a real desktop.
  - Mark: a teal rounded square with two side-by-side panes, the right one dimmed, which stands for a display split in two. The tray icon draws the same mark in code (`mark_rgba` in `app.rs`), so no icon file or build step is added. The panes stay distinct at 16 and 32 px (checked in a unit test).
  - Composition: centred. A large headline, one short line, a row of feature names, then scenes.
  - Files: sources and the render command in `assets/source/readme.html`; light and dark pairs and the social preview in `assets/` (about 0.65 MB in all); the landing page `docs/index.html` with its own copies of the images it uses in `docs/assets/`, so it works when a hosting setting publishes only `docs/`. The page follows the system light or dark setting, makes no network request and loads no font.
  - Rendering: a headless browser, local only. The README images were re-encoded lossy at quality 92 to keep the set small.
- Why: a consumer-facing tray tool is read in seconds, so a calm layout with a strong headline and simple product scenes tells what it does fastest [agent]. One accent keeps the mark readable at tray size and the pictures consistent in both themes [agent]. Drawing the icon in code keeps the build unchanged [agent]. Copying the images into `docs/assets/` costs about 0.5 MB and avoids broken images on a hosted page [agent].
- Rejected: a technical-drawing look with grid lines and cut corners (too niche for the audience) [user]. A coral accent with a ring mark and a split layout, and a blue accent with a four-quarter mark and a headline over a wide scene (both were drafted as sketches; the teal split-screen direction was chosen) [user]. An ICO resource for the executable (needs a build step or a new tool; kept as an open item) [agent].
- Not covered: the executable's own icon, the images and the landing page on a hosting site and on a phone, the tray icon on a real taskbar, and the landing page speed and accessibility scores.
### DW-D14: The Window Switcher is a small panel next to the cursor, not a full-screen grid

- Decision: while a window is dragged, a small panel appears next to the cursor, close to the dragged window. Top row: one button per display (1, 2, ...) that sends the window to that display. Bottom row: layout thumbnails (four quarters, left half, right half, top half, bottom half); dropping on one places the window in that layout on the chosen display. No full-screen overlay and no 3x3 zone grid. Stated on 2026-12-18 with a reference picture [user].
- Why: a trial of 0.1.0-rc.2 showed that the full-screen grid is not the intended interaction [user].
- What breaks if ignored: the core feature keeps a different interaction from the one wanted, and Phase 2 code (3x3 tiles, per-display layered window covering the work area) stays as shipped.
- Rejected: the full-screen 3x3 grid built in Phase 2 - it was not wanted [user].
- Scope: DW-D8 (native layered window, no egui for the overlay) stays valid as the drawing approach for the small panel unless the sketch review shows otherwise; the tile model, `displaywise-platform::targets` 3x3 zones and the settings that limit tiles change with the rework (roadmap Phase 8). A sketch is approved before any code [user]. The rc.2 release stays as it is for now [user].

### DW-D15: Lesson - an interaction spec needs a sketch approved before code

- Mistake: the introduction said "an overlay shows one tile per display with half and quarter targets" with no mockup; it was read as a full-screen zone overlay and built that way, and the result was first seen in rc.2.
- Why it looked reasonable: the sentence was literally satisfied by a grid of tiles; nothing in the pack said how large the overlay was or where it appeared [agent].
- Second cause: during Phase 2 a helper from another vendor showed exactly the intended small panel under the cursor and was treated as interference (see the Third-party helpers note in `displaywise.roadmap.md` Phase 2) instead of as a hint to the intended interaction [agent].
- Fix: DW-D14 states the interaction with a sketch; from now on any feature with a visual interaction gets a sketch in the introduction and approval of that sketch before code. Behaviour seen in other software while testing is raised as a question, never filed as noise.
### DW-D16: Build the layout boxes first; the per-display buttons come later

- Decision: the core of the Window Switcher, and the main selling point of the product, is the row of layout boxes that appears while a window is dragged and snaps the window into a quarter or half of the display on drop. Phase 8 builds and ships the layout boxes first, working on a single display. The per-display buttons (send to display 1, 2, ...) are not needed now and follow later. Decided on 2026-12-18.
- Why: snapping a dragged window into a layout is the daily pain point; moving between displays matters only with two or more displays [user].
- What breaks if ignored: Phase 8 waits on multi-display work and a two-display machine before the core feature reaches the user.
- Answers DW-Q2 part (5) for now: with one display, the panel shows the layout boxes only. Superseded by DW-D18 (D): with one display the panel also shows the display button and the number badge.
- Update 2026-12-18: the display buttons are needed now, not later; the panel must work with two displays from the first build. Shape: a top part with one button per display (1, 2) and below it a row of layout boxes (quarters, left and right halves, top and bottom halves). While a window is dragged, every display shows a large number badge in its lower-left corner, the same number as on its button. The panel is attached to the top edge of the dragged window, not placed at a fixed offset from the cursor. There is no full-screen tile. With one display the panel shows only the layout row and no badge.

### DW-D17: Window Switcher panel details

- Closes DW-Q2. Its six questions are answered by (a) to (j) below: the display that holds the window is used by a layout, there is no full-screen region, a drop on a display button keeps size and relative position, the box set is three boxes with eight regions, one display shows the layout row only, and the panel is attached to the top edge of the window.
- Decision: the drag panel is built as follows. Decided on 2026-12-18 on the approved sketch [user].
  - (a) The layout row has three boxes drawn as small screens with regions: box 1 four regions (top-left, top-right, bottom-left, bottom-right), box 2 left and right halves, box 3 top and bottom halves. Eight drop positions, no full-screen region. The region under the cursor is filled with the accent before the drop.
  - (b) The target display of the layout row is the display that holds the dragged window when the move starts, and its button is lit. Hovering another display button makes that display the target (its button and its badge light up). A drop on a layout region places the window in that layout on the target display.
  - (c) Superseded by DW-D18 (E): a drop on a display button now moves the window to that display and maximizes it. Original text: a drop on a display button moves the window to that display, keeps its size (shrunk to fit the work area when larger), keeps its relative position and does not maximize.
  - (d) Superseded by DW-D18 (C): the panel is now placed under the cursor. Original text: the panel is attached to the top edge of the dragged window and centred on it: the display-buttons card sits above the window top, a short stem, then the layout card overlapping the title bar. It is placed once when the move starts and stays fixed. With no room above, the whole panel moves down; when it would leave the display sideways it is shifted inside; it is always inside the work area of the display that holds the window.
  - (e) A large number badge in a rounded card at the lower left of the work area of every display, scaled by the DPI of that display, shown only during a drag. The number is the display number Windows uses. The badge of the target display is lit.
  - (f) Duplicate mode counts as one display.
  - (g) Superseded by DW-D18 (D): one display now shows its button and badge too. Original text: with one display only the layout row is shown, with no display buttons and no badge.
  - (h) The panel appears only when the window really moves (not on a click, not on a resize) and disappears at the drop, on Esc, or when the move ends without a change of position. It takes no focus and lets every click through; it exists only during a drag. A drop outside the panel leaves the window where it was dropped.
  - (i) Superseded by DW-D18 (A): a translucent target preview is now shown. Original text: no preview outline of the target position on the display.
  - (j) White card, soft shadow, rounded corners, teal accent (`#0a7f70` light, `#2dd4bf` dark), the Windows app mode (`AppsUseLightTheme`), system font. Buttons and boxes are at least 40 points high and 56 points wide, scaled by DPI (the current sizes are in DW-D19). The numeral of an idle badge is dark on a light translucent card (light) or light on a dark one (dark); the lit badge is the accent with its contrast text.
- Details settled while building [agent]:
  - The target display set by hovering a display button stays the target until another button is hovered, so the cursor can travel on to a layout region.
  - Size on another display: "keeps its size" means the same size as seen by the person, so the pixel size is scaled by the ratio of the two display DPI values (200 by 150 pixels at 144 DPI becomes 133 by 100 at 96 DPI), then shrunk to fit. The relative position is the position in the source work area as a fraction, applied to the target work area, then clamped inside it.
  - Display number: the digits at the end of the display device name (`\\.\DISPLAY2` is display 2), which is the numbering of the display settings and the identify overlay on a normal setup. When a name has no number, or repeats one, the display takes the lowest number still free, in list order. Every surface (drag panel badges and buttons, identify badges, settings pickers, the group editor, the quick panel) takes the number from one function, `displaywise_platform::display_numbers`. The displays are listed in number order. Not checked against the identify overlay on a machine with two displays.
  - The system move loop holds the mouse, so the panel never receives a click. What is under the cursor is read from the cursor position every 16 ms and once more at the drop. Esc ends the loop with the window back at its start rectangle; a drop whose window rectangle equals the rectangle at the start of the loop is treated as cancelled and places nothing.
  - The panel is built from the visible frame of the window (not the invisible border) on the first poll that shows a move, so a move of a few pixels between the press and that poll can shift it by that much. A window that was maximized is restored by the system first; the panel is built from the restored frame.
  - Drawing: one layered window with per-pixel alpha for the panel and one for each badge, drawn with a small software canvas (anti-aliased rounded shapes, soft shadow) and the system font for the numerals; this keeps DW-D8 (native layered windows, no egui).
  - Top margin: the push-down rule keeps the panel at least 16 points (scaled by the display DPI: 16 px at 100 percent, 24 px at 150 percent) below the top of the work area of the holding display, so a window at the top of the display does not put the panel against the screen edge.
  - Coexistence with the snap layouts bar of Windows 11: with the system option "Show snap layouts when I drag a window to the top of my screen" on, Windows shows its own bar at the top centre of the screen as soon as any window drag starts, even with the window and the cursor far from the top edge (seen with a window top at y=250). Both panels then show. DisplayWise coexists with it and never changes that setting (no registry write, no policy). The README limits and the settings window say so in a short note, and the settings window has a button that opens the Windows multitasking page (`ms-settings:multitasking`) through the shell. Decided after the rc.3 trial [user].
  - The settings `halves` and `quarters` no longer apply: the three boxes are always present. Old configuration files still load and the two keys are ignored and dropped on the next save (layout version 5).
- Why: these were chosen on the approved sketch (`sketch with one and two displays`) so the layout row works first and the display buttons and badges extend it [user]. The details above follow from the polled-cursor design and from keeping the window the same size to the eye [agent].
- What breaks if ignored: the panel would fall back to a different interaction from the approved one, or the display numbers and the target display would disagree with what is shown.
- Rejected: a full-screen tile (no full-screen region is wanted) [user]. A preview outline on the target display in this build [user]. Following the cursor or the window with the panel (it stays fixed after it is placed) [user]. Keeping the pixel size on another display (the window would look different) [agent].
- Not covered: turning the Windows bar off or on from DisplayWise (not done by design), a real second display (buttons, badges, a display left of or above the primary one, mixed scales, a drag across displays), touch, and the display numbering against the identify overlay. The model of all of these is covered by unit tests (`displaywise-platform::switcher_panel`), and a two-display end-to-end case (`e2e_display_buttons`) is written and skipped on a one-display machine.
### DW-D18: Window Switcher panel follows the cursor

- Decision: seven changes to the drag panel of DW-D17, decided on 2026-12-18 after a real-drag comparison on this machine [user]. They replace DW-D17 choices (c), (d), (g) and (i); the other choices stay.
  - (A) Target preview: while the cursor is over a layout region, a translucent rectangle on the target display covers the position the window will take, inset by 12 points so the window outline stays visible; over a display button the whole work area of that display is previewed. Soft accent fill (about 18 percent), 2 point accent border, rounded corners; one click-through, non-activating, top-most layered window per display, created when first needed and removed with the panel.
  - (B) The panel appears only after the dragged window has moved at least 4 physical pixels from where the move started (straight distance), never on a still press; resizes still show nothing.
  - (C) Placement: when the panel first appears it is centred horizontally under the cursor with its top 48 points below the cursor, then it stays fixed. Without room below it flips so that its bottom is 24 points above the cursor. It is kept at least 16 points inside every edge of the work area of the display that holds the cursor. The display card is on top and the layout row below it, stacked with a short stem (now a 4 point gap, see DW-D19); they no longer overlap the title bar.
  - (D) One display also shows its display button (lit as the current target) and its number badge. Duplicate mode still counts as one display.
  - (E) A drop on a display button moves the window to that display and maximizes it: the restored rectangle is first moved onto the target work area (size kept by the DPI ratio, shrunk to fit), then the window is maximized, so it ends on that display with a sensible restore size. There is still no ninth layout tile; a layout region places the window on the target display, which stays the display that holds the window at drag start unless another button was hovered.
  - (F) The layout row stays visible at all times (no reveal on hover).
  - (G) Superseded by DW-D19 for the panel sizes; the badge size stays. Original text: about 1.3 times larger than rc.4 at every scale: button 88 by 50 points, layout box 78 by 47, gaps 10, paddings, radii, fonts and the badge (101 by 78) by the same factor, all scaled by the display DPI.
- Why: the preview shows where the window will go before the drop [user]; placing the panel by the cursor keeps it in reach wherever the window is grabbed, also for a wide window grabbed near its side [user]; the one-display button gives a full-display action and the badge says which display is the target [user]; a larger panel is easier to aim at [user]; the 4 pixel threshold keeps the panel from flashing on an accidental movement [user].
- What breaks if ignored: the panel would sit away from the cursor on wide windows, give no hint of the result before the drop and offer no full-display action with one display.
- Rejected: revealing the layout row only after a hover (one step more to reach a layout) [user]. A ninth full-display tile in the layout row (the display button does it) [user]. A panel that follows the cursor during the drag (it stays fixed so the targets do not move away) [user].
- Not covered: a real second display (the buttons, the move and maximize on the other display, the badges and the previews there), mixed scales across displays, touch; these are covered by unit tests of the model only.

### DW-D19: Panel spacing: two cards, 6-point padding, larger content

- Decision: the drag panel keeps its two cards and its behaviour from DW-D18 and gets tighter spacing with larger content. Approved on 2026-12-18 on the sketch with less padding [user]. All sizes are points at 100 percent, scaled by the DPI of the display that holds the cursor.
  - Cards: padding 6 (was 10 to 14), radius 16, 1 point border, the same shadow and colours.
  - Display card: buttons 106 by 54, gap 6, label font 20 bold, monitor icon 22 by 15 with a 1.5 point line, button radius 11. With one display the card holds button 1 only: 106 + 12 + 2 = 120 wide, 54 + 12 + 2 = 68 high.
  - Layout card: three boxes 90 by 54, gap 6, box radius 8, 1.5 point lines, the same region fill rules; 3 x 90 + 2 x 6 + 12 + 2 = 296 wide, 68 high.
  - The display card is centred horizontally above the layout card with a 4 point gap (no stem): the layout card top is the display card top plus its height plus 4. The whole panel is 296 by 140 points.
  - The number badge, the previews, the placement (48 points under the cursor, the flip, 16 point margins), the 4 pixel threshold and the drop results are unchanged.
- Details settled while building [agent]: the model keeps one inset per card (6 points of padding plus the 1 point border, 7 in all) so the content sits inside the border; each size is rounded to whole pixels on its own, so the layout card at 120 percent is 373 pixels wide rather than 370. The sizes per scale are checked by the unit test `card_sizes_at_100_120_150_and_180_percent`.
- Why: less empty space around the targets and larger buttons and boxes, so the targets are easier to aim at in about the same panel area [user].
- What breaks if ignored: the panel would keep wide empty margins and smaller targets than the approved sketch.
- Rejected: one merged card (the two cards are kept) [user].
- Not covered: a real second display (the two-button display card) and mixed scales across displays; covered by the model unit tests only.

### DW-D21: v0.2.0 design choices settled with the design system

- Decision: settled on 2026-12-31 by the project owner [user], recorded in `docs/design/design-system.md` (Settled choices):
  - (a) The accent follows the Windows accent colour; the brand teal is the fallback and a setting (`appearance.accent = brand`).
  - (b) The drag panel, its badges and previews keep the approved brand teal whatever the accent setting is (`color.brand.*` tokens).
  - (c) The leftover `hotkeys.overlay_toggle` is dropped from the settings UI and from hotkey validation; it stays in the configuration file so older files load.
  - (d) The post-MVP feature backlog (app swap, synced brightness, touch gestures, per-display wallpaper) moves to v0.3; v0.2.0 is the UI and UX overhaul. Changes the release slot of DW-D2 and DW-D7.
  - (e) The quick panel shows the current display mode as the selected segment, read with a query only (`QueryDisplayConfig`); no segment is selected when the query fails.
  - (f) The real system backdrop (Mica) is used only on the settings window; floating panels stay opaque layered windows with their own shadow.
- Details settled while building the tokens [agent]: brand `color.accent.text` in the light theme is `#08695d` (the hover shade), because `#0a7f70` reached only 4.42:1 on `color.surface.base`; brand `color.accent.pressed` light is `#0b7466` so white text keeps 4.5:1; `color.stroke.control-strong` light is `#7d8592` (was `#8b93a0`, 2.9:1 on the hover fill); `elevation.3` takes the values the drag panel draws (0 / 1 / 4 and 0 / 13 / 34; dark alphas 27 and 47 percent, the draft said 50 and 60). Icons use a 24 grid in `docs/design/icons/` instead of the 20 point grid under `assets/icons/` of the draft.
- Why: the system accent makes the app feel native while the teal keeps the approved drag panel look [user]; the overlay hotkey has no feature since the full-screen grid was removed and blocked other hotkeys [user]; v0.2.0 is taken by the overhaul [user]; a read-only query changes nothing on the machine [user]; the backdrop needs a transparent framed window and floating panels already draw their own shadow [user].
- What breaks if ignored: a fixed teal everywhere ignores the user's Windows accent; a system accent on the drag panel changes the approved look; the dead hotkey keeps refusing combinations for no feature.
### DW-D22: v0.2.0 sketch picks per screen

- Decision: one direction per screen of the Phase 10 sketches, picked by the project owner [user]:
  - 01 quick panel: a, the tile grid, with the tile labels `Desktop` and `Record`;
  - 02 settings shell: a, a 240 point left navigation;
  - 03 General: a; 04 Window switcher: b, a hero card with a picture of the drag panel; 05 Cursor: a; 06 Hotkeys: a; 07 Quick panel page: a; 08 App groups: a; 09 About: b;
  - 10 first run: a; 11 group editor: a, and the wait time stays on the App groups page; 12 hotkey capture: a; 13 toasts: a, bottom right of the work area, 360 points wide;
  - 14 empty and error states: as sketched; 15 tray menu: a; 16 drag panel: tokens only, look unchanged.
  - A hotkey conflict message names the feature that holds the combination.
- Why: every build screen of the inventory needs one picked direction before its code starts (DW-D15) [user].
- What breaks if ignored: Phases 12 to 14 would build screens with no agreed look.
- Not covered: the picks were made on headless renders of the sketches; the built screens are compared with them in the phases that build them.
## Proposed decisions

### DW-D20: v0.2.0 UI toolkit: stay with egui and a custom theme, keep the native panels

- Status: proposed on 2026-12-31, not decided. The target look is `docs/design/design-system.md`, the screens are `docs/design/screen-inventory.md`.
- Question: can the current toolkit give the settings window and the dialogs a Windows 11 look (layered surfaces, system backdrop, system font, accent colour, rounded cards, icons, motion, accessibility), or does v0.2.0 need another toolkit?
- Scope of the question: only the settings window, the first run window and the dialogs are egui today (`displaywise::app`, `groups_ui`, about 950 lines). The quick panel (GDI, DW-D10), the drag panel, the badges and the preview (software canvas and layered windows, DW-D8, DW-D17) do not use egui, so their new look does not depend on this choice.
- Measured in the code at `3f3c790` [agent]:
  - Versions in `Cargo.lock`: eframe and egui 0.38.1, winit 0.30.13, accesskit 0.25.2 with accesskit_windows 0.35.3, wgpu 30.0.2.
  - eframe is used with its default features (`accesskit`, `default_fonts`, `system_fonts`, `wgpu` and others), so the settings window renders through wgpu, not glow. The DW-D8 spike measured the glow renderer.
  - The settings window uses the default egui look: no custom `Visuals`, no custom fonts, no images, no animation; errors use `Color32::LIGHT_RED`.
  - The v0.1.0 executable is 16578048 bytes; `cargo tree -p displaywise` lists 273 crates.
- Facts from sources [agent]:
  - egui 0.34 replaced its glyph rasterizer with Skrifa and vello_cpu, turned on font hinting and added an API for font variations; 0.35 added harfrust shaping, configurable hinting and subpixel binning ([epaint changelog](https://github.com/emilk/egui/blob/main/crates/epaint/CHANGELOG.md)). Variable system fonts can therefore be loaded with chosen axes.
  - egui 0.32 brought much better SVG support and images inside buttons ([egui 0.32.0 release](https://github.com/emilk/egui/releases/tag/0.32.0)); SVG loading lives in `egui_extras` ([docs.rs](https://docs.rs/crate/egui_extras/latest)).
  - eframe enables AccessKit by default on native platforms ([egui accessibility guide](https://github.com/emilk/egui/blob/main/docs/accessibility.md)).
  - eframe 0.38.1 has `wgpu` among its default features and `glow` as an option ([docs.rs features](https://docs.rs/crate/eframe/0.38.1/features)).
  - On Windows the wgpu swapchain is composited as opaque, so a transparent eframe window shows black; the glow renderer with a transparent window and a fully transparent clear colour gives per-pixel alpha ([engineering notes of an egui shell](https://github.com/Geguchh024/nook/blob/main/docs/NOTES.md), measured on Windows 11 build 26300). The system backdrop is rectangular with fixed DWM corners, which suits a normal framed window.
  - winit offers a system backdrop and a corner preference for Windows windows ([winit docs](https://docs.rs/winit/latest/winit/platform/windows/trait.WindowAttributesExtWindows.html)); the backdrop values are listed in [DWM_SYSTEMBACKDROP_TYPE](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type). Another toolkit reported the backdrop as applied while DWM never received it ([report](https://github.com/AvaloniaUI/Avalonia/issues/22867)), so the result has to be read back and seen, not assumed.
  - Slint 1.19.1 is the current release ([releases](https://github.com/slint-ui/slint/releases)); its Windows-style widget theme was reworked in 1.1 and AccessKit is always on ([Slint 1.1](https://slint.dev/blog/slint-1.1-released)). It is offered under GPLv3, a royalty-free licence or a commercial licence ([LICENSE](https://github.com/slint-ui/slint/blob/master/LICENSE.md)); its maintainers say a GPL or AGPL app uses it under the GPL at no cost ([discussion](https://github.com/slint-ui/slint/discussions/7596)). One user reports a 6.5 MB release binary ([discussion](https://github.com/slint-ui/slint/discussions/9570)); another reports idle memory going from about 19.5 MB to about 155.5 MB on 1.18 with the Skia renderer ([issue](https://github.com/slint-ui/slint/issues/13470)).
  - A web view app on Windows uses the system WebView2 and ships a small native binary ([overview](https://dev.to/huzaifa207/electron-vs-tauri-how-to-choose-for-your-next-desktop-app-392e)); the web view runs its own browser processes.
  - The Windows Rust bindings have no plans for UWP or WinUI XAML ([windows-rs issue](https://github.com/microsoft/windows-rs/issues/2153), [XAML removal](https://github.com/microsoft/windows-rs/pull/1836)), so the system's own modern controls are not reachable from Rust.
  - Content was rephrased for compliance with licensing restrictions.
- Options:

| | A: egui 0.38 with a custom theme (recommended) | B: Slint 1.19 for the settings window | C: web view for the settings window (native controls not viable) |
|---|---|---|---|
| Look reach | Full control of fills, strokes, radii, shadows, fonts and per-state visuals; SVG icons; animation helpers; backdrop through the window handle after a switch to glow; text drawn by the library, not by the system text renderer | Ready Windows-style widgets, declarative markup, good animation; backdrop needs the window handle as well; custom look means restyling its widgets | Everything CSS can do; the HTML sketches become the UI almost as they are |
| Accessibility | AccessKit on by default; names for icon-only controls set by hand | AccessKit always on | Browser accessibility tree, strong |
| Binary size | 16.6 MB today with wgpu; switching to glow is expected to shrink it (to be measured in Phase 11); icons add an SVG renderer | Reported about 6.5 MB for one app; real size depends on the renderer; eframe can go only if the tray loop moves too | Small binary; the system web view adds tens of MB of memory per window process at run time |
| Build time and disk | No new toolkit; one feature switch and `egui_extras`; the shared `target` stays as it is | A second UI toolkit and its compiler in the build, a renderer (Skia downloads prebuilt binaries); a few GB more in `target` during the switch | Web view crates plus an HTML and script layer with its own tooling; a second language in the repo |
| Effort | Theme module, about 15 shared widgets, settings pages rewritten on them; the logic stays | Rewrite of every settings screen in a new language, bridge to the app state, possibly removal of eframe | Rewrite of every settings screen in HTML and script, an IPC layer for every setting, packaging of the assets |
| Risk | Backdrop with glow may flash or fail (fallback: opaque layers); text sharpness at 115 percent must be checked | New toolkit risks (memory report above), two toolkits during the move | Startup time and memory of the web view for a tray app that should stay light; a second security surface (script) |
| Licence fit with AGPL-3.0 | MIT or Apache-2.0, fits | GPLv3 option fits (AGPL-3.0 section 13 allows combining with GPLv3 code) | Web view crates MIT or Apache-2.0, fits; the system web view is part of Windows |

- Recommendation: option A [agent]. The gap is the missing theme, not a missing capability: every element of the design system maps to an egui feature that exists in 0.38 (custom `Visuals` and `Style`, system fonts with variations, rounded and shadowed shapes, SVG images, animation helpers, AccessKit). The native panels keep their own drawing and take the same tokens, so one design system covers both. A keeps one toolkit, the licence and the build as they are, and has the smallest rewrite.
- Conditions on A [agent]: Phase 11 starts with a measured spike on one window: glow instead of wgpu, a transparent window, the main window backdrop set on the window handle and read back with `DwmGetWindowAttribute`, a dark title bar, `Segoe UI Variable` loaded from the system fonts folder, release size before and after, and screenshots at 100 and 115 percent in both themes. When the backdrop flashes or does not apply, the settings window ships with the opaque surfaces of the design system and the backdrop stays off. When text at 115 percent is visibly softer than system text in the screenshots, the choice is raised again with option B as the alternative.
- Why not B: it would buy ready widgets at the cost of a full rewrite in a new language and a second toolkit during the move, while the panels the user sees most are native anyway [agent].
- Why not C: it gives the richest look, but a tray tool that starts with Windows should not carry browser processes, and every setting would cross an IPC layer [agent].
- What breaks if ignored: v0.2.0 starts its screens on a toolkit choice nobody made, and the sketches of Phase 10 may assume effects (backdrop, shadows, motion) the chosen toolkit cannot reach.

## Open questions

None.
