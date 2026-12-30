#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod cursor;
mod groups;
mod notify;
mod panel;
#[cfg(all(test, windows))]
mod screens_snapshot;
mod settings;
mod snap_note;
mod switcher;
mod tray_menu;
// The shared look and components of v0.2.0; the gallery parts are used by the
// examples and tests only.
#[allow(dead_code)]
mod ui;
mod visibility;

use config::Config;
use displaywise_platform::tokens::size;
use eframe::egui;
use switcher::SwitcherHandle;

fn main() -> eframe::Result {
    let platform = displaywise_platform::current();
    if let Err(e) = platform.init_process() {
        eprintln!("DPI awareness not set: {e}");
    }

    let config_path = Config::default_path();
    let config = match &config_path {
        Some(path) => Config::load_from(path).unwrap_or_else(|e| {
            eprintln!("{e}; using defaults");
            Config::default()
        }),
        None => Config::default(),
    };
    if let Some(path) = &config_path {
        if !path.exists() {
            if let Err(e) = config.save_to(path) {
                eprintln!("{e}");
            }
        }
    }

    // the cursor clip belongs to the desktop session, not to a window: make sure
    // it never outlives this process, also after a panic
    #[cfg(windows)]
    let _clip_guard = {
        displaywise_platform::windows_cursor::install_panic_release();
        displaywise_platform::windows_cursor::ClipGuard::new()
    };

    let switcher = SwitcherHandle::spawn(config.switcher.settings(&config.appearance));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DisplayWise Settings")
            .with_icon(std::sync::Arc::new(ui::mark::window_icon()))
            .with_inner_size(app::SETTINGS_SIZE)
            .with_min_inner_size([size::WINDOW_MIN_WIDTH, size::WINDOW_MIN_HEIGHT - 32.0])
            .with_visible(false)
            // the framework shows the window after its first frame; keeping it far
            // off screen until the first show from the tray avoids a visible flash
            .with_position([app::OFFSCREEN, app::OFFSCREEN]),
        ..Default::default()
    };
    eframe::run_native(
        "DisplayWise",
        options,
        Box::new(move |cc| {
            let app = app::DisplayWiseApp::new(
                &cc.egui_ctx,
                std::sync::Arc::from(platform),
                config_path,
                config,
                switcher,
            )?;
            Ok(Box::new(app))
        }),
    )
}
