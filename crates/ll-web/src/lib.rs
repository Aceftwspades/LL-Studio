//! **LL Studio in the browser** (PLAN M10's web build): pick a style, a
//! built-in wood, a size and a number of layers, see the whole stack or
//! each layer as it will be cut with the cutting time, and download the
//! cut files (per sheet: SVG in LightBurn's colours, a LightBurn project,
//! GRBL G-code), all in the page: nothing is sent anywhere.
//!
//! - **Same engine:** the pieces are made by the same recipes and checked
//!   and nested by the same engine as the desktop app and `ll-cli`, on
//!   the page's one thread (the engine's inline evaluator; the browser has
//!   no threads to spare), against the chosen built-in wood (3 mm).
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

/// The wood the page cuts for unless another is picked.
const MATERIAL: &str = "ply-3mm-20w";
/// Its thickness, µm.
const THICKNESS: i32 = 3_000;
/// A 12″ sheet, µm.
const SHEET: (i32, i32) = (304_800, 304_800);
/// The G-code's full power: GRBL's default `$30`.
pub const S_MAX: u32 = 1_000;

/// The woods offered: each built-in material's id and a label naming the
/// laser it is set up for.
///
/// # Errors
/// If the built-in profiles can't be read.
pub fn woods() -> Result<Vec<(String, String)>, String> {
    let b = ll_export::builtins::builtins().map_err(|e| e.to_string())?;
    Ok(b.materials
        .iter()
        .map(|m| {
            let laser = b
                .machine(&m.machine)
                .map_or(m.machine.as_str(), |x| x.name.as_str());
            (m.id.clone(), format!("{} ({laser})", m.name))
        })
        .collect())
}

/// One sheet's cut files.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// The file name without its extension, e.g. `01_sheet_1of2`.
    pub stem: String,
    /// The SVG (LightBurn's colours).
    pub svg: String,
    /// A LightBurn project with the wood's settings.
    pub lbrn2: String,
    /// GRBL G-code with the wood's settings, full power [`S_MAX`].
    pub gcode: String,
}

/// A made piece: each layer's material (back first) and each sheet's
/// files.
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// Each layer's material, back first.
    pub layers: Vec<Vec<Shape>>,
    /// Each sheet's files.
    pub sheets: Vec<Sheet>,
    /// The cutting time, in words (an estimate from the wood's settings).
    pub time: String,
    /// Notes worth reading before cutting.
    pub notes: Vec<String>,
}

/// Makes `style` (an index into [`STYLES`]) `diameter_mm` across with
/// `layers` layers in the built-in material `wood` (see [`woods`]):
/// evaluated, checked and nested, ready to cut.
///
/// # Errors
/// If the built-in profiles can't be read, `wood` isn't one, or the piece
/// can't be made or nested.
pub fn make(style: usize, layers: u32, diameter_mm: i32, wood: &str) -> Result<Made, String> {
    let b = ll_export::builtins::builtins().map_err(|e| e.to_string())?;
    let m = b
        .material(wood)
        .ok_or_else(|| format!("no built-in material {wood}"))?;
    let motion = b.machine(&m.machine).map_or_else(
        || ll_export::time::Motion::for_controller(ll_model::profiles::Controller::Grbl),
        ll_export::time::Motion::for_machine,
    );
    let cut = ll_export::time::CutSettings::of(m);
    let w = Wood::of(m.min_width.get(), m.min_gap.get(), m.grain_factor_milli);
    let (_, recipe) = STYLES.get(style).copied().unwrap_or(STYLES[0]);
    let piece = recipe(
        layers.clamp(2, 9),
        diameter_mm.clamp(120, 290) * 1_000,
        2 * THICKNESS,
        w,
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
    let estimates: Vec<_> = sheets
        .iter()
        .map(|s| ll_export::time::estimate(&s.doc, cut, &motion))
        .collect();
    Ok(Made {
        layers: eval
            .layers
            .iter()
            .map(|l| l.written.written().material.clone())
            .collect(),
        sheets: sheets
            .iter()
            .enumerate()
            .map(|(k, s)| Sheet {
                stem: format!("{:02}_sheet_{}of{n}", k + 1, k + 1),
                svg: ll_export::svg::write::write(&s.doc),
                lbrn2: ll_export::lbrn2::write(&s.doc, cut, None).0,
                gcode: ll_export::gcode::write(&s.doc, cut, S_MAX),
            })
            .collect(),
        time: ll_export::time::sum(&estimates).words(),
        notes,
    })
}

/// Which files a download hands over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One SVG per sheet.
    Svg,
    /// One LightBurn project per sheet.
    Lbrn2,
    /// One G-code file per sheet.
    Gcode,
}

