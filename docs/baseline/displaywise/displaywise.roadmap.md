---
baseline_schema: "3.1.0"
pack: "displaywise"
document: "roadmap"
status: "active"
updated: "2026-12-31"
code_ref: "91384b2"
---

# DisplayWise - Roadmap

## Status

| Phase | Name | Status |
|---|---|---|
| Phase 1 | Project scaffold | done |
| Phase 2 | Window Switcher overlay | done; the tile overlay is superseded by Phase 8 |
| Phase 3 | App Groups | done |
| Phase 4 | Quick Panel | done |
| Phase 5 | Cursor tools | done |
| Phase 6 | Brand, README and landing | published |
| Phase 7 | MVP v0.1 release | released as v0.1.0 (Latest, 2026-12-30) |
| Phase 8 | Window Switcher rework: drag panel | done on one display (tighter panel of DW-D19, shipped in v0.1.0); two-display items verified by unit tests only |
| Phase 9 | v0.2.0 design system and tokens | done (documents and assets; no build) |
| Phase 10 | v0.2.0 sketches | done; picks recorded as DW-D22 |
| Phase 11 | v0.2.0 shell and shared components | headless done (11a), real-window check and the renderer choice waiting for a real-screen session |
| Phase 12 | v0.2.0 quick panel | headless done (12a), real-window e2e waiting for a real-screen session |
| Phase 13 | v0.2.0 settings with left navigation | headless done (13a), real-window check waiting for a real-screen session |
| Phase 14 | v0.2.0 other screens | headless done (14a, 14b), real-window check waiting for a real-screen session |
| Phase 15 | v0.2.0 polish, accessibility, scale tests, release | real-window checks done on a build and fixed; tray icon crop not obtained; edge cases stay known limits of this release; v0.2.0 built locally, waiting for a go to publish |

Execution: phases run in order and every step ends with its own commit. Nothing is pushed or published without an explicit go.

## Phase 1: Project scaffold

- Depends on: -
- Work: Cargo workspace (app crate `displaywise`, `platform` module/crate with a Windows implementation behind a trait per DW-D1), eframe app with tray icon and empty settings window, TOML config load/save, autostart toggle, AGPL-3.0 LICENSE file, `.gitignore`, CI workflow running `cargo fmt --check`, `cargo clippy` and `cargo test` on Windows.
- Acceptance: app starts to tray on Windows, settings window opens, config round-trips, CI green.
- Verify: run the built binary on a two-display setup and record what was observed.
- Status note: format, lint, tests and build pass locally and the CI workflow is in place. The two-display run is pending a go; CI has not run because the repository has no remote yet.

## Phase 2: Window Switcher overlay

- Depends on: Phase 1
- Work: overlay approach settled by spike (DW-D8: native layered window, module `displaywise-platform::overlay`); detect window drag start/end via SetWinEventHook; show per-display overlay tiles (full, halves, quarters); move and size the window with SetWindowPos on drop; correct DPI handling per display.
- Acceptance: dragging any normal window shows the overlay on all displays; dropping places it on the chosen target; idle overlay never blocks clicks.
- Verify: manual test on mixed-DPI displays.
- Status note: implemented, covered by unit and own-window tests, and by an end-to-end drag test with real mouse input on one display (`crates/displaywise/src/switcher/e2e.rs`, ignored by default; results in `docs/spikes/switcher-e2e.md`). The phase is closed on the one-display evidence; the multi-display cases are listed below as waiting for a two-display machine. Drag detection (WinEvent hook, `displaywise-platform::drag`), the target model (`displaywise-platform::targets`), the overlay controller (`displaywise::switcher`) and the settings (enabled, halves, quarters) are in place.
- Verified by the end-to-end test on 2026-12-17 (Windows 11 build 10.0.22631.6494, one display 1920x1080 at 114 percent, two full runs, 26 cases passed, 0 failed, 1 skipped):
  - a real drag of a normal window shows the overlay, the hot tile follows the cursor, and the drop places the visible frame on each of the 9 targets within 1 px;
  - the same for a thick-frame window, and for a maximized window (after the fix of the restore-at-drag-start defect);
  - after every drop no overlay window exists, no overlay is under any tile zone, and a click reaches the window, so the idle overlay does not block clicks;
  - a resize from each edge and a corner shows no overlay and places nothing; a click on the title bar without movement shows no overlay and moves nothing.
- Waiting for a two-display machine (not seen in a real drag; pure-logic tests cover the geometry):
  - the overlay on every display at once, with a second display;
  - a display placed left of or above the primary one;
  - a drag across displays of mixed scale (for example 100 percent next to 150 percent);
  - a drop outside every tile (window stays where it was dropped); the test display had no taskbar strip outside the work area.
- Technical notes:
  - Drag detection: `SetWinEventHook` for `EVENT_SYSTEM_MOVESIZESTART` and `EVENT_SYSTEM_MOVESIZEEND` on a thread with a message loop, out of context. Ignored: tool windows, child windows, invisible and cloaked windows, shell windows (desktop, taskbar) and the overlay class. An end event is reported only for the window whose start was reported.
  - Move or resize: the same events cover both. The controller records the window rectangle at the start and shows the overlays only after the rectangle moved with the same size; a changed size means a resize and ends the session. The overlay therefore appears one polling step (16 ms) after the move begins. A window maximized at the start is restored by the system as the drag begins; that first size change counts as a restore, not a resize, and the controller waits for the next move.
  - Tiles: each display work area (display minus taskbar) is cut into a 3x3 grid of hit zones. Corners select quarters, edge middles select halves, the centre selects the full work area. With quarters off a corner falls back to the left or right half (or full when halves are off too); with halves off an edge zone falls back to full. The taskbar strip hits no tile, so a drop there leaves the window where it was dropped.
  - Drawing: one layered window per display in physical pixels. A colour key makes the gaps and the area outside the tiles fully transparent; the tiles are blended at one overall opacity. The hot tile shows its target rectangle. While a drag is active the window is interactive over the tile zones only (`WM_NCHITTEST`), and it exists only during a drag, so it cannot block clicks when idle. Gaps scale with the display DPI.
  - Cursor: the position is read with `GetCursorPos` every 16 ms during a drag and once more at the drop; no input is sent.
  - Placement: all coordinates are physical pixels of the virtual desktop under per-monitor DPI awareness v2, so negative coordinates (display left of or above the primary) need no conversion. The window is restored if maximized, then `SetWindowPos` is applied twice with the invisible frame border removed using `DWMWA_EXTENDED_FRAME_BOUNDS`; the second pass corrects the size when moving to a display with another scale makes the system resize the window.
  - Third-party helpers: software shipped with some devices shows its own always-on-top helper windows and drop zones during a drag and can act on the same drop, for example by maximizing the window after it was placed.
  - Limits: windows of elevated processes cannot be seen from a normal process and are not tracked unless the app runs elevated; the platform layer has no stub for the overlay on other systems.

## Phase 3: App Groups

- Depends on: Phase 1
- Work: capture open top-level windows (exe path, args when available, display, rect) into a named group; relaunch a group and place each window when it appears; edit/delete groups in settings; no group limit.
- Acceptance: a saved group of three apps relaunches and lands on the saved displays and positions.
- Status note: implemented and verified on one display. The model and its storage (`displaywise::groups`, `[[groups]]` in the configuration file, version 2), capture of open windows, relaunch with placement, the settings section and the tray entries are in place. An end-to-end test (`crates/displaywise/src/groups/e2e.rs`, ignored by default; results in `docs/spikes/app-groups-e2e.md`) starts a group of three windows of a test program from this repository and checks each one lands on its saved rectangle within 1 px, then captures them back; two full runs passed all 5 cases. The decisions are recorded as DW-D9.
- Waiting for a two-display machine (pure-logic tests cover the arithmetic):
  - a group whose windows sit on two displays, including a display left of or above the primary one;
  - a launch onto a display with another scale than the primary one;
  - the settings list with more than one display (change of the display of an entry).
