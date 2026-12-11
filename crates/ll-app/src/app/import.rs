//! The import window (PLAN M6, v2.1 §6.4): a layered piece from the
//! user's own SVG drawing. Type or drop the files, check the layers in a
//! thumbnail strip (back first; move or flip them), and make the piece: it
//! opens in the editor, cut as drawn.

use super::{App, Screen};
use crate::io;
use eframe::egui;
use ll_io::svg_layers::{Dpi, Layers};
use ll_model::project::Assembly;
use ll_model::units::Um;

/// The window's settings and what it read.
#[derive(Default)]
pub(super) struct ImportState {
    pub(super) open: bool,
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
        [] => Err("Type or drop the .svg file(s) of your drawing.".to_owned()),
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

/// µm as mm to the nearest 0.1 ("120", "84.5"): a drawing's curves are
/// flattened inside its true size, so finer would read 119.996.
fn tenth(um: i32) -> String {
    let t = (i64::from(um) + 50).div_euclid(100);
    if t % 10 == 0 {
        format!("{}", t / 10)
    } else {
        format!("{}.{}", t.div_euclid(10), t.rem_euclid(10))
    }
}

/// A layer's rings drawn in `rect`, at the scale of the whole drawing's
/// box (so the thumbnails show how the layers register).
pub(super) fn thumbnail(
    ui: &egui::Ui,
    rect: egui::Rect,
    rings: &[Vec<(i32, i32)>],
    bbox: (i32, i32, i32, i32),
) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);
    let (x0, y0, x1, y1) = bbox;
    #[expect(clippy::cast_precision_loss, reason = "µm to pixels")]
    let (w, h) = ((x1 - x0).max(1) as f32, (y1 - y0).max(1) as f32);
    let k = ((rect.width() - 6.0) / w).min((rect.height() - 6.0) / h);
    let stroke = egui::Stroke::new(1.0, ui.visuals().text_color());
    for r in rings {
        #[expect(clippy::cast_precision_loss, reason = "µm to pixels")]
        let pts: Vec<egui::Pos2> = r
            .iter()
            .map(|&(x, y)| {
                egui::pos2(
                    rect.center().x + ((x - x0) as f32 - w / 2.0) * k,
                    rect.center().y + ((y - y0) as f32 - h / 2.0) * k,
                )
            })
            .collect();
        p.add(egui::Shape::closed_line(pts, stroke));
    }
}

impl App {
    pub(super) fn import_window(&mut self, ctx: &egui::Context) {
        if !self.import.open {
            return;
        }
        let dpi = if self.import.illustrator {
            Dpi::Illustrator
        } else {
            Dpi::Css
        };
        let files = self.import.files();
        let key = format!("{}|{}", files.join("\n"), self.import.illustrator);
        if self.import.read.as_ref().is_none_or(|(k, _)| *k != key) {
            let r = read(&files, dpi);
            self.import.order = r
                .as_ref()
                .map(|l| (0..l.layers.len()).collect())
                .unwrap_or_default();
            self.import.read = Some((key, r));
        }
        let mut open = true;
        let mut create = false;
        egui::Window::new("Import layers")
            .open(&mut open)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.label("A layered piece from your own drawing: an SVG's layers (Inkscape layers, or Illustrator's top-level groups), or one file per layer, back first. It's cut exactly as drawn; the checks say what's too thin or would fall out.");
                let l = ui.label("SVG files, one per line (or drop them on the window)").id;
                ui.add(egui::TextEdit::multiline(&mut self.import.paths).desired_rows(2).desired_width(f32::INFINITY))
                    .labelled_by(l);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.import.illustrator, "Illustrator file (72 px per inch)")
                        .on_hover_text("For a file whose size is in px or unitless: Illustrator's px are 1/72 in, Inkscape's 1/96");
                    ui.checkbox(&mut self.import.border, "LL Studio's frame")
                        .on_hover_text("Replace the drawing's own edge with a solid border inside the outline (18 mm; 6 mm on one layer), so the frame, combs and spacers have wood to sit on");
                    ui.checkbox(&mut self.import.bridge, "Bridge loose pieces")
                        .on_hover_text("Tie islands and cut-off wood back with bridges a wall wide, hidden behind the layer in front where they can be; otherwise they're reported and stop the export");
                    ui.checkbox(&mut self.import.glued, "Glued")
                        .on_hover_text("Glue the layers face to face instead of spacing them apart");
                });
                ui.separator();
                let Some((_, read)) = &self.import.read else {
                    return;
                };
                match read {
                    Err(e) => {
                        ui.label(e);
                    }
                    Ok(layers) => {
                        let all: Vec<&(i32, i32)> = layers.layers.iter().flat_map(|l| l.rings.iter().flatten()).collect();
                        let bbox = all.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, &&(x, y)| {
                            (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
                        });
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "{} layer(s), {} × {} mm. Back first:",
                                layers.layers.len(),
                                tenth(bbox.2 - bbox.0),
                                tenth(bbox.3 - bbox.1)
                            ));
                            if ui.button("Flip order").on_hover_text("Front first instead").clicked() {
                                self.import.order.reverse();
                            }
                        });
                        let mut swap: Option<(usize, usize)> = None;
                        egui::ScrollArea::horizontal().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let n = self.import.order.len();
                                for (pos, &k) in self.import.order.iter().enumerate() {
                                    let Some(layer) = layers.layers.get(k) else { continue };
                                    ui.vertical(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 96.0), egui::Sense::hover());
                                        thumbnail(ui, rect, &layer.rings, bbox);
                                        ui.label(format!("{}. {}", pos + 1, layer.name));
                                        ui.weak(format!("{} cut(s)", layer.rings.len()));
                                        ui.horizontal(|ui| {
                                            if pos > 0 && ui.small_button("Back").on_hover_text("Further back").clicked() {
                                                swap = Some((pos, pos - 1));
                                            }
                                            if pos + 1 < n && ui.small_button("Forward").on_hover_text("Further forward").clicked() {
                                                swap = Some((pos, pos + 1));
                                            }
                                        });
                                    });
                                }
                            });
                        });
                        if let Some((a, b)) = swap {
                            self.import.order.swap(a, b);
                        }
                        for n in &layers.notes {
                            ui.weak(n);
                        }
                        ui.add_space(6.0);
                        if ui
                            .button("Make the piece")
                            .on_hover_text("Open it in the editor, the first layer at the back")
                            .clicked()
                        {
                            create = true;
                        }
                    }
                }
            });
        self.import.open = open;
        if create {
            self.make_imported(ctx);
        }
    }

    /// Builds the piece from the read layers in the chosen order and opens
    /// it.
    fn make_imported(&mut self, ctx: &egui::Context) {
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
            bridge: self.import.bridge,
        };
        match ll_engine::byo::piece(&drawn, assembly, opts) {
            Ok(b) => {
                let n = b.piece.layers.len();
                let name = drawn.last().map_or_else(
                    || "Imported piece".to_owned(),
                    |(n, _)| format!("Imported: {n}"),
                );
                let doc = super::document_of(b.piece, &name);
                self.open_document(doc, ctx, n.saturating_sub(1));
                self.screen = Screen::Editor;
                self.import.open = false;
                self.message = format!(
                    "{} Cut as drawn: the checks say what to fix in the drawing.",
                    b.notes.join(" ")
                );
            }
            Err(e) => self.message = e,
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
            [tenth(119_996), tenth(84_460), tenth(84_440), tenth(0)],
            ["120", "84.5", "84.4", "0"]
        );
    }
}
