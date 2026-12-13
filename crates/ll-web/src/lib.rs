//! **LL Studio in the browser** (PLAN M10's web build, first cut): pick a
//! style, a size and a number of layers, see each layer as it will be
//! cut, and download the cut files (one SVG per sheet, LightBurn's
//! colours), all in the page: nothing is sent anywhere.
//!
//! - **Same engine:** the pieces are made by the same recipes and checked
//!   and nested by the same engine as the desktop app and `ll-cli`, on
//!   the page's one thread (the engine's inline evaluator; the browser has
//!   no threads to spare). The wood is 3 mm Baltic birch ply on the
//!   built-in 20 W diode profile.
//! - **The page:** the app runs in a `<canvas>` (`web/index.html`); see
//!   `web/README.md` for building it.
//!
//! Everything but the browser entry point builds on the desktop too, so
//! the workspace's checks cover it.

use ll_core::geom::Point;
use ll_core::ops::Shape;
use ll_engine::key::Lod;
use ll_engine::pipeline::{Evaluator, ProfilesIn};
use ll_gen::recipe::Wood;
use ll_model::project::Piece;
use std::collections::BTreeSet;

/// A recipe: layers, diameter (µm), gap (µm), wood → piece.
type Recipe = fn(u32, i32, i32, Wood) -> Piece;

/// The styles offered: name and recipe.
pub const STYLES: [(&str, Recipe); 13] = [
    ("Lace mandala", ll_gen::recipe::mandala_piece),
    ("Islamic star lace", ll_gen::recipe::islamic_piece),
    ("Sunflower", ll_gen::recipe::sunflower_piece),
    ("Theta maze", ll_gen::recipe::maze_piece),
    ("Quasicrystal", ll_gen::recipe::multigrid_piece),
    ("Celtic knot", ll_gen::recipe::knot_piece),
    ("Kolam", ll_gen::recipe::kolam_piece),
    ("Rose window", ll_gen::recipe::tracery_piece),
    ("Art deco sunburst", ll_gen::recipe::deco_piece),
    ("Hyperbolic tiling", ll_gen::recipe::hyperbolic_piece),
    ("Leaf veins", ll_gen::recipe::growth_piece),
    ("Isohedral tessellation", ll_gen::recipe::isohedral_piece),
    ("Region fills", ll_gen::recipe::regionfill_piece),
];

/// The wood the page cuts for.
const MATERIAL: &str = "ply-3mm-20w";
/// Its thickness, µm.
const THICKNESS: i32 = 3_000;
/// A 12″ sheet, µm.
const SHEET: (i32, i32) = (304_800, 304_800);

/// A made piece: each layer's material (back first) and each sheet's SVG.
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// Each layer's material, back first.
    pub layers: Vec<Vec<Shape>>,
    /// Each sheet: a file name and the SVG.
    pub sheets: Vec<(String, String)>,
    /// Notes worth reading before cutting.
    pub notes: Vec<String>,
}

/// Makes `style` (an index into [`STYLES`]) `diameter_mm` across with
/// `layers` layers: evaluated, checked and nested, ready to cut.
///
/// # Errors
/// If the built-in profiles can't be read, or the piece can't be made or
/// nested.
pub fn make(style: usize, layers: u32, diameter_mm: i32) -> Result<Made, String> {
    let b = ll_export::builtins::builtins().map_err(|e| e.to_string())?;
    let m = b
        .material(MATERIAL)
        .ok_or_else(|| format!("no built-in material {MATERIAL}"))?;
    let wood = Wood::of(m.min_width.get(), m.min_gap.get(), m.grain_factor_milli);
    let (_, recipe) = STYLES.get(style).copied().unwrap_or(STYLES[0]);
    let piece = recipe(
        layers.clamp(2, 9),
        diameter_mm.clamp(120, 290) * 1_000,
        2 * THICKNESS,
        wood,
    );
    let eval = Evaluator::new(256 << 20)
        .evaluate(&piece, &ProfilesIn::new(m, THICKNESS), Lod::Full)
        .map_err(|e| e.to_string())?;
    let notes = eval
        .issues
        .iter()
        .filter(|i| i.finding.code.severity() != ll_model::issue::Severity::Info)
        .map(|i| format!("layer {}: {:?}", i.index + 1, i.finding.code))
        .collect();
    let sheets = match ll_engine::export::export_sheets(&piece, &eval, &BTreeSet::new(), SHEET)
        .map_err(|e| e.to_string())?
    {
        Ok(sheets) => sheets,
        Err(blocked) => return Err(format!("the piece can't be nested: {blocked:?}")),
    };
    let n = sheets.len();
    Ok(Made {
        layers: eval
            .layers
            .iter()
            .map(|l| l.written.written().material.clone())
            .collect(),
        sheets: sheets
            .iter()
            .enumerate()
            .map(|(k, s)| {
                (
                    format!("{:02}_sheet_{}of{n}.svg", k + 1, k + 1),
                    ll_export::svg::write::write(&s.doc),
                )
            })
            .collect(),
        notes,
    })
}

