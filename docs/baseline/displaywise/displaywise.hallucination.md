---
baseline_schema: "3.1.0"
pack: "displaywise"
document: "hallucination"
status: "active"
updated: "2026-12-17"
code_ref: "uncommitted"
---

# DisplayWise - Decisions and open questions

## Entry index

| ID | About | Status | Related |
|---|---|---|---|
| DW-D1 | Target platform for the first release | closed | - |
| DW-D2 | Touch gestures release slot | closed | - |
| DW-D3 | License | closed | - |
| DW-D4 | Product name | closed | - |
| DW-D5 | UI and system stack | closed | DW-Q1 |
| DW-D6 | Product identity and references to other products | closed | DW-D4 |
| DW-D7 | MVP v0.1 feature scope | closed | DW-D2 |
| DW-Q1 | How to build the drag overlay window | open | DW-D5 |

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

## Open questions

### DW-Q1: How should the drag overlay window be built?

- Context: the overlay must be transparent, always on top, span the target display and let clicks pass through when idle. egui/eframe is weak here (emilk/egui issue 1677, discussion 4446).
- Options: (a) eframe viewport plus Win32 extended styles (WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_EX_TOPMOST, WS_EX_NOACTIVATE) set through the window handle; (b) a native Win32 layered window drawn directly, with egui used only for panel and settings.
- Recommendation: spike (a) first in Phase 2; switch to (b) if click-through or z-order is unreliable. To be settled by the orchestrator with evidence from the spike, confirmed by the owner.
