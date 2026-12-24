//! The inlay window (PLAN §5.0, M2f): a motif from an SVG as pockets in a
//! ground board and mirrored inserts in a second wood, with the fit gap
//! from the T8c ladder.

use super::App;
use super::document::{Want, browse_button, path_width};
use crate::io;
use eframe::egui;
use egui::{Color32, Pos2, Stroke};
use ll_engine::inlay::{Inlay, InlaySpec, guide, inlay};
use ll_engine::pipeline::ProfilesIn;
use ll_export::svg::Op;
use ll_export::svg::write::Document;

/// The window's settings, mm.
pub(super) struct InlayState {
    pub(super) open: bool,
    pub(super) svg_path: String,
    size: f64,
    round: bool,
    width: f64,
    height: f64,
    corner: f64,
    ground: Option<String>,
    insert: Option<String>,
    gap: f64,
    backer: bool,
    message: String,
    /// The last result and the settings it was made from.
    made: Option<(String, Result<Inlay, String>)>,
}

impl Default for InlayState {
    fn default() -> Self {
        Self {
            open: false,
            svg_path: String::new(),
            size: 60.0,
            round: true,
            width: 100.0,
            height: 100.0,
            corner: 6.0,
            ground: None,
            insert: None,
            gap: 0.0,
            backer: false,
            message: String::new(),
            made: None,
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a board's size in µm")]
fn um(mm: f64) -> i32 {
    (mm * 1_000.0).round() as i32
}

impl App {
    /// The woods offered: the current laser's, (id, name).
    fn inlay_woods(&self) -> Vec<(String, String)> {
        let Some(b) = self.profiles.as_ref() else {
            return Vec::new();
        };
        let machine = b.material(&self.material).map(|m| m.machine.clone());
        b.materials
            .iter()
            .filter(|m| Some(&m.machine) == machine.as_ref())
            .map(|m| (m.id.clone(), m.name.clone()))
            .collect()
    }

    /// The two woods: ground (the current wood unless chosen) and insert
    /// (the first other wood unless chosen).
    fn inlay_pair(&self, woods: &[(String, String)]) -> (String, String) {
        let ground = self
            .inlay
            .ground
            .clone()
            .unwrap_or_else(|| self.material.clone());
        let insert = self.inlay.insert.clone().unwrap_or_else(|| {
            woods
                .iter()
                .map(|(id, _)| id)
                .find(|id| id.contains("walnut") && **id != ground)
                .or_else(|| woods.iter().map(|(id, _)| id).find(|id| **id != ground))
                .cloned()
                .unwrap_or_else(|| ground.clone())
        });
        (ground, insert)
    }

    fn make_inlay(&self, ground: &str, insert: &str) -> Result<Inlay, String> {
        let s = &self.inlay;
        if s.svg_path.trim().is_empty() {
            return Err("Choose the motif: an SVG file (or drop one on this window).".to_owned());
        }
        let text = io::read_text(s.svg_path.trim())?;
        let motif = ll_io::svg_import::motif(&text, um(s.size)).map_err(|e| e.to_string())?;
        let b = self.profiles.as_ref().ok_or("no wood profiles")?;
        let find = |id: &str| b.material(id).cloned().ok_or(format!("no wood `{id}`"));
        let (gm, im) = (find(ground)?, find(insert)?);
        let t = self.thickness();
        let board = if s.round {
            (um(s.width), um(s.width), um(s.width) / 2)
        } else {
            let (w, h) = (um(s.width), um(s.height));
            (w, h, um(s.corner).min(w.min(h) / 2))
        };
        inlay(
            &InlaySpec {
                motif,
                board,
                gap: um(s.gap),
                backer: s.backer,
                insert_stock: super::STOCK,
            },
            &ProfilesIn::new(&gm, t),
            &ProfilesIn::new(&im, t),
        )
    }

    pub(super) fn inlay_window(&mut self, ctx: &egui::Context) {
        if !self.inlay.open {
            return;
        }
        // An SVG dropped while the window is open is its motif.
        if let Some(p) = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")))
        }) {
            self.inlay.svg_path = p.display().to_string();
        }
        let woods = self.inlay_woods();
        let (ground, insert) = self.inlay_pair(&woods);
        let s = &self.inlay;
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            s.svg_path,
            s.size,
            s.round,
            s.width,
            s.height,
            s.corner,
            ground,
            insert,
            s.gap,
            s.backer,
            self.material,
            self.thickness()
        );
        if self.inlay.made.as_ref().is_none_or(|(k, _)| *k != key) {
            let r = self.make_inlay(&ground, &insert);
            self.inlay.made = Some((key, r));
        }
        let name_of = |id: &str| {
            woods
                .iter()
                .find(|(i, _)| i == id)
                .map_or_else(|| id.to_owned(), |(_, n)| n.clone())
        };
        let mut open = true;
        let mut export = false;
        let mut browse = false;
        egui::Window::new("Inlay")
            .open(&mut open)
            .default_width(760.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(280.0);
                        let s = &mut self.inlay;
                        ui.horizontal(|ui| {
                            let l = ui.label("Motif").id;
                            ui.add(
                                egui::TextEdit::singleline(&mut s.svg_path)
                                    .hint_text("path to an SVG, or drop one here")
                                    .desired_width(path_width(200.0)),
                            )
                            .labelled_by(l);
                            browse = browse_button(ui);
                        });
                        let num = |ui: &mut egui::Ui, label: &str, v: &mut f64, r: (f64, f64), speed: f64, hover: &str| {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                ui.add(egui::DragValue::new(v).range(r.0..=r.1).speed(speed).suffix(" mm"))
                                    .labelled_by(l)
                                    .on_hover_text(hover);
                            });
                        };
                        num(ui, "Motif size", &mut s.size, (10.0, 280.0), 1.0, "The motif's longer side");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.round, true, "Round board");
                            ui.selectable_value(&mut s.round, false, "Rectangle");
                        });
                        if s.round {
                            num(ui, "Diameter", &mut s.width, (20.0, 290.0), 1.0, "The ground board's diameter");
                        } else {
                            num(ui, "Width", &mut s.width, (20.0, 290.0), 1.0, "The ground board's width");
                            num(ui, "Height", &mut s.height, (20.0, 290.0), 1.0, "The ground board's height");
                            num(ui, "Corner", &mut s.corner, (0.0, 100.0), 0.5, "The board's corner radius");
                        }
                        for (label, which, current) in [("Ground", 0, &ground), ("Inserts", 1, &insert)] {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                egui::ComboBox::from_id_salt(("inlay-wood", which))
                                    .selected_text(name_of(current))
                                    .show_ui(ui, |ui| {
                                        for (id, name) in &woods {
                                            if ui.selectable_label(id == current, name).clicked() {
                                                let slot = if which == 0 { &mut s.ground } else { &mut s.insert };
                                                *slot = Some(id.clone());
                                            }
                                        }
                                    })
                                    .response
                                    .labelled_by(l);
                            });
                        }
                        num(ui, "Gap per side", &mut s.gap, (-0.2, 0.3), 0.005, "From your T8c inlay ladder: the gap that fit best (negative is a press fit)");
                        ui.checkbox(&mut s.backer, "Backer").on_hover_text("Also cut the board's outline to glue behind: the pockets go right through");
                        ui.add_space(6.0);
                        let ok = matches!(&s.made, Some((_, Ok(m))) if m.errors.is_empty());
                        if ui
                            .add_enabled(ok, egui::Button::new("Export"))
                            .on_hover_text("Write the ground board, the insert sheet(s) and the backer to a folder of its own in the LL Studio folder")
                            .clicked()
                        {
                            export = true;
                        }
                        if !s.message.is_empty() {
                            ui.label(&s.message);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| match &self.inlay.made {
                        Some((_, Ok(m))) => {
                            // One scale for both, so inserts and pockets
                            // look the same size.
                            let span = m
                                .inserts
                                .first()
                                .map_or(span_of(&m.ground), |d| span_of(&m.ground).max(span_of(d)));
                            ui.horizontal(|ui| {
                                paint_doc(ui, &m.ground, "Ground board", span);
                                if let Some(d) = m.inserts.first() {
                                    paint_doc(ui, d, "Inserts (mirrored)", span);
                                }
                            });
                            for e in &m.errors {
                                ui.colored_label(ui.visuals().error_fg_color, e);
                            }
                            for n in &m.notes {
                                ui.label(n);
                            }
                            if m.errors.is_empty() {
                                ui.label(format!(
                                    "{} insert(s) of {} in {}.",
                                    m.pieces,
                                    name_of(&insert),
                                    name_of(&ground)
                                ));
                                for g in guide(&name_of(&ground), &name_of(&insert), self.inlay.backer) {
                                    ui.label(g);
                                }
                            }
                        }
                        Some((_, Err(e))) => {
                            ui.label(e);
                        }
                        None => {}
                    });
                });
            });
        if export && let Some((_, Ok(m))) = &self.inlay.made {
            self.inlay.message = self.write_inlay(m, &ground, &insert);
        }
        self.inlay.open = open;
        if browse {
            self.want = Some(Want::Motif);
        }
    }

    fn write_inlay(&self, m: &Inlay, ground: &str, insert: &str) -> String {
        let mut files = vec![(format!("01_inlay_ground_{ground}.svg"), &m.ground)];
        for (k, d) in m.inserts.iter().enumerate() {
            files.push((format!("{:02}_inlay_inserts_{insert}.svg", k + 2), d));
        }
        if let Some(d) = &m.backer {
            files.push((
                format!("{:02}_inlay_backer_{ground}.svg", files.len() + 1),
                d,
            ));
        }
        // Named after the motif's file.
        let motif = io::stem(std::path::Path::new(self.inlay.svg_path.trim()));
        let mut out = io::export_for(&self.export_dir, &format!("Inlay {motif}"));
        let mut n = 0;
        for (name, doc) in files {
            let stem = name.strip_suffix(".svg").unwrap_or(&name).to_owned();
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
        io::finished(out, &format!("Wrote {n} file(s)"))
    }
}

