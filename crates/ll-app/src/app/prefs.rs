//! Preferences (UI_DESIGN §9): how the app looks, the LL Studio folder,
//! the laser software, the 3D printer with what its coupons measured (M4),
//! and the cutting-time correction from a timed sheet. Everything here is
//! saved as it's changed.

use super::App;
use super::first_run::NO_WOOD;
use super::notices::Do;
use super::wood::AIR;
use crate::controls::{Controls, IconButton, Tone};
use crate::icon::Icon;
use crate::io;
use crate::theme::{self, SCALES, THEMES};
use eframe::egui;
use egui::{ComboBox, TextEdit, Ui};
use ll_engine::coupons::Coupon;
use ll_export::svg::write::mm;

/// One of the printer's measured fits: its name, what it is, the test print
/// that measures it, the values it can have and what it is until it's
/// measured, µm.
struct Fit {
    name: &'static str,
    about: &'static str,
    print: Coupon,
    range: core::ops::RangeInclusive<i32>,
    default: i32,
    /// Where it's kept.
    of: fn(&mut io::ShellState) -> &mut Option<i32>,
}

const FITS: [Fit; 4] = [
    Fit {
        name: "Comb fit",
        about: "Added to every comb slot: the snuggest slot of the test print your ply goes all the way into without forcing. Its label is in hundredths of a mm: +10 is 0.1",
        // For the ply in use (`test_print_of`).
        print: Coupon::Fit(3_000),
        range: -200..=1_000,
        default: ll_print::comb::FIT,
        of: |s| &mut s.comb_fit_um,
    },
    Fit {
        name: "Diffuser",
        about: "How thick a printed diffuser is: the thinnest square of the test print that hides every LED at 18 mm",
        print: Coupon::Diffuser,
        range: 400..=2_000,
        default: ll_print::diffuser::THICKNESS,
        of: |s| &mut s.diffuser_um,
    },
    Fit {
        name: "Frame joint",
        about: "The play in a split frame's joints: the snuggest pair of the test print whose laps slide together and take the pin. Its label is in hundredths of a mm: 15 is 0.15",
        print: Coupon::Joints,
        range: ll_print::frame::JOINT_RANGE,
        default: ll_print::frame::JOINT,
        of: |s| &mut s.frame_joint_um,
    },
    Fit {
        name: "M3 insert hole",
        about: "The holes a printed frame's back panel screws into: the one in the test print your heat-set inserts melt into best",
        print: Coupon::Hardware,
        range: ll_print::frame::INSERT_HOLE_RANGE,
        default: ll_print::frame::INSERT_HOLE,
        of: |s| &mut s.insert_hole_um,
    },
];

impl App {
    /// Draws the whole interface a step larger (1) or smaller (−1), or at
    /// its own size (0).
    pub(super) fn resize_interface(&mut self, step: i32) {
        let now = self.shell.scale.unwrap_or(100);
        let next = match step {
            0 => Some(100),
            1.. => SCALES.into_iter().find(|k| *k > now),
            _ => SCALES.into_iter().rev().find(|k| *k < now),
        };
        if let Some(next) = next {
            self.scale_interface(next);
        }
    }

    fn scale_interface(&mut self, percent: u32) {
        if self.shell.scale.unwrap_or(100) != percent {
            self.shell.scale = Some(percent);
            theme::set_scale(&self.ctx, percent);
            io::save_shell(&self.shell);
        }
    }

    /// Draws the app in a theme, by its saved name.
    pub(super) fn set_theme(&mut self, id: &str) {
        self.shell.theme = Some(id.to_owned());
        theme::set_theme(&self.ctx, id);
        io::save_shell(&self.shell);
    }

    pub(super) fn prefs_body(&mut self, ui: &mut Ui) {
        ui.section("Look", true, |ui| self.look_prefs(ui));
        ui.section("Laser", true, |ui| self.laser_prefs(ui));
        ui.section("Files", true, |ui| self.file_prefs(ui));
        ui.section("3D printer", true, |ui| self.printer_prefs(ui));
        ui.section("Cutting times", true, |ui| self.time_prefs(ui));
    }

    fn look_prefs(&mut self, ui: &mut Ui) {
        ui.row("Theme", |ui, _| {
            let now = self.shell.theme.as_deref().unwrap_or(THEMES[0].0);
            let mut k = THEMES.iter().position(|t| t.0 == now).unwrap_or(0);
            let choices: [_; 3] = std::array::from_fn(|k| (k, None, THEMES[k].1, ""));
            if ui.choose(&mut k, &choices) {
                self.set_theme(THEMES[k].0);
            }
        });
        ui.row("Interface size", |ui, id| {
            let now = self.shell.scale.unwrap_or(100);
            let mut to = now;
            let combo = ComboBox::from_id_salt("scale").selected_text(format!("{now} %"));
            let r = ui.pick(combo, |ui| {
                for k in SCALES {
                    ui.selectable_value(&mut to, k, format!("{k} %"));
                }
            });
            r.response
                .labelled_by(id)
                .on_hover_text("How large everything in the window is, words and all");
            self.scale_interface(to);
        });
    }

