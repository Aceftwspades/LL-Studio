//! The inlay (PLAN §5.0, M2f): a motif from an SVG as pockets in a ground
//! board, and mirrored inserts from a second wood, with the gap that fit
//! best on the T8c ladder.

use super::App;
use super::document::Want;
use super::tools::{Made, Not, Thing, file_row, um};
use super::wood::wood_pick;
use crate::controls::{Controls, amount};
use crate::io;
use eframe::egui;
use egui::Ui;
use ll_engine::inlay::{InlaySpec, guide, inlay};
use ll_engine::pipeline::ProfilesIn;
use ll_model::profiles::MaterialProfile;

/// Its settings, mm.
pub(super) struct InlayState {
    /// The motif's file.
    pub(super) path: String,
    size: f64,
    round: bool,
    width: f64,
    height: f64,
    corner: f64,
    /// The two woods, once they're chosen.
    ground: Option<String>,
    insert: Option<String>,
    gap: f64,
    backer: bool,
}

impl Default for InlayState {
    fn default() -> Self {
        Self {
            path: String::new(),
            size: 60.0,
            round: true,
            width: 100.0,
            height: 100.0,
            corner: 6.0,
            ground: None,
            insert: None,
            gap: 0.0,
            backer: false,
        }
    }
}

impl App {
    /// The woods for the laser the current one is for.
    fn inlay_woods(&self) -> Vec<&MaterialProfile> {
        let Some(b) = self.profiles.as_ref() else {
            return Vec::new();
        };
        let machine = b.material(&self.material).map(|m| &m.machine);
        b.materials
            .iter()
            .filter(|m| Some(&m.machine) == machine)
            .collect()
    }

    /// The ground's wood (the current one unless another is chosen) and the
    /// inserts' (the first other one, walnut if there is any).
    fn inlay_pair(&self) -> Option<(&MaterialProfile, &MaterialProfile)> {
        let woods = self.inlay_woods();
        let find = |id: &String| woods.iter().copied().find(|m| m.id == *id);
        let s = &self.inlay;
        let ground = s.ground.as_ref().and_then(find);
        let ground = ground.or_else(|| find(&self.material))?;
        let mut others = woods.iter().copied().filter(|m| m.id != ground.id);
        let insert = s.insert.as_ref().and_then(find).or_else(|| {
            let walnut = others.clone().find(|m| m.id.contains("walnut"));
            walnut.or_else(|| others.next())
        });
        Some((ground, insert.unwrap_or(ground)))
    }

    pub(super) fn inlay_key(&self) -> String {
        let s = &self.inlay;
        let size = (s.size, s.width, s.height, s.corner, s.gap);
        // The woods with their kerfs: a test cut changes them.
        let t = self.thickness();
        let woods = self.inlay_pair().map(|(g, i)| {
            let kerf = |m| ProfilesIn::new(m, t);
            (&g.id, kerf(g), &i.id, kerf(i))
        });
        format!("{:?}", (&s.path, size, s.round, woods, s.backer))
    }

