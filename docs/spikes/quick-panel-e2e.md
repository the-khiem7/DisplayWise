# Quick panel end-to-end test

Question: does the quick panel open on the chosen display, take no more focus than itself, close the way it should, and do its buttons work when pressed with a real mouse?

## Method

The tests are in `crates/displaywise/src/panel/e2e.rs`. They are `#[ignore]` by default and never run in CI. Run them on Windows with:

```text
cargo build -p displaywise --example test_window
cargo test -p displaywise panel::e2e -- --ignored --test-threads=1 --nocapture
```

Rules the tests keep:

- Simulated mouse input (`SetCursorPos`, `SendInput`) goes only to the panel window and to a small topmost window the test creates itself. Before every press the window under the point must belong to the test process and, for panel presses, must be the panel; otherwise the run ends at once. No key input is sent: Esc is posted to the panel window as a message.
- Actions that change the desktop are faked and only counted: show desktop (it minimizes other programs' windows), the four display modes and the screen recorder. The tests never change the display mode and never record the screen.
- The real microphone is used in two cases only, with a guard that restores the original mute state on a normal end, on a panic and on the timeout path, and reads it back.
- The real screenshot is used in one case only, into a folder under the temporary folder that the test deletes at once. Only the first eight bytes of the file are read; the picture is never opened.
- The group button starts the `test_window` example of this repository, which opens one titled window; the test closes it and checks that no `test_window.exe` process is left.
- Every case ends after 30 s at most. After each case no panel window, no harness window and no `test_window.exe` process remains.

## Environment

- Windows 11, build 10.0.22631.
- One display: 1920x1080, work area 1920x1080, scale 114 percent (DPI 110), primary. The panel is 413x326 px there (360x unscaled width at 100 percent).

## Results

Six cases, all passed. A full run takes about 10 s.

| Case | Result |
|---|---|
| Open from the tray path (toggle) with the default dock | The window rectangle equals the computed dock rectangle (1493,740 413x326, the bottom right of the work area) within 1 px, lies inside the work area, has the top-most and tool-window styles (no taskbar entry), its client size equals the layout size, and it is the foreground window |
| Esc | Reported as `Escape`, the window is gone, and the foreground returns to a window of the test process |
| Dock display setting | The explicit device name of the primary display and a display name that is not connected both give a panel on the primary display |
| Focus moves to another window of the test process | Panel closes, reason `FocusLost` |
| Real click on the test window outside the panel | Panel closes, reason `FocusLost` (the foreground change is seen before the timer check for outside clicks) |
| Toggle twice | Opens, then closes |
| Every button with the real mouse | Show desktop, microphone, record, the four display modes, screenshot and the group button each reached their action. With the faked platform: `show_desktop`, microphone flipped twice, `recorder`, `projection` for each of the four modes in order, and a capture request for the whole 1920x1080 display, after which the panel returned. The group button started the test program and its window was placed (`Placed`); the window was closed afterwards |
| Microphone round trip with the real default capture device | Original state live (not muted); one press muted it, a second press unmuted it, read back from the system each time; final state live |
| Microphone guard on failure paths | After a deliberate panic inside the guard and after a simulated timeout, the real state equals the original (live) |
| Screenshot into a temporary folder | One file `DisplayWise-<date>_<time>.png`, 302048 bytes, starts with the eight byte PNG signature; folder deleted |
| Hotkey registration without key input | The first registration of the test combination works; a second panel in the same process asking for it is refused with a message that names the combination; changing it to another combination clears the message; an invalid text is reported as not set; a combination released by a closed panel can be registered again |

## Not verified

- Touch. The panel handles `WM_POINTERDOWN` and `WM_POINTERUP` of touch and pen through the same `press` and `release` functions as the mouse messages, and those use the same pure hit test (`panel_layout::hit`), but no touch device was present and no touch input was injected, so the touch path has not been run.
- The real show desktop call, the real display mode switch and the real opening of the screen recording tool were not run: each changes or opens other programs' windows or the display mode.
- Pressing the panel hotkey (a key press was not sent), and the second and later displays (one display only).
- Whether the panel is out of the picture of a screenshot: the panel hides for 250 ms before the capture, but the picture was not opened.