- Not verified with real third-party programs on purpose (tests start only the test program): hand-off to a running instance, splash windows, programs that restore their own position.
- Technical notes:
  - Storage: each entry keeps the executable path, the arguments, the show state (normal or maximized), the display (device name, with list position and size as hints), the effective DPI at capture time and the rectangle in physical pixels relative to the top left corner of the display work area. Window titles are not stored. Old files load through serde defaults and are saved as version 2.
  - Capture: `EnumWindows` lists visible, top-level windows that are not cloaked, tool windows, minimized, owned by another window, titleless or owned by this process; the executable comes from `QueryFullProcessImageNameW`, the arguments from the command line in the process environment block (`NtQueryInformationProcess`, `ReadProcessMemory`), the rectangle from `DWMWA_EXTENDED_FRAME_BOUNDS`. The user picks windows with a filter; capturing all is the filter that accepts every window. A window whose executable cannot be read (an elevated or protected process) or that is hosted by `ApplicationFrameHost.exe` cannot be saved and is not offered. When the command line cannot be read, only the path is saved.
  - Start: `CreateProcessW` with the executable as application name and a command line built with the `CommandLineToArgvW` quoting rules, no shell, no elevation (a program that needs administrator rights reports a launch failure), working folder set to the program folder.
  - Matching: all entries start first. Each poll (100 ms) matches, in this order, a window of the started process, then a new window of the same executable, and after 3 s also a window of the same executable that was open before (a program that hands its work to a running instance). Windows already given to an entry are skipped, and process matches of all entries come before name matches, so an entry that shows no window cannot take the window of another entry with the same program. Each entry has its own timeout (default 15 s, `app_groups.launch_timeout_secs`).
  - Placement: the saved display is found by device name; a missing display falls back to the primary display and is reported as `DisplayMissing`. The saved offset and size are scaled by the ratio of the display DPI to the saved DPI, then clamped inside the work area (at least 100 px each way). The Phase 2 placement code moves the window (restore from maximized first, two passes for DPI changes); a maximized entry is placed on its display and then maximized. Half a second after the first placement the window is looked at once more and placed again if the program moved it.
  - Limits: a window that is maximized at capture time is saved with the maximized frame, so its restored size after leaving the maximized state is the system default; a program that shows a splash window before its main window gets the splash window placed; tray launches show no result list (the settings window shows the last result); packaged apps hosted by `ApplicationFrameHost.exe` are not supported.

## Phase 4: Quick Panel

- Depends on: Phase 1
- Work: small touch-friendly panel docked on a display chosen in settings; actions: show desktop, mic mute toggle (Core Audio), projection mode, screenshot, screen recording (via OS tools), launch App Groups.
- Acceptance: each action works from the panel with mouse and touch.
- Status note: implemented and checked with the mouse on one display; the phase is closed and the items below stay on the verification waiting list. The panel (`displaywise-platform::panel_host`, `panel_layout`; `displaywise::panel`) opens from the tray entry `Quick panel`, from the configurable hotkey (default `Ctrl+Alt+P`) and from a button in the settings window; the settings hold enabled, dock display, hotkey and screenshot folder. The decisions are recorded as DW-D10 (window approach and docking) and DW-D11 (how each action is carried out). An end-to-end test (`crates/displaywise/src/panel/e2e.rs`, ignored by default; results in `docs/spikes/quick-panel-e2e.md`) presses every button with the real mouse on the panel only and passed all 6 cases in the last full run (each case also passed on its own).
- Verified on 2026-12-17 (Windows 11 build 10.0.22631, one display 1920x1080 at 114 percent):
  - the panel sits at its computed dock rectangle inside the work area of the primary display (also for an explicit device name and for a display that is not connected), is top-most, has no taskbar entry and is the foreground window; it closes on Esc, on focus loss and on a click outside, and the foreground stays with the test process;
  - each button with the real mouse: microphone, show desktop, screen recorder, the four display modes, screenshot and the group button reach their action (the show desktop, display mode and recorder calls are faked in the test); the group button started the test program and its window was placed;
  - microphone: the real default capture device was muted and unmuted from the panel and read back each time; the state before the test (live) was restored on a normal end, after a panic and on the timeout path;
  - screenshot: one real PNG file in a temporary folder, with a valid signature and a non-zero size, deleted at once and never opened;
  - hotkey registration: accepted, refused when the combination is taken, released on exit.
- Waiting for verification (not seen in a real run):
  - touch: the touch and pen pointer messages call the same press and release functions and the same hit test as the mouse, but no touch device was present and no touch was injected, so the acceptance wording "with mouse and touch" is not met yet;
  - the real show desktop call, the real display mode change and the real opening of the screen capture app: each acts on other programs' windows or on the display mode, so the tests fake them (the shell object is created, the display switch program is found, neither is started);
  - the press of the hotkey itself (no key input is sent), a second display, and whether the panel is out of the screenshot picture (it hides for 250 ms before the copy; the picture is never opened).
- Technical notes:
  - Window: a native popup on its own thread with its own message loop (DW-D10). The thread also registers the hotkey, because `RegisterHotKey` ties the hotkey to the thread. The controller thread (`displaywise::panel::controller`) joins the window, the model and the platform; the pure model (`displaywise::panel::model`) holds what the buttons show and do.
  - Layout: 360 px wide at 100 percent, 12 px margin, 8 px gaps, buttons 48 px high, all scaled by the DPI of the dock display; the panel is docked in the bottom right of the work area and clipped to it when larger. The groups list shows six groups at most, then points to the settings.
  - Closing: Esc and loss of the foreground are window messages; a timer also catches a press outside when the panel never became the foreground window. Destroying the window by the program does not count as a close by the user.
  - Screenshot: the panel steps aside for 250 ms, the display is copied with GDI including layered windows, and the PNG is written to the configured folder with a time stamped name; the name is shown in the panel.
  - Recording: opens the system screen capture app; there is no unattended start or stop, so the button only opens it (DW-D11).
  - Limits: the panel needs the foreground right to close on focus loss; when the system refuses it (no recent input) the panel stays open and Esc does not reach it, and a press outside, the hotkey or the tray entry closes it; an action that opens another program (display mode, recorder) takes the foreground and so closes the panel; the number of groups shown is capped at six.
## Phase 5: Cursor tools

- Depends on: Phase 1
- Work: lock cursor to the current display (ClipCursor) via hotkey and panel toggle, auto-release on lock/unlock of the session; shake-to-locate highlight.
- Acceptance: cursor cannot leave the locked display; shaking shows the highlight on the cursor's display.
- Status note: implemented and covered by unit tests and by end-to-end tests on one display; both acceptance items passed, so the phase is closed and the items under "Waiting" stay on the waiting list. Pieces: the lock state machine and clip rectangle (`displaywise-platform::cursor_lock`), the clip calls and guards (`windows_cursor`), the window that reports the hotkey, session and display changes (`cursor_host`), the shake detector and ring geometry (`shake`), the ring window (`highlight`), the engine and thread (`displaywise::cursor`), a `[cursor]` section in the configuration file (layout version 4), a `Cursor tools` section in the settings window, a `Cursor lock` button on the quick panel and a check item with a tooltip in the tray menu. The decisions are recorded as DW-D12. End-to-end tests are in `crates/displaywise/src/cursor/e2e.rs` (ignored by default; results in `docs/spikes/cursor-tools-e2e.md`).
- Verified on 2026-12-17 (Windows 11 build 10.0.22631, one display 1920x1080 at 114 percent):
  - the ring window is layered, click-through, top-most, no-activate, has no taskbar entry, is centred on the cursor and stays inside its display; across 37 screen copies taken while it was up, the pixels outside the ring never changed, the ring was seen sweeping inwards over 89 pixel positions, and the picture was identical after the window went away;
  - a real shake of the cursor (6 swings per second, 500 px wide, inside a window of the test) showed exactly one ring; slow back and forth, a straight line, a circle of three turns per second and a still cursor showed none; with shake off none appeared.
