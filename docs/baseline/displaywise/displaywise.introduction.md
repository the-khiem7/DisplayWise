---
baseline_schema: "3.1.0"
pack: "displaywise"
document: "introduction"
status: "active"
updated: "2026-12-17"
code_ref: "b684fa3"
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

1. The user plugs a laptop into an external display and drags a code editor window. An overlay shows one tile per display with half and quarter targets; dropping on "left half of display 2" places the window there.
2. The user clicks the "Code" app group: the editor, a terminal and a browser open together, each at its saved position and display.
3. During a game or presentation the user locks the cursor to one display; when the cursor is lost, shaking the mouse highlights it.

## Target (MVP v0.1)

| Feature | Behaviour |
|---|---|
| Window Switcher | Overlay while dragging a window: send to another display, snap to half or quarter |
| App Groups | Capture open apps and their positions as a named group; relaunch and place the whole group; no group limit |
| Quick Panel | Small touch-friendly panel docked on any chosen display: show desktop, mic mute toggle, projection mode, screenshot, screen recording |
| Cursor tools | Lock cursor to one display; shake to locate |
| Tray and settings | Tray icon, settings window, start with Windows, TOML config |

Planned after MVP (v0.2): swap apps between two displays, synced brightness across displays (DDC/CI for external, WMI for built-in), multi-finger touch gestures, per-display wallpaper.

## Constraints

- Windows first; platform-specific code sits behind a platform layer so Linux and macOS can be added later (`displaywise.hallucination.md` DW-D1).
- Stack: Rust with eframe/egui for UI, windows-rs for Win32 APIs (DW-D5).
- License: AGPL-3.0 (DW-D3).
- Product identity is original. The project, its docs, README, brand assets and commits never name another vendor's product as a source, model or inspiration, in any form (DW-D6).
- Use only features any Windows PC offers; no vendor-specific hardware or drivers.
- Indie, non-commercial project: no pricing, accounts, telemetry or cloud services.
- Nothing is pushed or published to GitHub without the owner's explicit go.

## Current truth

- Phase 1 (scaffold) is done: tray icon, settings window, TOML config, autostart. Phase 2 (Window Switcher) is implemented: drag detection, per-display overlay with tiles, placement on drop, and settings to turn it off or limit the tiles; an end-to-end drag test with real mouse input passes on one display. The runs on two displays (overlay on every display, display left of or above the primary, mixed scale, drop outside every tile) wait for a two-display machine.
- Branding, README and landing page are not started; they are produced in the execution flow (`displaywise.roadmap.md` Phase 6).
