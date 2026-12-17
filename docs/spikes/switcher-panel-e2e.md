# Window switcher panel end-to-end drag test

Question: with real mouse input, does dragging a normal window show the panel at its top edge, does a drop on a layout region place the window in that layout, does the panel stay out of the way when idle, and does it vanish on every path?

## Method

The tests are in `crates/displaywise/src/switcher/e2e.rs`. They are `#[ignore]` by default and never run in CI. Run them on Windows with:

```text
cargo test -p displaywise e2e -- --ignored --test-threads=1 --nocapture
```

Each case creates its own visible, titled, resizable top-level window, activates it with one click, presses on its title bar (or an edge for resizes) and moves the cursor with `SendInput`. The real switcher runs against it: the switcher thread, the WinEvent drag hook, the controller, the layered panel window and the badge windows. A case passes when all of these hold:

- the panel window appears after the window started to move and not on a click or a resize;
- the foreground window stays the dragged window (no focus taken);
- the panel is anchored at the top edge of the window (within a few pixels of the frame the panel was built on), centred on it, and inside the work area; the layout row of each case is found from the panel window rectangle the system reports and the logical sizes of the layout, not from the product code;
- with the cursor over the middle of a region cell, that cell shows the accent colour on the composed screen (read with `GetPixel`) and a cell of another box does not;
- after the release the visible frame (`DWMWA_EXTENDED_FRAME_BOUNDS`) equals the expected part of the work area within 1 px (plain arithmetic on the work area, independent of the product code) and the window is no longer maximized;
- after the drop no switcher window exists and a click on the test window reaches it.

Further cases: a drop away from the panel leaves the window where it was dropped; one Escape (posted to the window that is in its move loop) ends the move, puts the window back at its start rectangle and places nothing even with the cursor over a region; resizes from each edge and a corner show no panel; a click on the title bar without movement shows no panel; a maximized window dragged to a region is restored and placed. A separate case draws a badge (idle and lit) and the panel with a hot region on the real desktop without a drag and reads the colours back.

Safety rules of the harness are those of `switcher-e2e.md`: before every injected input it checks that the window under the destination belongs to the test process, that the foreground window belongs to it once the test window was activated and that the cursor is where the harness left it. A violation releases a held button and ends the process. Each case ends after 30 s at most. The only key sent is the Escape posted to the harness window. No other window is moved, resized or focused. The tolerance rule for third-party always-on-top helper windows of `switcher-e2e.md` applies; none was seen under the cursor during these runs.

## Environment

- Windows 11, build 10.0.22631.
- One display: rect 0,0 1920x1080, work area 0,0 1920x1080 (the taskbar hides itself), scale 114 percent (effective DPI 110), primary.

## Results

Two full runs on 2026-12-17 of every test: 30 cases passed, none failed, one skipped in each run.

| Case | Result |
|---|---|
| Normal window dragged to each of the 8 regions (top-left, top-right, bottom-left, bottom-right, left, right, top, bottom) | 8 of 8 pass in both runs; panel up, anchored, centred, inside, foreground kept, region cell lit, frame equals the expected part of the work area (for example bottom-right 960,540 960x540) |
| Thick-frame window (caption, thick frame, edge styles), the same 8 regions | 8 of 8 pass |
| Maximized window dragged to the left half and to the bottom-right quarter | 2 of 2 pass (restored, panel built on the restored frame, placed, not maximized) |
| Drop away from the panel | pass; the window stayed where it was dropped |
| Escape during the move, cursor over the left half | pass; the window returned to its start rectangle, nothing placed |
| Resize from the right, left, top and bottom edge and the bottom-right corner | 5 of 5 pass, no switcher window seen |
| Click on the title bar without movement | pass, no switcher window, no movement |
| Badge idle and lit, panel with a hot region, windows removed (drawn on the real desktop, read back from the screen) | 4 of 4 pass |
| Display buttons (needs two displays) | skipped: only one display is connected |
| Idle after every case: no switcher window left, a click reaches the test window | pass in every drop case |

With one display no badge window is created (by design), so the badge is checked by the drawing case, not during a drag.

## Not verified here

Only one display was present. These stay unverified by a real drag; the unit tests of the panel model (`displaywise-platform::switcher_panel`), the drawing code and the controller cover their arithmetic and state:

- a second display: the display buttons, the badge on every display, the lit target badge, and the layout on the other display;
- a display placed left of or above the primary one (negative coordinates) in a real drag;
- mixed scale, for example 100 percent next to 150 percent, and a drag across displays;
- a drop on a display button (the two-display end-to-end case `e2e_display_buttons` is written and was not run);
- the display numbers against the identify overlay of the system;
- touch and pen input.