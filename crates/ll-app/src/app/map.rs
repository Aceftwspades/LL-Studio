//! The street map window (PLAN M7): a layered map of a place's roads from
//! an OpenStreetMap export. Type or drop the `.osm` file, set how far the
//! map reaches and where its centre is, check the layers, and make the
//! piece: it opens in the editor with LL Studio's frame.

use super::App;
use super::document::{Opening, Want};
use super::import::thumbnail;
use super::tools::file_row;
use crate::controls::{Controls, Primary, Tone, amount, tally};
use crate::{io, theme};
use eframe::egui;
use egui::{Label, ScrollArea, TextEdit, Ui};
use ll_engine::byo::DrawnLayer;
use ll_engine::streetmap::{Map, Rank, Water};
use ll_model::project::Assembly;
use ll_model::units::Um;

/// A map's layers, notes, and whether it has water.
type Made = (Vec<DrawnLayer>, Vec<String>, bool);

/// The window's settings and what it made.
pub(super) struct MapState {
    /// The `.osm` file.
    pub(super) path: String,
    /// A part of the area in the file, not all of it.
    part: bool,
    /// Metres from the part's centre to the map's edge.
    radius: f64,
    /// The part's centre as typed, "lat,lon" (empty: the area's middle).
    centre: String,
    /// Layers, 2–4.
    layers: u32,
    /// Scored along the bottom of the frame (empty: none).
    pub(super) title: String,
    /// What the file and settings gave: the layers and notes, or why not;
    /// for the settings they were made with.
    made: Option<(String, Result<Made, String>)>,
}

impl Default for MapState {
    fn default() -> Self {
        Self {
            path: String::new(),
            part: false,
            radius: 500.0,
            centre: String::new(),
            layers: 3,
            title: String::new(),
            made: None,
        }
    }
}

fn rank(c: ll_io::osm::Class) -> Rank {
    match c {
        ll_io::osm::Class::Major => Rank::Major,
        ll_io::osm::Class::Main => Rank::Main,
        ll_io::osm::Class::Rail => Rank::Rail,
        ll_io::osm::Class::Street => Rank::Street,
        ll_io::osm::Class::Service => Rank::Service,
    }
}

/// "lat,lon" as degrees, if it reads and is on the map.
fn centre_of(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.split_once(',')?;
    let (la, lo) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
    (la.abs() <= 85.0 && lo.abs() <= 180.0).then_some((la, lo))
}

impl App {
    /// Takes in only what's within `m` metres of the middle (tests).
    #[cfg(test)]
    pub(super) fn map_radius_for_test(&mut self, m: f64) {
        (self.map.part, self.map.radius) = (true, m);
    }

    /// The map's layers for the window's settings: the layers, notes, and
    /// whether it has water (so the bridger ties the plate back).
    fn make_map_layers(
        &self,
        diameter: i32,
    ) -> Result<(Vec<DrawnLayer>, Vec<String>, bool), String> {
        let path = self.map.path.trim();
        if path.is_empty() {
            return Err(
                "Choose the .osm file you exported from openstreetmap.org, or drop it here."
                    .to_owned(),
            );
        }
        let data = ll_io::osm::read(&io::read_text(path)?).map_err(|e| e.to_string())?;
        let (a, b, c, d) = data.bounds.unwrap_or((0.0, 0.0, 0.0, 0.0));
        let centre = if !self.map.part || self.map.centre.trim().is_empty() {
            ((a + c) / 2.0, (b + d) / 2.0)
        } else {
            centre_of(&self.map.centre)
                .ok_or("The centre is latitude,longitude in degrees, e.g. 51.5074,-0.1278")?
        };
        let radius = if self.map.part {
            self.map.radius
        } else {
            let ns = (c - a) / 2.0 * 110_574.0;
            let ew = (d - b) / 2.0 * 111_320.0 * libm::cos(centre.0.to_radians());
            ns.min(ew).max(50.0)
        };
        let wood = self.usual_walls();
        let map = Map {
            w: diameter,
            h: 0,
            rim: ll_engine::byo::BORDER,
            centre,
            radius_m: radius,
            layers: self.map.layers.clamp(2, 4),
            wall: wood.wall,
            min_gap: wood.min_gap,
            grain: self.usual_grain(),
        };
        let roads: Vec<(Rank, Vec<(f64, f64)>)> = data
            .roads
            .iter()
            .map(|(c, l)| (rank(*c), l.clone()))
            .collect();
        let water = Water {
            areas: data.water.clone(),
            rivers: data.rivers.clone(),
        };
        let wet = !water.areas.is_empty() || !water.rivers.is_empty();
        let (layers, mut notes) = ll_engine::streetmap::layers(&roads, &water, &map)?;
        notes.push(ll_io::osm::CREDIT.to_owned());
        Ok((layers, notes, wet))
    }

