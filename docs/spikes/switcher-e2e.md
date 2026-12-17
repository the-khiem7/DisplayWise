> Superseded: the full-screen tile overlay described here was replaced by the drag panel. See switcher-panel-e2e.md. The text below is kept as the record of the earlier design.

# Window switcher end-to-end drag test

Question: with real mouse input, does dragging a normal window show the overlay on every display, does the drop place the window on the chosen target, and does the switcher stay out of the way when idle?

## Method

The tests are in `crates/displaywise/src/switcher/e2e.rs`. They are `#[ignore]` by default and never run in CI. Run them on Windows with:

```text
cargo test -p displaywise e2e -- --ignored --test-threads=1 --nocapture
```

Each case creates its own visible, titled, resizable top-level window, activates it with one click, presses on its title bar (or an edge for resizes) and moves the cursor with `SendInput`. The real switcher runs against it: the switcher thread, the WinEvent drag hook, the controller and the native overlays. The expected target comes from plain arithmetic on the display work area (halves and quarters), independent of the product code. A case passes when all of these hold:

- one overlay window per display, each with the display rectangle, appears during the drag;
- the hot colour follows the cursor: it shows on the tile under a waypoint, and moves to the target tile while the waypoint tile clears (pixels read back from the overlay with `PrintWindow`);
- after the release the visible frame (`DWMWA_EXTENDED_FRAME_BOUNDS`) equals the target within 1 px, and the window is no longer maximized;
- after the drop no overlay window exists, `WindowFromPoint` at the centre of every tile zone returns no overlay, and a click on the test window reaches it.

Resize cases pass when no overlay window exists at any point, the window size changed, and the window keeps the size it was dragged to. The click case presses and releases on the title bar without moving and expects no overlay and no movement.

Safety rules of the harness: before every injected input it checks that the window under the destination belongs to the test process, that the foreground window belongs to it once the test window was activated, and that the cursor is where the harness left it. A violation releases a held button and ends the process. Each case ends after 30 s at most. No keyboard input is sent, and no other window is moved, resized or focused.

## Third-party helper windows

Software installed with some devices shows its own always-on-top helper windows during a window drag, including one centred under the cursor and its own drop zones. On the test machine such a window was under the cursor during most drags. The harness tolerates a foreign window under the cursor only while its own window is in the system move loop (checked with `GetGUIThreadInfo` and `GUI_INMOVESIZE`), where the loop captures the mouse; it never presses over a foreign window and aborts on a button-up outside the move loop. Each occurrence is counted in the case summary.

Such a helper can also act on the drop. In one early run, a release over the helper's drop target maximized the test window after the switcher had placed it. The harness now moves the cursor, inside the chosen tile zone, to a point with no foreign window under it before the release. Users who run such software can see both tools react to the same drop.

## Environment

- Windows 11, build 10.0.22631.6494.
- One display: rect 0,0 1920x1080, work area 0,0 1920x1080 (the taskbar hides itself), scale 114 percent (effective DPI 110), primary.

## Results

Two full runs on 2026-12-17. In each, 26 cases passed, none failed and one was skipped (see below). A full run takes about 52 s.

| Case | Result |
|---|---|
| Normal window, display 0, top-left, top, top-right, left, full, right, bottom-left, bottom, bottom-right | 9 of 9 pass in both runs; target and frame equal (for example top-left 0,0 960x540, right 960,0 960x1080, bottom-right 960,540 960x540) |
| Thick-frame window (`WS_CAPTION`, `WS_THICKFRAME`, edge styles), every tile on display 0 | 9 of 9 pass |
| Maximized window dragged to the left half and to the bottom-right quarter | 2 of 2 pass after the fix below; failed before it |
| Resize from the right, left, top and bottom edge and the bottom-right corner | 5 of 5 pass, no overlay window seen |
| Click on the title bar without movement | pass, no overlay, no movement |
| Drop outside every tile | skipped: the work area equals the display, so no point outside every tile exists |
| Idle after every drop: no overlay window, no overlay under any zone centre, click reaches the window | pass in all 20 drop cases |

## Defect found and fixed

Dragging a maximized window showed no overlay and placed nothing. The system restores a maximized window to its normal size as the drag begins, and the controller took that size change for a resize and ended the session. The controller now records at drag start whether the window was maximized and treats the first size change after the restore as a restore, then waits for the next move. A unit test covers it, and the maximized cases above pass.

## Not verified here

Only one display was present, so these stay unverified by a real drag; the pure-logic tests of the target model and the controller cover their geometry:

- a second display, and the overlay shown on every display at once;
- a display placed left of or above the primary one (negative coordinates);
- mixed scale, for example 100 percent next to 150 percent, with a drop that crosses displays;
- a drop outside every tile (a taskbar strip or another bar outside the work area); it needs a display with a visible taskbar.
