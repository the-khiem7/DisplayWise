# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-31

A new look for every screen.

### Added

- Settings window with a left navigation: General, Window switcher, Cursor, Hotkeys, Quick panel, App groups and About pages.
- Design tokens shared by every screen, and a light, dark or system theme.
- Accent setting: the Windows accent colour or the DisplayWise teal.
- New quick panel: a grid of tiles for show desktop, screenshot, screen recording, microphone and cursor lock, a display mode control and the app groups, with a button that opens the settings.
- Toasts: short notices for group launches, cursor lock changes, screenshots and errors, also read out by screen readers.
- Identify displays: each display shows its number for a moment, with the same numbers everywhere in the app.
- Icons and states in the tray menu.
- A welcome window at the first start.
- Hotkey capture box: click it and press the new combination.
- App group editor: pick the windows of a group from a list and refresh the list.

### Changed

- The drag panel takes its colours from the design tokens and follows the chosen theme.
- A hotkey conflict message names the feature that already uses the combination.
- The overlay hotkey is gone from the settings. An older file keeps its value, and it is never registered.

### Fixed

- Hotkey capture keeps recording until another control takes the focus, a click lands elsewhere or the window loses focus, and the app's own hotkeys are paused while a box records.
- The quick panel and the drag panel follow the chosen theme; an open quick panel takes a new theme at once.
- The quick panel docks clear of an auto-hide taskbar.
- The settings and welcome windows show the DisplayWise mark as their window icon.
- With one display, the duplicate, extend and second only modes show as disabled.
- The welcome window fits its content, the chosen item of a drop-down list stays readable with any accent, and the Theme and Accent boxes share one width.
- A window whose title holds a path is named by its program, and console windows are no longer offered for a group.
- Each display shows one number everywhere, and the group editor shows its whole empty window list.

## [0.1.0] - 2026-12-30

First stable release.

### Added

- Window switcher: drag a window and a small panel under the cursor offers a display button and layout boxes. The drop is previewed and the window is placed in the chosen cell.
- App groups: save a set of apps with their places and launch them together.
- Quick panel: a docked panel with buttons for show desktop, microphone, screenshot, screen recording, display modes, an app group and cursor lock.
- Cursor tools: lock the cursor to one display with a hotkey, and a shake gesture that shows a ring around the cursor.
- Tray app with a settings window, optional autostart and a single-file Windows executable.
## [0.1.0-rc.7] - 2026-12-18

### Fixed

- Window switcher: a button label that is wider than its button goes on two lines at a space, or shrinks to a minimum size, instead of being cut.
- Window switcher: the dividing lines inside the layout boxes sit on whole pixels, so they stay sharp at fractional display scales.
- Window switcher: the highlighted layout cell is filled with the full accent colour, as in the approved look.

## [0.1.0-rc.6] - 2026-12-18

### Changed

- Window switcher: the drag panel has less empty space and larger targets. Its two cards have 6 points of padding and sit 4 points apart; display buttons are 106 by 54 points and layout boxes 90 by 54, with 6 points between them. Placement, previews and drop results are unchanged.
- README picture and landing page demo show the tighter panel.

## [0.1.0-rc.5] - 2026-12-17

### Added

- Window switcher: a light preview on the display shows where the window will go while the cursor is over a layout box, and the whole display while it is over a display button.
- With one display the panel also shows the display button and the number badge.

### Changed

- The drag panel opens under the cursor (48 points below it, or above it near the bottom of the display) instead of at the top edge of the window, and stays there.
- The panel appears only after the window has moved 4 pixels.
- A drop on a display button moves the window to that display and maximizes it.
- The panel is about 1.3 times larger.
- README, pictures and landing page show the new panel; the README limits note that device software can show its own drag helper at the same time.

## [0.1.0-rc.4] - 2026-12-17

### Added

