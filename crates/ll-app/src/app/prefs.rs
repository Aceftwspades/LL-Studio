//! Preferences (UI_DESIGN §3.4 M2a shell): the export folder, the laser
//! software, and the cutting-time correction from a timed sheet.

use super::App;
use crate::io;
use eframe::egui;
use ll_model::profiles::LaserSoftware;

impl App {
    pub(super) fn prefs_window(&mut self, ctx: &egui::Context) {
        if !self.prefs.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Preferences")
            .open(&mut open)
            .collapsible(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.strong("Files");
                ui.horizontal(|ui| {
                    let l = ui.label("Export folder").id;
                    let r = ui
                        .add(egui::TextEdit::singleline(&mut self.export_dir).desired_width(300.0))
                        .labelled_by(l);
                    if r.lost_focus() {
                        self.shell.export_dir = Some(self.export_dir.clone());
                        io::save_shell(&self.shell);
                    }
                });
                ui.horizontal(|ui| {
                    let l = ui.label("Laser software").id;
                    let before = self.software;
                    egui::ComboBox::from_id_salt("pref_software")
                        .selected_text(match self.software {
                            LaserSoftware::K40Whisperer => "K40 Whisperer",
                            _ => "LightBurn",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.software, LaserSoftware::LightBurn, "LightBurn");
                            ui.selectable_value(
                                &mut self.software,
                                LaserSoftware::K40Whisperer,
                                "K40 Whisperer",
                            );
                        })
                        .response
                        .labelled_by(l);
                    if self.software != before {
                        self.shell.k40 = self.software == LaserSoftware::K40Whisperer;
                        io::save_shell(&self.shell);
                    }
                });
                ui.separator();
                ui.strong("Cutting-time estimates");
                let machine = self
                    .profiles
                    .as_ref()
                    .and_then(|b| b.machine(ll_export::builtins::DEFAULT_MACHINE))
                    .cloned();
                let Some(machine) = machine else {
                    ui.label("No laser profile.");
                    return;
                };
                ui.label(format!(
                    "{}: estimates × {:.2}. Time one sheet from Start to done, then enter both numbers to correct every estimate.",
                    machine.name,
                    f64::from(machine.time_factor_milli) / 1000.0
                ));
                ui.horizontal(|ui| {
                    let l = ui.label("Estimated min").id;
                    ui.add(egui::TextEdit::singleline(&mut self.prefs.estimated).desired_width(60.0))
                        .labelled_by(l);
                    let l = ui.label("Actual min").id;
                    ui.add(egui::TextEdit::singleline(&mut self.prefs.actual).desired_width(60.0))
                        .labelled_by(l);
                    if ui.button("Correct the estimates").clicked() {
                        let parse = |t: &str| t.trim().parse::<f64>().ok();
                        match (parse(&self.prefs.estimated), parse(&self.prefs.actual)) {
                            (Some(e), Some(a)) => {
                                match ll_export::time::recalibrate(machine.time_factor_milli, e, a) {
                                    Some(f) => {
                                        let mut m = machine.clone();
                                        m.time_factor_milli = f;
                                        self.prefs.result = match io::save_machine(&m) {
                                            Ok(_) => {
                                                if let Ok(b) = io::profiles() {
                                                    self.profiles = Some(b);
                                                }
                                                self.prefs.estimated.clear();
                                                self.prefs.actual.clear();
                                                format!(
                                                    "Saved: estimates × {:.2} from now on.",
                                                    f64::from(f) / 1000.0
                                                )
                                            }
                                            Err(e) => format!("Couldn't save: {e}"),
                                        };
                                    }
                                    None => {
                                        self.prefs.result =
                                            "Both times must be more than 0 minutes.".to_owned();
                                    }
                                }
                            }
                            _ => {
                                self.prefs.result =
                                    "Type both times in minutes, e.g. 31 and 38.".to_owned();
                            }
                        }
                    }
                });
                if !self.prefs.result.is_empty() {
                    ui.label(&self.prefs.result);
                }
            });
        if !open {
            self.prefs.open = false;
        }
    }
}