- Lock verified on 2026-12-17 against the real cursor (same display), two full runs, 5 cases passed each: with the primary display cut to its left half in the display list and a test window covering exactly that half, the lock set the clip to that rectangle (`GetClipCursor` read back equal), three attempts to move the cursor outside (right of the half, bottom right and top right corner of the desktop) always ended inside the half; the second toggle, a session lock input, a session unlock input, a display change that removes the display, turning the lock off in the settings, ending the tool while locked, the drop guard and a panic hook each released the clip; after every case `GetClipCursor` equalled the virtual desktop (0,0 1920x1080) and no window or process was left. The first run found a defect (an injected display change did not refresh the display list, so the lock stayed after its display went away) that was fixed before the two full runs.
- Waiting for other conditions (pure-logic tests cover the arithmetic):
  - a second display (lock to the display under the cursor with more than one display, lock on a display left of or above the primary, the ring on a display of another scale);
  - the real session lock and unlock (the Windows lock screen) and a real change of the display configuration, which the tests only inject as inputs;
  - the real global hotkey press;
  - the tray tooltip and check mark while the settings window is hidden (the tray is refreshed from the window's logic step; not looked at in a real run).
- Technical notes:
  - Lock: `ClipCursor` to the full rectangle of the display under the cursor when the lock starts, taskbar included (DW-D12). The display is remembered by its device name; a display change looks it up again, clips the new rectangle when it still exists and releases when it does not. A session lock or unlock, turning the lock off, and the end of the program release it.
  - Release safety: the clip belongs to the desktop session. `ClipGuard` releases on drop, `install_panic_release` releases from a panic hook, the cursor thread holds a guard, and `main` holds one; only a clip set by this process is released.
  - Shake: the cursor is read with `GetCursorPos` every 16 ms (no hook, no input sent). The pure detector counts direction reversals per axis with a minimum swing over a 600 ms window, rejects circles (both axes swing alike and are out of step) and waits 1.5 s after a detection. The swing is measured in logical pixels, so a high-scale display needs a longer swing in physical pixels. `shake_sensitivity` 1 to 10 maps to a swing of 120 down to 39 logical pixels and 4 or 3 reversals; the default is 5 (84 pixels, 3 reversals).
  - Ring: a layered window with a colour key around the cursor, cut at the edges of the cursor's display, drawn at 16 ms steps for 600 ms; the ring shrinks from 90 to 18 logical pixels and fades, then the window is destroyed.
  - Limits: the lock does not follow the cursor to another display; the lock is system wide, so another program that sets its own clip replaces it; full screen programs that clip the cursor themselves can override it while they run.

## Phase 6: Brand, README and landing

- Depends on: Phase 2
- Work: brand signature, README with illustrations (light and dark), landing page when it fits, using a headless browser for the images. Original identity only (DW-D6).
- Acceptance: README and assets reviewed.
- Status note: published with v0.1.0. The look is a clean, calm one with a single teal accent and a split-screen mark (DW-D13). The sources are in `assets/source/`, the light and dark images in `assets/`, the README is rewritten, the landing page is `docs/index.html` (no network request, follows the system theme, checked in a headless browser at desktop and phone width; speed and accessibility scores not run) and the tray icon is drawn in code from the mark. Open: the executable has no icon resource, the images were not seen on a hosting site or a phone, the tray icon was not seen on a real taskbar, and nothing is published (no Pages setting, no push).

## Phase 7: MVP v0.1 release

- Depends on: Phase 2, Phase 3, Phase 4, Phase 5, Phase 6
- Work: release build, installer or portable executable, changelog, leak check that no other vendor or product is named anywhere (DW-D6).
- Acceptance: approval recorded; publish only on an explicit go. Met: the go was given and v0.1.0 is published.
- Status: released as v0.1.0 (Latest) on 2026-12-30. The single executable is `DisplayWise-0.1.0-windows-x64.exe`, 16578048 bytes, SHA-256 `8828ffc24e0bc7c2ebf12c9e840280290676f9dfa6f057d8050b360112c700b1`, attached to the release. It follows the release candidates rc.1 to rc.7; their notes below stay as history. The steps under "Publish later" were the plan and are done.

### Release notes: 0.1.0-rc.6

- Package: `dist/DisplayWise-0.1.0-rc.6-windows-x64.exe`, 16569344 bytes, SHA-256 `47dd1164910227723dbcdea13899f38b058cf7e1af424becb25cc7e6575cbee9`, in `dist/DisplayWise-0.1.0-rc.6-windows-x64.exe.sha256`. The rc.1 to rc.5 files stay in `dist/` and are superseded.
- Build as for rc.5 (static C runtime, path prefixes of the source folder, the cargo home and the toolchain home remapped through `RUSTFLAGS` for that one command). The first build remapped only the source folder and the cargo home and left toolchain paths with the user name in the panic locations of the standard library; the published build also remaps the toolchain home. The byte scan (ASCII and UTF-16) of the final file finds no user name, machine name, home path, repository path or user-prefixed cargo or toolchain path. Icon at 16, 24, 32, 48, 64, 128 and 256 px; file version 0.1.0.6, product version 0.1.0-rc.6.
- Gates: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass (110 and 159 tests, 29 end-to-end tests ignored by default). The switcher end-to-end tests ran twice: 32 passed, 1 failed, 1 skipped per run; the failure is the maximized drop on the bottom-right quarter, where helper software of the device acted on the same drop (see `docs/spikes/switcher-panel-e2e.md`).
- Smoke test from an empty temporary folder: starts, tray window present, no window of the process on screen at start (the only visible window is the 18 by 18 transparent event window of the windowing library at 0,0, the same as rc.5), `Settings` shows the window centred (660 by 754 at 630,163) and closing hides it, `Settings` shows it again, `Quick panel` opens and closes, `Quit` ends the process with code 0; the configuration file kept its hash and time, no autostart value exists and none was written, the temporary folder held only the executable and was removed.
- Real drag of the packaged executable with the repository test window (30 steps of 2 px at 45 ms after a 700 ms hold, then 25 steps to the left half of the second box): the panel measured 339 by 161 px at 114 percent; the left half preview was 14,14 932x1052; the window ended at 0,0 960x1080; no switcher window was left.

Changes in rc.6 (DW-D19): the panel keeps two cards with 6 points of padding and a 4 point gap, buttons 106 by 54 points, boxes 90 by 54, gaps 6; behaviour unchanged.

### Release notes: 0.1.0-rc.5

- Package: `dist/DisplayWise-0.1.0-rc.5-windows-x64.exe`, 16570368 bytes, SHA-256 `1fcbb71568948eb878fac09e351bbe25fa9275ef4b843d2f70b79c6bb9008b59`, one standalone file (no zip, no companion files). The hash is in `dist/DisplayWise-0.1.0-rc.5-windows-x64.exe.sha256`. The rc.1 to rc.4 files stay in `dist/` and are superseded. README, LICENSE and CHANGELOG stay in the repository.
- Standalone: built with the static C runtime (`-C target-feature=+crt-static` through `RUSTFLAGS` for that one command). The import table lists only system libraries and api-set names of the operating system; no C runtime redistributable library is imported. Icon and version information are embedded.
- Build: `cargo build --release -p displaywise` with the shared `target` and the path prefixes remapped through `RUSTFLAGS` for that one command. A scan of the executable bytes (ASCII and UTF-16) found none of the user name, machine name, home path, repository path or a user-prefixed cargo or registry path.
- Gates: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass (110 and 158 tests, 29 end-to-end tests ignored by default; the switcher end-to-end tests were run twice, see Phase 8).
- Smoke test of the executable run from an empty temporary folder: the process starts, creates its tray window (class `tray_icon_app`), no window of the process is on screen at start (the settings window exists but sits far off screen), the tray `Settings` command shows it centred, closing it hides it, the tray `Settings` command shows it again, the tray `Quick panel` command opens and closes the panel, and the tray `Quit` command ends the process. The user configuration file was not changed and no file was created; autostart was not turned on.

Verified:

- One display (Windows 11 build 10.0.22631, 1920x1080 at 114 percent): window switcher drag and drop on all 9 targets, groups of three windows placed within 1 px, the quick panel with the real mouse, microphone mute and unmute, a real screenshot file, the cursor lock against the real clip, the shake ring. Details are in the phase notes above and in `docs/spikes/`.
- The standalone executable starts, shows its tray window, and quits through its own tray command.
- The executable carries the icon (16, 24, 32, 48, 64, 128 and 256 px) and version information (product DisplayWise, file version 0.1.0.5, product version 0.1.0-rc.5, licence string), read back from its resource table.

Not verified:

- A second display: the overlay on every display, a display left of or above the primary one, mixed scales, groups over two displays, the lock with several displays.
- Touch and pen input.
- The real show desktop call, the real display mode change and the real screen recording tool (faked in tests).
- The real press of every hotkey.
- The real Windows lock screen and a real display configuration change (only injected inputs).
- Windows of elevated programs, and packaged apps hosted by the application frame host.
- The tray icon on a real taskbar, and the tray menu opened by hand (the smoke test sent the menu commands to the tray window).
- The window is shown for a moment at its off-screen position during the first frame; it cannot be seen. The tray icon on a real taskbar and the icon in file listings were not looked at; the resource table was read (5 icon sizes) instead.

How to run (same text as the README):

The release candidate is one file, `DisplayWise-0.1.0-rc.5-windows-x64.exe`. It needs nothing next to it and has no installer.

- Start: run the file. No window opens at start. Look for the DisplayWise icon in the notification area of the taskbar (it may be under the hidden icons arrow) and open `Settings` from its menu.
- Settings file: `config.toml` in the `DisplayWise` folder of your roaming application data. It is created at the first start. Delete it to return to the defaults.
- Autostart: open `Settings` from the tray menu and turn on the autostart option. It writes one value under the current user Run key. Turn the option off to remove it.
- Quit: right-click the tray icon and choose `Quit`. The cursor lock is released on exit.
- Check the download: compare the SHA-256 of the file with the one in the `.sha256` file next to it.
- Known limits: see the verified and unverified lists below.

Changes in rc.5 (DW-D18): the drag panel opens under the cursor after 4 pixels of movement, with a display button also on one display, a number badge, a translucent target preview and a maximize on a button drop, about 1.3 times larger. A real drag of the packaged executable with the repository test window placed the window exactly on the left half and maximized it on a button drop, and the panel flipped above the cursor near the bottom.

Changes in rc.4: the drag panel keeps a 16 point (DPI scaled) margin to the top of the work area; the settings window has a note about the Windows snap layouts bar and a button to its settings page (the setting itself is never changed); the README limits explain how to turn the bar off. The button was not pressed in the smoke test (the Windows Settings app was not started).

Changes in rc.3: the Window Switcher is the drag panel of Phase 8 (see the Phase 8 section and DW-D17); the settings no longer have halves and quarters; the pictures, README and landing page show the panel. Its unverified items (display buttons, badges and the move to another display on a real second display, mixed scales, touch) are listed in Phase 8.

Changes since rc.1 (technical notes):

- Settings window at start: eframe shows the root window itself after the first painted frame (`post_rendering` calls `set_visible(true)`), which overrides `with_visible(false)`. The first frame now sends the hide command (`displaywise::visibility::WindowVisibility`, covered by unit tests) and the window is created far off screen (-32000) so that the single frame before the hide cannot be seen. The first show from the tray centres it on the screen; later shows keep its position. Closing the window hides it.
- Icon and version information: `crates/displaywise/build.rs` uses the build dependency `winresource` (one new crate, MIT) with the resource compiler of the installed SDK. The icon `assets/displaywise.ico` is built from the mark at seven sizes by `assets/source/make_icon.py` (Pillow).

Publish later (steps only, none executed):

1. Decide the date and confirm the version `0.1.0-rc.5` (or move to `0.1.0`).
2. Create a remote repository and push the branch.
3. Tag the release commit, for example `v0.1.0-rc.5`.
4. Create a release for the tag, mark it as a pre-release, attach the executable and the `.sha256` file, and paste the changelog section.
5. Check the downloaded file against the hash.
## Phase 8: Window Switcher rework (drag panel)

- Depends on: Phase 2
- Work: replace the 3x3 grid overlay by the drag panel (introduction, "Window Switcher interaction"; decisions DW-D17 and DW-D18; DW-D18 holds the changes of rc.5): a card of display buttons and a layout row of three boxes (eight regions) under the cursor, a target preview, a number badge on every display. Keep drag detection and placement. Remove the halves and quarters settings (configuration layout version 5). Extend the end-to-end drag test for the panel.
- Acceptance: dragging a window shows the panel under the cursor after 4 pixels of movement; hovering a region or a button shows the preview of the result; dropping on a layout region places the window in that layout on the target display; dropping on a display button maximizes the window on that display; the panel and the previews never exist when no drag is active, never take focus and never block clicks.
- Verify: end-to-end drag test with real mouse input on one display (`docs/spikes/switcher-panel-e2e.md`); two-display behaviour through unit tests of the model, and a two-display run when a two-display machine is available.
- Status: done on one display (rc.6). rc.6 (DW-D19) changes only the sizes; its two end-to-end runs gave 32 passed, 1 failed (maximized drop on the bottom-right quarter, taken over by device helper software that covered the whole cell), 1 skipped. The rc.5 results follow. All acceptance items that can be seen on one display pass in two full end-to-end runs (33 cases passed, 0 failed, 1 skipped per run): the panel appears after 4 to 5 pixels of window movement and not on a click or a resize, sits centred 48 points under the cursor (or 24 points above it near the bottom) and 16 points inside the work area, keeps the dragged window in the foreground, lights the region under the cursor, shows the preview 12 points inside the target (and the whole work area for the display button), places the window on each of the 8 regions within 1 px (normal, thick-frame and maximized windows), maximizes it on a display button drop, leaves it after a drop away from the panel, cancels on Esc, lets clicks through the preview and leaves no window behind. Verified by unit tests only, not seen on a real second display: several display buttons, the move and maximize on another display, badges and previews on another display, a display left of or above the primary one, mixed scales (100, 120, 150 and 180 percent are covered as single-display cases), a window partly off screen, duplicate mode as one display. Not verified at all: touch and pen, the display numbers against the identify overlay, a drag across displays of different scale, the interplay with helper software of the device that may act on the same drop.
- Source: DW-D14 (the interaction), DW-D15 (sketch before code), DW-D16 (layout boxes first), DW-D17 (details), DW-D18 (cursor placement, preview, one-display button, maximize, threshold) and DW-D19 (tighter spacing and sizes, rc.6).
- Technical notes:
  - Model (`displaywise-platform::switcher_panel`, pure): panel geometry from the cursor and the display list (centred under the cursor, flip above, 16 point margins, cursor display for size and clamp, window display for the first target), 4 pixel movement threshold, hit test of eight regions and the display buttons, target display, preview rectangles, move to display and maximize, badge rectangle, display number from the device name. Sizes are logical points scaled by the DPI of the display that holds the cursor (DW-D19: box 90 by 54, button 106 by 54, gaps 6, card inset 6 points plus the 1 point border, 4 points between the cards; the stem of rc.5 is gone).
  - Drawing (`displaywise-platform::raster`, `panel_render`, `overlay`): a software canvas with anti-aliased rounded shapes and shadows, shown with `UpdateLayeredWindow` in click-through, no-activate, top-most tool windows: one for the panel, one per badge, one preview per display created when first needed. The large preview uses a fast frame fill (only the rounded corners are computed per pixel). Light or dark follows `AppsUseLightTheme`.
  - Controller (`displaywise::switcher::controller`): a drag is pending until the window has moved 4 pixels with the same size (a size change is a resize; a first size change of a maximized window is its restore). The panel, the badges and the preview slots are built once at that moment from the cursor position. The cursor is polled every 16 ms to light the region, the button, the badge and to move or hide the preview; the drop is evaluated from the cursor position at the end of the move loop. A display button drop places the restored rectangle on the target display and then maximizes the window. A move that ends at the rectangle it started from (Esc) places nothing. All windows are destroyed with the drag state on every path (drop, Esc, cancel, settings off, thread end).
  - rc.6 (DW-D19): only the sizes changed; at 114 percent the panel is 339 by 161 pixels with one display (rc.5 was larger with wider margins). Card radius 16, button radius 11, box radius 8, lines 1.5, label font 20. The bottom-flip end-to-end case starts its window 40 px lower because the shorter panel fits below the cursor at the old position.
  - Removed in rc.3: the tile model (`targets`), the tile grid overlay window and the hit-test grid helper. Removed in rc.5: the placement at the window top edge.
  - Coexistence (rc.4): the Windows snap layouts bar can show at the top centre during any drag while that Windows option is on; DisplayWise does not touch the option. The settings window has a note and a button that opens `ms-settings:multitasking`.
  - Limits: the system move loop owns the mouse, so the panel is never clicked, only hovered by the polled cursor; touch dragging of a title bar is not covered; the panel stays where it appeared.

## v0.2.0: UI and UX overhaul

Goal of the release: every window feels like a modern Windows 11 desktop app. The quick panel becomes tiles with icons and states, the settings window gets a left navigation with short pages, and the missing screens (first run, group editor, hotkey capture, toasts, about) are added. Behaviour of the features stays as in v0.1.0. Sources: `docs/design/design-system.md` (tokens and components), `docs/design/screen-inventory.md` (screens with build, later or skip), DW-D20 (toolkit, proposed).

Rules for every v0.2.0 phase:

- No phase writes the registry, the clipboard or a Windows setting. Autostart stays a user action in the settings window; tests never toggle it. Reading system values (app mode, accent colour, high contrast, animation effects, display configuration) is allowed.
- Disk: one shared `target`, narrow `cargo check -p` and `cargo test -p` commands, free space checked before a full build (stop under 10 GB). On 2026-12-31 the drive had 88.9 GB free and `target` was empty after a clean, so the first full build of a phase is a cold build (estimated 3 to 5 GB of `target`, measured when it runs).
- Evidence is committed only when it holds no personal data: screenshots show own windows on a plain background, never a real desktop, and are taken at 100 and 115 percent in light and dark.
- Runs that open real windows on screen need a real-screen session on the machine; phases list them as real-machine effects.

## Phase 9: v0.2.0 design system and tokens

- Depends on: Phase 8
- Goal: one source of visual truth that code and sketches share.
- Steps: (1) review `docs/design/design-system.md` (type, spacing, radii, elevation, colour tokens light, dark and high contrast, states, icon list and licence rule, motion, components); (2) generate `tokens.css` from its tables for the sketches (a small script or by hand, checked by a test that compares names); (3) a contrast check of every text and state pair against its surface (4.5:1 text, 3:1 non-text), as a unit test over the token tables once they exist in code (Phase 11) and as a script over `tokens.css` now; (4) draw the icon set as SVG under `docs/design/icons/` on a 24 grid; (5) settle the open token questions (accent source default, drag panel accent).
- Evidence: the reviewed design system file, `tokens.css`, the icon SVG files with a contact sheet page, the contrast check output.
- Real-machine effects: none (documents, a stylesheet and SVG files; the contact sheet is rendered headless in a temporary folder).
- Disk: under 5 MB; no Cargo build.
- Exit criteria: every token used by the Phase 10 sketches exists in the tables; every icon listed has light and dark renders on the contact sheet; contrast check passes; the accent questions are answered.
- Status note (2026-12-31): done. `docs/design/design-system.md` reviewed (status reviewed, settled choices of DW-D21, tokens added for every size the components name); `docs/design/tokens.json` is the source and `docs/design/tokens.css` is generated from it with light, dark and contrast themes, a system accent sample and reduced motion; `tools/build_tokens.py --check` passes (no stale output, the token names of the file and the tables match both ways). Contrast: `tools/check_contrast.py` passes 348 of 348 pairs (58 pairs in six theme and accent combinations: light and dark with the brand and the system sample accent, and two Windows contrast theme samples); lowest text ratio 4.53:1 (white on the pressed system sample accent), lowest non-text ratio 3.44:1 (light `color.stroke.control-strong` on the hover fill); five tokens exempt as decorative or disabled. Icons: 42 files (34 icons and 8 filled variants) under `docs/design/icons/`, own drawings, AGPL-3.0; `tools/build_icon_sheet.py --check` passes; the contact sheet `docs/design/icons/index.html` was rendered headless at 1300 by 2600 pixels in a temporary folder and looked at in both themes, then deleted. Value changes found by the check are listed in DW-D21. DW-D20 stays proposed; nothing in this phase depends on it.

## Phase 10: v0.2.0 sketches

- Depends on: Phase 9
- Goal: pick one direction per screen before any code (DW-D15).
- Steps: (1) one HTML sketch file per screen with 2 or 3 distinct directions: quick panel, settings shell and each settings page (General, Window switcher, Cursor, Hotkeys, Quick panel, App groups, About), first run, group editor, hotkey capture, toasts and info bars, empty and error states, tray menu, drag panel token check; (2) each direction in light and dark, at 100 and 115 percent, using only `tokens.css`; (3) one index page that shows every screen with its directions side by side and a recommendation per screen; (4) PNG renders per frame for review; (5) the pick per screen is recorded as a decision in the hallucination document.
- Evidence: the sketch pages and renders (kept private, outside the published tree), the pick recorded per screen.
- Real-machine effects: none (headless browser renders in a temporary folder).
- Disk: about 50 to 100 MB of renders; no Cargo build.
- Exit criteria: every build screen of the inventory has a picked direction; no code of Phases 11 to 14 starts before the pick of its screens.
- Status note: done. One direction per screen is picked and recorded as DW-D22.

## Phase 11: v0.2.0 shell and shared components

- Depends on: Phase 10, DW-D20 decided
- Goal: the token module, the theme and the shared components every screen is built from, on the chosen toolkit.
- Steps (written for option A of DW-D20): (1) spike on the settings window: glow renderer instead of wgpu, transparent window, main window backdrop on the window handle and read back, dark title bar, round corners, `Segoe UI Variable` from the system fonts folder with fallback, release size before and after, screenshots at 100 and 115 percent light and dark; record the result and the fallback taken; (2) `displaywise-platform::tokens`: the token tables as Rust constants and a `Theme` built from the app mode, the accent source (read only) and high contrast, with a change notification; contrast unit test; (3) egui theme: `Visuals` and `Style` from the tokens, fonts, icon loading from `assets/icons/` (SVG renderer); (4) components: nav item, card, settings row, toggle, segmented control, list row, empty state, info bar, button primary, secondary and subtle, tooltip, dialog, combo box, text box, slider, progress ring, hotkey capture, display picker, each with keyboard handling and AccessKit names, and a gallery example window that shows all of them; (5) native side: the drag panel colour table replaced by the token theme (look unchanged with the brand accent, checked by its existing render tests), a shared icon rasterizer for the native panels, a native toast window (layered, no-activate, top-most, bottom right of the work area); (6) reduced motion and high contrast switches read from the system.
- Evidence: spike notes with measured sizes and DWM read-back values; unit tests for tokens, contrast, theme switching and component state logic; gallery screenshots at 100 and 115 percent light and dark; the drag panel render tests still pass unchanged.
- Real-machine effects: the spike and the gallery open own windows on screen (needs a real-screen session); the toast window is shown with own text only; nothing else.
- Disk: cold build 3 to 5 GB in `target` (estimate), plus about 0.5 GB per release size measurement; `egui_extras` with SVG support and an SVG renderer added.
- Exit criteria: the spike result is recorded and the backdrop decision (on or opaque fallback) is made; all components exist with tests; the gallery matches the picked sketches in both themes at both scales; `cargo fmt`, `clippy -D warnings` and `cargo test --workspace` pass.
- Status note 11a (headless, no window shown):
  - Tokens: `docs/design/tools/build_tokens_rs.py` writes `displaywise-platform::tokens` from `tokens.json` (`--check` passes); `displaywise-platform::contrast` runs the 58 pairs in six themes (348 checks) as a unit test; `displaywise-platform::theme` resolves app mode, accent source, high contrast and reduced motion through a `SystemValues` trait, and `windows_theme` reads them without writing (`AppsUseLightTheme`, the `AccentPalette` value, `SPI_GETHIGHCONTRAST` with the system colours, `SPI_GETCLIENTAREAANIMATION`). The system sample shades give exactly the sample token values; an accent that fails a pair moves one shade outwards, then falls back to the brand teal. No change notification yet.
  - Drag panel: its colour table is built from the tokens; a test compares it with the approved table and the existing render tests pass unchanged.
  - Icons: the 42 SVG files are built into the program and rasterised with resvg (no text, font or raster image support). Measured on the release gallery example: 16231424 bytes with resvg, 15126528 bytes with the rasteriser stubbed out, so resvg adds 1104896 bytes (about 1.05 MiB, 7 percent). Kept for now; an own rasteriser of the icon paths is a later option worth about 1 MB.
  - egui side (`displaywise::ui`): style from the tokens, `Segoe UI Variable` read from the system fonts folder with `wght` and `opsz` set per family (fallback `Segoe UI` static files, then the built-in font), icon textures tinted per state, and the components nav item and list, card, settings row, divider, tile, toggle, segmented control, list row, empty state, info bar, toast with a queue model, primary, secondary, subtle and icon buttons, keycap, hotkey capture (conflict names the feature), text box with error line, tooltip, progress ring and dialog. Each has its state colours as a pure function, keyboard handling and an AccessKit role and name. The v0.1.0 settings window does not use them yet.
  - Gallery: `examples/gallery.rs` opens a window and was compiled only. `examples/gallery_png.rs` and a unit test render the gallery with a software renderer of egui's triangles (no window, no GPU); the pictures at 100 and 115 percent in light and dark were looked at in a temporary folder and deleted. Unit tests check the accessibility tree (roles, names, toggled and selected states, descriptions, the modal dialog), Tab then Space on a toggle, arrow keys on the segmented control and key capture after a click.
  - Spike measurements on 2026-12-31 (release, shared `target`, sccache on; cold means an empty `target/release`):

| | wgpu (eframe default) | glow only |
|---|---|---|
| `displaywise.exe` | 16377856 bytes before 11a, 16378880 after (the new module is not linked into the app yet) | 9611776 bytes |
| Gallery example | 16231424 bytes | 9464832 bytes |
| Crates in `cargo tree` (normal and build) | 214 before 11a, 230 after | 201 |
| Cold build | 108 s, 214 units, sccache 47 percent hits | 67 s, 201 units, sccache 78 percent hits |
| Warm rebuild after touching `main.rs` | 5.2 s before 11a, 5.6 s after | 4.6 s |

  - The glow build used `default-features = false` with `glow`, `accesskit`, `clipboard`, `default_fonts`, `links` and `system_fonts`; the change was measured and reverted, not committed. The two cold builds had different sccache hit rates, so their times are not a fair comparison; the size and crate numbers are.
  - Transparent window, read from the code and the docs, not run: egui-wgpu asks for a premultiplied or postmultiplied alpha mode when the window is transparent and falls back to an opaque mode with a warning when the surface offers none, which is the case reported for Windows swapchains on a window handle; its DirectComposition path is a hidden feature. The glow renderer gives per-pixel alpha with a transparent window and a transparent clear colour (DW-D20 sources). Only glow is a candidate for the backdrop test.
  - Needs a real-screen session: the backdrop on the window handle and its read-back with `DwmGetWindowAttribute`, the dark title bar, round corners, text sharpness at 115 percent against system text, gallery screenshots in a real window at 100 and 115 percent light and dark, and whether glow starts on the machine's driver.

## Phase 12: v0.2.0 quick panel

- Depends on: Phase 11
- Goal: the quick panel of the picked sketch: tiles with icons and states, display mode segmented control, group list with empty state, both themes.
- Steps: (1) pure layout from tokens in `panel_layout` (header, tile grid, segmented control, group list, status line), hit test, focus order, tested at 100, 125, 150, 175 and 200 percent; (2) drawing moves from GDI to the software canvas and a layered window with per-pixel alpha, rounded corners and the `elevation.3` shadow, as the drag panel; (3) states: on, off, pressed, hover, disabled, busy, unavailable (no microphone), keyboard focus ring; (4) current display mode read with a read-only display configuration query and shown as the selected segment; (5) keyboard: Tab and arrow keys, Enter and Space, Esc; (6) accessibility: an AccessKit tree on the panel window (tile names, toggle states, radio group for the display modes, list of groups); (7) open and close motion with reduced motion respected; (8) the settings button opens the settings window at the quick panel page, the empty group state opens it at App groups.
- Evidence: layout and model unit tests; the existing end-to-end panel test adapted to the new layout (same safety rules: own windows, faked shell, display mode and recorder calls); screenshots at 100 and 115 percent light and dark; an accessibility tree dump of the panel.
- Real-machine effects: the end-to-end test opens the panel and presses its buttons with the mouse on the panel only; microphone mute and unmute of the default device, restored after the test as in v0.1.0; one screenshot file in a temporary folder, deleted at once; the show desktop, display mode and recorder calls stay faked. No display mode change. Needs a real-screen session.
- Disk: incremental builds, under 1 GB more in `target`.
- Exit criteria: every action works from the new panel with mouse and keyboard; the panel follows the app mode and the accent; a screen reader tree lists every control with a name; screenshots match the picked sketch.
- Status note 12a (headless, no window shown): headless done, real-window e2e waiting for a real-screen session.
  - Layout (`panel_layout`): header, tiles three then two per row, the display mode segmented control, the group rows or the empty state card, the status line; every size from the tokens, rounded per size. Measured at 100 percent, in points: body 360 by 444 (sketch 360 by 444), header 40, tiles 106 or 107 by 72 and 164 by 72, segmented control 336 by 64 with segments 81 by 58, group rows 344 by 40, settings button 40 by 40, empty card 336 by 204, status line 360 by 40. At 115 percent every size is within 0.5 point of these. Unit tests at 100, 125, 150, 175 and 200 percent check sizes, even padding, no overlaps and hit tests; targets are at least `size.control-panel` (the `Edit` link 32 high).
  - Drawing (`panel_draw`): the software canvas with per-pixel alpha and the `elevation.3` shadow, as the drag panel; states rest, hover, pressed, focus ring (inner and outer ring), on, off, disabled, busy (progress ring) and unavailable; captions `On`, `Muted`, `No microphone`, `Off`, `Display 1`, `Turned off`; error line on `color.status.error-soft`. Text is cut with an ellipsis; a test measures every fixed text in the system font at six scales. Text uses `Segoe UI Variable Text` and its `Semibold` face (a weight the face lacks would be emboldened by GDI). Pixel tests cover the key cells in both themes.
  - Display mode: `Platform::projection_mode` reads `QueryDisplayConfig` (`QDC_DATABASE_CURRENT`, read only); the panel reads it on open and every 500 ms while open; no segment is selected when it fails. The fake platform answers it in tests.
  - Keyboard (`panel_focus`): Tab and Shift+Tab over the controls in reading order with the segmented control as one stop, arrow keys between the segments (they move the focus; Enter or Space applies a mode, because a mode change reconfigures the displays), Enter and Space press, Esc closes; the ring shows only after a key.
  - Accessibility (`panel_a11y`): an AccessKit tree (window, settings button, tile group with toggle buttons, radio group, link, list with `Launch <name>` buttons or the empty state group, status line polite or assertive), served by the AccessKit Windows adapter on `WM_GETOBJECT`; unit tests on the tree and a dump per state. No screen reader was run.
  - Motion (`panel_motion`): hover and press fades in `motion.fast`, open fade and slide in `motion.enter`; none with reduced motion. No close motion.
  - Window (`panel_host`): a layered window with `UpdateLayeredWindow`; a press on the shadow closes the panel like a click outside. Code only, not run. The settings button opens the settings window at the quick panel section, the `Edit` link and the empty state button at App groups (scrolled to in the v0.1.0 window until Phase 13).
  - Evidence: in the private evidence folder: seven states (rest, active, launching, empty, hover, pressed, disabled) in light and dark at 100 and 115 percent, a side-by-side with the sketch render per sketch state, and the sizes with the tree dump. Written by the ignored test `panel::snapshot` without a window.
  - Differs from the sketch on purpose: group rows have no `3 apps` caption (the panel gets names only); while a group starts, the other rows are disabled (v0.1.0 behaviour); the empty state button is 144 by 40 (`size.control-panel`, the sketch draws 136 by 32).
  - Needs a real-screen session: the panel e2e test (`panel::e2e`, adapted to the shadow margin, not run) and one look at the real panel: does the main use work end to end with mouse, touch and keyboard, and does it look and feel like a finished Windows 11 panel.

## Phase 13: v0.2.0 settings with left navigation

- Depends on: Phase 11
- Goal: the settings window of the picked sketch: left navigation and pages General, Window switcher, Cursor, Hotkeys, Quick panel, App groups and About.
- Steps: (1) shell: navigation pane, page area, page change motion, window size 880 by 640 with a minimum of 640 by 480, narrow layout below 640 points; (2) General: start with Windows, theme, accent source, configuration folder shown without the user name with `Open folder`, reset to defaults with a confirm dialog; (3) Window switcher: switch, small panel picture, snap bar note as an info bar with its settings button; (4) Cursor: lock switch, lock now, state, shake switch and sensitivity; (5) Hotkeys: every hotkey on one page with the hotkey capture control and per-row errors, the leftover overlay hotkey handled as decided; (6) Quick panel: switch, display picker, screenshot folder, open now; (7) App groups: group cards with launch, edit, delete and last results, `New group`; (8) About: version, licence, source link, releases link opened in the browser on a click; (9) configuration layout: new keys (`appearance.theme`, `appearance.accent`, first run seen) with a version bump and a test that loads version 5 files.
- Evidence: unit tests for every page's state logic and the configuration migration; screenshots of every page at 100 and 115 percent light and dark; an AccessKit tree dump of each page; a keyboard-only walk through every page recorded as a test of the focus order.
- Real-machine effects: own settings window on screen (real-screen session); the configuration file is written only in a temporary folder during tests; the autostart switch is not toggled; `Open folder` and the browser links are not pressed in tests.
- Disk: incremental builds, under 1 GB more in `target`.
- Exit criteria: every v0.1.0 setting is reachable on its page; no page shows the user name or a full local path; errors use the error tokens; screenshots match the picked sketches; gates pass.
- Status note 13a (headless, no window shown): headless done, real-window check waiting for a real-screen session.
  - Shell (`displaywise::settings`): a 240 point navigation (mark and name, icon and label items, About at the bottom, a warning icon on Hotkeys while a hotkey does not work), the page title and the page in a layer with a rounded top left corner, page motion (`motion.page`, none with reduced motion), icons only below `size.narrow-breakpoint`. The client area is 880 by 608 points so the framed window is about 880 by 640, minimum 640 by 448. The window reads a snapshot (`Env`) and returns effects the app runs, so nothing on the machine is touched by a page.
  - Pages: General (start with Windows, theme, accent source, configuration folder as `%APPDATA%\DisplayWise` with `Open folder`, reset with a confirm dialog that keeps the app groups), Window switcher (hero card with the drag panel picture, switch, snap bar info bar with its button), Cursor (lock switch, lock or release with the state pill, hotkey keycaps with `Change in Hotkeys`, shake switch and sensitivity), Hotkeys (both hotkeys with the capture control, Ctrl, Alt and Shift only, a conflict names the feature, a combination Windows refused shows on its row, Backspace clears, restore defaults), Quick panel (switch, display boxes with a dashed box for a saved display that is not connected, screenshot folder with `Change...` and `Open`, hotkey, `Open the panel now`), App groups (cards with launch, edit and delete and the last results inside, empty state, wait time), About (version, licence, source and releases links, the no network call statement). `Learn more` disclosures carry the longer help. Every v0.1.0 setting is on a page.
  - Dialogs and layers: group editor (name with validation, window picker with check boxes, entries with a display picker and remove), confirm delete, confirm reset, screenshot folder; toasts in the bottom right of the window; an error info bar with `Try again` when saving fails.
  - Welcome: shown once when the configuration has not seen it (`first_run_seen`, false only on a new install); `Done`, `Open settings` or closing the window stores the flag.
  - Configuration version 6: `[appearance]` with `theme` (system, light, dark) and `accent` (system, brand) and `first_run_seen`; a v0.1.0 file loads with every value kept and the first run marked seen. `hotkeys.overlay_toggle` is still read and written but never shown or checked for conflicts; an empty hotkey means no hotkey.
  - Theme: the settings window uses the Phase 11a style and components; the theme is resolved from the appearance settings and the system values (read only) at start, on a change and every 2 seconds. Backend unchanged (wgpu).
  - Evidence: in the private evidence folder, 20 states (every page, the conflict and refused hotkeys, capture mode, the missing display, empty, running and finished groups, the editor, three dialogs, toasts with the save error, the welcome) in light and dark at 100 and 115 percent, and a side-by-side with the sketch render for the 16 states that have one. Written by the ignored test `settings::snapshot` without a window. Read off the side-by-side pictures at 100 percent: navigation items, card edges and the page title within 2 points of the sketch; rows 64 points as sketched.
  - Differs from the sketch on purpose: the result list says `Placed` instead of `Placed on display 1` (the run state has no display); `Change...` with a typed folder instead of `Choose...` with a folder picker; the hotkey capture mode shows `Press a combination` instead of the held modifiers; the group editor dialog fits the 608 point window, so its window list scrolls after four rows and the dialog has no footer band; the reset dialog keeps the app groups.
  - Needs a real-screen session: does the settings window work end to end for its main use (change a setting, capture a hotkey, make, launch, edit and delete a group, open the folders and links) with mouse and keyboard, and does it look and feel like a finished Windows 11 app (title bar, corners, text sharpness at 115 percent, the welcome on a new install, theme and accent following Windows).

## Phase 14: v0.2.0 other screens

- Depends on: Phase 13 (Phase 12 for the toasts started from the panel)
- Goal: first run, app group editor, hotkey capture flows, toasts and the remaining states of the inventory.
- Steps: (1) first run window on the first start without a configuration file: features, hotkeys, start with Windows switch, `Open settings`; never shown again once closed; (2) group editor dialog: name, window picker with icons and titles, entries with display picker, remove, wait time, validation; replaces the inline capture list; confirm delete dialog; (3) hotkey capture: capture mode, conflict and refusal messages, cancel and clear; (4) toasts for group launches from the tray or the panel (`2 of 3 placed`, `Show details`), cursor lock and release, screenshot saved, errors; (5) identify displays: shows the number badges for 3 seconds from the display pickers; (6) tray menu: icons, separators, lock label by state, `About`, disabled `No app groups yet`; (7) empty and error states of the inventory.
- Evidence: unit tests of the editor, capture and toast models; screenshots of each screen and state at 100 and 115 percent light and dark; end-to-end group test extended to the editor with the repository test program only.
- Real-machine effects: own windows on screen; the group test starts only the repository test program; toasts and badges are own windows; no input to other programs; real-screen session needed.
- Disk: incremental builds, under 1 GB more in `target`.
- Exit criteria: every build screen of the inventory exists and matches its picked sketch; first run shows once; gates pass.
- Status note 14a (headless, no window shown): headless done, real-window check waiting for a real-screen session. Steps (1) to (3) were built with Phase 13a.
  - Toasts (`displaywise-platform::toast`, `toast_draw`, `toast_host`): one layered, top-most, tool window that never activates (`WS_EX_NOACTIVATE`, `MA_NOACTIVATE`), on its own thread, with per-pixel alpha and the `elevation.3` shadow; cards 360 points wide in the bottom right of the work area of the display under the cursor, `space.md` from the edges, `space.sm` apart, newest at the bottom, at most 3 (the oldest leaves first), above the quick panel while it is open. Each card: mark, icon in the colour of its tone, title, one line cut with an ellipsis, an optional action button, a close button. Timer 4 s from the design system (no token holds it), errors stay, hovering any toast pauses every timer; in with `motion.enter` and the 8 point slide, out with a `motion.exit` fade, none with reduced motion. The theme follows Windows, as the quick panel does. Code only, not run.
  - Toast sources (`displaywise::notify`): a group launched from the tray or the panel (`Code: 2 of 3 placed`, the first problem on the line, `Show details` opens App groups), cursor locked (`Cursor locked to display 1`, the release hotkey) and released, a lock error, screenshot saved with `Open folder`, a tray launch that could not start. Launches from the settings window keep the in-window toast. The first look at each state is silent. They go through `Platform::show_toast`, so the test fakes record them.
  - Identify displays (`displaywise-platform::identify`): the drag panel badges on every display for 3 seconds, numbered as the drag panel badges number them (`displaywise_platform::display_numbers`, which the settings pickers and the group editor also use); `Identify displays` on the Quick panel page and in the group editor when more than one display is connected.
  - Tray menu (`displaywise::tray_menu`): Quick panel with its hotkey, `Lock cursor to this display` or `Release cursor` with its hotkey, `Launch group` with the groups and `New group...` (or a disabled `No app groups yet`), Settings, About, Quit, with separators. Native menu items with the drawn icons as item bitmaps (32-bit premultiplied, the small icon size of the primary display DPI, tinted with the system menu text colour, grey when disabled); chosen over owner-drawn items because the system keeps drawing the menu, its keys and its accessibility. The menu is rebuilt when its state or the DPI changes. No headless render of the system menu exists; the evidence draws the menu model with Windows 11 menu metrics.
  - Empty and error states added: no capturable windows in the group editor (empty state with `Refresh`), a group entry whose saved display is not connected (warning line), error toasts. Already covered: no groups (settings page, quick panel), no microphone (quick panel tile), a saved dock display that is not connected (Quick panel page), settings not saved (info bar with `Try again`).
  - Evidence: in the private evidence folder: the toast stack, an error toast with the close button hovered, the identify badges, the tray menu with and without groups, the empty editor, an entry on a missing display and the Quick panel page, in light and dark at 100 and 115 percent, side-by-sides with sketches 13a and 15a, and the measured card sizes. Written by the ignored tests `screens_snapshot` and `settings::snapshot::p14_settings_pictures`.
  - Differs from the sketch on purpose: toasts are `space.sm` (8 points) apart instead of about 10; a fully successful launch toast has no `Show details`; the sub menu opens beside its entry where the system puts it; Esc reaches a toast only if the system gives it the keyboard, which a window that never activates does not get, so the close button is the way to close an error toast.
  - Needs a real-screen session: does a tray or panel launch, a lock, a release and a screenshot show the toast where expected without taking the focus, do hover, `Show details`, `Open folder` and close work, do the badges show on every display for 3 seconds, and does the tray menu look like a finished Windows 11 menu with crisp icons at 100 to 200 percent in light and dark mode.
- Status note 14b (headless, no window shown): one display numbering and polish.
  - Display numbers: one function, `displaywise_platform::display_numbers`, gives the number of every display, and the drag panel badges and buttons, the identify badges, the display boxes of the Quick panel page, the display picker of the group editor and the lock texts all take it. The number is the one in the device name, as the drag panel badge already showed; a name without a number, or one that repeats a number, takes the lowest free number in list order. Before this the settings, the group editor and the identify badges numbered displays by list position, so a display could carry two numbers. Unit tests on fake layouts cover a display left of and above the primary one, a list order that differs from the numbers, a gap in the device numbers and names without a number.
  - Toast announcement (`displaywise-platform::toast_a11y`): the toast window serves an AccessKit tree through the Windows adapter: the window, a status node per toast whose name is the title and the line as one sentence (polite, errors assertive, atomic), the action button and `Close`, both pressable from assistive technology. A new toast node with a name and a live setting raises the live region event. A toast that fades out leaves the tree. Unit tests on the tree; no screen reader was run.
  - Tray menu icon tint: the icons were already tinted with `COLOR_MENUTEXT` (grey `COLOR_GRAYTEXT` when disabled), read when the menu is built; the tint now goes through `windows_menu::MenuColours` and a unit test injects light and dark menu colours. No change in behaviour.

## Phase 15: v0.2.0 polish, accessibility, scale tests and release

- Depends on: Phase 12, Phase 13, Phase 14
- Goal: a consistent, accessible, scale-correct v0.2.0 and its release.
- Steps: (1) visual pass over every screen against the sketches, spacing and token use; (2) accessibility: keyboard-only use of every screen, AccessKit names and roles checked from tree dumps, contrast test, high contrast mode, reduced motion; (3) scale: model tests at 100, 125, 150, 175 and 200 percent and screenshots at 100 and 115 percent light and dark of every screen as evidence; (4) README, landing page and pictures updated to the new look from their HTML sources; CHANGELOG; (5) release build as in v0.1.0 (static C runtime, path prefixes remapped, byte scan for personal data, icon and version check), size compared with v0.1.0; (6) smoke test of the packaged executable from an empty temporary folder; (7) publish only on an explicit go.
- Evidence: the screenshot set, the accessibility and contrast results, the release size and SHA-256, the smoke test log, the leak audit result.
- Real-machine effects: real-app tests of the packaged executable (tray, settings, quick panel, toasts) need a real-screen session; high contrast and reduced motion are switched only by a person by hand, or tested through injected values, never set by a test; nothing writes the registry, the clipboard or a Windows setting.
- Disk: one release build (about 0.5 to 1 GB in `target`), the executable in `dist/`.
- Exit criteria: all gates pass; every screen has its four screenshots; accessibility and contrast checks pass; the smoke test passes; the release waits for a go.
- Fixes after the first real-screen run (headless, one commit each with a test):
  - Hotkey capture: the box and the focus ring asked egui's `Response::has_focus`, which is also false while Windows reports another window active, so capture ended one frame after the click and no ring showed; they now use egui's own focus, capture ends only when another control takes the focus, a click lands elsewhere or the window loses focus, and the app unregisters its own global hotkeys while a box captures.
  - Panel themes: the quick panel and the drag panel follow `appearance.theme` (`System` reads the Windows app mode); an open quick panel opens again when the appearance changes, the drag panel takes it at the next drag.
  - Auto-hide taskbar: the panel docks clear of an auto-hide bar (`SHAppBarMessage`, read only); the bottom of 1131 on a 1080 display was the transparent shadow margin of the window, the body was on screen.
  - Window icon: the settings and welcome window use the brand mark (eframe sets the small and large icons); the executable icon already holds 16 to 256 pixels.
  - Finish items: one Learn more on the Window switcher page; the chosen combo item is `text.primary` on the soft accent (contrast at least 4.5 in both themes, also with a yellow accent); Theme and Accent boxes share one width; Duplicate, Extend and Second only show disabled with one display; the welcome window fits its content (it was held at the settings minimum height).
  - Group screens: a window whose title holds a path is named by its program, and console windows are not listed, so a group never starts a console program.
  - Not changed: the tray icon is added at start and re-added on `TaskbarCreated` by the tray crate; its visibility on an auto-hide taskbar was not investigated further.
- Status note 15 (release build): the real-window checks ran on a build and the fixes above came from them. A cropped screenshot of the tray icon was not obtained. The edge cases (second display, mixed scale, touch) were not tried and stay known limits of v0.2.0. Version 0.2.0 is built and smoke tested from an empty temporary folder; publishing waits for a go.
- Known limits of v0.2.0: second display not tried; mixed scale not tried; touch not tried; the tray icon on an auto-hide taskbar was not cropped; the tray menu follows the Windows theme, not the app theme; hotkey capture records Ctrl, Alt and Shift combinations only; the theme drop-down list is not exposed to screen readers; Mica is not used, surfaces are opaque.

## Bug list from the rc.2 trial

Set aside on 2026-12-18: no separate bug list is collected now; work focuses on the core feature, the layout boxes of the Window Switcher (Phase 8, DW-D16).

## Backlog (v0.3)

- Swap apps between two displays.
- Synced brightness across displays (DDC/CI via dxva2, WMI for built-in panel).
- Multi-finger touch gestures (DW-D2).
- Per-display wallpaper.

## Risks

| Risk | Mitigation |
|---|---|
| egui overlay cannot be transparent or per-tile hittable | Resolved: native layered window (DW-D8) |
| Drag detection misses some windows (elevated or UWP) | Document limits; optional run-as-admin |
| Mixed DPI breaks placement math | Per-monitor DPI awareness v2 from Phase 1 |

## Next action

v0.1 is done. v0.2.0 is planned as a UI and UX overhaul (Phases 9 to 15). Phase 9 (design system and tokens) is done. Phase 10 is done (DW-D22). The first real-screen run of the Phase 11 to 14 screens and its fixes are recorded under Phase 15; v0.2.0 is built locally and smoke tested; next: publish v0.2.0 on a go, then redraw the README pictures of the settings window and the quick panel. The feature backlog above moves to v0.3 (DW-D21).

Not verified, needs a two-display machine (pure-logic tests cover the arithmetic):

- two displays at once for the Window Switcher, App Groups, the quick panel dock and the cursor lock, including a display left of or above the primary one;
- displays of mixed scale (for example 100 percent next to 150 percent);
- a drop outside every target on a second display.

Not verified, other conditions:

- touch and pen input on the quick panel (no touch device was present);
- the real show desktop call, the real projection mode change and the real screen recording app from the quick panel;
- real global hotkey presses (quick panel, cursor lock);
- tray clicks and the tray tooltip on a real taskbar;
- the real session lock screen and a real change of the display configuration.

Decision: release candidate 6 (tighter panel spacing, DW-D19) was published as a pre-release on 2026-12-18 [user]. Public history stays as it is [user]. v0.1.0 was published on 2026-12-30 [user].