- Settings window: a note under the window switcher option about the snap layouts bar that Windows can show during any window drag, and a button that opens the Windows multitasking settings. DisplayWise never changes that Windows setting.

### Changed

- The drag panel keeps at least 16 points (scaled by the display DPI) between its top and the top of the work area.
- README limits explain how to turn the Windows snap layouts bar off.

## [0.1.0-rc.3] - 2026-12-17

### Changed

- Window switcher: the full-screen grid of tiles is replaced by a small drag panel. When a window starts to move, a panel appears at its top edge with a row of three layout boxes (four quarters, left or right half, top or bottom half). The box under the cursor lights up and a drop on it places the window there. With two or more displays the panel also has a button per display, every display shows its number in the lower left corner, hovering a button aims the layouts at that display and a drop on a button moves the window there with its size and position kept. A drop outside the panel leaves the window, Esc cancels, and nothing is shown for a click or a resize. The panel follows the Windows light or dark mode.
- Configuration file layout version 5. The halves and quarters options of the switcher are gone; older files still load and the two keys are ignored.
- README, pictures and landing page show the new panel.

## [0.1.0-rc.2] - 2026-12-17

### Added

- The executable has an icon (the split-screen mark at 16, 24, 32, 48, 64, 128 and 256 px) and version information (product name, description, version and licence).

### Fixed

- The settings window no longer shows at start. The app starts with only its tray icon, and the window opens from the tray menu and hides when closed. The framework showed the window after the first painted frame, so the first frame now hides it.

## [0.1.0-rc.1] - 2026-12-17

### Added

- Brand mark, light and dark illustrations, a social preview and a single-file landing page (docs/index.html).
- Tray icon drawn in code from the split-screen mark.
- README rewritten with pictures, hotkeys and stated limits.

- Quick panel: a small panel docked on a display of your choice with show desktop, microphone mute, screenshot, screen recording, the four display modes, app groups and the cursor lock; opened from the tray, a hotkey (default `Ctrl+Alt+P`) or the settings window. Configuration file layout version 3 with a `[panel]` section.

- Window switcher: while a window is dragged, an overlay on every display offers full, half and quarter tiles; dropping on a tile places the window there, dropping elsewhere leaves it.
- Drag detection for normal top-level windows, placement that restores maximized windows and ignores invisible window borders, and per-display work area and DPI in the display list.
- Settings to turn the switcher off and to turn halves and quarters on or off.

- App groups: save open windows (program, arguments, display, position, maximized or not) as a named group, start the whole group again and place each window; groups are listed, renamed, edited and deleted in the settings window and can be launched from the tray menu. There is no limit on the number of groups.
- Platform layer: list open application windows with their program and arguments, start a program without a shell or elevation, and maximize a window.
- Configuration file layout version 2 with `[app_groups]` and `[[groups]]`; version 1 files load unchanged.

- Cursor lock: hold the cursor on the display it is on with a hotkey (default `Ctrl+Alt+L`), a quick panel button or a tray entry; released on session lock and unlock, when the display goes away, when turned off and on exit, including after a panic.
- Shake to locate: shaking the mouse shows a ring around the cursor on its display; sensitivity and on/off are in the settings.
- Platform layer: cursor clip calls, a window for hotkey, session and display change messages, and the highlight ring window.
- Configuration file layout version 4 with a `[cursor]` section; older files load unchanged.

### Fixed

- Window switcher: dragging a maximized window now shows the overlay and places the window; before, the restore at the start of the drag was taken for a resize.

## [0.0.1]

### Added

- Cargo workspace with the `displaywise` application and the `displaywise-platform` crate.
- Platform trait for display listing and autostart, with a Windows implementation and a stub for other systems.
- Per-monitor DPI awareness v2 at startup.
- TOML configuration with a version field and configurable hotkeys.
- Autostart through the current user Run key.
- Tray icon with Settings and Quit, and a settings window.
- AGPL-3.0 license and a Windows CI workflow.
