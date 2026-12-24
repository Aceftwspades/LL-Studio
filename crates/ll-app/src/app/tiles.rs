//! The tile panel (PLAN §5.0's tile sets, M3a; UI_DESIGN §3.3): Penrose
//! tiles, hats or spectres in a frame for the wall, or cut apart as a
//! puzzle with spares, a tray and a solution card.

use super::App;
use super::tools::{Made, Not, Thing, um};
use crate::controls::{Controls, amount, tally};
use eframe::egui;
use egui::Ui;
use ll_core::geom::Point;
use ll_engine::puzzle::{Puzzle, puzzle};
use ll_engine::tiles::{Fill, Frame, TileSet, edge_min, make};
use ll_export::svg::Op;
use ll_gen::tiles::{TileKind, Tiling};

/// Its settings, mm.
pub(super) struct TilesState {
    tiling: Tiling,
    /// Spectres' sides bent into S curves (kept while another tiling is
    /// chosen).
    curved: bool,
    frame: Frame,
    size: f64,
    edge: f64,
    border: f64,
    whole: bool,
    two_woods: bool,
    arcs: bool,
    puzzle: bool,
    spares: u32,
    tray: bool,
    boxed: bool,
}

impl Default for TilesState {
    fn default() -> Self {
        Self {
            tiling: Tiling::KitesDarts,
            curved: true,
            frame: Frame::Circle,
            size: 280.0,
            edge: 40.0,
            border: 8.0,
            whole: false,
            two_woods: false,
            arcs: false,
            puzzle: false,
            spares: 2,
            tray: true,
            boxed: false,
        }
    }
}

impl TilesState {
    pub(super) fn key(&self) -> String {
        let size = (self.size, self.edge, self.border);
        let how = (self.whole, self.two_woods, self.arcs);
        let puzzle = (self.puzzle, self.spares, self.tray, self.boxed);
        format!("{:?}", (self.tiling, self.frame, size, how, puzzle))
    }

    /// What the panel is of.
    fn of(&self) -> &'static str {
        match self.tiling {
            Tiling::KitesDarts => "kites and darts",
            Tiling::Rhombs => "rhombs",
            Tiling::Hats => "hats",
            Tiling::Spectres { .. } => "spectres",
        }
    }
}

/// Whether a tile is the second of its set's two kinds.
fn second(kind: TileKind) -> bool {
    match kind {
        TileKind::Kite | TileKind::Thick | TileKind::Hat | TileKind::Spectre => false,
        TileKind::Dart | TileKind::Thin | TileKind::HatMirror | TileKind::SpectreTurned => true,
    }
}

/// The panel as it's drawn: its frame, and its two kinds of tile told apart
/// (in two woods, or the second a little darker).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "a panel's points, in µm"
)]
fn drawn(made: &ll_engine::tiles::Made, wood: [f32; 3], other: [f32; 3]) -> Thing {
    let mut tiles = [Vec::new(), Vec::new()];
    let mut lines = Vec::new();
    for (kind, poly) in &made.pieces {
        let ring: Vec<Point> = poly
            .iter()
            .map(|p| Point::new(p[0].round() as i32, p[1].round() as i32))
            .collect();
        let mut line: Vec<[f32; 2]> = ring.iter().map(|p| [p.x as f32, p.y as f32]).collect();
        line.extend(line.first().copied());
        lines.push(line);
        tiles[usize::from(second(*kind))].push(ring);
    }
    // One by one: neighbours share their edges.
    let mesh = |rings: Vec<Vec<Point>>| {
        let shapes: Vec<_> = rings
            .into_iter()
            .map(|mut r| {
                if ll_core::flatten::area2(&r) < 0 {
                    r.reverse();
                }
                vec![r]
            })
            .collect();
        ll_mesh::triangulate(&shapes)
    };
    let [first, others] = tiles;
    let mut parts = vec![(mesh(first), wood), (mesh(others), other)];
    if let Some((_, doc)) = made.sheets.first() {
        // The frame: what's released, less the tiles in it. The arcs are
        // scored on the tiles.
        let ring = |op| {
            let of = doc.paths.iter().filter(move |p| p.op == op);
            of.flat_map(|p| &p.contours)
                .map(|c| (c.closed, ll_core::flatten::flatten(c, 25)))
        };
        let outer: Vec<_> = ring(Op::Release)
            .filter(|r| r.0)
            .map(|r| vec![r.1])
            .collect();
        let holes: Vec<_> = made
            .pieces
            .iter()
            .map(|(_, poly)| {
                let p = |p: &[f64; 2]| Point::new(p[0].round() as i32, p[1].round() as i32);
                vec![poly.iter().map(p).collect::<Vec<_>>()]
            })
            .collect();
        let less = ll_core::ops::Bool::Difference;
        if let Ok(frame) = ll_core::ops::boolean(&outer, &holes, less) {
            parts.push((ll_mesh::triangulate(&frame), wood));
        }
        let points = |l: Vec<Point>| l.iter().map(|p| [p.x as f32, p.y as f32]).collect();
        lines.extend(ring(Op::Score).map(|(_, l)| points(l)));
    }
    Thing {
        parts,
        lines,
        ..Thing::default()
    }
    .measured()
}

