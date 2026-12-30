//! Gallery window: every shared component in its states, in the theme of the
//! system. Opens a window on screen; run it only in a real-screen session:
//! `cargo run -p displaywise --example gallery [-- light|dark|contrast]`.

#[allow(dead_code)]
#[path = "../src/ui/mod.rs"]
mod ui;

use displaywise_platform::theme::{AppMode, Preferences, Theme};
use eframe::egui;

fn main() -> eframe::Result {
    let mode = match std::env::args().nth(1).as_deref() {
        Some("light") => AppMode::Light,
        Some("dark") => AppMode::Dark,
        _ => AppMode::System,
    };
    let prefs = Preferences {
        mode,
        ..Default::default()
    };
    #[cfg(windows)]
    let theme = Theme::resolve(prefs, &displaywise_platform::windows_theme::WindowsValues);
    #[cfg(not(windows))]
    let theme = Theme::resolve(prefs, &displaywise_platform::theme::FixedValues::default());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DisplayWise components")
            .with_inner_size([1000.0, 1500.0]),
        ..Default::default()
    };
    eframe::run_native(
        "DisplayWise components",
        options,
        Box::new(move |cc| {
            let (fonts, _) = ui::fonts::definitions(&ui::fonts::SystemFonts::new());
            cc.egui_ctx.set_fonts(fonts);
            ui::style::apply(&cc.egui_ctx, &theme);
            let mut state = ui::gallery::GalleryState::default();
            Ok(Box::new(Gallery(move |ui: &mut egui::Ui| {
                egui::ScrollArea::vertical().show(ui, |ui| ui::gallery::show(ui, &mut state));
            })))
        }),
    )
}

struct Gallery<F: FnMut(&mut egui::Ui)>(F);

impl<F: FnMut(&mut egui::Ui)> eframe::App for Gallery<F> {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Frame::new()
            .inner_margin(24)
            .show(ui, |ui| (self.0)(ui));
    }
}
