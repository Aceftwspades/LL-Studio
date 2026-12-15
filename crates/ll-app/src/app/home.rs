//! Home (UI_DESIGN §3.5): New piece and Open, Your first cut, your projects
//! (the `.llproj` files in the export folder, newest first), samples,
//! pending test cuts and your setup.

use super::{App, Screen, Style, new_document};
use crate::io;
use eframe::egui;
use ll_model::profiles::Calibration;

/// A sample piece: (title, style, layers, diameter mm, glued).
const SAMPLES: [(&str, Style, u32, i32, bool); 5] = [
    ("7-layer spaced mandala", Style::Lace, 7, 260, false),
    ("7-layer rosette mandala", Style::Rosette, 7, 260, false),
    (
        "7-layer Islamic star mandala",
        Style::Islamic,
        7,
        260,
        false,
    ),
    (
        "7-layer glued aligned mandala",
        Style::Aligned,
        7,
        260,
        true,
    ),
    ("5-layer vortex", Style::Vortex, 5, 220, false),
];

/// Your first cut ②: a small mandala that fits one sheet.
const FIRST_PIECE: (&str, Style, u32, i32, bool) =
    ("3-layer mandala, 160 mm", Style::Lace, 3, 160, false);

fn age(min: u64) -> String {
    match min {
        0..=1 => "just now".to_owned(),
        2..=59 => format!("{min} min ago"),
        60..=1_439 => format!("{} h ago", min / 60),
        _ => format!("{} days ago", min / 1_440),
    }
}

impl App {
    /// Opens a sample as an untitled copy.
    fn open_sample(&mut self, ctx: &egui::Context, s: (&str, Style, u32, i32, bool)) {
        let mut doc = new_document(s.2, s.3, s.1, s.4, self.wood());
        let mut project = (*doc.project).clone();
        project.name = s.0.to_owned();
        doc.project = std::sync::Arc::new(project);
        self.start_with(ctx, doc);
        self.claim_new(io::now_ms());
        self.screen = Screen::Editor;
        self.message.clear();
    }

    fn open_path(&mut self, ctx: &egui::Context, path: &str) {
        match io::open_project(path) {
            Ok(loaded) => {
                let read_only = loaded.readability == ll_model::format::Readability::NewerReadOnly;
                self.start_with(ctx, loaded.document);
                self.saved_rev = Some(self.rev);
                self.claim_new(io::now_ms());
                self.screen = Screen::Editor;
                self.message = if read_only {
                    "Opened a file from a newer LL Studio: look, but update to export.".to_owned()
                } else {
                    format!("Opened {path}")
                };
            }
            Err(e) => self.message = e,
        }
    }