/// The drawn parts' box: (x0, y0, x1, y1), µm.
fn bounds(d: &Document) -> (i32, i32, i32, i32) {
    let mut b = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for v in d
        .paths
        .iter()
        .flat_map(|p| &p.contours)
        .flat_map(ll_core::geom::Contour::vertices)
    {
        b = (b.0.min(v.x), b.1.min(v.y), b.2.max(v.x), b.3.max(v.y));
    }
    b
}

/// The drawn parts' longer side, µm.
pub(super) fn span_of(d: &Document) -> i32 {
    let b = bounds(d);
    (b.2 - b.0).max(b.3 - b.1).max(1)
}

/// A cut document drawn in 230 points square, `span` µm across, centred:
/// outlines dark, holes red, scores and engraves blue.
pub(super) fn paint_doc(ui: &mut egui::Ui, d: &Document, caption: &str, span: i32) {
    ui.vertical(|ui| {
        let (resp, painter) = ui.allocate_painter(egui::vec2(230.0, 230.0), egui::Sense::hover());
        let r = resp.rect;
        painter.rect_filled(r, 2.0, Color32::from_rgb(0xfb, 0xf7, 0xf0));
        // The drawn parts, not the whole sheet.
        let (x0, y0, x1, y1) = bounds(d);
        if x1 > x0 {
            let k = (r.width() - 16.0) / span as f32;
            let (x0, y0) = ((x0 + x1 - span) / 2, (y0 + y1 - span) / 2);
            let at = |p: ll_core::geom::Point| {
                Pos2::new(
                    r.min.x + 8.0 + (p.x - x0) as f32 * k,
                    r.min.y + 8.0 + (p.y - y0) as f32 * k,
                )
            };
            for p in &d.paths {
                let colour = match p.op {
                    Op::Release => Color32::from_rgb(0x20, 0x20, 0x20),
                    Op::Cut => Color32::from_rgb(0xc0, 0x20, 0x20),
                    _ => Color32::from_rgb(0x20, 0x50, 0xc0),
                };
                for c in &p.contours {
                    let mut pts: Vec<Pos2> = ll_core::flatten::flatten(c, 50)
                        .into_iter()
                        .map(at)
                        .collect();
                    if c.closed
                        && let Some(&f) = pts.first()
                    {
                        pts.push(f);
                    }
                    painter.add(egui::Shape::line(pts, Stroke::new(1.0, colour)));
                }
            }
        }
        ui.label(caption);
    });
}
