//! The street map window (PLAN M7): a layered map of a place's roads from
//! an OpenStreetMap export. Type or drop the `.osm` file, set how far the
//! map reaches and where its centre is, check the layers, and make the
//! piece: it opens in the editor with LL Studio's frame.

use super::{App, Screen};
use crate::io;
use eframe::egui;
use ll_engine::byo::DrawnLayer;
use ll_engine::streetmap::{Map, Rank, Water};
use ll_model::project::Assembly;
use ll_model::units::Um;

/// A map's layers, notes, and whether it has water.
type Made = (Vec<DrawnLayer>, Vec<String>, bool);

/// The window's settings and what it made.
pub(super) struct MapState {
    pub(super) open: bool,
    /// The `.osm` file.
    pub(super) path: String,
    /// Metres from the centre to the window's edge (0: half the area).
    radius: f64,
    /// The centre as typed, "lat,lon" (empty: the area's middle).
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
            open: false,
            path: String::new(),
            radius: 0.0,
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
    /// Sets the window's radius (tests).
    #[cfg(test)]
    pub(super) fn map_radius_for_test(&mut self, m: f64) {
        self.map.radius = m;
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
                "Type or drop the .osm file you exported from openstreetmap.org.".to_owned(),
            );
        }
        let data = ll_io::osm::read(&io::read_text(path)?).map_err(|e| e.to_string())?;
        let (a, b, c, d) = data.bounds.unwrap_or((0.0, 0.0, 0.0, 0.0));
        let centre = if self.map.centre.trim().is_empty() {
            ((a + c) / 2.0, (b + d) / 2.0)
        } else {
            centre_of(&self.map.centre)
                .ok_or("The centre is latitude,longitude in degrees, e.g. 51.5074,-0.1278")?
        };
        let radius = if self.map.radius > 0.0 {
            self.map.radius
        } else {
            let ns = (c - a) / 2.0 * 110_574.0;
            let ew = (d - b) / 2.0 * 111_320.0 * libm::cos(centre.0.to_radians());
            ns.min(ew).max(50.0)
        };
        let wood = self.wood();
        let map = Map {
            w: diameter,
            h: 0,
            rim: ll_engine::byo::BORDER,
            centre,
            radius_m: radius,
            layers: self.map.layers.clamp(2, 4),
            wall: wood.wall,
            min_gap: wood.min_gap,
            grain: self.grain(),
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

    pub(super) fn map_window(&mut self, ctx: &egui::Context) {
        if !self.map.open {
            return;
        }
        let diameter = self.new_diameter * 1_000;
        let key = format!(
            "{}|{}|{}|{}|{}|{}",
            self.map.path.trim(),
            self.map.radius,
            self.map.centre.trim(),
            self.map.layers,
            diameter,
            self.material
        );
        if self.map.made.as_ref().is_none_or(|(k, _)| *k != key) {
            let made = self.make_map_layers(diameter);
            self.map.made = Some((key, made));
        }
        let mut open = true;
        let mut create = false;
        egui::Window::new("Street map")
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label("A layered map of a place's roads. On openstreetmap.org, move to the place, click Export and save the .osm file; then type its path here or drop it on the window. The main roads stand proud at the front; lakes and rivers are cut through the back plate.");
                let l = ui.label(".osm file").id;
                ui.add(egui::TextEdit::singleline(&mut self.map.path).desired_width(f32::INFINITY))
                    .labelled_by(l);
                ui.horizontal(|ui| {
                    let r = ui.label("Radius (m, 0 = the whole area)").id;
                    ui.add(egui::DragValue::new(&mut self.map.radius).range(0.0..=50_000.0).speed(10.0))
                        .labelled_by(r);
                    let c = ui.label("Centre (lat,lon; blank = the middle)").id;
                    ui.add(egui::TextEdit::singleline(&mut self.map.centre).desired_width(160.0))
                        .labelled_by(c);
                });
                ui.horizontal(|ui| {
                    let n = ui.label("Layers").id;
                    ui.add(egui::DragValue::new(&mut self.map.layers).range(2..=4)).labelled_by(n);
                    ui.weak(format!("{} mm round (the new piece's size)", self.new_diameter));
                });
                ui.horizontal(|ui| {
                    let t = ui.label("Title").id;
                    ui.add(egui::TextEdit::singleline(&mut self.map.title).desired_width(220.0))
                        .labelled_by(t)
                        .on_hover_text("The place's name, scored along the bottom of the frame (leave blank for none)");
                });
                ui.separator();
                let Some((_, made)) = &self.map.made else {
                    return;
                };
                match made {
                    Err(e) => {
                        ui.label(e);
                    }
                    Ok((layers, notes, _)) => {
                        let half = diameter / 2;
                        let bbox = (-half, -half, half, half);
                        egui::ScrollArea::horizontal().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (k, (name, rings)) in layers.iter().enumerate() {
                                    ui.vertical(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(egui::vec2(110.0, 110.0), egui::Sense::hover());
                                        super::import::thumbnail(ui, rect, rings, bbox);
                                        ui.label(format!("{}. {name}", k + 1));
                                    });
                                }
                            });
                        });
                        for n in notes {
                            ui.weak(n);
                        }
                        ui.add_space(6.0);
                        if ui.button("Make the map").on_hover_text("Open it in the editor, the back plate at the back").clicked() {
                            create = true;
                        }
                    }
                }
            });
        self.map.open = open;
        if create {
            self.make_map(ctx);
        }
    }

    fn make_map(&mut self, ctx: &egui::Context) {
        let Some((_, Ok((layers, notes, wet)))) = &self.map.made else {
            return;
        };
        let assembly = Assembly::Spaced {
            gap: Um::new_checked(i64::from(2 * super::THICKNESS)).unwrap_or(Um::ZERO),
        };
        let opts = ll_engine::byo::Opts {
            frame: ll_engine::byo::Frame::Border,
            bridge: *wet,
        };
        match ll_engine::byo::piece(layers, assembly, opts) {
            Ok(mut b) => {
                let n = b.piece.layers.len();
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
                self.open_document(doc, ctx, n.saturating_sub(1));
                self.screen = Screen::Editor;
                self.map.open = false;
                self.message = format!("Street map made. {notes}.");
            }
            Err(e) => self.message = e,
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
