//! The import window (PLAN M6, v2.1 §6.4): a layered piece from the
//! user's own SVG drawing. Type or drop the files, check the layers in a
//! thumbnail strip (back first; move or flip them), and make the piece: it
//! opens in the editor, cut as drawn.

use super::App;
use super::document::{Opening, Want};
use crate::controls::{Controls, IconButton, Primary, Tone};
use crate::icon::Icon;
use crate::theme::{self, colors};
use crate::{dialogs, io};
use eframe::egui;
use egui::{Label, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2, vec2};
use ll_io::svg_layers::{Dpi, Layers};
use ll_model::project::Assembly;
use ll_model::units::Um;
use ll_model::words::{count, tenths};

/// The window's settings and what it read.
#[derive(Default)]
pub(super) struct ImportState {
    /// The files, one per line (one file: its layers; more: a layer each).
    pub(super) paths: String,
    illustrator: bool,
    glued: bool,
    /// LL Studio's border instead of the drawing's own edge.
    border: bool,
    /// Loose pieces tied back with bridges.
    bridge: bool,
    /// What the files gave, for the paths and DPI it was read with.
    pub(super) read: Option<(String, Result<Layers, String>)>,
    /// The layers' order, back first: indices into the read layers.
    order: Vec<usize>,
}

impl ImportState {
    /// Adds a dropped file to the list.
    pub(super) fn add(&mut self, path: &str) {
        if !self.paths.is_empty() && !self.paths.ends_with('\n') {
            self.paths.push('\n');
        }
        self.paths.push_str(path);
    }

    fn files(&self) -> Vec<String> {
        self.paths
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

/// The files read as layers: one file's layers, or a layer per file.
fn read(files: &[String], dpi: Dpi) -> Result<Layers, String> {
    let texts: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            let name = std::path::Path::new(f)
                .file_stem()
                .map_or_else(|| f.clone(), |s| s.to_string_lossy().into_owned());
            io::read_text(f).map(|t| (name, t))
        })
        .collect::<Result<_, _>>()?;
    match texts.as_slice() {
        [] => Err("Choose the .svg file or files of your drawing, or drop them here.".to_owned()),
        [(name, text)] => {
            ll_io::svg_layers::read(text, name, dpi).map_err(|e| format!("{name}: {e}"))
        }
        many => {
            let refs: Vec<(&str, &str)> =
                many.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
            ll_io::svg_layers::read_files(&refs, dpi).map_err(|e| e.to_string())
        }
    }
}

/// A layer's rings in a picture `side` points square, at the scale of the
/// whole drawing's box (so the pictures show how the layers register).
pub(super) fn thumbnail(
    ui: &mut Ui,
    side: f32,
    rings: &[Vec<(i32, i32)>],
    (x0, y0, x1, y1): (i32, i32, i32, i32),
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    let c = colors(ui);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, c.field);
    #[expect(clippy::cast_precision_loss, reason = "µm to points")]
    let (w, h) = ((x1 - x0).max(1) as f32, (y1 - y0).max(1) as f32);
    let k = (side - 10.0) / w.max(h);
    for r in rings {
        #[expect(clippy::cast_precision_loss, reason = "µm to points")]
        let at = |&(x, y): &(i32, i32)| {
            let from = vec2((x - x0) as f32 - w / 2.0, (y - y0) as f32 - h / 2.0);
            rect.center() + from * k
        };
        let ring = r.iter().map(at).collect();
        p.add(egui::Shape::closed_line(ring, Stroke::new(1.0, c.text)));
    }
}

/// The drawing's layers side by side in their `order`, back first, to move
/// and flip.
fn drawn_layers(ui: &mut Ui, layers: &Layers, order: &mut [usize]) {
    let all = layers.layers.iter().flat_map(|l| l.rings.iter().flatten());
    let bbox = all.fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, &(x, y)| {
        (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
    });
    ui.horizontal(|ui| {
        ui.label(format!(
            "{}, {} × {} mm. Back first:",
            count(layers.layers.len(), "layer"),
            tenths(bbox.2 - bbox.0),
            tenths(bbox.3 - bbox.1)
        ));
        if ui
            .button("Flip order")
            .on_hover_text("Front first instead")
            .clicked()
        {
            order.reverse();
        }
    });
    let mut swap: Option<(usize, usize)> = None;
    ScrollArea::horizontal().show(ui, |ui| {
        ui.horizontal(|ui| {
            for (pos, &k) in order.iter().enumerate() {
                let Some(layer) = layers.layers.get(k) else {
                    continue;
                };
                ui.vertical(|ui| {
                    thumbnail(ui, 112.0, &layer.rings, bbox);
                    ui.label(format!("{}. {}", pos + 1, layer.name));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let move_to = |ui: &mut Ui, on: bool, icon, name, about| {
                            let b = IconButton::new(icon, name).small();
                            ui.add_enabled(on, b).on_hover_text(about).clicked()
                        };
                        let back = "Further back";
                        if move_to(ui, pos > 0, Icon::ARROW_LEFT, back, back) {
                            swap = Some((pos, pos - 1));
                        }
                        let forth = "Further forward";
                        let on = pos + 1 < order.len();
                        if move_to(ui, on, Icon::ARROW_RIGHT, forth, forth) {
                            swap = Some((pos, pos + 1));
                        }
                        ui.label(theme::small(count(layer.rings.len(), "cut"), ui));
                    });
                });
            }
        });
    });
    if let Some((a, b)) = swap {
        order.swap(a, b);
    }
    for n in &layers.notes {
        ui.add(Label::new(theme::small(n, ui)).wrap());
    }
}

