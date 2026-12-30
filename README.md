<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.webp">
    <img src="assets/banner.webp" alt="DisplayWise. Every window in place. A quiet tray app for more than one display." width="100%">
  </picture>
</p>

DisplayWise is a small Windows tray app for people who work with more than one display. It places windows in a layout as you drag them. It reopens a set of apps in one click. It keeps everyday actions in a small panel, and it helps you find the cursor.

This is version 0.2.0. It brings a new settings window with a left navigation, a light, dark or system theme, a new quick panel with tiles, short notices for results, and a welcome window at the first start. Download the single executable and its SHA-256 file from the [Releases](https://github.com/the-khiem7/DisplayWise/releases) page, or build it from source.

**Jump to:** [Features](#features) · [How it works](#how-it-works) · [Build](#build-and-run) · [Configuration](#configuration) · [Hotkeys](#hotkeys) · [Limits](#limits-and-unverified-items) · [License](#license)

## Features

### Window switcher

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/scene-switcher-dark.webp">
  <img src="assets/scene-switcher.webp" alt="A window is dragged over a plain desktop. A small panel under the cursor shows a display button and three layout boxes, with the left half lit. A light preview covers the left half of the display, and a number badge sits at the lower left." width="100%">
</picture>

Drag a window by its title bar. After a few pixels of movement a small, compact panel opens under the cursor and stays there. Its upper card has a button for each display; its row of three boxes offers eight layouts: four quarters, left or right half, top or bottom half. The box under the cursor lights up and a light preview on the display shows where the window will go. Drop the window on a box and it moves and resizes to fit that part of the display. Drop it on a display button and it is maximized on that display.

Every display shows its number in the lower left corner while you drag, and the number of the target display is lit. With two or more displays, hover a button to aim the layouts at that display. Drop the window anywhere else and it stays where it is. Esc cancels. Resizing a window or clicking its title bar shows nothing. The panel can be turned off in the settings.

### App groups

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/scene-groups-dark.webp">
  <img src="assets/scene-groups.webp" alt="A group card named Code with three apps and a Launch button lists an editor, a terminal and a browser, each kept at the same size and place. An arrow leads to a desktop where each app sits in its saved place." width="100%">
</picture>

Open your apps and arrange them. Save the open windows as a named group. A group keeps each app's program path, its arguments when they can be read, its display and its position.

Start a group from the settings window or from the tray menu under `Launch group`. Each window is waited for and then placed. The number of groups is not limited.

### Quick panel

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/scene-panel-dark.webp">
  <img src="assets/scene-panel.webp" alt="A quick panel docked in the bottom right of a desktop. A header with the app name and a settings button, tiles for desktop, screenshot and record, a microphone tile that is on and a cursor lock tile that is off, a display mode control with four pictured modes and Extend selected, and two app group rows with a launch button each." width="100%">
</picture>

A small panel docks in the bottom right corner of the display you choose, clear of an auto-hide taskbar. Its tiles offer:

- `Desktop`, to show the desktop
- `Microphone`, to mute or unmute the default microphone
- `Screenshot`, a PNG of the display the panel sits on
- `Record`, which opens the system screen recording tool
- a display mode control with the four modes: PC only, duplicate, extend, second only (with one display, only PC only can be picked)
- your app groups
- the cursor lock

A button on the panel opens the settings. Esc, a click outside or the hotkey closes it.

### Cursor lock

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/scene-lock-dark.webp">
  <img src="assets/scene-lock.webp" alt="Two displays side by side. The cursor stops at the right edge of the locked display and the second display stays out of reach." width="100%">
</picture>

Lock the cursor to the display it is on, taskbar included. The lock ends when you toggle it again, when the Windows session is locked or unlocked, when the display goes away, when you turn it off in the settings, and when DisplayWise quits.

### Shake to locate

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/scene-shake-dark.webp">
  <img src="assets/scene-shake.webp" alt="A quick zigzag of the cursor, then a ring that closes in on the cursor." width="100%">
</picture>

Shake the mouse. A ring shrinks onto the cursor and fades within 0.6 seconds. Slow back and forth movement, straight lines and circles do not trigger it. The sensitivity is a setting.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/workflow-dark.webp">
  <img src="assets/workflow.webp" alt="Three steps: drag a window to a layout box, start an app group, lock the cursor or shake to find it." width="100%">
</picture>

DisplayWise lives in the tray. The tray menu and the settings window reach every feature. The settings window, the quick panel and the drag panel follow the theme set under General > Appearance: light, dark, or the same as Windows, with the Windows accent colour or the DisplayWise teal. The window switcher reads window move events and the cursor position, and sends no input. Settings are kept in one TOML file.

<details>
<summary>What each feature calls</summary>

- Window switcher: window move events (`SetWinEventHook`) for drag detection, layered click-through windows for the panel, the badges and the target preview, `SetWindowPos` for placement, per-monitor DPI.
- App groups: `EnumWindows` to capture, `CreateProcessW` to start, placement with the same code as the switcher.
- Quick panel: its own popup window and thread, Core Audio for the microphone, GDI for the screenshot.
- Cursor tools: `ClipCursor` for the lock, the cursor position read every 16 ms for the shake, a layered click-through window for the ring.

</details>

## Build and run

Requires a stable Rust toolchain on Windows. There is no installer. The release is a single executable, see [Run](#run).

```
cargo build --release
cargo test --workspace
```

The binary is `target/release/displaywise.exe`. Start it and look for the tray icon. To start it with Windows, use the autostart option in the settings window.

## Run

The release is one file, `DisplayWise-0.2.0-windows-x64.exe`. It needs nothing next to it and has no installer.

- Start: run the file. At the first start a welcome window opens; after that no window opens at start. Look for the DisplayWise icon in the notification area of the taskbar (it may be under the hidden icons arrow) and open `Settings` from its menu.
- Settings file: `config.toml` in the `DisplayWise` folder of your roaming application data. It is created at the first start. Delete it to return to the defaults.
- Autostart: open `Settings` from the tray menu and turn on the autostart option. It writes one value under the current user Run key. Turn the option off to remove it.
- Quit: right-click the tray icon and choose `Quit`. The cursor lock is released on exit.
- Check the download: compare the SHA-256 of the file with the one in the `.sha256` file next to it.
- Known limits: see [Limits and unverified items](#limits-and-unverified-items).
## Configuration

Settings live in `config.toml` inside the `DisplayWise` folder of your roaming application data. Most of them can be changed in the settings window.

| Section | Keys | Meaning |
|---|---|---|
| top level | `version` | Layout version of the file. Older files load with defaults. |
| top level | `first_run_seen` | Set once the welcome window was closed. |
| `[appearance]` | `theme`, `accent` | Theme: `system`, `light` or `dark`. Accent: `system` for the Windows accent colour, `brand` for the DisplayWise teal. |
| `[hotkeys]` | `lock_cursor`, `quick_panel` | Global hotkeys written as text, such as `Ctrl+Alt+P`. Older files may hold `overlay_toggle`; it is kept and never registered. |
| `[panel]` | `enabled`, `display`, `screenshot_dir` | Allow the panel. The display it docks on (empty or a missing display means the primary display). The folder for screenshots (default: `DisplayWise` in the pictures folder). |
| `[cursor]` | `lock_enabled`, `shake_enabled`, `shake_sensitivity` | Allow the lock. Allow the shake ring. Shake sensitivity from 1 to 10 (default 5). |
| `[switcher]` | `enabled` | Turn the drag panel on or off. Older files may hold `halves` and `quarters`; they are ignored. |
| `[app_groups]` | `launch_timeout_secs` | How long to wait for each app's window (default 15). |
| `[[groups]]` | per group | The saved groups. Edit them in the settings window. |

## Hotkeys

| Action | Default | Setting |
|---|---|---|
| Open or close the quick panel | `Ctrl+Alt+P` | `hotkeys.quick_panel` |
| Lock or release the cursor | `Ctrl+Alt+L` | `hotkeys.lock_cursor` |

Change a hotkey in the settings: click its box and press the new combination. A hotkey must differ from the others; the settings window names the feature that already uses it. If Windows refuses a combination because another program holds it, the settings window says so.

## Limits and unverified items

- Tested on one display only. Not yet seen on a second display: several display buttons, the move to another display, the badges and previews there, a display left of or above the primary one, mixed scales, groups spread over two displays, the lock with several displays. The panel's two-display behaviour is covered by unit tests only.
- Touch input for the quick panel has not been tried. The panel handles touch and pen messages like the mouse, but no touch device was used.
- The real `Desktop`, display mode and screen recorder actions were faked in tests because they act on other programs. The real hotkey presses and the real Windows lock screen were not exercised.
- Windows of programs that run as administrator are not seen by a normal run of DisplayWise and cannot be saved in a group. Packaged apps shown through the application frame host cannot be saved either.
- The lock is system wide. Another program that sets its own cursor clip replaces it, and a full screen program may override it while it runs.
- Windows 11 can show its own snap layouts bar at the top of the screen as soon as you start to drag a window, even when the window is far from the top edge. That is a Windows feature, so while it is on, both panels show during a drag. DisplayWise leaves that setting alone and never changes it. To turn the Windows bar off, open Settings > System > Multitasking > Snap windows and switch off "Show snap layouts when I drag a window to the top of my screen". The settings window has a button that opens that page.
- Software shipped with some devices can show its own drag helper at the same time.
- Software that ships with some devices can show its own helper windows during a drag and act on the same drop.
- `Record` only opens the system recording tool. You start and stop the recording there.

## License

AGPL-3.0-only. See [LICENSE](LICENSE).