impl App {
    pub(super) fn tile_settings(&mut self, ui: &mut Ui) {
        const MM: (usize, &str) = (1, " mm");
        let s = &mut self.tiles;
        let was = s.tiling;
        let spectres = Tiling::Spectres { curved: s.curved };
        ui.row("Tiles", |ui, id| {
            let sets = [
                (
                    Tiling::KitesDarts,
                    "Kites and darts",
                    "Penrose's first pair",
                ),
                (
                    Tiling::Rhombs,
                    "Rhombs",
                    "Penrose's thick and thin diamonds",
                ),
                (
                    Tiling::Hats,
                    "Hats",
                    "One shape, and its mirror image, that tiles only without repeating",
                ),
                (
                    spectres,
                    "Spectres",
                    "One shape that tiles only without repeating, and never with its mirror image",
                ),
            ];
            let now = sets.iter().find(|t| t.0 == s.tiling).map_or("", |t| t.1);
            let combo = egui::ComboBox::from_id_salt("tiling").selected_text(now);
            let r = ui.pick(combo, |ui| {
                for (t, name, about) in sets {
                    ui.selectable_value(&mut s.tiling, t, name)
                        .on_hover_text(about);
                }
            });
            r.response.labelled_by(id);
        });
        let spectres = matches!(s.tiling, Tiling::Spectres { .. });
        if spectres {
            ui.row("Sides", |ui, _| {
                ui.choose(
                    &mut s.curved,
                    &[
                        (
                            true,
                            None,
                            "Curved",
                            "Each side the same S curve, so a spectre flipped over fits nowhere",
                        ),
                        (
                            false,
                            None,
                            "Straight",
                            "The plain polygon: it tiles the same way as long as none is flipped",
                        ),
                    ],
                );
            });
            s.tiling = Tiling::Spectres { curved: s.curved };
        }
        // A hat spans about 3½ long edges, a spectre about 4 sides: start
        // them smaller.
        if s.tiling == Tiling::Hats && was != Tiling::Hats && s.edge > 25.0 {
            s.edge = 20.0;
        }
        if spectres && !matches!(was, Tiling::Spectres { .. }) && s.edge > 15.0 {
            s.edge = 12.0;
        }
        let least = f64::from(edge_min(s.tiling)) / 1_000.0;
        let edge = (
            "Tile edge",
            "The tiles' long edge: about, for Penrose tiles (they step by the golden ratio); exactly, for hats (their √3 sides) and spectres (every side)",
        );
        amount(ui, edge, &mut s.edge, least..=120.0, MM);
        ui.section("Frame", true, |ui| {
            ui.row("Shape", |ui, _| {
                ui.choose(
                    &mut s.frame,
                    &[
                        (Frame::Circle, None, "Round", ""),
                        (Frame::Square, None, "Square", ""),
                    ],
                );
            });
            let across = ("Across", "The whole panel");
            amount(ui, across, &mut s.size, 80.0..=295.0, MM);
            let border = ("Border", "The frame round the tiles");
            amount(ui, border, &mut s.border, 4.0..=40.0, MM);
            ui.add_enabled_ui(!s.puzzle, |ui| {
                ui.check(&mut s.whole, "Whole tiles only")
                    .on_hover_text(
                        "The border follows whole tiles, instead of cutting through them",
                    )
                    .on_disabled_hover_text("A puzzle's tiles are always whole");
            });
        });
        ui.section("Make it", true, |ui| {
            ui.row("As", |ui, _| {
                ui.choose(
                    &mut s.puzzle,
                    &[
                        (false, None, "A panel", "Glued on a back board, for the wall"),
                        (
                            true,
                            None,
                            "A puzzle",
                            "The tiles cut apart to lay by hand, with a solution card to print. Not a toy: 14 and up",
                        ),
                    ],
                );
            });
            if s.puzzle {
                let spares = ("Spares", "Extra tiles of each kind, for the ones that chip");
                tally(ui, spares, &mut s.spares, 0..=20);
                ui.check(&mut s.tray, "Tray")
                    .on_hover_text("A ring round the solution, 0.5 mm to spare, glued on a base; engraved NOT A TOY · 14+");
                ui.check(&mut s.boxed, "Box")
                    .on_hover_text("A finger-jointed box with a lift-off lid that holds the set; engraved NOT A TOY · 14+");
            } else {
                ui.check(&mut s.two_woods, "Two woods")
                    .on_hover_text("Cut the panel twice, in two woods, and swap one kind of tile between them");
            }
            let own_way = matches!(s.tiling, Tiling::Hats | Tiling::Spectres { .. });
            s.arcs &= !own_way;
            ui.add_enabled_ui(!own_way, |ui| {
                ui.check(&mut s.arcs, "Matching arcs")
                    .on_hover_text("Score the matching arcs on the tiles (Conway's on kites and darts, Penrose's on rhombs): they join into curves running across the panel")
                    .on_disabled_hover_text("Hats and spectres don't need them: their shape alone keeps the tiling from repeating");
            });
        });
    }