    pub(super) fn inlay_settings(&mut self, ui: &mut Ui) {
        const MM: (usize, &str) = (1, " mm");
        let s = &mut self.inlay;
        let browse = file_row(
            ui,
            (
                "Motif",
                "An SVG drawing",
                "What's laid into the board: an SVG's closed shapes. You can also drop one on the window",
            ),
            &mut s.path,
        );
        let size = ("Motif size", "Its longer side");
        amount(ui, size, &mut s.size, 10.0..=280.0, MM);
        ui.section("Board", true, |ui| {
            ui.row("Shape", |ui, _| {
                ui.choose(
                    &mut s.round,
                    &[(true, None, "Round", ""), (false, None, "Rectangle", "")],
                );
            });
            if s.round {
                amount(ui, ("Diameter", ""), &mut s.width, 20.0..=290.0, MM);
            } else {
                amount(ui, ("Width", ""), &mut s.width, 20.0..=290.0, MM);
                amount(ui, ("Height", ""), &mut s.height, 20.0..=290.0, MM);
                let corner = ("Corners", "How round they are");
                amount(ui, corner, &mut s.corner, 0.0..=100.0, MM);
            }
            ui.row("Back", |ui, _| {
                ui.check(&mut s.backer, "Cut a backer").on_hover_text(
                    "The board's outline again, to glue behind: the pockets go right through",
                );
            });
        });
        let (mut ground, mut insert) = (None, None);
        ui.section("Woods", true, |ui| {
            let woods = self.inlay_woods();
            let Some((g, i)) = self.inlay_pair() else {
                return;
            };
            ui.row("Board", |ui, id| {
                ground = wood_pick(
                    ui,
                    (id, "ground", "What the pockets are cut in"),
                    &woods,
                    &g.id,
                );
            });
            ui.row("Inserts", |ui, id| {
                insert = wood_pick(ui, (id, "insert", "What fills them"), &woods, &i.id);
            });
        });
        let s = &mut self.inlay;
        s.ground = ground.or(s.ground.take());
        s.insert = insert.or(s.insert.take());
        let gap = (
            "Gap per side",
            "From your T8c inlay ladder: the gap that fit best. Below 0 is a press fit",
        );
        amount(ui, gap, &mut s.gap, -0.2..=0.3, (3, " mm"));
        if browse {
            self.want_file(Want::Motif);
        }
    }

    pub(super) fn make_inlay(&self) -> Result<Made, Not> {
        let s = &self.inlay;
        let path = s.path.trim();
        if path.is_empty() {
            return Err(Not::Yet(
                "Choose the motif, or drop one here: an SVG drawing.",
            ));
        }
        let motif = ll_io::svg_import::motif(&io::read_text(path)?, um(s.size))
            .map_err(|e| e.to_string())?;
        let (g, i) = self
            .inlay_pair()
            .ok_or_else(|| "There are no woods for this laser.".to_owned())?;
        let t = self.thickness();
        let board = if s.round {
            (um(s.width), um(s.width), um(s.width) / 2)
        } else {
            let (w, h) = (um(s.width), um(s.height));
            (w, h, um(s.corner).min(w.min(h) / 2))
        };
        let spec = InlaySpec {
            motif,
            board,
            gap: um(s.gap),
            backer: s.backer,
            insert_stock: self.sheet(),
        };
        let made = inlay(&spec, &ProfilesIn::new(g, t), &ProfilesIn::new(i, t))?;
        let mut things = vec![Thing::cut(&made.ground, "Board", self.wood_color(&g.id))];
        let mut notes = Vec::new();
        if made.errors.is_empty() {
            let n = ll_model::words::count(made.pieces, "insert");
            notes.push(format!("{n} of {} in {}.", i.name, g.name));
            notes.extend(guide(&g.name, &i.name, s.backer));
        }
        notes.extend(made.notes);
        let mut sheets = vec![(format!("01_inlay_ground_{}.svg", g.id), made.ground)];
        for (k, d) in made.inserts.into_iter().enumerate() {
            let name = if k == 0 {
                "Inserts, from the back".to_owned()
            } else {
                format!("Inserts, sheet {}", k + 1)
            };
            things.push(Thing::cut(&d, &name, self.wood_color(&i.id)));
            sheets.push((format!("{:02}_inlay_inserts_{}.svg", k + 2, i.id), d));
        }
        if let Some(d) = made.backer {
            let n = sheets.len() + 1;
            sheets.push((format!("{n:02}_inlay_backer_{}.svg", g.id), d));
        }
        // Named after the motif's file.
        let of = io::stem(std::path::Path::new(path));
        Ok(Made {
            title: format!("Inlay {of}"),
            sheets,
            things,
            notes,
            wrong: made.errors,
            ..Made::default()
        })
    }
}
