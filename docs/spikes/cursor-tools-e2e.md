# Cursor tools end-to-end test

Question: does a shake of the cursor show a ring on the cursor's display, is the ring window click-through and transparent outside the ring, and does the cursor lock hold the cursor and let go on every path?

## Method

The tests are in `crates/displaywise/src/cursor/e2e.rs`. They are `#[ignore]` by default and never run in CI.

```text
cargo test -p displaywise cursor::e2e::ring -- --ignored --test-threads=1 --nocapture
cargo test -p displaywise cursor::e2e::s -- --ignored --test-threads=1 --nocapture
```

The first command runs the ring case, the second the three shake cases. The lock cases (`lock_*`) clip the real cursor and run only with `DISPLAYWISE_E2E_LOCK=yes`:

```text
set DISPLAYWISE_E2E_LOCK=yes
cargo test -p displaywise cursor::e2e::lock -- --ignored --test-threads=1 --nocapture
```

Rules the tests keep:

- Ring and shake cases create their own windows only. The cursor is moved with `SetCursorPos` only to points inside a window of the test; each point is checked against the window rectangle and the window under it must belong to the test process, otherwise the run ends. No clip, no click, no key input.
- The ring case reads the desktop with `BitBlt` (layered windows included) into memory and compares pixels outside and along a strip through the ring with a copy taken before the ring existed.
- Lock cases: a borderless top-most window covers exactly the left half of the display; the display list given to the tool names that half `HALF`; the cursor starts in the middle of the window; while locked, three `SetCursorPos` calls aim outside the window (right of the half, bottom right corner, top right corner of the desktop) and the position read back must stay inside the half. Each case holds the clip 1 to 3 s.
- Release paths of the lock cases: the end of the case; a `ClipGuard` that releases on drop (also on a failed assertion or a panic); a panic hook; a watchdog thread that calls `ClipCursor(NULL)` 5 s after any clip was set; the 30 s case timeout; the safety abort. After every case `GetClipCursor` is read and compared with the virtual desktop, and the in-process held flag must be false.
- Every case ends after 30 s at most. After each case no window of the test remains.

## Environment

- Windows 11, build 10.0.22631, one display 1920x1080 at 114 percent (110 DPI as reported).

## Results

Run on 2026-12-17.

| Case | Result |
|---|---|
| Ring window | passed: layered, click-through, top-most, no-activate, no taskbar entry; window 234x234 centred on the cursor point and inside the display; 37 screen copies while it was up: 0 changes outside the ring, ring seen over 89 pixel positions from 18 to 106 px from the centre, picture identical after the window was destroyed |
| Shake (6 swings per second, 500 px wide, harness window 900x600) | passed: one ring on the display of the cursor, window seen 67 times in polls of 8 ms, never outside the display, centred inside the harness window; gone afterwards; exactly one ring for the shake |
| No ring (slow back and forth, a straight line, a circle of 3 turns per second, a still cursor) | passed: 0 rings |
| Shake off | passed: 0 rings |
| Lock: toggle, then toggle again | passed: clip read back equal to the half rectangle (0,0 960x1080); three attempts to leave ended inside it; released by the second toggle |
| Lock: session lock and unlock inputs | passed: each released the clip |
| Lock: display change | passed: the same display was clipped again; a display list without it released the lock (after a fix, see below) |
| Lock: settings turn the lock off | passed: released; a later toggle did nothing |
| Lock: end of the tool, drop guard, panic hook | passed: each released the clip |

The lock cases ran twice in full after one fix: 5 of 5 passed both times, each case holding the clip 0.2 to 1 s, and the whole run took about 2 s. After every case `GetClipCursor` equalled the virtual desktop (0,0 1920x1080) and no window or process was left. The first run failed one case: an injected display change did not refresh the display list in the tool, so the lock stayed when the display was removed; the tool now looks the displays up again on that input, as it does for the real message. The watchdog and the timeout never fired.

The lock cases ran only on explicit request. Without the variable they print `SKIPPED` and return, so a plain `--ignored` run never clips the cursor.

## Not verified

- The lock on more than one display, and the real clip against another program that sets its own clip.
- A second display; the real Windows lock screen; a real display configuration change; the real hotkey press; the tray tooltip and check mark while the settings window is hidden.