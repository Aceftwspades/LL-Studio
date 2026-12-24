//! The tile-panel window (PLAN §5.0's tile sets, M3a; UI_DESIGN §3.3): a
//! wall-art panel of Penrose tiles, hats or spectres, its pieces previewed,
//! and Export; or the puzzle variant (separate tiles with spares, a tray, a
//! solution card). What they make is kept until a setting changes.

use super::App;
use crate::io;
use eframe::egui;
use egui::{Color32, Pos2, Stroke};
use ll_engine::pipeline::ProfilesIn;
use ll_engine::puzzle::Puzzle;
use ll_engine::tiles::{Fill, Frame, Made, TileSet, edge_min, make};
use ll_gen::tiles::{TileKind, Tiling};

/// What the window last made, and from what.
pub(super) struct Cached {
    spec: TileSet,
    puzzle: Option<Puzzle>,
    made: Result<Made, String>,
    puzzled: Option<Result<ll_engine::puzzle::Made, String>>,
}

/// The window's settings, mm.
pub(super) struct TilesState {
    pub(super) open: bool,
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
    message: String,
    cache: Option<Cached>,
}

impl Default for TilesState {
    fn default() -> Self {
        Self {
            open: false,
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
            message: String::new(),
            cache: None,
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a panel's size in µm")]
fn um(mm: f64) -> i32 {
    (mm * 1_000.0).round() as i32
}

impl App {
    /// The panel the window describes, with the current wood's kerf.
    fn tiles_spec(&self) -> TileSet {
        let s = &self.tiles;
        let kerf = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map_or(0, |m| {
                let k = ProfilesIn::new(m, self.thickness()).kerf();
                (k.release.0 + k.release.1) / 2
            });
        TileSet {
            tiling: s.tiling,
            frame: s.frame,
            size: um(s.size),
            edge: um(s.edge),
            border: um(s.border),
            // The puzzle's solution is whole tiles.
            fill: if s.whole || s.puzzle {
                Fill::Whole
            } else {
                Fill::Clip
            },
            two_woods: s.two_woods,
            arcs: s.arcs,
            sheet: super::STOCK,
            kerf,
        }
    }

    /// The puzzle the window describes (its solution is the panel's whole
    /// tiles).
    fn puzzle_spec(&self) -> Puzzle {
        let t = self.tiles_spec();
        Puzzle {
            tiling: t.tiling,
            frame: t.frame,
            size: t.size,
            edge: t.edge,
            border: t.border,
            spares: self.tiles.spares,
            gap: 2_000,
            clearance: 500,
            tray: self.tiles.tray,
            boxed: self.tiles.boxed,
            thickness: self.thickness(),
            arcs: t.arcs,
            sheet: t.sheet,
            kerf: t.kerf,
        }
    }

    pub(super) fn tiles_window(&mut self, ctx: &egui::Context) {
        if !self.tiles.open {
            return;
        }
        // Made again only when a setting (or the wood's kerf) changes.
        let spec = self.tiles_spec();
        let pspec = self.tiles.puzzle.then(|| self.puzzle_spec());
        let cache = match self.tiles.cache.take() {
            Some(c) if c.spec == spec && c.puzzle == pspec => c,
            _ => Cached {
                made: make(&spec),
                puzzled: pspec.as_ref().map(ll_engine::puzzle::puzzle),
                spec,
                puzzle: pspec,
            },
        };
        let (made, puzzle) = (&cache.made, &cache.puzzled);
        let mut open = true;
        let mut export = false;
        egui::Window::new("Tile panel")
            .open(&mut open)
            .default_width(720.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(260.0);
                        let s = &mut self.tiles;
                        let was = s.tiling;
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.tiling, Tiling::KitesDarts, "Kites & darts");
                            ui.selectable_value(&mut s.tiling, Tiling::Rhombs, "Rhombs");
                            ui.selectable_value(&mut s.tiling, Tiling::Hats, "Hats")
                                .on_hover_text("The hat: one shape (and its mirror image) that tiles only without repeating");
                            ui.selectable_value(&mut s.tiling, Tiling::Spectres { curved: s.curved }, "Spectres")
                                .on_hover_text("The spectre: one shape that tiles only without repeating, and never with its mirror image");
                        });
                        let spectres = matches!(s.tiling, Tiling::Spectres { .. });
                        if spectres {
                            ui.checkbox(&mut s.curved, "Curved sides")
                                .on_hover_text("Each side bent into the same S curve, so a spectre flipped over fits nowhere. Off: the straight-sided polygon, which tiles the same way if none is flipped");
                            s.tiling = Tiling::Spectres { curved: s.curved };
                        }
                        // A hat spans about 3½ long edges, a spectre about
                        // 4 sides: start them smaller.
                        if s.tiling == Tiling::Hats && was != Tiling::Hats && s.edge > 25.0 {
                            s.edge = 20.0;
                        }
                        if spectres && !matches!(was, Tiling::Spectres { .. }) && s.edge > 15.0 {
                            s.edge = 12.0;
                        }
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.frame, Frame::Circle, "Circle");
                            ui.selectable_value(&mut s.frame, Frame::Square, "Square");
                        });
                        let num = |ui: &mut egui::Ui, label: &str, v: &mut f64, r: (f64, f64), hover: &str| {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                ui.add(egui::DragValue::new(v).range(r.0..=r.1).speed(1.0).suffix(" mm"))
                                    .labelled_by(l)
                                    .on_hover_text(hover);
                            });
                        };
                        num(ui, "Across", &mut s.size, (80.0, 295.0), "The panel's size: the disc's diameter or the square's side");
                        let least = f64::from(edge_min(s.tiling)) / 1_000.0;
                        num(ui, "Tile edge", &mut s.edge, (least, 120.0), "The tiles' long edge: about, for Penrose tiles (the tiling steps by the golden ratio); exactly, for hats (their √3 sides) and spectres (every side)");
                        num(ui, "Border", &mut s.border, (4.0, 40.0), "The frame round the tiles");
                        ui.checkbox(&mut s.whole, "Whole tiles only")
                            .on_hover_text("Keep whole tiles, the border following them, instead of filling the frame to the border");
                        let monotile = matches!(s.tiling, Tiling::Hats | Tiling::Spectres { .. });
                        if monotile {
                            s.arcs = false;
                        }
                        ui.add_enabled(!monotile, egui::Checkbox::new(&mut s.arcs, "Matching arcs"))
                            .on_hover_text("Score the matching arcs on the tiles (Conway's on kites and darts, Penrose's on rhombs): they join into curves running across the panel")
                            .on_disabled_hover_text("Hats and spectres need no matching arcs: their shape alone keeps the tiling from repeating");
                        ui.checkbox(&mut s.puzzle, "Puzzle")
                            .on_hover_text("The tiles cut apart to lay by hand: spares, nested as their own lattices, a tray and a solution card to print. Not a toy: 14+");
                        if s.puzzle {
                            ui.horizontal(|ui| {
                                let l = ui.label("Spares").id;
                                ui.add(egui::DragValue::new(&mut s.spares).range(0..=20))
                                    .labelled_by(l)
                                    .on_hover_text("Extra tiles of each kind, for the ones that chip");
                            });
                            ui.checkbox(&mut s.tray, "Tray")
                                .on_hover_text("A ring whose opening is the solution with 0.5 mm to spare, glued on a base; engraved NOT A TOY · 14+");
                            ui.checkbox(&mut s.boxed, "Box")
                                .on_hover_text("A finger-jointed box with a lift-off lid to keep the set in: it holds the tray with the spares on it (or the tiles loose); engraved NOT A TOY · 14+");
                        } else {
                            ui.checkbox(&mut s.two_woods, "Two woods")
                                .on_hover_text("Cut the panel twice in two woods and swap one kind of tile between them");
                        }
                        ui.add_space(6.0);
                        let ready = match puzzle {
                            Some(p) => p.is_ok(),
                            None => made.is_ok(),
                        };
                        if ui
                            .add_enabled(ready, egui::Button::new("Export"))
                            .on_hover_text(if puzzle.is_some() {
                                "Write the tile sheets, the tray and the solution card to a folder of its own in the LL Studio folder"
                            } else {
                                "Write the panel and its back board to a folder of its own in the LL Studio folder"
                            })
                            .clicked()
                        {
                            export = true;
                        }
                        if !s.message.is_empty() {
                            ui.label(&s.message);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| match (made, puzzle) {
                        (Ok(m), Some(Ok(p))) => {
                            // The solution, then the puzzle's lines.
                            preview(ui, m);
                            for line in &p.lines {
                                ui.label(line);
                            }
                        }
                        (_, Some(Err(e))) | (Err(e), None) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                        (Ok(m), None) => {
                            preview(ui, m);
                            for line in &m.lines {
                                ui.label(line);
                            }
                        }
                        (Err(e), Some(Ok(_))) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                    });
                });
            });
        if export {
            match puzzle {
                Some(Ok(p)) => {
                    self.tiles.message = self.write_tile_sheets(&p.sheets, Some(&p.card));
                }
                None => {
                    if let Ok(m) = made {
                        self.tiles.message = self.write_tile_sheets(&m.sheets, None);
                    }
                }
                Some(Err(_)) => {}
            }
        }
        self.tiles.cache = Some(cache);
        self.tiles.open = open;
    }

    /// Writes the cut files as the laser software wants them, and a
    /// puzzle's solution card.
    fn write_tile_sheets(
        &self,
        sheets: &[(String, ll_export::svg::write::Document)],
        card: Option<&str>,
    ) -> String {
        // Named after its tiling and size: another one gets its own folder.
        let s = &self.tiles;
        let what = if card.is_some() { "puzzle" } else { "panel" };
        let tiling = match s.tiling {
            Tiling::KitesDarts => "kites and darts",
            Tiling::Rhombs => "rhombs",
            Tiling::Hats => "hats",
            Tiling::Spectres { .. } => "spectres",
        };
        let title = format!("Tile {what}, {tiling} {} mm", s.size);
        let mut out = io::export_for(&self.export_dir, &title);
        let mut n = 0;
        for (name, doc) in sheets {
            let stem = name.strip_suffix(".svg").unwrap_or(name).to_owned();
            for (suffix, d) in ll_export::adapter::files(doc, self.software) {
                let file = if suffix.is_empty() {
                    name.clone()
                } else {
                    format!("{stem}_{suffix}.svg")
                };
                if let Err(e) = io::export_sheet(&mut out, &file, &d) {
                    return e;
                }
                n += 1;
            }
        }
        let mut wrote = format!("Wrote {n} cut file(s)");
        if let Some(card) = card {
            if let Err(e) = out.write("00_puzzle_solution_card.svg", card.as_bytes()) {
                return e;
            }
            wrote.push_str(" and the solution card");
        }
        io::finished(out, &wrote)
    }
}