    fn tested(&self) -> bool {
        self.profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .is_some_and(|m| matches!(m.calibration, Calibration::Tested(_)))
    }

    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(8.0);
        ui.heading("LL Studio");
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .button("New piece…")
                .on_hover_text("Choose a style, shape, size and layers")
                .clicked()
            {
                self.new_open = true;
            }
            if ui
                .button("Name sign…")
                .on_hover_text("Words on a plate, stencil-cut or engraved, with hang holes")
                .clicked()
            {
                self.sign.open = true;
            }
            if ui
                .button("Street map…")
                .on_hover_text("A layered map of a place's roads from an OpenStreetMap export (.osm): the main roads at the front, lakes and rivers through the back")
                .clicked()
            {
                self.map.open = true;
            }
            if ui
                .button("Import layers…")
                .on_hover_text("A layered piece from your own SVG drawing (Inkscape or Illustrator layers, or a file per layer), cut as drawn")
                .clicked()
            {
                self.import.open = true;
            }
            if ui
                .button("Star map…")
                .on_hover_text("The night sky over a place at a moment, stars as holes")
                .clicked()
            {
                self.stars.open = true;
            }
            if ui
                .button("Sound wave…")
                .on_hover_text("A voice memo or song as a sound wave, cut in one piece")
                .clicked()
            {
                self.wave.open = true;
            }
            if ui
                .button("Inlay…")
                .on_hover_text("A motif from an SVG inlaid in a board: pockets in one wood, mirrored inserts from another")
                .clicked()
            {
                self.inlay.open = true;
            }
            if ui
                .button("Lamp shade…")
                .on_hover_text("A lamp shade from flexure panels: cylinder, tapered or prism, with its rings and the bulb clearance checked")
                .clicked()
            {
                self.lamp.open = true;
            }
            if ui
                .button("Tile panel…")
                .on_hover_text("A wall-art panel of Penrose tiles, a pattern that never repeats: every edge cut once for the tiles either side, and a back board")
                .clicked()
            {
                self.tiles.open = true;
            }
            let l = ui.label("Open").id;
            ui.add(
                egui::TextEdit::singleline(&mut self.open_text)
                    .hint_text("path to a .llproj file")
                    .desired_width(320.0),
            )
            .labelled_by(l);
            if ui.button("Open").clicked() {
                let p = self.open_text.trim().to_owned();
                self.open_path_now(&ctx, &p);
            }
        });
        ui.add_space(12.0);

        if !self.shell.first_cut_dismissed {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("YOUR FIRST CUT");
                    if ui.small_button("Dismiss").clicked() {
                        self.shell.first_cut_dismissed = true;
                        io::save_shell(&self.shell);
                    }
                });
                ui.horizontal(|ui| {
                    let done = self.tested();
                    ui.label(if done {
                        "1 Test cut: done"
                    } else {
                        "1 Test cut (about 8 min)"
                    });
                    if !done && ui.button("Save test file").clicked() {
                        match io::write_test_cut(&self.export_dir) {
                            Ok(path) => {
                                let entry = (self.material.clone(), io::today());
                                if !self.shell.pending_tests.contains(&entry) {
                                    self.shell.pending_tests.push(entry);
                                    io::save_shell(&self.shell);
                                }
                                self.message = format!(
                                    "Wrote {path} and what to measure next to it. Cut it in {}, then Enter results here.",
                                    ll_export::adapter::name(self.software)
                                );
                            }
                            Err(e) => self.message = e,
                        }
                    }
                    ui.separator();
                    ui.label("2 A one-sheet piece");
                    if ui.button(FIRST_PIECE.0).clicked() {
                        self.open_sample(&ctx, FIRST_PIECE);
                    }
                    ui.separator();
                    ui.label("3 The 7-layer mandala");
                    if ui.button("Open it").clicked() {
                        self.open_sample(&ctx, SAMPLES[0]);
                    }
                });
            });
            ui.add_space(12.0);
        }

        ui.columns(2, |cols| {
            cols[0].strong("YOUR PROJECTS");
            let found = io::list_projects(&self.export_dir, 8);
            if found.is_empty() {
                cols[0].label("None yet: start from a sample.");
                cols[0]
                    .add(egui::Label::new(egui::RichText::new(&self.export_dir).weak()).truncate())
                    .on_hover_text(&self.export_dir);
            }
            for f in found {
                let clicked = cols[0]
                    .horizontal(|ui| {
                        ui.button(format!("{} · {}", f.name, age(f.age_min)))
                            .on_hover_text(&f.path)
                            .clicked()
                    })
                    .inner;
                if clicked {
                    self.open_path_now(&ctx, &f.path);
                }
            }
            cols[1].strong("SAMPLES");
            for s in SAMPLES {
                if cols[1].horizontal(|ui| ui.button(s.0).clicked()).inner {
                    self.open_sample(&ctx, s);
                }
            }
        });
        ui.add_space(12.0);

        ui.columns(2, |cols| {
            cols[0].strong("PENDING TEST CUTS");
            if self.shell.pending_tests.is_empty() {
                cols[0].label("None.");
            }
            let mut enter = None;
            for (id, date) in &self.shell.pending_tests {
                let name = self
                    .profiles
                    .as_ref()
                    .and_then(|b| b.material(id))
                    .map_or(id.clone(), |m| m.name.clone());
                cols[0].horizontal(|ui| {
                    ui.label(format!("{name} test cut, saved {date}"));
                    if ui.button("Enter results").clicked() {
                        enter = Some(id.clone());
                    }
                });
            }
            if let Some(id) = enter {
                self.material = id;
                self.send_profiles();
                self.results = Some(crate::results_form::ResultsForm::new(io::today()));
            }
            cols[1].strong("YOUR SETUP");
            let b = self.profiles.as_ref();
            let machine = b
                .and_then(|b| b.machine(ll_export::builtins::DEFAULT_MACHINE))
                .map_or("no laser profile".to_owned(), |m| m.name.clone());
            let material = b
                .and_then(|b| b.material(&self.material))
                .map(|m| {
                    let state = match &m.calibration {
                        Calibration::Tested(d) => format!("tested {d}"),
                        Calibration::Estimated => "estimated".to_owned(),
                    };
                    format!("{} ({state})", m.name)
                })
                .unwrap_or_default();
            cols[1].label(format!(
                "{machine} · {}",
                ll_export::adapter::name(self.software)
            ));
            cols[1].label(material);
            cols[1].label("Sheets: 12 × 12 in");
            cols[1].label("Files go to:");
            cols[1]
                .add(egui::Label::new(egui::RichText::new(&self.export_dir).weak()).truncate())
                .on_hover_text(&self.export_dir);
            if cols[1]
                .horizontal(|ui| ui.button("Preferences").clicked())
                .inner
            {
                self.prefs.open = true;
            }
        });
        ui.add_space(8.0);
        ui.label(&self.message);
    }

    fn open_path_now(&mut self, ctx: &egui::Context, path: &str) {
        if path.is_empty() {
            self.message = "Type the path of a .llproj file first.".to_owned();
        } else {
            self.open_path(ctx, path);
        }
    }
}
