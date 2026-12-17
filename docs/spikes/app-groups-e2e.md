# App groups end-to-end test

Question: does a saved group of applications start again and put every window back on its saved display and rectangle, and does the capture read the open windows back into the same description?

## Method

The tests are in `crates/displaywise/src/groups/e2e.rs`. They are `#[ignore]` by default and never run in CI. Run them on Windows with:

```text
cargo test -p displaywise groups::e2e -- --ignored --test-threads=1 --nocapture
```

The only application the tests start is the `test_window` example of this repository (`crates/displaywise/examples/test_window.rs`). It opens one titled window, keeps it until it is closed, and ends by itself after 120 s at most. The group entries point at it, each with its own title as an argument. The tests send no mouse or keyboard input, and they never start, move, resize, focus or close any other program. From the window list of the system they keep only the windows whose executable is the example program.

A case passes when:

- every entry reports the expected result;
- the visible frame (`DWMWA_EXTENDED_FRAME_BOUNDS`) of each window equals the rectangle the entry resolves to, within 1 px;
- the cleanup closes every window with `WM_CLOSE`, and afterwards no window and no `test_window.exe` process remains.

Each case ends after 30 s at most (a watchdog ends the process and the example programs).

## Environment

- Windows 11, build 10.0.22631.
- One display: 1920x1080, work area 1920x1080, scale 114 percent, primary.

## Results

Two full runs, five cases each, all passed. A run takes about 8 s.

| Case | Result |
|---|---|
| Group of three windows with distinct rectangles on the primary display (30 by 35, 28 by 40 and 34 by 30 percent of the work area) | all three `Placed` in about 0.6 s; each frame equals its rectangle within 1 px (for example 57,54 576x378, 768,129 537x432, 288,561 652x324) |
| Capture of the three open windows afterwards | three entries; executable path, arguments (title argument read from the process), display name and rectangle (within 1 px) equal the saved ones |
| The same group launched, closed and launched again | both launches place both windows within 1 px |
| Entry whose saved display is not connected | result `DisplayMissing`; the window sits on the primary display at the saved relative rectangle |
| Entry saved as maximized | window is maximized and its centre is on the saved display |
| Group with a missing executable, a program that never opens a window (2 s timeout) and a normal entry | `LaunchFailed`, `TimedOut`, `Placed` in 2.05 s; the other entries are not delayed |
| Cleanup | after every case no `test_window.exe` process and no window was left |

## Not verified here

Only one display was present. These stay unverified by a real run; the pure-logic tests of the display lookup, fallback, scaling and clamping cover their arithmetic:

- a group spread over two displays, including a display left of or above the primary one (negative coordinates);
- a launch on a display with another scale than the primary one;
- relaunching third-party applications: the tests start no program besides the example, so hand-off to a running instance, programs that show a splash window first, and programs that restore their own position after the window appears are covered by unit tests with a scripted fake system only.