impl Made {
    /// Each sheet's file of `kind`: name, MIME type and text.
    pub fn files(&self, kind: Kind) -> Vec<(String, &'static str, &str)> {
        self.sheets
            .iter()
            .map(|s| match kind {
                Kind::Svg => (format!("{}.svg", s.stem), "image/svg+xml", s.svg.as_str()),
                Kind::Lbrn2 => (
                    format!("{}.lbrn2", s.stem),
                    "application/xml",
                    s.lbrn2.as_str(),
                ),
                Kind::Gcode => (format!("{}.gcode", s.stem), "text/plain", s.gcode.as_str()),
            })
            .collect()
    }
}

/// The colour layer `k` of `n` is drawn in on the stack view: back layers
/// darker, the front lightest, like the wood in a lit frame.
#[must_use]
pub fn shade(k: usize, n: usize) -> [u8; 3] {
    let dark = [70.0_f32, 40.0, 20.0];
    let light = [235.0_f32, 190.0, 130.0];
    #[expect(clippy::cast_precision_loss, reason = "a handful of layers")]
    let t = if n <= 1 {
        1.0
    } else {
        k as f32 / (n - 1) as f32
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "0–255 by construction"
    )]
    let c = [0, 1, 2].map(|i| (dark[i] + (light[i] - dark[i]) * t + 0.5) as u8);
    c
}

/// What the viewer shows: the whole stack, or one layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    /// Every layer, back to front.
    Stack,
    /// One layer (an index into `Made::layers`).
    Layer(usize),
}

/// The page's state.
pub struct WebApp {
    style: usize,
    layers: u32,
    diameter_mm: i32,
    woods: Vec<(String, String)>,
    wood: String,
    view: View,
    made: Option<Made>,
    message: String,
}

impl Default for WebApp {
    fn default() -> Self {
        let (woods, message) = match woods() {
            Ok(w) => (w, "Pick a style and a wood, and press Make.".to_owned()),
            Err(e) => (Vec::new(), e),
        };
        Self {
            style: 0,
            layers: 5,
            diameter_mm: 200,
            woods,
            wood: MATERIAL.to_owned(),
            view: View::Stack,
            made: None,
            message,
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

impl WebApp {
    fn inputs(&self) -> (usize, u32, i32, String) {
        (self.style, self.layers, self.diameter_mm, self.wood.clone())
    }

    fn invalidate_if_edited(&mut self, before: &(usize, u32, i32, String)) {
        if self.made.is_some() && &self.inputs() != before {
            self.made = None;
            self.message = "Settings changed. Press Make to refresh files.".to_owned();
        }
    }

    fn make_now(&mut self) {
        self.made = None;
        match make(self.style, self.layers, self.diameter_mm, &self.wood) {
            Ok(m) => {
                let sheets = match m.sheets.len() {
                    1 => "1 sheet".to_owned(),
                    n => format!("{n} sheets"),
                };
                self.message = if m.notes.is_empty() {
                    format!("{sheets}, about {} of cutting. Ready to cut.", m.time)
                } else {
                    format!(
                        "{sheets}, about {} of cutting. {} notes to check: {}",
                        m.time,
                        m.notes.len(),
                        m.notes.join("; ")
                    )
                };
                if let View::Layer(k) = self.view {
                    self.view = View::Layer(k.min(m.layers.len().saturating_sub(1)));
                }
                self.made = Some(m);
            }
            Err(e) => self.message = e,
        }
    }
}

impl eframe::App for WebApp {
    fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
        use eframe::egui;
        egui::Panel::top("controls").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let before = self.inputs();
                ui.strong("LL Studio");
                egui::ComboBox::from_id_salt("style")
                    .selected_text(STYLES[self.style.min(STYLES.len() - 1)].0)
                    .show_ui(ui, |ui| {
                        for (k, (name, _)) in STYLES.iter().enumerate() {
                            ui.selectable_value(&mut self.style, k, *name);
                        }
                    });
                let label = self
                    .woods
                    .iter()
                    .find(|(id, _)| *id == self.wood)
                    .map_or(self.wood.as_str(), |(_, l)| l.as_str());
                egui::ComboBox::from_id_salt("wood")
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for (id, l) in &self.woods {
                            ui.selectable_value(&mut self.wood, id.clone(), l);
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
                self.invalidate_if_edited(&before);
                if ui.button("Make").clicked() {
                    self.make_now();
                }
            });
            if let Some(m) = &self.made {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Download:");
                    for (kind, text, tip) in [
                        (
                            Kind::Svg,
                            "SVG",
                            "One SVG per sheet, in LightBurn's colours.",
                        ),
                        (
                            Kind::Lbrn2,
                            "LightBurn",
                            "One LightBurn project per sheet with the wood's settings.",
                        ),
                        (
                            Kind::Gcode,
                            "G-code",
                            "One GRBL G-code file per sheet with the wood's settings; \
                             full power is S1000 (GRBL's default $30).",
                        ),
                    ] {
                        if ui.button(text).on_hover_text(tip).clicked() {
                            for (name, mime, body) in m.files(kind) {
                                download(&name, mime, body);
                            }
                        }
                    }
                });
            }
            ui.label(&self.message);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(m) = &self.made else {
                return;
            };
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.view, View::Stack, "Stack");
                for k in (0..m.layers.len()).rev() {
                    ui.selectable_value(&mut self.view, View::Layer(k), format!("Layer {}", k + 1));
                }
            });
            let rect = ui.available_rect_before_wrap();
            #[expect(clippy::cast_precision_loss, reason = "µm to screen points")]
            let size = (self.diameter_mm * 1_000) as f32 * 1.05;
            let painter = ui.painter_at(rect);
            let n = m.layers.len();
            let shown: Vec<(usize, &Vec<Shape>)> = match self.view {
                View::Stack => m.layers.iter().enumerate().collect(),
                View::Layer(k) => m.layers.get(k).map(|l| (k, l)).into_iter().collect(),
            };
            for (k, layer) in shown {
                let colour = match self.view {
                    View::Stack => {
                        let [r, g, b] = shade(k, n);
                        egui::Color32::from_rgb(r, g, b)
                    }
                    View::Layer(_) => egui::Color32::from_rgb(200, 60, 40),
                };
                let width = if self.view == View::Stack { 1.5 } else { 1.0 };
                for ring in rings_in(layer, rect, size) {
                    painter.add(egui::Shape::line(ring, egui::Stroke::new(width, colour)));
                }
            }
        });
    }
}

