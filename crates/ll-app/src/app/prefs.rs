//! Preferences (UI_DESIGN §3.4 M2a shell): the LL Studio folder, the laser
//! software, the cutting-time correction from a timed sheet, and the 3D
//! printer with what its coupons measured (M4).

use super::App;
use crate::io;
use eframe::egui;

/// A clearance or thickness typed in mm, within `range` µm.
fn parse_um(text: &str, range: core::ops::RangeInclusive<i32>) -> Option<i32> {
    let t = text.trim();
    let (neg, digits) = t.strip_prefix('-').map_or((false, t), |d| (true, d));
    let v = ll_model::calibration::parse_mm(digits).ok()?;
    let v = if neg { -v } else { v };
    range.contains(&v).then_some(v)
}

impl App {
    /// The 3D printer and its coupon results.
    fn printer_prefs(&mut self, ui: &mut egui::Ui) {
        ui.strong("3D printer");
        ui.horizontal(|ui| {
            let l = ui.label("Printer").id;
            let mut p = self
                .shell
                .printer
                .clone()
                .unwrap_or_else(|| "x2d".to_owned());
            let before = p.clone();
            egui::ComboBox::from_id_salt("pref_printer")
                .selected_text(if p == "none" {
                    "No printer"
                } else {
                    "Bambu Lab X2D"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut p, "x2d".to_owned(), "Bambu Lab X2D");
                    ui.selectable_value(&mut p, "none".to_owned(), "No printer");
                })
                .response
                .labelled_by(l);
            if p != before || self.shell.printer.is_none() {
                self.shell.printer = Some(p);
                io::save_shell(&self.shell);
            }
        });
        if self.shell.printer.as_deref() == Some("none") {
            return;
        }
        if self.prefs.comb_fit.is_empty() {
            self.prefs.comb_fit =
                ll_export::svg::write::mm(self.shell.comb_fit_um.unwrap_or(ll_print::comb::FIT));
        }
        if self.prefs.frame_joint.is_empty() {
            self.prefs.frame_joint = ll_export::svg::write::mm(
                self.shell.frame_joint_um.unwrap_or(ll_print::frame::JOINT),
            );
        }
        if self.prefs.insert_hole.is_empty() {
            self.prefs.insert_hole = ll_export::svg::write::mm(
                self.shell
                    .insert_hole_um
                    .unwrap_or(ll_print::frame::INSERT_HOLE),
            );
        }
        if self.prefs.diffuser.is_empty() {
            self.prefs.diffuser = ll_export::svg::write::mm(
                self.shell
                    .diffuser_um
                    .unwrap_or(ll_print::diffuser::THICKNESS),
            );
        }
        ui.horizontal(|ui| {
            let l = ui.label("Comb fit, mm").id;
            ui.add(egui::TextEdit::singleline(&mut self.prefs.comb_fit).desired_width(60.0))
                .labelled_by(l)
                .on_hover_text("From the print fit coupon (ll-cli print-coupon): the snuggest slot your ply goes all the way into without forcing. Its label is in hundredths of a mm: +10 is 0.10. Added to every comb slot");
            let l = ui.label("Diffuser, mm").id;
            ui.add(egui::TextEdit::singleline(&mut self.prefs.diffuser).desired_width(60.0))
                .labelled_by(l)
                .on_hover_text("From the diffuser thickness coupon (ll-cli print-coupon --diffuser): the thinnest square that hides every LED at 18 mm");
            let l = ui.label("Frame joint, mm").id;
            ui.add(egui::TextEdit::singleline(&mut self.prefs.frame_joint).desired_width(60.0))
                .labelled_by(l)
                .on_hover_text("From the joint coupon (ll-cli print-coupon --joints): the snuggest pair whose laps slide together and take the pin. Its label is in hundredths: 15 is 0.15. Used in split printed frames' joints");
            let l = ui.label("M3 insert hole, mm").id;
            ui.add(egui::TextEdit::singleline(&mut self.prefs.insert_hole).desired_width(60.0))
                .labelled_by(l)
                .on_hover_text("From the hardware coupon (ll-cli print-coupon --hardware): the M3 hole (4.0, 4.1 or 4.2) your heat-set inserts melt into best. Used for the pockets a printed frame's back panel screws into");
            if ui.button("Save").clicked() {
                let fit = parse_um(&self.prefs.comb_fit, -200..=1_000);
                let dif = parse_um(&self.prefs.diffuser, 400..=2_000);
                let joint = parse_um(&self.prefs.frame_joint, ll_print::frame::JOINT_RANGE);
                let hole = parse_um(&self.prefs.insert_hole, ll_print::frame::INSERT_HOLE_RANGE);
                self.prefs.printer_result = match (fit, dif, joint, hole) {
                    (Some(f), Some(d), Some(j), Some(h)) => {
                        self.shell.comb_fit_um = Some(f);
                        self.shell.diffuser_um = Some(d);
                        self.shell.frame_joint_um = Some(j);
                        self.shell.insert_hole_um = Some(h);
                        io::save_shell(&self.shell);
                        "Saved: new combs, diffusers and printed frames use these.".to_owned()
                    }
                    (None, ..) => "The comb fit is −0.2 to 1 mm, e.g. 0.1 or -0.05.".to_owned(),
                    (_, None, ..) => "The diffuser is 0.4 to 2 mm thick, e.g. 0.6.".to_owned(),
                    (_, _, None, _) => "The frame joint is 0.05 to 0.5 mm, e.g. 0.15.".to_owned(),
                    (.., None) => "The M3 insert hole is 3.8 to 4.4 mm, e.g. 4.1.".to_owned(),
                };
            }
        });
        if !self.prefs.printer_result.is_empty() {
            ui.label(&self.prefs.printer_result);
        }
        let prices = self
            .prefs
            .prices
            .get_or_insert_with(|| self.shell.filament_prices.clone());
        let l = ui.label("Filament prices per kg").id;
        ui.add(
            egui::TextEdit::multiline(prices)
                .desired_rows(2)
                .hint_text("Bambu PLA Basic=19.99\nBambu PETG HF=21.99"),
        )
        .labelled_by(l)
        .on_hover_text("One filament line per row, name=price per kg, in your currency. A line's name prices all its colours; a full name (Bambu PLA Basic Black) prices just that colour. The BOM's filament lines then give the cost");
        if ui.button("Save prices").clicked() {
            let text = prices.clone();
            self.prefs.prices_result = match ll_print::estimate::parse_prices(&text) {
                Ok(p) => {
                    self.shell.filament_prices = text;
                    io::save_shell(&self.shell);
                    format!("Saved {} prices: the next export's BOM uses them.", p.len())
                }
                Err(e) => e,
            };
        }
        if !self.prefs.prices_result.is_empty() {
            ui.label(&self.prefs.prices_result);
        }
    }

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
                    let l = ui.label("LL Studio folder").id;
                    let r = ui
                        .add(egui::TextEdit::singleline(&mut self.export_dir).desired_width(super::document::path_width(300.0)))
                        .labelled_by(l)
                        .on_hover_text("Your projects, and a folder for each piece's cut files");
                    if r.lost_focus() {
                        self.set_folder(self.export_dir.clone());
                    }
                    self.browse(ui, super::document::Want::Folder);
                });
                ui.horizontal(|ui| {
                    let l = ui.label("Laser software").id;
                    let before = self.software;
                    egui::ComboBox::from_id_salt("pref_software")
                        .selected_text(ll_export::adapter::name(self.software))
                        .show_ui(ui, |ui| {
                            for (s, n) in ll_export::adapter::ALL {
                                ui.selectable_value(&mut self.software, s, n);
                            }
                        })
                        .response
                        .labelled_by(l);
                    if self.software != before {
                        self.shell.set_laser_software(self.software);
                        io::save_shell(&self.shell);
                    }
                });
                ui.separator();
                self.printer_prefs(ui);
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
