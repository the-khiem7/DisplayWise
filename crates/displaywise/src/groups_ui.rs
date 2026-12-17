//! The "App groups" part of the settings window.

use crate::config::Config;
use crate::groups::capture::{capturable, capture_entries};
use crate::groups::runner::GroupRunner;
use crate::groups::{
    add_group, find_display, remove_group, rename_group, retarget, Entry, Group, ShowState,
};
use displaywise_platform::{DisplayInfo, Platform, WindowInfo};
use eframe::egui;
use std::collections::HashMap;
use std::sync::Arc;

/// A list of open windows with a checkbox each, shown while a group is made.
struct CaptureDialog {
    name: String,
    windows: Vec<(WindowInfo, bool)>,
    hidden: usize,
}

/// State of the App groups section.
pub struct GroupsPanel {
    platform: Arc<dyn Platform>,
    runner: GroupRunner,
    dialog: Option<CaptureDialog>,
    rename: HashMap<u64, String>,
    confirm_delete: Option<u64>,
    status: String,
}

/// Text for one entry in a list: program and arguments.
fn entry_label(entry: &Entry) -> String {
    if entry.args.is_empty() {
        entry.exe_name().to_owned()
    } else {
        format!("{} {}", entry.exe_name(), entry.args.join(" "))
    }
}

fn display_label(index: usize, display: &DisplayInfo) -> String {
    let primary = if display.primary { ", primary" } else { "" };
    format!(
        "Display {} ({}x{}{primary})",
        index + 1,
        display.width,
        display.height
    )
}

impl GroupsPanel {
    /// Creates the panel; the runner is shared with the tray menu.
    pub fn new(platform: Arc<dyn Platform>, runner: GroupRunner) -> Self {
        Self {
            platform,
            runner,
            dialog: None,
            rename: HashMap::new(),
            confirm_delete: None,
            status: String::new(),
        }
    }

    /// Opens the window list.
    fn open_dialog(&mut self) {
        match self.platform.top_level_windows(true) {
            Ok(all) => {
                let total = all.len();
                let windows = capturable(all);
                self.dialog = Some(CaptureDialog {
                    name: String::new(),
                    hidden: total - windows.len(),
                    windows: windows.into_iter().map(|w| (w, false)).collect(),
                });
                self.status.clear();
            }
            Err(e) => self.status = format!("Could not list open windows: {e}"),
        }
    }

    /// Draws the section. Returns true when the groups changed and the
    /// configuration must be saved.
    pub fn show(&mut self, ui: &mut egui::Ui, config: &mut Config) -> bool {
        let mut changed = false;
        let displays = self.platform.displays().unwrap_or_default();

        ui.heading("App groups");
        ui.label("A group starts several apps and puts each window back where it was.");
        ui.horizontal(|ui| {
            if ui.button("New group from open windows...").clicked() {
                self.open_dialog();
            }
            ui.label("Wait for each window (seconds):");
            let before = config.app_groups.launch_timeout_secs;
            ui.add(egui::DragValue::new(&mut config.app_groups.launch_timeout_secs).range(1..=300));
            changed |= config.app_groups.launch_timeout_secs != before;
        });

        changed |= self.show_dialog(ui, config, &displays);

        if config.groups.is_empty() && self.dialog.is_none() {
            ui.label("No groups yet.");
        }
        let mut launch: Option<u64> = None;
        let mut delete: Option<u64> = None;
        for group in config.groups.iter_mut() {
            changed |= self.show_group(ui, group, &displays, &mut launch, &mut delete);
        }
        if let Some(id) = delete {
            changed |= remove_group(&mut config.groups, id);
            self.confirm_delete = None;
        }
        if changed {
            self.runner
                .sync(&config.groups, config.app_groups.launch_timeout_secs);
        }
        if let Some(id) = launch {
            // Use the latest edits, then start.
            self.runner
                .sync(&config.groups, config.app_groups.launch_timeout_secs);
            match self.runner.start(id) {
                Ok(()) => self.status.clear(),
                Err(e) => self.status = e,
            }
        }
        if self.runner.is_running() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        if !self.status.is_empty() {
            ui.colored_label(egui::Color32::LIGHT_RED, &self.status);
        }
        changed
    }

