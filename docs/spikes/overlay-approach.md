# Overlay approach spike (DW-Q1)

Question: can an eframe/egui viewport serve as the drag overlay (transparent, topmost, covers one display, click-through when idle), or does the overlay need a native layered window?

## Method

The spike is `crates/displaywise/examples/overlay_spike` (`native` and `egui` modes). Each run creates the overlay on the secondary display if present, else the primary, then reads window and screen state. It sends no input. Probes: window rect against the monitor rect, extended styles, `WM_NCHITTEST` sent to the window, `WindowFromPoint` at two points, foreground window before and after, z-order position among visible top-level windows, and one screen pixel read with the overlay shown and hidden. Every run ends by itself and has a watchdog that exits after 18 seconds.

## Environment

- Windows 11, build 10.0.22631.
- CPU class: 8-core mobile x64, 23 GB RAM, integrated plus discrete GPU (hybrid).
- One display: 1920x1080 px at effective DPI 110 (114 percent scale). No secondary display was present, so mixed-DPI placement was not measured.
- Rust stable, eframe 0.38.1 (glow renderer, default), windows crate 0.101.0.

## Results

| Check | Option (a) eframe viewport | Option (b) native layered window |
|---|---|---|
| Borderless, topmost, covers the display | Yes. Rect equal to the monitor rect (1920x1080 at 0,0), as created and after an explicit `SetWindowPos` | Yes. Rect equal at creation |
| Transparent empty area | No. The empty area rendered black: screen pixel 0x000000 with the overlay shown, desktop colour with it hidden | Yes by alpha blend: a 90/255 tint over the desktop (pixel 0x543115 shown against 0x151515 hidden) |
| Click-through when idle | Yes with `with_mouse_passthrough(true)` (WS_EX_LAYERED and WS_EX_TRANSPARENT set; `WindowFromPoint` returns the window below). Toggling to interactive removed WS_EX_LAYERED and made the whole window hit-testable | Yes. `WM_NCHITTEST` returns HTTRANSPARENT; `WindowFromPoint` returns the window below |
| Foreground not stolen | Yes (foreground unchanged) | Yes (foreground unchanged) |
| No taskbar entry, no activation | No by default: WS_EX_APPWINDOW set, WS_EX_NOACTIVATE and WS_EX_TOOLWINDOW unset. Needs manual style patching | Yes: WS_EX_TOOLWINDOW and WS_EX_NOACTIVATE set at creation |
| Above normal windows | Yes (topmost, index 6, first normal window index 8) | Yes (topmost, index 6, first normal window index 7) |
| DPI (physical rect equals monitor rect) | Equal on the single display. egui sizes the window in logical points, so a mixed-DPI setup would need an explicit `SetWindowPos` in physical pixels; not measurable here | Equal, created directly in physical pixels under per-monitor v2 awareness |
| Switch to interactive during a drag | Whole window only: tiles and gaps both accept hits. Per-tile pass-through is not possible | Yes in 55 microseconds. Tile area returns HTCLIENT and `WindowFromPoint` returns the overlay; the rest stays HTTRANSPARENT and passes through. Switching back restores full click-through |

## Verdict

Option (b), a native layered window. Option (a) failed two requirements on the test machine: the empty area is opaque black, and the window shows in the taskbar with activation allowed unless its styles are patched afterwards. Passthrough is all-or-nothing, so tiles cannot be the only hittable region. Option (b) met every probe. The reusable module is `displaywise-platform::overlay` (window) and `displaywise-platform::geometry` (rect and DPI math).

## Limits

- One display only; secondary and mixed-DPI runs remain for the Phase 2 manual test.
- The eframe check used the default glow renderer. The wgpu renderer was not tried.
- Real mouse hits were not injected. Hit behaviour is shown by `WM_NCHITTEST` and `WindowFromPoint` results.