impl App {
    /// Reads the files again when they, or how they're read, have changed.
    fn read_drawing(&mut self) {
        let s = &mut self.import;
        let files = s.files();
        let key = format!("{}|{}", files.join("\n"), s.illustrator);
        if s.read.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let dpi = if s.illustrator {
            Dpi::Illustrator
        } else {
            Dpi::Css
        };
        let r = read(&files, dpi);
        let n = r.as_ref().map_or(0, |l| l.layers.len());
        s.order = (0..n).collect();
        s.read = Some((key, r));
    }

    pub(super) fn import_body(&mut self, ui: &mut Ui) {
        ui.label("A layered piece from your own drawing: an SVG's layers (Inkscape's layers, or Illustrator's top-level groups), or a file for each layer, back first. It's cut exactly as drawn; the checks say what's too thin or would fall out.");
        let l = ui.label("SVG files, one to a line; or drop them here").id;
        ui.horizontal_top(|ui| {
            let room = if dialogs::SYSTEM { 92.0 } else { 0.0 };
            let e = TextEdit::multiline(&mut self.import.paths)
                .desired_rows(2)
                .desired_width(ui.available_width() - room);
            ui.field(e).labelled_by(l);
            self.browse(ui, Want::Drawing);
        });
        let s = &mut self.import;
        ui.horizontal_wrapped(|ui| {
            ui.check(&mut s.illustrator, "Illustrator file (72 px per inch)")
                .on_hover_text("For a file whose size is in px or unitless: Illustrator's px are 1/72 in, Inkscape's 1/96");
            ui.check(&mut s.border, "LL Studio's frame")
                .on_hover_text("Replace the drawing's own edge with a solid border inside the outline (18 mm; 6 mm on one layer), so the frame, combs and spacers have wood to sit on");
            ui.check(&mut s.bridge, "Bridge loose pieces")
                .on_hover_text("Tie islands and cut-off wood back with bridges a wall wide, hidden behind the layer in front where they can be; otherwise they're reported and stop the export");
            ui.check(&mut s.glued, "Glued")
                .on_hover_text("Glue the layers face to face instead of spacing them apart");
        });
        ui.add_space(4.0);
        self.read_drawing();
        let empty = self.import.paths.trim().is_empty();
        match &self.import.read {
            None => {}
            // Nothing is wrong yet: the files are still to be chosen.
            Some((_, Err(e))) if empty => {
                ui.weak(e);
            }
            Some((_, Err(e))) => {
                ui.notice(Tone::Error, e.as_str());
            }
            Some((_, Ok(layers))) => drawn_layers(ui, layers, &mut self.import.order),
        }
    }

    pub(super) fn import_foot(&mut self, ui: &mut Ui) {
        let ready = matches!(&self.import.read, Some((_, Ok(_))));
        if ui
            .add_enabled(ready, Primary("Make the piece"))
            .on_hover_text("Open it in the editor, the first layer at the back")
            .clicked()
        {
            self.make_imported();
        }
    }

    /// Builds the piece from the read layers in the chosen order and opens
    /// it.
    fn make_imported(&mut self) {
        let Some((_, Ok(layers))) = &self.import.read else {
            return;
        };
        let drawn: Vec<ll_engine::byo::DrawnLayer> = self
            .import
            .order
            .iter()
            .filter_map(|&k| layers.layers.get(k))
            .map(|l| (l.name.clone(), l.rings.clone()))
            .collect();
        let assembly = if self.import.glued {
            Assembly::Glued
        } else {
            Assembly::Spaced {
                gap: Um::new_checked(i64::from(2 * super::THICKNESS)).unwrap_or(Um::ZERO),
            }
        };
        let opts = ll_engine::byo::Opts {
            frame: if self.import.border {
                ll_engine::byo::Frame::Border
            } else {
                ll_engine::byo::Frame::Drawn
            },
            bridge: if self.import.bridge {
                ll_engine::byo::Bridge::All
            } else {
                ll_engine::byo::Bridge::None
            },
        };
        match ll_engine::byo::piece(&drawn, assembly, opts) {
            Ok(b) => {
                let name = drawn.last().map_or_else(
                    || "Imported piece".to_owned(),
                    |(n, _)| format!("Imported: {n}"),
                );
                let doc = super::document_of(b.piece, &name);
                self.open_piece(Opening::made(doc).saying(format!(
                    "{} Cut as drawn: the checks say what to fix in the drawing.",
                    b.notes.join(" ")
                )));
            }
            Err(e) => self.fail(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_go_one_per_line() {
        let mut s = ImportState::default();
        s.add("/a/back.svg");
        s.add("/a/front.svg");
        assert_eq!(s.files(), ["/a/back.svg", "/a/front.svg"]);
        assert!(read(&[], Dpi::Css).is_err());
        assert_eq!(
            [tenths(119_996), tenths(84_460), tenths(84_440), tenths(0)],
            ["120", "84.5", "84.4", "0"]
        );
    }
}
