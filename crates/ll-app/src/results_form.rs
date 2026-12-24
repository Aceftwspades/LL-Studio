//! The test-cut results form (UI_DESIGN §3.6): the same readings as
//! `ll-cli test-cut form`, typed in mm, with what they change shown as
//! they're typed, saved to the user's profile folder as a tested material.
//!
//! The readings go through `ll_model::calibration::sheet::parse` (the same
//! parser and messages as the CLI) and `calibration::apply`.

use crate::controls::{Controls, Tone};
use crate::theme;
use eframe::egui;
use egui::{Grid, Label, TextEdit, Ui};
use ll_model::calibration::{Applied, apply, sheet};
use ll_model::profiles::MaterialProfile;
use std::collections::BTreeMap;

/// A part of the test cut: its number and name on the sheet, what to know
/// about measuring it, and its readings (sheet name, label).
struct Part {
    name: &'static str,
    about: &'static str,
    rows: &'static [(&'static str, &'static str)],
}

const PARTS: [Part; 6] = [
    Part {
        name: "1 · Kerf squares, the left ones",
        about: "Cut as holes. X is left to right on the bed, Y front to back. Measure a square with the outside jaws, and an opening with the inside jaws just below the face.",
        rows: &[
            ("holes_x_part", "X: the square that dropped out"),
            ("holes_x_hole_top", "X: the opening, at the top"),
            ("holes_x_hole_back", "X: the opening, at the back"),
            ("holes_y_part", "Y: the square that dropped out"),
            ("holes_y_hole_top", "Y: the opening, at the top"),
            ("holes_y_hole_back", "Y: the opening, at the back"),
        ],
    },
    Part {
        name: "1 · Kerf squares, the right ones",
        about: "Cut as outlines, measured the same way.",
        rows: &[
            ("outlines_x_part", "X: the square that dropped out"),
            ("outlines_x_hole_top", "X: the opening, at the top"),
            ("outlines_x_hole_back", "X: the opening, at the back"),
            ("outlines_y_part", "Y: the square that dropped out"),
            ("outlines_y_hole_top", "Y: the opening, at the top"),
            ("outlines_y_hole_back", "Y: the opening, at the back"),
        ],
    },
    Part {
        name: "9 or 2 · No calipers?",
        about: "The kerf comb's gaps (9), or the tightest peg slot (2), do instead of the squares.",
        rows: &[
            ("comb_gap_bottom", "Comb gap, bottom face"),
            ("comb_gap_top", "Comb gap, top face"),
            ("peg_slot", "Peg slot: A, B, C or D"),
        ],
    },
    Part {
        name: "8 · Serpentine",
        about: "The fastest line that cut through everywhere.",
        rows: &[("speed", "Speed, mm/s"), ("passes", "Passes")],
    },
    Part {
        name: "4 · Walls",
        about: "The thinnest that survived.",
        rows: &[
            ("wall_along_grain", "Along the grain"),
            ("wall_across_grain", "Across the grain"),
        ],
    },
    Part {
        name: "3 · Holes",
        about: "",
        rows: &[("smallest_hole", "The smallest that dropped out, Ø")],
    },
];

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

    /// Draws the readings, and what they change in `profile`.
    pub(crate) fn body(&mut self, ui: &mut Ui, profile: &MaterialProfile) {
        ui.label("In mm. Leave out what you didn't measure: it keeps the value it has.");
        ui.row("Test date", |ui, id| {
            ui.field(TextEdit::singleline(&mut self.date).desired_width(110.0))
                .labelled_by(id);
        });
        for p in &PARTS {
            ui.section(p.name, true, |ui| {
                if !p.about.is_empty() {
                    ui.add(Label::new(theme::small(p.about, ui)).wrap());
                }
                Grid::new(p.name)
                    .num_columns(2)
                    .min_col_width(240.0)
                    .show(ui, |ui| {
                        for (key, label) in p.rows {
                            let l = ui.label(*label).id;
                            let v = self.values.entry(key).or_default();
                            ui.field(TextEdit::singleline(v).desired_width(90.0))
                                .labelled_by(l);
                            ui.end_row();
                        }
                    });
            });
        }
        match self.preview(profile) {
            Ok(a) if a.changes.is_empty() => {}
            Ok(a) => {
                ui.section("What changes", true, |ui| {
                    for c in &a.changes {
                        ui.label(c.to_string());
                    }
                    for n in &a.notes {
                        ui.notice(Tone::Info, n.as_str());
                    }
                });
            }
            Err(problems) => {
                for p in problems {
                    ui.notice(Tone::Error, p);
                }
            }
        }
    }
}
