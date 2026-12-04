//! First run (UI_DESIGN §4.1): one question per screen, each with why we
//! ask, every step skippable. The answers land in Home's saved state; the
//! wood becomes the material, the thickness and grain go to the engine.

use super::App;
use crate::io;
use eframe::egui;

const STEPS: u8 = 6;

impl App {
    fn finish_first_run(&mut self) {
        self.first_run_step = 0;
        self.shell.first_run_done = true;
        self.shell.material = Some(self.material.clone());
        io::save_shell(&self.shell);
        self.send_profiles();
    }

    pub(super) fn first_run_window(&mut self, ctx: &egui::Context) {
        if self.first_run_step == 0 {
            return;
        }
        let step = self.first_run_step;
        let mut next = false;
        let mut back = false;
        let mut skip_all = false;
        egui::Window::new(format!("Welcome to LL Studio · {step} of {STEPS}"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(520.0)
            .show(ctx, |ui| {
                match step {
                    1 => {
                        ui.strong("Which laser do you cut with?");
                        let machines: Vec<(String, String)> = self
                            .profiles
                            .as_ref()
                            .map(|b| b.machines.iter().map(|m| (m.id.clone(), m.name.clone())).collect())
                            .unwrap_or_default();
                        for (_, name) in &machines {
                            ui.label(format!("● {name}"));
                        }
                        ui.small("Why we ask: kerf, speeds and cutting times depend on the laser. Other lasers come as profiles in your profile folder.");
                    }
                    2 => {
                        ui.strong("Which program sends the files to the laser?");
                        for (s, n) in ll_export::adapter::ALL {
                            ui.radio_value(&mut self.software, s, n);
                        }
                        ui.small("Why we ask: the files and the cutting steps are written for it.");
                    }
                    3 => {
                        ui.strong("Air assist?");
                        let mut a = self.shell.air_assist.clone().unwrap_or_else(|| "manual".to_owned());
                        ui.radio_value(&mut a, "none".to_owned(), "None");
                        ui.radio_value(&mut a, "manual".to_owned(), "Yes, I switch it on by hand");
                        ui.radio_value(&mut a, "auto".to_owned(), "Yes, the laser switches it");
                        self.shell.air_assist = Some(a);
                        ui.small("Why we ask: lace needs air assist on through the cut; the steps remind you when you switch it by hand.");
                    }
                    4 => {
                        ui.strong("Is laser mode on ($32=1)?");
                        ui.label("In LightBurn's Console type $$ and look for $32=1. If it says $32=0, type $32=1 and press Enter.");
                        ui.small("Why we ask: without laser mode a GRBL laser pauses at every corner, and lace over-burns there.");
                    }
                    5 => {
                        ui.strong("A 3D printer?");
                        let mut p = self.shell.printer.clone().unwrap_or_else(|| "x2d".to_owned());
                        ui.radio_value(&mut p, "x2d".to_owned(), "Bambu Lab X2D");
                        ui.radio_value(&mut p, "none".to_owned(), "No printer");
                        self.shell.printer = Some(p);
                        ui.small("Why we ask: with a printer, Make offers printed parts (edge combs, diffusers, keyhole inserts, jig corners) and Export writes 3MF files for Bambu Studio. Print the fit coupon (ll-cli print-coupon) first and enter what it measured in Preferences.");
                    }
                    _ => {
                        ui.strong("Your board");
                        let wood = ui.label("Wood").id;
                        let materials: Vec<(String, String)> = self
                            .profiles
                            .as_ref()
                            .map(|b| b.materials.iter().map(|m| (m.id.clone(), m.name.clone())).collect())
                            .unwrap_or_default();
                        let current = materials
                            .iter()
                            .find(|(id, _)| *id == self.material)
                            .map_or(self.material.clone(), |(_, n)| n.clone());
                        egui::ComboBox::from_id_salt("first_wood")
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                for (id, name) in &materials {
                                    ui.selectable_value(&mut self.material, id.clone(), name);
                                }
                            })
                            .response
                            .labelled_by(wood);
                        ui.horizontal(|ui| {
                            let l = ui.label("Thickness, mm").id;
                            if self.first_run_thickness.is_empty() {
                                self.first_run_thickness = "3.0".to_owned();
                            }
                            ui.add(egui::TextEdit::singleline(&mut self.first_run_thickness).desired_width(60.0))
                                .labelled_by(l);
                        });
                        ui.small("No calipers? Keep 3.0: it's marked estimated until a test cut.");
                        if self.material != "ply-3mm-20w" {
                            ui.label("Solid wood: which way does the grain run on the bed?");
                            ui.radio_value(&mut self.shell.grain_y, false, "Left ↔ right");
                            ui.radio_value(&mut self.shell.grain_y, true, "Front ↔ back");
                        }
                        ui.small("Why we ask: walls bridging across the grain need to be wider, and spacer stacks follow the thickness.");
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if step > 1 && ui.button("Back").clicked() {
                        back = true;
                    }
                    if ui.button(if step == STEPS { "Done" } else { "Next" }).clicked() {
                        next = true;
                    }
                    if ui.button("Skip setup").clicked() {
                        skip_all = true;
                    }
                });
            });
        if back {
            self.first_run_step -= 1;
        } else if skip_all {
            self.finish_first_run();
        } else if next {
            if step == 2 {
                self.shell.set_laser_software(self.software);
            }
            if step == STEPS {
                if let Ok(t) = ll_model::calibration::parse_mm(&self.first_run_thickness)
                    && (1_000..=12_000).contains(&t)
                {
                    self.shell.thickness_um = Some(t);
                }
                self.finish_first_run();
            } else {
                self.first_run_step += 1;
            }
        }
    }
}
