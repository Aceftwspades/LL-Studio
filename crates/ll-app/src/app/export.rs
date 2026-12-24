//! The Export panel (UI_DESIGN §4.6): what's in the way, the laser software,
//! where the files go and which are written, and the one Export button.

use super::{App, Screen, View, document};
use crate::controls::{Controls, Primary, Tone};
use crate::icon::Icon;
use crate::{controls, io};
use eframe::egui;
use egui::{Button, DragValue, Label, TextEdit, Ui};
use ll_model::edit::Edit;

impl App {
    pub(super) fn export_panel(&mut self, ui: &mut Ui) {
        self.bed_notice(ui);
        self.in_the_way(ui);
        ui.section("Files", true, |ui| self.file_rows(ui));
        ui.section("Also write", true, |ui| {
            ui.check(&mut self.export_lbrn2, "LightBurn projects").on_hover_text(
                "Each sheet as a LightBurn project too (.lbrn2): layers 00–03 with the wood's speed, passes and starting powers (100 % cut, 15 % score, 20 % engrave) to check in LightBurn",
            );
            ui.check(&mut self.export_gcode, "G-code").on_hover_text(
                "Each sheet as GRBL G-code too (.gcode): laser off on every travel, dynamic power, starting settings. Run it once at power 0 (a dry run) before cutting",
            );
            ui.check(&mut self.mockup_on_export, "Mock-up picture").on_hover_text(
                "A 2400 × 1800 picture of the piece in 3D (.png), with the sheets",
            );
        });
        ui.add_space(2.0);
        let r = ui.add_enabled(!self.work.newer, Primary("Export sheets"));
        if r.on_hover_text(
            "The cut files, one for each sheet, front layer first, the assembly sheet and the printed parts. Exporting again replaces the last export; files of your own in the folder stay",
        )
        .on_disabled_hover_text("Saved by a newer LL Studio: update LL Studio to export it")
        .clicked()
        {
            self.export_sheets();
        }
        for line in &self.exported {
            ui.add(Label::new(line).wrap());
        }
        ui.add_space(4.0);
        let steps = (
            Icon::LIST_CHECKS.atom(controls::BESIDE),
            "The steps at the laser",
        );
        if ui
            .add(Button::new(steps))
            .on_hover_text("Cut it: the settings for each layer, and the sheets in order")
            .clicked()
        {
            self.view = View::CutIt;
        }
    }

    /// The errors and notes that would stop the export.
    fn in_the_way(&mut self, ui: &mut Ui) {
        let (errors, notes) = self.found();
        let (tone, words) = match (errors, notes) {
            (0, 0) => return,
            (0, n) => (
                Tone::Warning,
                format!(
                    "{} to look at first: accept the ones you're happy to cut as they are.",
                    ll_model::words::count(n, "note")
                ),
            ),
            (n, _) => (
                Tone::Error,
                format!("{} to fix first.", ll_model::words::count(n, "error")),
            ),
        };
        ui.notice(tone, words);
        ui.horizontal(|ui| {
            if ui
                .button("Show the checks")
                .on_hover_text("On the right, under the layers")
                .clicked()
            {
                self.show_checks();
            }
            if errors == 0
                && ui
                    .button("Accept them all")
                    .on_hover_text("Cut the piece as it is: accepts every note on it")
                    .clicked()
            {
                self.accept_all();
            }
        });
        ui.add_space(4.0);
    }

    /// The laser software, the folder, and how many copies.
    fn file_rows(&mut self, ui: &mut Ui) {
        ui.row("Laser software", |ui, id| {
            self.software_pick(ui, id);
        });
        let to = io::export_for(&self.export_dir, &self.title());
        let to = to.dir();
        ui.row("Folder", |ui, _| {
            // The piece's own; the one that's in is in Preferences.
            let name = to.file_name().map(|n| n.to_string_lossy().into_owned());
            let there = io::exists(to);
            let room = ui.available_width() - if there { 70.0 } else { 0.0 };
            ui.scope(|ui| {
                ui.set_max_width(room);
                ui.add(Label::new(name.unwrap_or_default()).truncate())
                    .on_hover_text(format!(
                        "{}\nThis piece's own folder. The LL Studio folder it's in is in Preferences",
                        to.display()
                    ));
            });
            if there
                && ui.button("Show").on_hover_text("Open the folder").clicked()
                && let Err(e) = io::reveal(&to.join("00_mandala_assembly.html"))
            {
                self.fail(e);
            }
        });
        if self.doc.project.piece.layers.len() != 1 {
            return;
        }
        ui.row("Copies", |ui, id| {
            let v = DragValue::new(&mut self.copies).range(1..=200);
            ui.add_enabled_ui(self.names_path.trim().is_empty(), |ui| {
                ui.num(v)
                    .labelled_by(id)
                    .on_hover_text("How many to nest on the sheets (an ornament set)")
                    .on_disabled_hover_text("One for each name in the list below");
            });
        });
        ui.row("Names", |ui, id| {
            let wide = document::path_width(ui.available_width());
            let e = TextEdit::singleline(&mut self.names_path)
                .hint_text("a list, if you like")
                .desired_width(wide);
            ui.field(e).labelled_by(id).on_hover_text("A CSV with a name in each row (the first column, or the one headed `name`): one copy for each, its name engraved along the bottom of its rim");
            self.browse(ui, document::Want::Names);
        });
    }

    /// The printer's fits as they were last measured (Preferences) go into
    /// the piece, if it was made with others.
    pub(super) fn use_measured_fits(&mut self) {
        if self.screen != Screen::Editor || self.work.newer {
            return;
        }
        let piece = std::sync::Arc::clone(&self.doc.project.piece);
        let mut m = piece.make.clone();
        self.settle(&mut m, &piece);
        if m != piece.make {
            self.send_edit(Edit::SetMake(Box::new(m)));
        }
    }
}
