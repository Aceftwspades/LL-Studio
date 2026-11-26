//! The test-cut results form (UI_DESIGN §3.6): the same readings as
//! `ll-cli test-cut form`, typed in mm, with a live before → after preview,
//! saved to the user's profile folder as a tested material.
//!
//! The readings go through `ll_model::calibration::sheet::parse` (the same
//! parser and messages as the CLI) and `calibration::apply`.

use eframe::egui;
use ll_model::calibration::{Applied, apply, sheet};
use ll_model::profiles::MaterialProfile;
use std::collections::BTreeMap;

/// (sheet name, label) rows, grouped under a heading.
const GROUPS: [(&str, &[(&str, &str)]); 6] = [
    (
        "1 Kerf squares, left = hole cut (X = left-right on the bed, Y = front-back)",
        &[
            ("holes_x_part", "X: dropped square, outside jaws"),
            ("holes_x_hole_top", "X: opening just below the top"),
            ("holes_x_hole_back", "X: opening from the back"),
            ("holes_y_part", "Y: dropped square, outside jaws"),
            ("holes_y_hole_top", "Y: opening just below the top"),
            ("holes_y_hole_back", "Y: opening from the back"),
        ],
    ),
    (
        "1 Kerf squares, right = outline cut",
        &[
            ("outlines_x_part", "X: dropped square"),
            ("outlines_x_hole_top", "X: opening, top"),
            ("outlines_x_hole_back", "X: opening, back"),
            ("outlines_y_part", "Y: dropped square"),
            ("outlines_y_hole_top", "Y: opening, top"),
            ("outlines_y_hole_back", "Y: opening, back"),
        ],
    ),
    (
        "No calipers? 9 Kerf comb gaps, or 2 the tightest peg slot",
        &[
            ("comb_gap_bottom", "comb gap, bottom face"),
            ("comb_gap_top", "comb gap, top face"),
            ("peg_slot", "peg slot (A, B, C or D)"),
        ],
    ),
    (
        "8 Serpentine: where it cut through everywhere",
        &[("speed", "speed, mm/s"), ("passes", "passes")],
    ),
    (
        "4 Walls: thinnest that survived",
        &[
            ("wall_along_grain", "along the grain"),
            ("wall_across_grain", "across the grain"),
        ],
    ),
    (
        "3 Holes",
        &[("smallest_hole", "smallest that dropped out, Ø")],
    ),
];

/// What the form wants done this frame.
pub(crate) enum Action {
    /// Nothing yet.
    None,
    /// Close without saving.
    Close,
    /// Save this profile.
    Save(MaterialProfile),
}

/// Open form state.
pub(crate) struct ResultsForm {
    values: BTreeMap<&'static str, String>,
    date: String,
}

impl ResultsForm {
    /// An empty form dated `date` (`YYYY-MM-DD`).
    pub(crate) fn new(date: String) -> Self {
        Self {
            values: BTreeMap::new(),
            date,
        }
    }

    /// The readings as a results sheet (only filled rows).
    fn sheet(&self) -> String {
        self.values
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| format!("{k} = {}\n", v.trim()))
            .collect()
    }

    /// The preview: the applied profile, or what's wrong.
    pub(crate) fn preview(&self, profile: &MaterialProfile) -> Result<Applied, Vec<String>> {
        let readings = sheet::parse(&self.sheet())?;
        apply(profile, &readings, &self.date)
    }

    #[cfg(test)]
    pub(crate) fn set(&mut self, key: &'static str, v: &str) {
        self.values.insert(key, v.to_owned());
    }

    /// Draws the window for `profile`.
    pub(crate) fn show(&mut self, ctx: &egui::Context, profile: &MaterialProfile) -> Action {
        let mut action = Action::None;
        let mut open = true;
        egui::Window::new(format!("Test-cut results · {}", profile.name))
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.label("Values in mm. Leave blank anything you didn't measure: it keeps its current value.");
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for (heading, rows) in GROUPS {
                        ui.strong(heading);
                        egui::Grid::new(heading).num_columns(2).show(ui, |ui| {
                            for (key, label) in rows {
                                let l = ui.label(*label).id;
                                let v = self.values.entry(key).or_default();
                                ui.add(egui::TextEdit::singleline(v).desired_width(80.0))
                                    .labelled_by(l);
                                ui.end_row();
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let l = ui.label("Test date").id;
                    ui.add(egui::TextEdit::singleline(&mut self.date).desired_width(100.0))
                        .labelled_by(l);
                });
                let preview = self.preview(profile);
                match &preview {
                    Ok(a) => {
                        ui.label("Before → after:");
                        for c in &a.changes {
                            ui.label(format!("  {c}"));
                        }
                        for n in &a.notes {
                            ui.label(format!("Note: {n}"));
                        }
                    }
                    Err(problems) => {
                        for p in problems {
                            ui.colored_label(egui::Color32::from_rgb(0xc0, 0x30, 0x30), p);
                        }
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        action = Action::Close;
                    }
                    let save = ui.add_enabled(
                        preview.is_ok(),
                        egui::Button::new(format!("Save to {}", profile.name)),
                    );
                    if save.clicked()
                        && let Ok(a) = preview
                    {
                        action = Action::Save(a.profile);
                    }
                });
            });
        if !open {
            action = Action::Close;
        }
        action
    }
}
