//! The star-map window (PLAN §4a, M2p): the sky over a place at a moment,
//! from the Bright Star Catalogue file, previewed and exported.

use super::App;
use super::document::{Want, browse_button, path_width};
use super::inlay::{paint_doc, span_of};
use crate::io;
use eframe::egui;
use ll_engine::pipeline::ProfilesIn;
use ll_engine::starmap::MapOptions;
use ll_gen::starmap::{Star, parse_bsc5};

/// A built map: its document and lines, or why not.
type Made = Result<(ll_export::svg::write::Document, Vec<String>), String>;

/// The window's settings.
pub(super) struct StarState {
    pub(super) open: bool,
    pub(super) catalog: String,
    /// The parsed catalogue and the path it came from.
    stars: Option<(String, Result<Vec<Star>, String>)>,
    date: String,
    time: String,
    zone: String,
    lat: f64,
    lon: f64,
    diameter: f64,
    mag: f64,
    min_hole: f64,
    moon: bool,
    lace: bool,
    label: String,
    message: String,
    /// The last result and the settings it came from.
    made: Option<(String, Made)>,
}

impl Default for StarState {
    fn default() -> Self {
        Self {
            open: false,
            catalog: String::new(),
            stars: None,
            date: "2024-06-21".to_owned(),
            time: "22:30".to_owned(),
            zone: "Europe/London".to_owned(),
            lat: 51.5074,
            lon: -0.1278,
            diameter: 200.0,
            mag: 5.0,
            min_hole: 2.8,
            moon: true,
            lace: false,
            label: String::new(),
            message: String::new(),
            made: None,
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a piece's size in µm")]
fn um(mm: f64) -> i32 {
    (mm * 1_000.0).round() as i32
}

impl App {
    fn star_piece(
        &self,
        stars: &[Star],
    ) -> Result<(ll_export::svg::write::Document, Vec<String>), String> {
        let s = &self.stars;
        let when = ll_io::when::local(s.date.trim(), s.time.trim(), s.zone.trim())?;
        let m = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .ok_or("no wood profile")?;
        let p = ProfilesIn::new(m, self.thickness());
        let (doc, mut lines) = ll_engine::starmap::piece(
            stars,
            when.unix,
            (s.lat, s.lon),
            &MapOptions {
                diameter: um(s.diameter),
                rim: if s.lace { 22_000 } else { 12_000 },
                mag: s.mag,
                max_hole: 5_000,
                min_hole: um(s.min_hole),
                moon: s.moon,
                lace: s.lace,
                label: Some(s.label.clone()),
            },
            &p,
        )?;
        lines.insert(0, format!("UTC {} (offset {}).", when.utc, when.offset));
        if let Some(n) = when.note {
            lines.insert(1, n);
        }
        Ok((doc, lines))
    }

    pub(super) fn star_window(&mut self, ctx: &egui::Context) {
        if !self.stars.open {
            return;
        }
        let path = self.stars.catalog.trim().to_owned();
        if !path.is_empty() && self.stars.stars.as_ref().is_none_or(|(p, _)| *p != path) {
            let r = io::read_text(&path).and_then(|t| {
                let s = parse_bsc5(&t);
                if s.len() < 1_000 {
                    Err(format!(
                        "{path} isn't the BSC5 `catalog` file ({} stars read)",
                        s.len()
                    ))
                } else {
                    Ok(s)
                }
            });
            self.stars.stars = Some((path, r));
        }
        let s = &self.stars;
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            s.catalog,
            s.label,
            s.date,
            s.time,
            s.zone,
            s.lat,
            s.lon,
            s.diameter,
            s.mag,
            s.min_hole,
            s.moon,
            s.lace,
            self.material,
            self.thickness()
        );
        if self.stars.made.as_ref().is_none_or(|(k, _)| *k != key) {
            let r = match &self.stars.stars {
                Some((_, Ok(st))) => Some(self.star_piece(st)),
                Some((_, Err(e))) => Some(Err(e.clone())),
                None => None,
            };
            self.stars.made = r.map(|r| (key, r));
        }
        let mut open = true;
        let mut export = false;
        let mut browse = false;
        egui::Window::new("Star map")
            .open(&mut open)
            .default_width(720.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(280.0);
                        let s = &mut self.stars;
                        let text = |ui: &mut egui::Ui, label: &str, v: &mut String, hint: &str, hover: &str| {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(170.0))
                                    .labelled_by(l)
                                    .on_hover_text(hover);
                            });
                        };
                        ui.horizontal(|ui| {
                            let l = ui.label("Catalogue").id;
                            ui.add(
                                egui::TextEdit::singleline(&mut s.catalog)
                                    .hint_text("BSC5 `catalog` file")
                                    .desired_width(path_width(170.0)),
                            )
                            .labelled_by(l)
                            .on_hover_text("The Yale Bright Star Catalogue's `catalog` file, from VizieR (V/50)");
                            browse = browse_button(ui);
                        });
                        text(ui, "Date", &mut s.date, "YYYY-MM-DD", "The local date");
                        text(ui, "Time", &mut s.time, "HH:MM", "The local time");
                        text(ui, "Time zone", &mut s.zone, "Europe/London", "The IANA name for the place: it knows its past clock changes");
                        let num = |ui: &mut egui::Ui, label: &str, v: &mut f64, r: (f64, f64), speed: f64, suffix: &str| {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                ui.add(egui::DragValue::new(v).range(r.0..=r.1).speed(speed).suffix(suffix))
                                    .labelled_by(l);
                            });
                        };
                        num(ui, "Latitude", &mut s.lat, (-90.0, 90.0), 0.01, "°");
                        num(ui, "Longitude", &mut s.lon, (-180.0, 180.0), 0.01, "° (east +)");
                        num(ui, "Diameter", &mut s.diameter, (80.0, 290.0), 1.0, " mm");
                        num(ui, "Faintest star", &mut s.mag, (1.0, 6.5), 0.05, " mag");
                        num(ui, "Smallest hole", &mut s.min_hole, (0.8, 5.0), 0.05, " mm");
                        ui.checkbox(&mut s.moon, "Moon phase in the rim");
                        ui.checkbox(&mut s.lace, "Lace rim");
                        text(ui, "Label", &mut s.label, "a name or a date", "Engraved along the bottom of the rim");
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(matches!(s.made, Some((_, Ok(_)))), egui::Button::new("Export"))
                            .on_hover_text("Write starmap.svg to a folder of its own in the LL Studio folder")
                            .clicked()
                        {
                            export = true;
                        }
                        if !s.message.is_empty() {
                            ui.label(&s.message);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| match &self.stars.made {
                        Some((_, Ok((doc, lines)))) => {
                            paint_doc(ui, doc, "", span_of(doc));
                            for l in lines {
                                ui.label(l);
                            }
                        }
                        Some((_, Err(e))) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        None => {
                            ui.label("Give the catalogue file: the Yale Bright Star Catalogue's `catalog` from VizieR (V/50).");
                        }
                    });
                });
            });
        if export && let Some((_, Ok((doc, _)))) = &self.stars.made {
            // Named after its label, or its night.
            let s = &self.stars;
            let of = if s.label.trim().is_empty() {
                format!("{} {}", s.date.trim(), s.time.trim())
            } else {
                s.label.trim().to_owned()
            };
            let mut out = io::export_for(&self.export_dir, &format!("Star map {of}"));
            let mut failed = None;
            for (suffix, d) in ll_export::adapter::files(doc, self.software) {
                let file = if suffix.is_empty() {
                    "starmap.svg".to_owned()
                } else {
                    format!("starmap_{suffix}.svg")
                };
                if let Err(e) = io::export_sheet(&mut out, &file, &d) {
                    failed = Some(e);
                    break;
                }
            }
            self.stars.message = failed.unwrap_or_else(|| io::finished(out, "Wrote starmap.svg"));
        }
        self.stars.open = open;
        if browse {
            self.want = Some(Want::Stars);
        }
    }
}