    fn file_prefs(&mut self, ui: &mut Ui) {
        ui.row("LL Studio folder", |ui, id| {
            let wide = super::document::path_width(ui.available_width());
            let e = TextEdit::singleline(&mut self.export_dir).desired_width(wide);
            let r = ui
                .field(e)
                .labelled_by(id)
                .on_hover_text("Your projects, and a folder for each piece's files");
            if r.lost_focus() {
                self.set_folder(self.export_dir.clone());
            }
            self.browse(ui, super::document::Want::Folder);
        });
    }

    /// The laser, and what goes with it.
    fn laser_prefs(&mut self, ui: &mut Ui) {
        let now = self.laser().map(|m| (m.id.clone(), m.name.clone()));
        let (id, name) = now.unwrap_or_default();
        let mut to = None;
        ui.row("Laser", |ui, label| {
            let combo = ComboBox::from_id_salt("laser").selected_text(name);
            let r = ui.pick(combo, |ui| {
                for (k, name, ready) in self.lasers() {
                    let r = ui.add_enabled(ready, egui::Button::selectable(k == id, name));
                    if r.on_disabled_hover_text(NO_WOOD).clicked() && k != id {
                        to = Some(k);
                    }
                }
            });
            r.response.labelled_by(label).on_hover_text(
                "Kerf, speeds and cutting times go by it. Picking another one also picks its software and air assist, below",
            );
        });
        if let Some(to) = to {
            self.use_laser(&to);
        }
        ui.row("Laser software", |ui, id| {
            self.software_pick(ui, id);
        });
        ui.row("Air assist", |ui, id| {
            let now = self.shell.air_assist.as_deref().unwrap_or(AIR[1].0);
            let mut to = now;
            let name = AIR.iter().find(|a| a.0 == now).map_or(now, |a| a.1);
            let r = ui.pick(ComboBox::from_id_salt("air").selected_text(name), |ui| {
                for (k, name) in AIR {
                    ui.selectable_value(&mut to, k, name);
                }
            });
            r.response
                .labelled_by(id)
                .on_hover_text("The steps under Cut it say when to switch it on");
            if to != now {
                self.shell.air_assist = Some(to.to_owned());
                io::save_shell(&self.shell);
            }
        });
    }

    /// A pick of the program that opens the cut files.
    pub(super) fn software_pick(&mut self, ui: &mut Ui, label: egui::Id) {
        let was = self.software;
        let name = ll_export::adapter::name(was);
        let combo = ComboBox::from_id_salt("software").selected_text(name);
        let r = ui.pick(combo, |ui| {
            for (s, n) in ll_export::adapter::ALL {
                ui.selectable_value(&mut self.software, s, n);
            }
        });
        r.response
            .labelled_by(label)
            .on_hover_text("What opens the cut files: each one tells its layers apart its own way");
        if self.software != was {
            self.shell.set_laser_software(self.software);
            io::save_shell(&self.shell);
        }
    }

    /// The 3D printer and its coupon results.
    fn printer_prefs(&mut self, ui: &mut Ui) {
        let mut has = self.has_printer();
        ui.row("Printer", |ui, id| {
            let name = |has| if has { "Bambu Lab X2D" } else { "None" };
            let was = has;
            let combo = ComboBox::from_id_salt("pref_printer").selected_text(name(has));
            let r = ui.pick(combo, |ui| {
                for k in [true, false] {
                    ui.selectable_value(&mut has, k, name(k));
                }
            });
            r.response
                .labelled_by(id)
                .on_hover_text("Without one, Make offers no printed parts");
            if has != was {
                self.shell.printer = Some(if has { "x2d" } else { "none" }.to_owned());
                io::save_shell(&self.shell);
            }
        });
        if !has {
            return;
        }
        ui.label(theme::small(
            "What your test prints measured: new printed parts are made to it. Each has a button that saves its test print.",
            ui,
        ));
        for f in &FITS {
            self.fit_row(ui, f);
        }
        ui.add_space(4.0);
        let prices = self
            .prefs
            .prices
            .get_or_insert_with(|| self.shell.filament_prices.clone());
        let l = ui.label("Filament prices, per kg").id;
        let e = TextEdit::multiline(prices)
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .hint_text("Bambu PLA Basic=19.99\nBambu PETG HF=21.99");
        let r = ui.field(e).labelled_by(l).on_hover_text(
            "A filament to a line, name=price, in your currency. A line's name (Bambu PLA Basic) prices all its colours; a full name (Bambu PLA Basic Black) that colour. The bill of materials then says what the printed parts cost",
        );
        if r.lost_focus() && *prices != self.shell.filament_prices {
            self.prefs.prices_wrong = match ll_print::estimate::parse_prices(prices) {
                Ok(_) => {
                    self.shell.filament_prices.clone_from(prices);
                    io::save_shell(&self.shell);
                    None
                }
                Err(e) => Some(e),
            };
        }
        if let Some(e) = &self.prefs.prices_wrong {
            ui.notice(Tone::Error, e.as_str());
        }
    }

