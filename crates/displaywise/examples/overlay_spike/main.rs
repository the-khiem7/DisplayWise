//! Overlay spike: tests two ways to build the drag overlay window.
//!
//! Usage: `overlay_spike native` or `overlay_spike egui`. The run ends on its
//! own after at most 20 seconds and writes its report to stdout and to a file
//! in the temp folder. No input is injected.

#[cfg(windows)]
mod egui_overlay;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod probe;

#[cfg(windows)]
fn main() {
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    let mode = std::env::args().nth(1).unwrap_or_default();
    // Watchdog: never outlive 18 seconds.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(18));
        eprintln!("watchdog: exiting");
        std::process::exit(2);
    });
    // SAFETY: called once before any window exists.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let list = probe::monitors();
    let mon = probe::target(&list);
    let mut report = probe::describe_displays(&list);
    report += &format!(
        "target: {}x{} px, dpi {}\n",
        mon.width(),
        mon.height(),
        mon.dpi
    );
    report += &match mode.as_str() {
        "native" => native::run(mon),
        "egui" => egui_overlay::run(mon),
        _ => "usage: overlay_spike native|egui\n".to_string(),
    };
    print!("{report}");
    let file = std::env::temp_dir().join(format!("dw_spike_{mode}.txt"));
    let _ = std::fs::write(file, &report);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("windows only");
}