    pub(super) fn make_tiles(&self) -> Result<Made, Not> {
        let s = &self.tiles;
        let k = self.own_profiles()?.kerf();
        let kerf = (k.release.0 + k.release.1) / 2;
        let spec = TileSet {
            tiling: s.tiling,
            frame: s.frame,
            size: um(s.size),
            edge: um(s.edge),
            border: um(s.border),
            // A puzzle's solution is whole tiles.
            fill: if s.whole || s.puzzle {
                Fill::Whole
            } else {
                Fill::Clip
            },
            two_woods: s.two_woods && !s.puzzle,
            arcs: s.arcs,
            sheet: self.sheet(),
            kerf,
        };
        let panel = make(&spec)?;
        let wood = self.wood_color(&self.material);
        let other = if spec.two_woods {
            ll_render::wood_tone("walnut")
        } else {
            wood.map(|v| v * 0.66)
        };
        let things = vec![drawn(&panel, wood, other)];
        let what = if s.puzzle { "puzzle" } else { "panel" };
        // Named after its tiles and size: another one, another folder.
        let title = format!("Tile {what}, {} {} mm", s.of(), s.size);
        if !s.puzzle {
            return Ok(Made {
                title,
                things,
                sheets: panel.sheets,
                notes: panel.lines,
                ..Made::default()
            });
        }
        let set = puzzle(&Puzzle {
            tiling: spec.tiling,
            frame: spec.frame,
            size: spec.size,
            edge: spec.edge,
            border: spec.border,
            spares: s.spares,
            gap: 2_000,
            clearance: 500,
            tray: s.tray,
            boxed: s.boxed,
            thickness: self.thickness(),
            arcs: spec.arcs,
            sheet: spec.sheet,
            kerf,
        })?;
        Ok(Made {
            title,
            things,
            sheets: set.sheets,
            more: vec![(
                "00_puzzle_solution_card.svg".to_owned(),
                set.card.into_bytes(),
            )],
            notes: set.lines,
            ..Made::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tools::Tool;
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn every_tiling_is_drawn_whole_and_summed_up() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1440.0, 900.0))
            .build_eframe(|cc| App::new(&cc.egui_ctx));
        h.state_mut().enter_tool(Tool::Tiles);
        h.run_steps(3);
        for (name, words) in [
            ("Kites and darts", " kites, "),
            ("Rhombs", "thick rhombs"),
            ("Hats", " hats"),
            // They start at 12 mm sides.
            ("Spectres", "side 12 mm"),
        ] {
            h.get_by_label("Tiles").click();
            h.run_steps(3);
            h.get_by_label(name).click();
            h.run_steps(3);
            assert!(h.query_by_label_contains(words).is_some(), "{name}");
            let made = h.state_mut().made(Tool::Tiles);
            let Ok(m) = &*made else {
                panic!("{name}");
            };
            // The tiles and the frame round them are all of the panel: 280 mm
            // across, less what the laser takes (twice the areas, µm²).
            #[expect(clippy::cast_precision_loss, reason = "an area")]
            let area = m.things[0].parts.iter().map(|p| p.0.area2()).sum::<i64>() as f64;
            let all = core::f64::consts::FRAC_PI_2 * 280_000.0 * 280_000.0;
            assert!((area / all - 1.0).abs() < 0.01, "{name}: {}", area / all);
        }
    }
}
