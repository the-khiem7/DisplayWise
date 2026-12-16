//! Option (a): an eframe viewport made transparent, topmost and click-through.

use crate::probe::{self, Mon};
use eframe::egui;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::UpdateWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SW_HIDE,
};

const TITLE: &str = "DwSpikeEgui";

struct Spike {
    mon: Mon,
    started: Instant,
    step: u32,
    hwnd: HWND,
    fg_before: HWND,
    out: Arc<Mutex<String>>,
    corrected: bool,
}

impl Spike {
    fn log(&self, s: &str) {
        self.out.lock().unwrap().push_str(s);
    }
}

fn find() -> HWND {
    // SAFETY: plain lookup by title.
    unsafe { FindWindowW(None, w!("DwSpikeEgui")).unwrap_or_default() }
}

impl eframe::App for Spike {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(20));
        let ms = self.started.elapsed().as_millis();
        if self.hwnd.0.is_null() {
            self.hwnd = find();
        }
        let h = self.hwnd;
        match self.step {
            0 if ms > 700 && !h.0.is_null() => {
                self.log(&format!(
                    "egui pixels_per_point={} native_pixels_per_point={:?}\n",
                    ctx.pixels_per_point(),
                    ctx.native_pixels_per_point()
                ));
                self.log(&probe::report(
                    "egui, as created",
                    h,
                    &self.mon,
                    self.fg_before,
                ));
                self.step = 1;
            }
            1 if ms > 800 => {
                // Place with SetWindowPos in physical pixels (own window).
                // SAFETY: our own window.
                unsafe {
                    let _ = SetWindowPos(
                        h,
                        Some(HWND_TOPMOST),
                        self.mon.rect.left,
                        self.mon.rect.top,
                        self.mon.width(),
                        self.mon.height(),
                        SWP_NOACTIVATE,
                    );
                }
                self.corrected = true;
                self.step = 2;
            }
            2 if ms > 1300 => {
                self.log(&probe::report(
                    "egui, after SetWindowPos correction, idle",
                    h,
                    &self.mon,
                    self.fg_before,
                ));
                ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(false));
                self.step = 3;
            }
            3 if ms > 1800 => {
                self.log(&probe::report(
                    "egui, MousePassthrough(false) (interactive)",
                    h,
                    &self.mon,
                    self.fg_before,
                ));
                ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(true));
                self.step = 4;
            }
            4 if ms > 2300 => {
                self.log(&probe::report(
                    "egui, MousePassthrough(true) again",
                    h,
                    &self.mon,
                    self.fg_before,
                ));
                let (px, py) = (
                    self.mon.rect.left + 3 * self.mon.width() / 4,
                    self.mon.rect.top + self.mon.height() / 2,
                );
                let shown = probe::screen_pixel(px, py);
                // SAFETY: our own window.
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                    let _ = UpdateWindow(h);
                }
                self.step = 5;
                self.log(&format!("pixel shown={shown:#08x} "));
                self.started = Instant::now() - Duration::from_millis(2400);
            }
            5 if ms > 2700 => {
                let (px, py) = (
                    self.mon.rect.left + 3 * self.mon.width() / 4,
                    self.mon.rect.top + self.mon.height() / 2,
                );
                let hidden = probe::screen_pixel(px, py);
                self.log(&format!(
                    "hidden={hidden:#08x} (equal means the empty area is fully transparent)\n"
                ));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                self.step = 6;
            }
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // A visible tile in the left half so rendering is proven.
        let r = ui.max_rect();
        let tile = egui::Rect::from_min_max(r.min, egui::pos2(r.center().x, r.max.y));
        ui.painter().rect_filled(
            tile,
            0.0,
            egui::Color32::from_rgba_unmultiplied(20, 100, 200, 90),
        );
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }
}

pub fn run(mon: Mon) -> String {
    let out = Arc::new(Mutex::new(String::new()));
    let fg_before = probe::foreground();
    // Position and size in logical points using the target scale: the
    // creation scale of the viewport may differ, which the report shows.
    let k = mon.dpi as f32 / 96.0;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_mouse_passthrough(std::env::var_os("SPIKE_NOPASS").is_none())
            .with_position([mon.rect.left as f32 / k, mon.rect.top as f32 / k])
            .with_inner_size([mon.width() as f32 / k, mon.height() as f32 / k]),
        ..Default::default()
    };
    let o2 = out.clone();
    let res = eframe::run_native(
        TITLE,
        options,
        Box::new(move |_cc| {
            Ok(Box::new(Spike {
                mon,
                started: Instant::now(),
                step: 0,
                hwnd: HWND::default(),
                fg_before,
                out: o2,
                corrected: false,
            }))
        }),
    );
    let mut s = out.lock().unwrap().clone();
    if let Err(e) = res {
        s.push_str(&format!("eframe error: {e}\n"));
    }
    s
}