/// Offers `text` as a file named `name` of type `mime` (the browser's
/// download).
#[cfg(target_arch = "wasm32")]
fn download(name: &str, mime: &str, text: &str) {
    use wasm_bindgen::JsCast as _;
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(text));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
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
fn download(_name: &str, _mime: &str, _text: &str) {}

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
    fn editing_any_input_or_failing_a_rebuild_removes_old_files() {
        let mut app = WebApp::default();
        let edits: [fn(&mut WebApp); 4] = [
            |a| a.diameter_mm = 250,
            |a| a.layers = 3,
            |a| a.style = 1,
            |a| a.wood = "walnut-3mm-20w".to_owned(),
        ];
        for edit in edits {
            app.make_now();
            let before = app.inputs();
            app.invalidate_if_edited(&before);
            assert!(app.made.is_some());
            edit(&mut app);
            app.invalidate_if_edited(&before);
            assert!(app.made.is_none());
        }
        app.make_now();
        assert!(app.made.is_some());
        app.wood = "missing".to_owned();
        app.make_now();
        assert!(app.made.is_none());
        assert!(app.message.contains("missing"));
        app.wood = MATERIAL.to_owned();
        app.make_now();
        assert!(app.made.is_some());
    }

    #[test]
    fn every_style_makes_a_piece_ready_to_cut() {
        // The cheapest size: every style evaluates and nests.
        for (k, (name, _)) in STYLES.iter().enumerate() {
            let m = make(k, 3, 160, MATERIAL).unwrap_or_else(|e| unreachable!("{name}: {e}"));
            assert_eq!(m.layers.len(), 3, "{name}");
            assert!(!m.sheets.is_empty(), "{name}");
            assert!(
                m.sheets.iter().all(|s| s.svg.starts_with("<?xml")),
                "{name}"
            );
        }
    }

    #[test]
    fn every_wood_is_offered_and_each_sheet_has_all_three_files() {
        let w = woods().unwrap();
        assert!(w.iter().any(|(id, _)| id == MATERIAL));
        assert!(w.iter().any(|(_, l)| l.starts_with("Walnut 3 mm (")));
        let m = make(0, 3, 160, "walnut-3mm-20w").unwrap();
        assert!(!m.time.is_empty());
        for kind in [Kind::Svg, Kind::Lbrn2, Kind::Gcode] {
            let files = m.files(kind);
            assert_eq!(files.len(), m.sheets.len());
            for (name, _, body) in files {
                assert!(
                    name.starts_with("01_") || name.contains("_sheet_"),
                    "{name}"
                );
                assert!(!body.is_empty(), "{name}");
            }
        }
        let (name, mime, g) = &m.files(Kind::Gcode)[0];
        assert!(name.ends_with(".gcode") && *mime == "text/plain");
        assert!(g.contains("M4"), "dynamic power");
        assert!(m.files(Kind::Lbrn2)[0].2.contains("LightBurnProject"));
        assert!(make(0, 3, 160, "no-such-wood").is_err());
    }

    #[test]
    fn the_stack_shades_back_layers_darker() {
        assert_eq!(shade(0, 5), [70, 40, 20]);
        assert_eq!(shade(4, 5), [235, 190, 130]);
        assert_eq!(shade(0, 1), [235, 190, 130]);
        let mid = shade(2, 5);
        assert!((70..235).contains(&mid[0]));
    }
}
