//! Home (UI_DESIGN §3.5): New piece and Open, Your first cut, your projects
//! (the ones opened lately and the ones in the LL Studio folder, newest
//! first), samples, pending test cuts and your setup.

use super::document::{Leave, Opening, age};
use super::tools::Tool;
use super::window::Window;
use super::wood::sheet_words;
use super::{App, Style, new_document};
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

impl App {
    /// Opens a sample: a copy to change, with nothing to save until it is.
    fn open_sample(&mut self, s: (&str, Style, u32, i32, bool)) {
        let mut doc = new_document(s.2, s.3, s.1, s.4, self.wood());
        std::sync::Arc::make_mut(&mut doc.project).name = s.0.to_owned();
        self.open_piece(Opening::sample(doc));
    }

    fn tested(&self) -> bool {
        self.profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .is_some_and(|m| matches!(m.calibration, Calibration::Tested(_)))
    }

    pub(super) fn home(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading("LL Studio");
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("New piece…")
                .on_hover_text("Choose a style, shape, size and layers")
                .clicked()
            {
                self.open_window(Window::NewPiece);
            }
            if ui
                .button("Open…")
                .on_hover_text("Open a project (.llproj); you can also drop one on the window")
                .clicked()
            {
                self.open();
            }
            ui.separator();
            for (w, name, about) in [
                (
                    Window::StreetMap,
                    "Street map…",
                    "A layered map of a place's roads from an OpenStreetMap export (.osm): the main roads at the front, lakes and rivers through the back",
                ),
                (
                    Window::Import,
                    "Import layers…",
                    "A layered piece from your own SVG drawing (Inkscape or Illustrator layers, or a file for each layer), cut as drawn",
                ),
            ] {
                if ui.button(name).on_hover_text(about).clicked() {
                    self.open_window(w);
                }
            }
            for t in Tool::ALL {
                if ui.button(t.name()).on_hover_text(t.about()).clicked() {
                    self.leave_for(Leave::Tool(t));
                }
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
                                self.offer(
                                    format!(
                                        "Wrote the test cut, and what to measure next to it. Cut it in {}, then enter the results here.",
                                        ll_export::adapter::name(self.software)
                                    ),
                                    super::notices::Do::Show(path.into()),
                                );
                            }
                            Err(e) => self.fail(e),
                        }
                    }
                    ui.separator();
                    ui.label("2 A one-sheet piece");
                    if ui.button(FIRST_PIECE.0).clicked() {
                        self.open_sample(FIRST_PIECE);
                    }
                    ui.separator();
                    ui.label("3 The 7-layer mandala");
                    if ui.button("Open it").clicked() {
                        self.open_sample(SAMPLES[0]);
                    }
                });
            });
            ui.add_space(12.0);
        }

        ui.columns(2, |cols| {
            cols[0].strong("YOUR PROJECTS");
            let found = io::list_projects(&self.export_dir, &self.shell.recent, 8);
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
                            .on_hover_text(f.path.display().to_string())
                            .clicked()
                    })
                    .inner;
                if clicked {
                    self.open_file(&f.path);
                }
            }
            cols[1].strong("SAMPLES");
            for s in SAMPLES {
                if cols[1].horizontal(|ui| ui.button(s.0).clicked()).inner {
                    self.open_sample(s);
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
                self.enter_results();
            }
            cols[1].strong("YOUR SETUP");
            let b = self.profiles.as_ref();
            let machine = self
                .laser()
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
            cols[1].label(format!("Sheets: {}", sheet_words(self.sheet())));
            cols[1].label("Files go to:");
            cols[1]
                .add(egui::Label::new(egui::RichText::new(&self.export_dir).weak()).truncate())
                .on_hover_text(&self.export_dir);
            if cols[1]
                .horizontal(|ui| ui.button("Preferences").clicked())
                .inner
            {
                self.open_window(Window::Preferences);
            }
        });
    }
}
