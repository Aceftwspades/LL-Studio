//! The star map (PLAN §4a, M2p): the sky over a place at a moment, from the
//! Bright Star Catalogue's file.

use super::App;
use super::document::Want;
use super::tools::{Made, Not, Thing, file_row, um};
use crate::controls::{Controls, amount};
use crate::io;
use eframe::egui;
use egui::{TextEdit, Ui};
use ll_engine::starmap::MapOptions;
use ll_gen::starmap::{Star, parse_bsc5};

/// Its settings.
pub(super) struct StarState {
    /// The catalogue's file, and the stars read from it.
    pub(super) path: String,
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
}

impl Default for StarState {
    fn default() -> Self {
        Self {
            path: String::new(),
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
        }
    }
}

impl StarState {
    pub(super) fn key(&self) -> String {
        let when = (&self.path, &self.date, &self.time, &self.zone);
        let sky = (self.lat, self.lon, self.mag, self.min_hole, self.diameter);
        format!(
            "{:?}",
            (
                when,
                sky,
                self.moon,
                self.lace,
                &self.label,
                self.stars.is_some()
            )
        )
    }
}

/// The stars in the catalogue at `path`.
fn read(path: &str) -> Result<Vec<Star>, String> {
    let stars = parse_bsc5(&io::read_text(path)?);
    if stars.len() < 1_000 {
        return Err(format!(
            "{path} isn't the Bright Star Catalogue's `catalog` file ({} stars read).",
            stars.len()
        ));
    }
    Ok(stars)
}

impl App {
    pub(super) fn star_settings(&mut self, ui: &mut Ui) {
        let s = &mut self.stars;
        let browse = file_row(
            ui,
            (
                "Star catalogue",
                "The BSC5 catalog file",
                "The Yale Bright Star Catalogue's file called catalog, from VizieR (V/50)",
            ),
            &mut s.path,
        );
        let text = |ui: &mut Ui, label: &str, v: &mut String, hint: &str, about: &str| {
            ui.row(label, |ui, id| {
                ui.field(TextEdit::singleline(v).hint_text(hint))
                    .labelled_by(id)
                    .on_hover_text(about);
            });
        };
        ui.section("The sky", true, |ui| {
            text(ui, "Date", &mut s.date, "YYYY-MM-DD", "The date there");
            text(ui, "Time", &mut s.time, "HH:MM", "The time there, by the clock");
            text(
                ui,
                "Time zone",
                &mut s.zone,
                "Europe/London",
                "The place's name in the IANA list, such as America/New_York: it knows when the clocks changed",
            );
            let north = ("Latitude", "Degrees north of the equator; south is negative");
            amount(ui, north, &mut s.lat, -90.0..=90.0, (4, "°"));
            let east = ("Longitude", "Degrees east of Greenwich; west is negative");
            amount(ui, east, &mut s.lon, -180.0..=180.0, (4, "°"));
            let faint = (
                "Faintest star",
                "Its magnitude: 4 leaves the constellations, 6 is all you see on a dark night",
            );
            amount(ui, faint, &mut s.mag, 1.0..=6.5, (2, " mag"));
        });
        ui.section("The map", true, |ui| {
            let size = ("Diameter", "The map's size, rim and all");
            amount(ui, size, &mut s.diameter, 80.0..=290.0, (1, " mm"));
            let hole = (
                "Smallest hole",
                "The faintest stars' holes; the brightest are 5 mm",
            );
            amount(ui, hole, &mut s.min_hole, 0.8..=5.0, (2, " mm"));
            ui.row("Rim", |ui, _| {
                ui.check(&mut s.lace, "Lace")
                    .on_hover_text("A wider rim, cut as lace");
                ui.check(&mut s.moon, "Moon")
                    .on_hover_text("That night's phase of the moon in the rim");
            });
            text(
                ui,
                "Label",
                &mut s.label,
                "a name or a date",
                "Engraved along the bottom of the rim",
            );
        });
        if browse {
            self.want_file(Want::Stars);
        }
    }

    /// Reads the catalogue once its file is chosen.
    pub(super) fn read_stars(&mut self) {
        let s = &mut self.stars;
        let path = s.path.trim();
        if path.is_empty() {
            s.stars = None;
        } else if s.stars.as_ref().is_none_or(|(p, _)| p != path) {
            s.stars = Some((path.to_owned(), read(path)));
        }
    }

    pub(super) fn make_star_map(&self) -> Result<Made, Not> {
        let s = &self.stars;
        let stars = match &s.stars {
            Some((_, Ok(stars))) => stars,
            Some((_, Err(e))) => return Err(e.clone().into()),
            None => {
                return Err(Not::Yet(
                    "Choose the star catalogue: the Yale Bright Star Catalogue's file called catalog, from VizieR (V/50).",
                ));
            }
        };
        let when = ll_io::when::local(s.date.trim(), s.time.trim(), s.zone.trim())?;
        let (doc, lines) = ll_engine::starmap::piece(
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
            &self.own_profiles()?,
        )?;
        let (day, clock) = when.utc.split_once('T').unwrap_or((&when.utc, ""));
        let mut notes = vec![format!(
            "{} in {} is {} UTC on {day}.",
            s.time.trim(),
            s.zone.trim(),
            clock.get(..5).unwrap_or(clock)
        )];
        notes.extend(when.note);
        notes.extend(lines);
        // Named after its label, or its night.
        let of = match s.label.trim() {
            "" => format!("{} {}", s.date.trim(), s.time.trim()),
            label => label.to_owned(),
        };
        Ok(Made {
            title: format!("Star map {of}"),
            things: vec![Thing::cut(&doc, "", self.wood_color(&self.material))],
            sheets: vec![("starmap.svg".to_owned(), doc)],
            notes,
            ..Made::default()
        })
    }
}