/// The pieces, coloured by kind, scaled to fit 420 × 420 points.
fn preview(ui: &mut egui::Ui, m: &Made) {
    let (resp, painter) = ui.allocate_painter(egui::vec2(420.0, 420.0), egui::Sense::hover());
    let r = resp.rect;
    painter.rect_filled(r, 4.0, ui.visuals().extreme_bg_color);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in m.pieces.iter().flat_map(|(_, poly)| poly) {
        (x0, y0, x1, y1) = (x0.min(p[0]), y0.min(p[1]), x1.max(p[0]), y1.max(p[1]));
    }
    if x1 <= x0 {
        return;
    }
    let k =
        ((f64::from(r.width()) - 20.0) / (x1 - x0)).min((f64::from(r.height()) - 20.0) / (y1 - y0));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    #[expect(clippy::cast_possible_truncation, reason = "screen points")]
    let at = |p: &[f64; 2]| {
        Pos2::new(
            r.center().x + ((p[0] - cx) * k) as f32,
            r.center().y + ((p[1] - cy) * k) as f32,
        )
    };
    let ink = ui.visuals().text_color();
    for (kind, poly) in &m.pieces {
        let fill = match kind {
            TileKind::Kite | TileKind::Thick | TileKind::Hat | TileKind::Spectre => {
                Color32::from_rgb(0xc8, 0xa0, 0x6e)
            }
            TileKind::Dart | TileKind::Thin | TileKind::HatMirror | TileKind::SpectreTurned => {
                Color32::from_rgb(0x6e, 0x4a, 0x2c)
            }
        };
        let pts: Vec<Pos2> = poly.iter().map(at).collect();
        fill_polygon(&painter, &pts, fill);
        painter.add(egui::Shape::closed_line(
            pts,
            Stroke::new(0.6, ink.gamma_multiply(0.6)),
        ));
    }
}

/// `pts` filled (darts, hats and spectres are concave, and egui fills only
/// convex shapes): triangulated, as a mesh.
fn fill_polygon(painter: &egui::Painter, pts: &[Pos2], colour: Color32) {
    #[expect(clippy::cast_possible_truncation, reason = "screen points × 100")]
    let mut ring: Vec<ll_core::geom::Point> = pts
        .iter()
        .map(|p| ll_core::geom::Point::new((p.x * 100.0) as i32, (p.y * 100.0) as i32))
        .collect();
    if ll_core::flatten::area2(&ring) < 0 {
        ring.reverse();
    }
    let m = ll_mesh::triangulate(&[vec![ring]]);
    let mut mesh = egui::Mesh::default();
    #[expect(clippy::cast_precision_loss, reason = "screen points")]
    for v in &m.vertices {
        mesh.colored_vertex(Pos2::new(v[0] as f32 / 100.0, v[1] as f32 / 100.0), colour);
    }
    mesh.indices = m.indices;
    painter.add(egui::Shape::mesh(mesh));
}