/// The page's state.
pub struct WebApp {
    style: usize,
    layers: u32,
    diameter_mm: i32,
    shown: usize,
    made: Option<Made>,
    message: String,
}

impl Default for WebApp {
    fn default() -> Self {
        Self {
            style: 0,
            layers: 5,
            diameter_mm: 200,
            shown: 0,
            made: None,
            message: "Pick a style and press Make.".to_owned(),
        }
    }
}

/// The rings of `shapes` scaled into `rect` (µm, centred on the origin,
/// `size` µm across).
fn rings_in(shapes: &[Shape], rect: eframe::egui::Rect, size: f32) -> Vec<Vec<eframe::egui::Pos2>> {
    let scale = rect.width().min(rect.height()) / size.max(1.0);
    #[expect(clippy::cast_precision_loss, reason = "µm to screen points")]
    let at = |p: &Point| rect.center() + eframe::egui::vec2(p.x as f32 * scale, p.y as f32 * scale);
    shapes
        .iter()
        .flatten()
        .map(|r| {
            let mut pts: Vec<_> = r.iter().map(at).collect();
            if let Some(&first) = pts.first() {
                pts.push(first);
            }
            pts
        })
        .collect()
}

impl eframe::App for WebApp {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        use eframe::egui;
        egui::Panel::top("controls").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("LL Studio");
                egui::ComboBox::from_id_salt("style")
                    .selected_text(STYLES[self.style.min(STYLES.len() - 1)].0)
                    .show_ui(ui, |ui| {
                        for (k, (name, _)) in STYLES.iter().enumerate() {
                            ui.selectable_value(&mut self.style, k, *name);
                        }
                    });
                ui.add(
                    egui::DragValue::new(&mut self.layers)
                        .range(2..=9)
                        .suffix(" layers"),
                );
                ui.add(
                    egui::DragValue::new(&mut self.diameter_mm)
                        .range(120..=290)
                        .suffix(" mm"),
                );
                if ui.button("Make").clicked() {
                    match make(self.style, self.layers, self.diameter_mm) {
                        Ok(m) => {
                            self.message = if m.notes.is_empty() {
                                format!("{} sheets, ready to cut.", m.sheets.len())
                            } else {
                                format!("{} notes to check: {}", m.notes.len(), m.notes.join("; "))
                            };
                            self.shown = m.layers.len().saturating_sub(1);
                            self.made = Some(m);
                        }
                        Err(e) => self.message = e,
                    }
                }
                if let Some(m) = &self.made
                    && ui.button("Download sheets").clicked()
                {
                    for (name, svg) in &m.sheets {
                        download(name, svg);
                    }
                }
            });
            ui.label(&self.message);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(m) = &self.made else {
                return;
            };
            ui.horizontal(|ui| {
                for k in (0..m.layers.len()).rev() {
                    ui.selectable_value(&mut self.shown, k, format!("Layer {}", k + 1));
                }
            });
            let rect = ui.available_rect_before_wrap();
            #[expect(clippy::cast_precision_loss, reason = "µm to screen points")]
            let size = (self.diameter_mm * 1_000) as f32 * 1.05;
            let painter = ui.painter_at(rect);
            for ring in rings_in(
                m.layers.get(self.shown).map_or(&[][..], Vec::as_slice),
                rect,
                size,
            ) {
                painter.add(egui::Shape::line(
                    ring,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(200, 60, 40)),
                ));
            }
        });
    }
}

/// Offers `text` as a file named `name` (the browser's download).
#[cfg(target_arch = "wasm32")]
fn download(name: &str, text: &str) {
    use wasm_bindgen::JsCast as _;
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(text));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("image/svg+xml");
    let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Some(a) = doc
        .create_element("a")
        .ok()
        .and_then(|e| e.dyn_into::<web_sys::HtmlAnchorElement>().ok())
    {
        a.set_href(&url);
        a.set_download(name);
        a.click();
    }
    let _ = web_sys::Url::revoke_object_url(&url);
}

/// On the desktop there is no browser to hand a file to.
#[cfg(not(target_arch = "wasm32"))]
fn download(_name: &str, _text: &str) {}

/// The page's entry point: runs the app in the canvas `ll_canvas`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use wasm_bindgen::JsCast as _;
    wasm_bindgen_futures::spawn_local(async {
        let Some(canvas) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("ll_canvas"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            return;
        };
        let _ = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|_| Ok(Box::new(WebApp::default()))),
            )
            .await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_makes_a_piece_ready_to_cut() {
        // The cheapest size: every style evaluates and nests.
        for (k, (name, _)) in STYLES.iter().enumerate() {
            let m = make(k, 3, 160).unwrap_or_else(|e| unreachable!("{name}: {e}"));
            assert_eq!(m.layers.len(), 3, "{name}");
            assert!(!m.sheets.is_empty(), "{name}");
            assert!(
                m.sheets.iter().all(|(_, svg)| svg.starts_with("<?xml")),
                "{name}"
            );
        }
    }
}