    /// A measured fit: dragging or typing it is all there is to it, and the
    /// arrow goes back to what it was before it was measured. Beside it, the
    /// test print that measures it.
    fn fit_row(&mut self, ui: &mut Ui, f: &Fit) {
        let was = *(f.of)(&mut self.shell);
        let mut to = was;
        let print = match f.print {
            Coupon::Fit(_) => Coupon::Fit(self.thickness()),
            other => other,
        };
        ui.row(f.name, |ui, id| {
            let button = 26.0 + ui.spacing().item_spacing.x;
            let side = if was.is_some() { 2.0 * button } else { button };
            ui.spacing_mut().interact_size.x = ui.available_width() - side;
            let now = was.unwrap_or(f.default);
            if let Some(um) = self.mm_box(ui, id, f.about, now, f.range.clone()) {
                to = Some(um);
            }
            if was.is_some()
                && ui
                    .add(IconButton::new(
                        Icon::ARROW_COUNTER_CLOCKWISE,
                        "Not measured",
                    ))
                    .on_hover_text(format!("Back to {} mm: not measured yet", mm(f.default)))
                    .clicked()
            {
                to = None;
            }
            self.test_print_button(ui, f.name, print);
        });
        self.test_print_steps(ui, print);
        if to != was {
            *(f.of)(&mut self.shell) = to;
            io::save_shell(&self.shell);
            self.use_measured_fits();
        }
    }

    /// Saves a test print, with how to print and read it beside it.
    pub(super) fn save_test_print(&mut self, print: Coupon) {
        let dir = std::path::Path::new(&self.export_dir).join("Test prints");
        let dir = dir.display().to_string();
        let saved = ll_engine::coupons::build(print).and_then(|(files, steps)| {
            let mut first = None;
            for (name, bytes) in &files {
                let path = io::write_bytes(&dir, name, bytes)?;
                first.get_or_insert((path, name.clone()));
            }
            let (path, name) = first.ok_or("it has no files")?;
            let words = name.replace(".3mf", ".txt");
            io::write_text(&dir, &words, &(steps.join("\n\n") + "\n"))?;
            Ok((path, name, steps))
        });
        match saved {
            Ok((path, name, steps)) => {
                self.offer(format!("Saved {name}"), Do::Show(path.into()));
                self.prefs.test_print = Some((print, steps));
            }
            Err(e) => self.fail(format!("Couldn't save the test print: {e}")),
        }
    }

    /// The test print that shows how far behind a diffuser the LEDs of
    /// `strip` have to sit.
    pub(super) fn distance_print(strip: Option<&str>) -> Coupon {
        let strip = strip
            .and_then(ll_model::led::strip)
            .filter(|s| s.per_metre > 0);
        Coupon::Distance(strip.map(|s| s.id))
    }

    /// The button beside a setting that saves the test print it's read off.
    pub(super) fn test_print_button(&mut self, ui: &mut Ui, setting: &str, print: Coupon) {
        let name = format!("Save the test print for {}", setting.to_lowercase());
        if ui
            .add(IconButton::new(Icon::DOWNLOAD_SIMPLE, &name))
            .on_hover_text(format!("{name}, for Bambu Studio"))
            .clicked()
        {
            self.save_test_print(print);
        }
    }

    /// How to print and read `print`, under its button once it's been saved.
    pub(super) fn test_print_steps(&mut self, ui: &mut Ui, print: Coupon) {
        let Some((of, steps)) = &self.prefs.test_print else {
            return;
        };
        if *of != print {
            return;
        }
        let words = steps.join("\n\n");
        ui.notice(Tone::Info, words);
        ui.add_space(4.0);
    }

    /// The correction of every estimated time, from one that was timed.
    fn time_prefs(&mut self, ui: &mut Ui) {
        let Some(machine) = self.laser().cloned() else {
            ui.weak("There's no laser profile.");
            return;
        };
        ui.label(theme::small(
            format!(
                "{}: estimates × {:.2}. Time one sheet from Start to done and enter both times, and every estimate is corrected.",
                machine.name,
                f64::from(machine.time_factor_milli) / 1000.0
            ),
            ui,
        ));
        for (label, text) in [
            ("Estimated, min", &mut self.prefs.estimated),
            ("Timed, min", &mut self.prefs.actual),
        ] {
            ui.row(label, |ui, id| {
                ui.field(TextEdit::singleline(text).desired_width(90.0))
                    .labelled_by(id);
            });
        }
        if ui.button("Correct the estimates").clicked() {
            self.prefs.wrong_times = match self.correct_times(&machine) {
                Ok(said) => {
                    self.say(said);
                    None
                }
                Err(e) => Some(e),
            };
        }
        if let Some(e) = &self.prefs.wrong_times {
            ui.notice(Tone::Error, e.as_str());
        }
    }