    fn show_dialog(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut Config,
        displays: &[DisplayInfo],
    ) -> bool {
        let mut create = false;
        let mut cancel = false;
        let Some(dialog) = self.dialog.as_mut() else {
            return false;
        };
        ui.separator();
        ui.strong("Choose the windows for the new group");
        ui.horizontal(|ui| {
            ui.label("Name:");
            ui.text_edit_singleline(&mut dialog.name);
        });
        ui.horizontal(|ui| {
            if ui.small_button("Select all").clicked() {
                dialog.windows.iter_mut().for_each(|w| w.1 = true);
            }
            if ui.small_button("Select none").clicked() {
                dialog.windows.iter_mut().for_each(|w| w.1 = false);
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("capture_list")
            .max_height(180.0)
            .show(ui, |ui| {
                for (window, selected) in dialog.windows.iter_mut() {
                    let exe = window.exe_name_lower().unwrap_or_default();
                    ui.checkbox(selected, format!("{} ({exe})", window.title));
                }
            });
        if dialog.windows.is_empty() {
            ui.label("No open windows can be saved.");
        }
        if dialog.hidden > 0 {
            ui.weak(format!(
                "{} open window(s) are not listed: their program path cannot be read.",
                dialog.hidden
            ));
        }
        let picked = dialog.windows.iter().filter(|w| w.1).count();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    picked > 0,
                    egui::Button::new(format!("Create group ({picked})")),
                )
                .clicked()
            {
                create = true;
            }
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
        ui.separator();

        let mut changed = false;
        if create {
            let selected: Vec<(isize, bool)> =
                dialog.windows.iter().map(|(w, s)| (w.id, *s)).collect();
            let entries = capture_entries(
                &dialog
                    .windows
                    .iter()
                    .map(|w| w.0.clone())
                    .collect::<Vec<_>>(),
                displays,
                |w| selected.iter().any(|(id, s)| *id == w.id && *s),
            );
            let name = dialog.name.clone();
            if entries.is_empty() {
                self.status = "Nothing could be saved from the selected windows.".to_owned();
            } else {
                add_group(&mut config.groups, &name, entries);
                changed = true;
                self.status.clear();
            }
            self.dialog = None;
        } else if cancel {
            self.dialog = None;
        }
        changed
    }

    fn show_group(
        &mut self,
        ui: &mut egui::Ui,
        group: &mut Group,
        displays: &[DisplayInfo],
        launch: &mut Option<u64>,
        delete: &mut Option<u64>,
    ) -> bool {
        let mut changed = false;
        let running = self.runner.is_running();
        egui::CollapsingHeader::new(format!("{} ({} apps)", group.name, group.entries.len()))
            .id_salt(("group", group.id))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !running && !group.entries.is_empty(),
                            egui::Button::new("Launch"),
                        )
                        .clicked()
                    {
                        *launch = Some(group.id);
                    }
                    if self.confirm_delete == Some(group.id) {
                        if ui.button("Confirm delete").clicked() {
                            *delete = Some(group.id);
                        }
                        if ui.button("Keep").clicked() {
                            self.confirm_delete = None;
                        }
                    } else if ui.button("Delete").clicked() {
                        self.confirm_delete = Some(group.id);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    let buffer = self
                        .rename
                        .entry(group.id)
                        .or_insert_with(|| group.name.clone());
                    let response = ui.text_edit_singleline(buffer);
                    if response.lost_focus() {
                        let text = buffer.clone();
                        let id = group.id;
                        if rename_group(std::slice::from_mut(group), id, &text) {
                            changed = true;
                        } else {
                            *buffer = group.name.clone();
                        }
                    }
                });
                let mut remove: Option<usize> = None;
                for (i, entry) in group.entries.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(entry_label(entry));
                        if entry.show_state == ShowState::Maximized {
                            ui.weak("maximized");
                        }
                        let selected = match find_display(displays, &entry.display) {
                            Some(d) => display_label(d, &displays[d]),
                            None => format!("{} (not connected)", entry.display.name),
                        };
                        egui::ComboBox::from_id_salt(("entry_display", group.id, i))
                            .selected_text(selected)
                            .show_ui(ui, |ui| {
                                for (d, display) in displays.iter().enumerate() {
                                    let current = find_display(displays, &entry.display) == Some(d);
                                    if ui
                                        .selectable_label(current, display_label(d, display))
                                        .clicked()
                                        && !current
                                    {
                                        retarget(entry, d, display);
                                        changed = true;
                                    }
                                }
                            });
                        if ui.small_button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    group.entries.remove(i);
                    changed = true;
                }
                self.show_results(ui, group.id);
            });
        changed
    }

    fn show_results(&self, ui: &mut egui::Ui, group_id: u64) {
        let Some(run) = self.runner.snapshot().filter(|r| r.group_id == group_id) else {
            return;
        };
        ui.separator();
        ui.strong(if run.done {
            "Last launch"
        } else {
            "Launching..."
        });
        for (name, result) in run.entry_names.iter().zip(&run.results) {
            match result {
                Some(r) if r.is_placed() => ui.label(format!("{name}: {}", r.describe())),
                Some(r) => ui.colored_label(
                    egui::Color32::LIGHT_RED,
                    format!("{name}: {}", r.describe()),
                ),
                None => ui.weak(format!("{name}: waiting for the window")),
            };
        }
    }
}
