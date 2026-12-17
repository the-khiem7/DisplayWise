---
baseline_schema: "3.1.0"
pack: "displaywise"
document: "hallucination"
status: "active"
updated: "2026-12-17"
code_ref: "344cdcc"
---

# DisplayWise - Decisions and open questions

## Entry index

| ID | About | Status | Related |
|---|---|---|---|
| DW-D1 | Target platform for the first release | closed | - |
| DW-D2 | Touch gestures release slot | closed | - |
| DW-D3 | License | closed | - |
| DW-D4 | Product name | closed | - |
| DW-D5 | UI and system stack | closed | DW-D8 |
| DW-D6 | Product identity and references to other products | closed | DW-D4 |
| DW-D7 | MVP v0.1 feature scope | closed | DW-D2 |
| DW-D8 | Drag overlay window approach (was DW-Q1) | closed | DW-D5 |
| DW-D9 | App group storage and relaunch rules | closed | DW-D7 |

## Closed decisions

### DW-D1: Ship Windows first, keep a platform layer for Linux and macOS

- Decision: the first releases target Windows only; all OS-specific calls go behind a platform trait/module so other platforms can be added later. Decided by the owner, 2026-12-17.
- Why: the owner uses Windows daily and wants a path to other platforms without a rewrite [user].
- Rejected: Windows only with no platform layer - the user chose to leave room for Linux/macOS [user]. Cross-platform from v0.1 - the user chose Windows first [user].

### DW-D2: Multi-finger touch gestures go to v0.2

- Decision: gestures are out of MVP v0.1 and planned for v0.2. Decided by the owner, 2026-12-17.
- Why: they only apply to touch displays and are not needed for the core multi-display workflow [agent].
- Rejected: gestures in MVP - the user chose v0.2 [user].

### DW-D3: License the project under AGPL-3.0

- Decision: AGPL-3.0. Decided by the owner, 2026-12-17.
- Why: the user chose it [user].
- Rejected: MIT OR Apache-2.0 dual license - the user chose AGPL [user].

### DW-D4: Name the product DisplayWise

- Decision: product, repository and crate name is DisplayWise (`displaywise` crate). Decided by the owner, 2026-12-17.
- Why: the owner wanted a common-word name with the -wise suffix; `displaywise` was free on crates.io and had no matching GitHub repository on 2026-12-17 [user].
- Rejected: Twinpane, Paneo, Screenwright, Monidock, Panehub, Splitdeck, Helmdesk, ScreenSpan, DeskSpan, DualDesk, SpanWise, DeskWise, ScreenWise - the user chose DisplayWise and found the earlier lists too niche [user].

### DW-D5: Build with Rust, eframe/egui and windows-rs

- Decision: Rust; eframe/egui (multi-viewport, one window per display) for panel, settings and overlay UI; windows-rs for Win32 (SetWinEventHook for drag detection, ClipCursor for cursor lock, EnumDisplayMonitors and SetWindowPos for placement, Core Audio for mic mute, dxva2 for DDC/CI brightness); serde + TOML for config; registry Run key for autostart. Rust + egui decided by the owner, 2026-12-17; the API list was approved as part of the business analysis brief on 2026-12-17.
- Why: the owner prefers Rust and egui [user]; the listed Win32 APIs cover every MVP feature without vendor drivers [agent].
- What breaks if ignored: a non-Rust UI stack contradicts the owner's stated preference.

### DW-D6: Keep the product identity original

- Decision: never name another vendor's product as source, model, inspiration or reimplementation target anywhere in the project (code, docs, README, brand, commit messages, issue text). Describe every feature as an answer to the owner's pain points. Decided by the owner, 2026-12-17.
- Why: minimise any legal link to other vendors; the product is built to solve pain points, not to mimic another app [user].
- What breaks if ignored: a single mention ties the public project to another vendor's product and trademark.
- Rejected: an "inspired by" note in the README - the user ruled out any mention in any form [user].

### DW-D7: Fix the MVP v0.1 scope

- Decision: MVP v0.1 = Window Switcher overlay, App Groups (no group limit), Quick Panel, cursor lock and shake-to-locate, tray + settings + autostart. v0.2 = app swap between displays, synced brightness, touch gestures, per-display wallpaper. Vendor-hardware features are out of scope. Decided by the owner by approving the business analysis brief, 2026-12-17.
- Why: covers the daily multi-display pain points with APIs available on any Windows PC [agent].

### DW-D8: Build the drag overlay as a native layered window

- Decision: the overlay is a native Win32 layered window (option b of the former open question DW-Q1), drawn without egui; egui stays for the panel and settings. Settled by a spike on 2026-12-17; reusable code is `displaywise-platform::overlay` and `displaywise-platform::geometry`. The owner confirms by approving this pack.
- Why: on Windows 11 build 10.0.22631 (one 1920x1080 display at 114 percent scale, glow renderer, eframe 0.38.1), an eframe viewport with passthrough stayed click-through and topmost but rendered its empty area opaque black, carried WS_EX_APPWINDOW without WS_EX_NOACTIVATE or WS_EX_TOOLWINDOW, and could not make only tiles hittable. The native window passed every probe: rect equal to the monitor rect, 90/255 alpha tint over the desktop, HTTRANSPARENT when idle, foreground unchanged, no taskbar entry, above normal windows, and a 55 microsecond switch to tile hits [agent]. Evidence: `docs/spikes/overlay-approach.md`.
- Rejected: option (a), eframe viewport with Win32 extended styles - failed transparency and per-tile hit testing on the test machine [agent].
- Not covered: secondary and mixed-DPI displays (single display only) and the wgpu renderer for egui; mixed-DPI stays open in Phase 2; the end-to-end drag test (`docs/spikes/switcher-e2e.md`) confirmed the overlay and placement on one display only.

### DW-D9: Store app groups in the configuration file and relaunch them with fixed rules

- Decision: groups live in `config.toml` (layout version 2). An entry keeps the executable path, the arguments, the show state, the display identity (device name) and the rectangle in physical pixels relative to the work area of that display, with the DPI of the display at capture time. Window titles are not stored. A group starts every entry without a shell and without elevation, finds each window (started process, then a new window of the same executable, then after 3 s an already open window of that executable), and places it with the Phase 2 placement code. A missing display falls back to the primary display; the rectangle is scaled by the DPI ratio and clamped inside the work area; a maximized entry is placed on its display and then maximized. Each entry waits 15 s by default, configurable. Settled while building Phase 3 on 2026-12-17.
- Why: one file keeps groups next to the other settings and survives edits by hand [agent]. A device name is the only display identity `EnumDisplayMonitors` gives without extra queries [agent]. Physical pixels relative to the work area stay valid when the taskbar moves or the display origin changes [agent]. Titles change from moment to moment and can hold private text, so they are not saved [agent].
- Rejected: `ShellExecute` or a shell command line - arguments would be interpreted by a shell [agent]. WMI for command lines - slower and heavier than reading the process environment block, which works for processes of the same user [agent]. Matching by window title - titles change [agent].
- Not covered: two-display runs and relaunching third-party programs (see `docs/spikes/app-groups-e2e.md`).

## Open questions

None.