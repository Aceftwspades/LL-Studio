//! First run (UI_DESIGN §4.1): one question per screen, each with why we
//! ask, every step skippable. The answers land in Home's saved state; the
//! wood becomes the material, the thickness and grain go to the engine.

use super::App;
use super::window::dialog;
use super::wood::AIR;
use crate::controls::{Controls, Primary, Radio};
use crate::{io, theme};
use eframe::egui;
use egui::{Align, Label, Layout, Ui};
use ll_model::profiles::Controller;

const STEPS: u8 = 6;
/// The question only a GRBL laser is asked.
const LASER_MODE: u8 = 4;

/// Why a laser can't be picked.
pub(super) const NO_WOOD: &str =
    "No wood has settings for this laser yet: add a wood profile for it to your profile folder";

/// Each question, and why it's asked.
const QUESTIONS: [(&str, &str); STEPS as usize] = [
    (
        "Which laser do you cut with?",
        "Kerf, speeds and cutting times depend on the laser. Other lasers come as profiles in your profile folder.",
    ),
    (
        "Which program sends the files to the laser?",
        "The files and the cutting steps are written for it.",
    ),
    (
        "Do you have air assist?",
        "Lace needs it on through the cut; the steps remind you when you switch it by hand.",
    ),
    (
        "Is laser mode on ($32=1)?",
        "Without it, a GRBL laser pauses at every corner, and lace over-burns there.",
    ),
    (
        "Do you have a 3D printer?",
        "With one, Make offers printed parts (edge combs, diffusers, keyhole inserts, jig corners) and Export writes 3MF files for Bambu Studio. Preferences has small test prints for how well its parts fit: print those first and enter what they show.",
    ),
    (
        "What do you cut?",
        "The checks go by what this wood can hold, and spacers and joints are made to its thickness. No calipers? Leave it at 3 mm. All of it can be changed under Design.",
    ),
];

/// Where a question leads.
enum Go {
    Next,
    Back,
    /// Past the rest of them.
    Out,
}

impl App {
    fn finish_first_run(&mut self) {
        self.first_run_step = 0;
        self.shell.first_run_done = true;
        self.shell.material = Some(self.material.clone());
        io::save_shell(&self.shell);
        self.tell_the_engine();
    }

    /// Asks the next of the setup questions, if they're being asked.
    pub(super) fn first_run(&mut self) {
        let step = self.first_run_step;
        if step == 0 || self.work.asking.is_some() {
            return;
        }
        let mut go = None;
        let title = QUESTIONS[usize::from(step - 1).min(QUESTIONS.len() - 1)];
        let grbl = self
            .laser()
            .is_none_or(|m| m.controller == Controller::Grbl);
        let asked: Vec<u8> = (1..=STEPS).filter(|s| *s != LASER_MODE || grbl).collect();
        let at = asked.iter().position(|s| *s == step).unwrap_or(0);
        // It stays until it's answered or skipped.
        let _away = dialog(&self.ctx.clone(), title.0, |ui| {
            ui.set_width(ui.max_rect().width());
            ui.label(theme::small(
                format!(
                    "Welcome to LL Studio · question {} of {}",
                    at + 1,
                    asked.len()
                ),
                ui,
            ));
            ui.add_space(4.0);
            self.question(ui, step);
            ui.add_space(4.0);
            ui.add(Label::new(theme::small(title.1, ui)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let next = if step == STEPS { "Done" } else { "Next" };
                let r = ui.add(Primary(next));
                // Enter goes on, unless something else was tabbed to.
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if r.clicked() {
                    go = Some(Go::Next);
                }
                if step > 1 && ui.button("Back").clicked() {
                    go = Some(Go::Back);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let skip = ui.button("Skip setup");
                    if skip
                        .on_hover_text(
                            "Everything can be set later: Find a command, Run setup again",
                        )
                        .clicked()
                    {
                        go = Some(Go::Out);
                    }
                });
            });
        });
        match go {
            None => {}
            Some(Go::Back) => self.first_run_step = asked[at.saturating_sub(1)],
            Some(Go::Out) => self.finish_first_run(),
            Some(Go::Next) => {
                if step == 2 {
                    self.shell.set_laser_software(self.software);
                }
                match asked.get(at + 1) {
                    Some(next) => self.first_run_step = *next,
                    None => self.finish_first_run(),
                }
            }
        }
    }

    /// The answers to question `step`.
    fn question(&mut self, ui: &mut Ui, step: u8) {
        match step {
            1 => {
                let now = self.laser().map(|m| m.id.clone());
                for (id, name, ready) in self.lasers() {
                    let on = now.as_ref() == Some(&id);
                    let r = ui.add_enabled(ready, Radio(on, &name));
                    if r.on_disabled_hover_text(NO_WOOD).clicked() && !on {
                        self.use_laser(&id);
                    }
                }
            }
            2 => {
                ui.one_of(&mut self.software, ll_export::adapter::ALL);
            }
            3 => {
                let now = self.shell.air_assist.as_deref().unwrap_or(AIR[1].0);
                let mut to = now;
                if ui.one_of(&mut to, AIR) {
                    self.shell.air_assist = Some(to.to_owned());
                }
            }
            LASER_MODE => {
                ui.label("In LightBurn's Console, type $$ and look for $32=1. If it says $32=0, type $32=1 and press Enter.");
            }
            5 => {
                let mut has = self.has_printer();
                if ui.one_of(&mut has, [(true, "Bambu Lab X2D"), (false, "No printer")]) {
                    self.shell.printer = Some(if has { "x2d" } else { "none" }.to_owned());
                }
            }
            _ => {
                self.wood_row(ui);
                self.board_rows(ui, self.usual_solid());
                self.sheet_row(ui);
                self.bed_notice(ui);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn only_a_grbl_laser_is_asked_about_laser_mode() {
        let asked = |laser: &str| {
            let mut h = Harness::builder()
                .with_size(egui::vec2(1_440.0, 900.0))
                .build_eframe(|cc| App::new(&cc.egui_ctx));
            h.state_mut().use_laser(laser);
            h.state_mut().first_run_step = 1;
            let mut asked = Vec::new();
            while h.state().first_run_step != 0 {
                h.run_steps(2);
                let step = h.state().first_run_step;
                asked.push(step);
                let last = step == STEPS;
                h.get_by_label(if last { "Done" } else { "Next" }).click();
                h.run_steps(2);
                assert!(asked.len() <= usize::from(STEPS), "it ends");
            }
            assert!(h.state().shell.first_run_done);
            asked
        };
        assert_eq!(asked("atomstack-a20-pro"), [1, 2, 3, LASER_MODE, 5, 6]);
        assert_eq!(asked("k40-40w"), [1, 2, 3, 5, 6]);
    }
}