    pub(super) fn map_body(&mut self, ui: &mut Ui) {
        ui.label("The roads of a place, in layers: the main roads stand proud at the front, and lakes and rivers are cut through the back.");
        let words = (
            "Map file",
            "an OpenStreetMap export (.osm)",
            "On openstreetmap.org, move to the place, click Export and save the .osm file. You can also drop it on the window",
        );
        let browse = file_row(ui, words, &mut self.map.path);
        let m = &mut self.map;
        ui.row("Area", |ui, _| {
            ui.choose(
                &mut m.part,
                &[
                    (
                        false,
                        None,
                        "All of it",
                        "The widest circle in the area you exported",
                    ),
                    (true, None, "Part of it", "A circle round a place in it"),
                ],
            );
        });
        if m.part {
            ui.row("Centre", |ui, id| {
                let e = TextEdit::singleline(&mut m.centre).hint_text("the middle of the area");
                ui.field(e)
                    .labelled_by(id)
                    .on_hover_text("Latitude,longitude in degrees, such as 51.5074,-0.1278");
            });
            let reach = (
                "Reaches",
                "From the centre to the map's edge, on the ground",
            );
            amount(ui, reach, &mut m.radius, 50.0..=20_000.0, (0, " m"));
        }
        let size = ("Size", "The piece's diameter");
        // The New piece window's size, which can be an ornament's.
        let mut mm = f64::from(self.new.mm.clamp(120, 290));
        if amount(ui, size, &mut mm, 120.0..=290.0, (0, " mm")) {
            #[expect(clippy::cast_possible_truncation, reason = "120 to 290")]
            let mm = mm.round() as i32;
            self.new.mm = mm;
        }
        tally(ui, ("Layers", ""), &mut m.layers, 2..=4);
        ui.row("Title", |ui, id| {
            let e = TextEdit::singleline(&mut m.title).hint_text("none");
            ui.field(e)
                .labelled_by(id)
                .on_hover_text("The place's name, scored along the bottom of the frame");
        });
        ui.add_space(4.0);
        let diameter = self.new.mm.clamp(120, 290) * 1_000;
        let m = &self.map;
        let key = format!(
            "{}|{:?}|{}|{}|{}|{}|{:?}|{}",
            m.path.trim(),
            m.part.then_some(m.radius),
            m.centre.trim(),
            m.layers,
            diameter,
            self.material,
            self.board(),
            self.profiles_number
        );
        if m.made.as_ref().is_none_or(|(k, _)| *k != key) {
            let made = self.make_map_layers(diameter);
            self.map.made = Some((key, made));
        }
        match &self.map.made {
            None => {}
            // Nothing is wrong yet: the file is still to be chosen.
            Some((_, Err(e))) if self.map.path.trim().is_empty() => {
                ui.weak(e);
            }
            Some((_, Err(e))) => {
                ui.notice(Tone::Error, e.as_str());
            }
            Some((_, Ok((layers, notes, _)))) => {
                let half = diameter / 2;
                let bbox = (-half, -half, half, half);
                ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (k, (name, rings)) in layers.iter().enumerate() {
                            ui.vertical(|ui| {
                                thumbnail(ui, 128.0, rings, bbox);
                                ui.label(format!("{}. {name}", k + 1));
                            });
                        }
                    });
                });
                for n in notes {
                    ui.add(Label::new(theme::small(n, ui)).wrap());
                }
            }
        }
        if browse {
            self.want_file(Want::Map);
        }
    }

    pub(super) fn map_foot(&mut self, ui: &mut Ui) {
        let ready = matches!(&self.map.made, Some((_, Ok(_))));
        if ui
            .add_enabled(ready, Primary("Make the map"))
            .on_hover_text("Open it in the editor, the back plate at the back")
            .clicked()
        {
            self.make_map();
        }
    }

    fn make_map(&mut self) {
        let Some((_, Ok((layers, notes, wet)))) = &self.map.made else {
            return;
        };
        let assembly = Assembly::Spaced {
            gap: Um::new_checked(i64::from(2 * super::THICKNESS)).unwrap_or(Um::ZERO),
        };
        let opts = ll_engine::byo::Opts {
            frame: ll_engine::byo::Frame::Border,
            bridge: if *wet {
                ll_engine::byo::Bridge::Back
            } else {
                ll_engine::byo::Bridge::None
            },
        };
        match ll_engine::byo::piece(layers, assembly, opts) {
            Ok(mut b) => {
                let notes = notes.join(". ");
                let title = self.map.title.trim();
                if !title.is_empty()
                    && let Some(front) = b.piece.layers.last_mut()
                {
                    let l = std::sync::Arc::make_mut(front);
                    if let Some(band) = l.bands.first_mut() {
                        *band = ll_model::imported::with_title(band, title, true);
                    }
                }
                let name = if title.is_empty() {
                    "Street map".to_owned()
                } else {
                    format!("Street map: {title}")
                };
                let doc = super::document_of(b.piece, &name);
                self.open_piece(Opening::made(doc).saying(format!("Street map made. {notes}.")));
            }
            Err(e) => self.fail(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_centre_reads_as_degrees() {
        assert_eq!(centre_of(" 51.5, -0.12 "), Some((51.5, -0.12)));
        assert_eq!(centre_of("95,0"), None);
        assert_eq!(centre_of("51.5"), None);
    }
}
