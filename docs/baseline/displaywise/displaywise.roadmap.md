---
baseline_schema: "3.1.0"
pack: "displaywise"
document: "roadmap"
status: "active"
updated: "2026-12-17"
code_ref: "8cd4658"
---

# DisplayWise - Roadmap

## Status

| Phase | Name | Status |
|---|---|---|
| Phase 1 | Project scaffold | done |
| Phase 2 | Window Switcher overlay | planned |
| Phase 3 | App Groups | planned |
| Phase 4 | Quick Panel | planned |
| Phase 5 | Cursor tools | planned |
| Phase 6 | Brand, README and landing | planned |
| Phase 7 | MVP v0.1 release candidate | planned |

Execution: one orchestrator for this repository runs the phases with Kiro workers; every step ends with a commit-composer commit. Nothing is pushed or published without the owner's go.

## Phase 1: Project scaffold

- Depends on: -
- Work: Cargo workspace (app crate `displaywise`, `platform` module/crate with a Windows implementation behind a trait per DW-D1), eframe app with tray icon and empty settings window, TOML config load/save, autostart toggle, AGPL-3.0 LICENSE file, `.gitignore`, CI workflow running `cargo fmt --check`, `cargo clippy` and `cargo test` on Windows.
- Acceptance: app starts to tray on Windows, settings window opens, config round-trips, CI green.
- Verify: run the built binary on a two-display setup and record what was observed.
- Status note: format, lint, tests and build pass locally and the CI workflow is in place. The two-display run is pending the owner's go; CI has not run because the repository has no remote yet.

## Phase 2: Window Switcher overlay

- Depends on: Phase 1
- Work: overlay approach settled by spike (DW-D8: native layered window, module `displaywise-platform::overlay`); detect window drag start/end via SetWinEventHook; show per-display overlay tiles (full, halves, quarters); move and size the window with SetWindowPos on drop; correct DPI handling per display.
- Acceptance: dragging any normal window shows the overlay on all displays; dropping places it on the chosen target; idle overlay never blocks clicks.
- Verify: manual test on mixed-DPI displays.
- Status note: the overlay spike is done (DW-D8). Remaining: drag detection, tile drawing, drop placement and the mixed-DPI run.

## Phase 3: App Groups

- Depends on: Phase 1
- Work: capture open top-level windows (exe path, args when available, display, rect) into a named group; relaunch a group and place each window when it appears; edit/delete groups in settings; no group limit.
- Acceptance: a saved group of three apps relaunches and lands on the saved displays and positions.

## Phase 4: Quick Panel

- Depends on: Phase 1
- Work: small touch-friendly panel docked on a display chosen in settings; actions: show desktop, mic mute toggle (Core Audio), projection mode, screenshot, screen recording (via OS tools), launch App Groups.
- Acceptance: each action works from the panel with mouse and touch.

## Phase 5: Cursor tools

- Depends on: Phase 1
- Work: lock cursor to the current display (ClipCursor) via hotkey and panel toggle, auto-release on lock/unlock of the session; shake-to-locate highlight.
- Acceptance: cursor cannot leave the locked display; shaking shows the highlight on the cursor's display.

## Phase 6: Brand, README and landing

- Depends on: Phase 2
- Work: brand signature, README with illustrations (light and dark), landing page when it fits, using the frontdoor stack. Original identity only (DW-D6).
- Acceptance: README and assets reviewed by the owner.

## Phase 7: MVP v0.1 release candidate

- Depends on: Phase 2, Phase 3, Phase 4, Phase 5, Phase 6
- Work: release build, installer or portable zip, changelog, leak check that no other vendor or product is named anywhere (DW-D6).
- Acceptance: owner approves; publish only on the owner's go.

## Backlog (v0.2)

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

Start Phase 2 (Window Switcher overlay), after the owner's go on the two-display run of Phase 1.