    fn correct_times(
        &mut self,
        machine: &ll_model::profiles::MachineProfile,
    ) -> Result<String, String> {
        let minutes = |t: &str| t.trim().parse::<f64>().ok();
        let (Some(e), Some(a)) = (minutes(&self.prefs.estimated), minutes(&self.prefs.actual))
        else {
            return Err("Type both times in minutes, e.g. 31 and 38.".to_owned());
        };
        let f = ll_export::time::recalibrate(machine.time_factor_milli, e, a)
            .ok_or("Both times must be more than 0 minutes.")?;
        let mut m = machine.clone();
        m.time_factor_milli = f;
        io::save_machine(&m).map_err(|e| format!("Couldn't save: {e}"))?;
        self.reload_profiles();
        self.prefs.estimated.clear();
        self.prefs.actual.clear();
        Ok(format!(
            "Every time is estimated × {:.2} from now on",
            f64::from(f) / 1000.0
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::window::Window;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::path::Path;

    fn preferences() -> Harness<'static, App> {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1_440.0, 1_400.0))
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        h.state_mut().open_window(Window::Preferences);
        h.run_steps(3);
        h
    }

    #[test]
    fn a_test_print_is_saved_with_how_to_read_it() {
        let mut h = preferences();
        for (name, file, words) in [
            ("comb fit", "print_coupon", "Push a scrap of the ply"),
            ("diffuser", "diffuser_coupon", "the thinnest that hides"),
            ("frame joint", "joint_coupon", "Drop each inner piece's lap"),
            ("m3 insert hole", "hardware_coupon", "heat-set inserts"),
        ] {
            h.get_by_label(&format!("Save the test print for {name}"))
                .click();
            h.run_steps(3);
            let dir = Path::new(&h.state().export_dir).join("Test prints");
            assert!(io::exists(&dir.join(format!("{file}.3mf"))));
            assert!(io::exists(&dir.join(format!("{file}.txt"))));
            assert_eq!(h.state().notices.last(), format!("Saved {file}.3mf"));
            assert!(h.query_by_label_contains(words).is_some(), "{name}'s steps");
        }
    }

    #[test]
    fn a_light_boards_distance_has_its_test_print() {
        use crate::app::{Style, Workspace, new_document};
        let mut h = Harness::builder()
            .with_size(egui::vec2(1_440.0, 1_400.0))
            .build_eframe(|cc| {
                let mut app = App::new(&cc.egui_ctx);
                let wood = ll_gen::recipe::Wood::PLY;
                let mut doc = new_document(3, 160, Style::Lace, false, wood);
                let mut project = (*doc.project).clone();
                let mut piece = (*project.piece).clone();
                piece.make.backlit = true;
                piece.make.backlight_strip = Some("btf-ws2812b-eco-144-ip30".to_owned());
                project.piece = std::sync::Arc::new(piece);
                doc.project = std::sync::Arc::new(project);
                app.open_piece(crate::app::document::Opening::made(doc));
                app.show_workspace(Workspace::Make);
                app
            });
        h.run_steps(4);
        h.get_by_label("Save the test print for board distance")
            .click();
        h.run_steps(3);
        let dir = Path::new(&h.state().export_dir).join("Test prints");
        assert!(io::exists(&dir.join("distance_coupon.3mf")));
        // For the strip that was picked.
        assert!(h.query_by_label_contains("144 LEDs/m, IP30 bare").is_some());
    }

    #[test]
    fn the_look_is_changed_and_kept() {
        let mut h = preferences();
        h.get_by_label("Light").click();
        h.run_steps(2);
        assert_eq!(h.state().shell.theme.as_deref(), Some("light"));
        assert!(!h.ctx.global_style().visuals.dark_mode);
        h.get_by_label("Dark").click();
        h.run_steps(2);
        assert_eq!(h.state().shell.theme.as_deref(), Some("dark"));
        assert!(h.ctx.global_style().visuals.dark_mode);
        h.get_by_label("Interface size").click();
        h.run_steps(2);
        h.get_by_label("125 %").click();
        h.run_steps(2);
        assert_eq!(h.state().shell.scale, Some(125));
        assert!((h.ctx.zoom_factor() - 1.25).abs() < 0.01);
    }
}
