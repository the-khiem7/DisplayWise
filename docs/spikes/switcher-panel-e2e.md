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
## Release candidate 5: panel under the cursor, target preview

Changes tested (DW-D18): the panel appears after 4 pixels of movement, centred 48 points under the cursor (flipped 24 points above it near the bottom, 16 points inside the work area), with a display card that has one button on one display, a number badge on that display, a translucent preview of the target 12 points inside it, and a maximize on a display button drop; the panel is about 1.3 times larger.

New and changed checks in `e2e.rs`:

- The harness moves the cursor 1 pixel every 45 ms after the press and records the cursor and the window movement when the panel appears. Placement is checked from the panel window rectangle: top 48 points below that cursor point (or bottom 24 points above it), centre on the cursor x (or clamped), 16 points from every work area edge, window movement between 4 and 6.5 pixels.
- Over a region the preview window ("DisplayWise preview") must equal the expected part of the work area inset by 12 points (within 1 px); over the display button it must equal the work area inset by 12 points. After every drop no switcher window, badge or preview is left.
- A drop on the display button must leave the test window maximized with its visible frame equal to the work area.
- A window near the bottom must get the panel above the cursor.
- A preview drawn over a test window must tint the screen, keep the test window under the point and in the foreground, and let a click through to it.
- Before a region drop the cursor is moved, inside the same cell, to a spot with no foreign window under it (the tolerance rule of `switcher-e2e.md`); a device helper window was under the cursor during most drags and, in one run before this rule, maximized the window after its own drop handling.

Environment as above (one display 1920x1080, 114 percent, taskbar hidden).

Results: two full runs on 2026-12-17 of every test, 33 cases passed, 0 failed, 1 skipped (display buttons, needs two displays) in each run.

| Case | Result (both runs) |
|---|---|
| 8 regions, normal window | 8 of 8 pass; panel at cursor + 55 px (48 points), centred within 1 px, window moved 4 to 5 px when it appeared; preview equal to the target inset by 14 px (for example left half 14,14 932x1052); frame equal to the target |
| 8 regions, thick-frame window | 8 of 8 pass |
| Maximized window to left half and bottom-right quarter | 2 of 2 pass |
| Display button drop | pass; preview 14,14 1892x1052; window maximized, frame 0,0 1920x1080 |
| Window near the bottom | pass; panel bottom 28 px (24 points) above the cursor |
| Drop away from the panel; Esc | pass; no preview away from the panel; Esc returns the window |
| 5 resizes, click without movement | 6 of 6 pass, no switcher window |
| Badge idle and lit, panel hot region, preview click-through, windows removed | 5 of 5 pass |

Not verified here: a second display (several buttons, move and maximize on another display, badges and previews there), mixed scale across displays, touch.

## Release candidate 6: tighter panel

Changes tested (DW-D19): two cards with 6 points of padding and a 4 point gap, buttons 106 by 54 points, boxes 90 by 54, gaps 6. Placement, previews, threshold and drop results are unchanged.

Changes in `e2e.rs`:

- The placement check also compares the panel size with the sizes of the model constants (3 boxes, 2 gaps and 2 insets wide; button and box height plus insets and the 4 point gap high), within 1 px.
- The bottom-flip case starts its window 40 px lower (200 px high, 220 px above the bottom), because the shorter panel fitted below the cursor at the rc.5 position and did not flip.
- A drop report names the class and rectangle of a foreign window under the drop point, when there is one.

Environment as above (one display 1920x1080, 114 percent, taskbar hidden).

Results: two full runs on 2026-12-18 of every switcher end-to-end test: 32 cases passed, 1 failed, 1 skipped (display buttons, needs two displays) in each run.

| Case | Result (both runs) |
|---|---|
| 8 regions, normal window | 8 of 8 pass; panel 339 by 161 px (296 by 140 points at 114 percent), top 55 px (48 points) under the cursor, centred within 1 px, window moved 4 to 5 px when it appeared; preview equal to the target inset by 14 px; frame equal to the target |
| 8 regions, thick-frame window | 8 of 8 pass |
| Maximized window to the left half | pass |
| Maximized window to the bottom-right quarter | fail in both runs: the preview was the bottom-right quarter inset by 14 px (the switcher's target was right), but the window ended on the top-right quarter. An always-on-top helper window of device software, 416 by 112 px and attached to the dragged window (126 px right of its left edge, 15 px above its top), covered the whole bottom-right cell, so the harness found no clear spot in the cell, and that helper acted on the same drop. The cell sits about 11 px higher than in rc.5, where a clear spot was found. Passed once in a separate run of this test alone. |
| Display button drop | pass; window maximized, frame 0,0 1920x1080 |
| Window near the bottom | pass; panel bottom 28 px (24 points) above the cursor |
| Drop away from the panel; Esc | pass |
| 5 resizes, click without movement | 6 of 6 pass, no switcher window |
| Badge idle and lit, panel hot region, preview click-through, windows removed | 5 of 5 pass |

Not verified here: a second display (a two-button display card), mixed scale, touch, and the maximized bottom-right drop on a machine without that helper software.
