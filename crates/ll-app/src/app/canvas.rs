//! The canvas (UI_DESIGN §3.2, §6): the piece from the front (Stack), its
//! layers side by side (Exploded) and the sheets as they'll be cut, each
//! layer in its own wood, with soft shadows between them; and the toolbar
//! that floats over it: which view, and the zoom.
//!
//! `ll_render::flat` draws the picture, only when something in it changed.
//! Without wgpu (the OpenGL build, the tests) egui draws the same items,
//! flat.

use super::front::{self, Front};
use super::tools::Thing;
use super::{App, View, keys, pictures, place_word, stock};
use crate::controls::{IconButton, Tip, Tone, dragged, elided, floating};
use crate::icon::Icon;
use crate::theme::{self, colors};
use eframe::egui;
use eframe::egui_wgpu::wgpu::FilterMode;
use egui::emath::GuiRounding as _;
use egui::{Align2, Color32, Pos2, Rect, Rgba, Shape, Stroke, TextStyle, Vec2, pos2, vec2};
use ll_engine::export::{PartKind, PlannedPart};
use ll_engine::key::Lod;
use ll_engine::pipeline::Evaluation;
use ll_mesh::Mesh2D;
use ll_model::ids::{LayerId, ModelRev};
use ll_model::issue::{IssueId, Severity};
use ll_render::flat::{Flat, Item, Look, Skin};

/// The closest and the furthest the 2D views zoom (1: the piece fits).
const ZOOM: core::ops::RangeInclusive<f32> = 0.5..=40.0;
/// How close a finding is shown.
const LOOK: f32 = 3.5;
/// Below the picture in Exploded and Sheets: the names.
const NAME: f32 = 22.0;
/// More findings in view than this are drawn small.
const CROWD: usize = 40;
/// Left for the toolbar under the piece.
pub(super) const TOOLBAR: f32 = 56.0;
/// What the canvas keeps between frames.
#[derive(Default)]
pub(super) struct Canvas {
    gpu: Gpu,
    /// The parts that aren't layers.
    parts: Option<Parts>,
}

/// The pictures and what they're drawn from.
#[derive(Default)]
pub(super) struct Gpu {
    flat: Option<Flat>,
    /// Whose meshes are on it.
    uploaded: Option<Whose>,
    /// The views' picture, and the small ones of each layer in Layers.
    view: Shown,
    small: Shown,
}

/// What the meshes on the GPU are of.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Whose {
    /// The open piece's evaluation and parts.
    Piece((ModelRev, Lod), PartsKey),
    /// What a tool made, or the New piece window's piece: the how-manieth.
    Made(u64),
}

/// A picture on the GPU, and what it shows.
#[derive(Default)]
struct Shown {
    texture: Option<egui::TextureId>,
    of: Option<(Vec<Item>, Look, [u32; 2], FilterMode)>,
}

/// Their numbers in [`Flat`].
const VIEW: u32 = 0;
const SMALL: u32 = 1;

impl Canvas {
    /// Forgets the piece it shows: another one is opening.
    pub(super) fn forget(&mut self) {
        self.parts = None;
        self.gpu.uploaded = None;
        self.gpu.view.of = None;
        self.gpu.small.of = None;
    }
}

impl Gpu {
    /// Draws `items` of `meshes`, which are `whose`, into picture `number`,
    /// `size` pixels, to be shown through `filter`: its texture, or `None`
    /// when there's nothing to draw. Only what changed is drawn again.
    fn draw(
        &mut self,
        rs: &eframe::egui_wgpu::RenderState,
        (whose, meshes): (Whose, &[&Mesh2D]),
        (number, size, filter): (u32, [u32; 2], FilterMode),
        items: Vec<Item>,
        look: Look,
    ) -> Option<egui::TextureId> {
        let flat = self.flat.get_or_insert_with(|| Flat::new(&rs.device));
        if self.uploaded.as_ref() != Some(&whose) {
            flat.set_meshes(&rs.device, meshes);
            self.uploaded = Some(whose);
            self.view.of = None;
            self.small.of = None;
        }
        let shown = if number == VIEW {
            &mut self.view
        } else {
            &mut self.small
        };
        let state = (items, look, size, filter);
        if shown.of.as_ref() != Some(&state) {
            let gpu = (&rs.device, &rs.queue);
            let out = flat.render(gpu, number, size, &state.0, &look)?;
            let mut egui_r = rs.renderer.write();
            if let Some(id) = shown.texture {
                egui_r.update_egui_texture_from_wgpu_texture(&rs.device, out, filter, id);
            } else {
                shown.texture = Some(egui_r.register_native_texture(&rs.device, out, filter));
            }
            shown.of = Some(state);
        }
        shown.texture
    }

    /// Small pictures of `layers`, `side` points square, one under another:
    /// each its wood's mesh, that of what's burnt into it, and its colour;
    /// `scale` points to a µm, on a screen with `ppp` pixels to a point.
    /// [`of_the_strip`] paints one.
    #[expect(clippy::cast_precision_loss, reason = "a few layers")]
    pub(super) fn strip(
        &mut self,
        rs: &eframe::egui_wgpu::RenderState,
        meshes: (Whose, &[&Mesh2D]),
        layers: &[(usize, Option<usize>, [f32; 3])],
        (side, scale): (f32, f32),
        (ppp, grain_along_x): (f32, bool),
    ) -> Option<egui::TextureId> {
        let items = layers
            .iter()
            .enumerate()
            .flat_map(|(i, &(mesh, burnt, color))| {
                let wood = Item {
                    mesh,
                    at: [side / 2.0 * ppp, (i as f32 + 0.5) * side * ppp],
                    level: 1,
                    color,
                    skin: Skin::Wood,
                    grain: [0.0; 2],
                };
                let marks = burnt.map(|m| front::marks(wood, m));
                core::iter::once(wood).chain(marks)
            });
        let look = Look {
            scale: scale * ppp,
            pitch: 1.5 * ppp,
            // Clear: the row's own ground shows round it.
            ground: [0.0; 4],
            shade: 0.5,
            grain_along_x,
        };
        let size = pixels(vec2(side, side * layers.len() as f32), ppp);
        let of = (SMALL, size, FilterMode::Nearest);
        self.draw(rs, meshes, of, items.collect(), look)
    }

    /// Paints `p`.
    pub(super) fn show(
        &mut self,
        ui: &egui::Ui,
        rs: Option<&eframe::egui_wgpu::RenderState>,
        (whose, meshes): (Whose, &[&Mesh2D]),
        mut p: Picture,
        grain_along_x: bool,
    ) {
        let painter = ui.painter_at(p.rect);
        let ppp = ui.ctx().pixels_per_point();
        let rect = p.rect.round_to_pixels(ppp);
        let Some(rs) = rs else {
            painter.rect_filled(rect, 0.0, p.ground);
            p.items.sort_by_key(|i| i.level);
            for i in &p.items {
                let at = rect.min + vec2(i.at[0], i.at[1]);
                let color = match i.skin {
                    Skin::Burnt => ll_render::burnt(i.color),
                    _ => i.color,
                };
                if let Some(m) = meshes.get(i.mesh) {
                    flat_mesh(&painter, m, at, p.scale, paint(color));
                }
            }
            return;
        };
        // The pixels drawn, to a point: the screen's, or four averaged to
        // each of those, also where a scored line is so much finer than a
        // pixel that it would break up into specks.
        #[expect(clippy::cast_precision_loss, reason = "a line's width, in µm")]
        let line = ll_mesh::face::LINE as f32 * p.scale * ppp;
        let (fine, filter) = if p.small || line < 0.3 {
            (2.0 * ppp, FilterMode::Linear)
        } else {
            (ppp, FilterMode::Nearest)
        };
        for i in &mut p.items {
            i.at = i.at.map(|v| v * fine);
        }
        let look = Look {
            scale: p.scale * fine,
            pitch: p.pitch * fine,
            ground: linear(p.ground),
            shade: 0.62,
            grain_along_x,
        };
        let of = (VIEW, pixels(rect.size(), fine), filter);
        if let Some(id) = self.draw(rs, (whose, meshes), of, p.items, look) {
            painter.image(id, rect, WHOLE, Color32::WHITE);
        }
    }
}

/// What the sheet plan is worked out from: the piece, the thickness, the
/// sheets' size, the copies, which wood each layer is and the kerf.
type PartsKey = (ModelRev, i32, (i32, i32), usize, Vec<usize>, i32);

/// The sheet plan, and the meshes of what's in it but the layers.
struct Parts {
    key: PartsKey,
    plan: Result<Vec<PlannedPart>, String>,
    /// The piece's outline and a whole sheet, then the plan's parts and
    /// what's scored on the sheets besides the layers' own marks.
    meshes: Vec<Mesh2D>,
    kinds: Vec<(PartKind, usize)>,
    scored: Vec<(PartKind, usize)>,
}

const OUTLINE: usize = 0;
const SHEET: usize = 1;

/// Every mesh there is to draw: the outline, a sheet and the parts that
/// aren't layers, then the layers' ([`front::faces`]).
fn meshes<'a>(parts: &'a Parts, e: &'a Evaluation) -> Vec<&'a Mesh2D> {
    parts.meshes.iter().chain(front::faces(e)).collect()
}

/// The whole of a texture.
const WHOLE: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1.0, 1.0),
};

/// `size` points in pixels.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a window's size in pixels"
)]
fn pixels(size: Vec2, ppp: f32) -> [u32; 2] {
    let px = |v: f32| (v * ppp).round().clamp(1.0, 8_192.0) as u32;
    [px(size.x), px(size.y)]
}

/// A linear colour as egui paints it.
pub(super) fn paint([r, g, b]: [f32; 3]) -> Color32 {
    Rgba::from_rgb(r, g, b).into()
}

pub(super) fn linear(c: Color32) -> [f32; 4] {
    let c = Rgba::from(c);
    [c.r(), c.g(), c.b(), c.a()]
}

/// Whether `p` lies on the material `shapes`.
fn on(shapes: &[ll_core::ops::Shape], (x, y): (f64, f64)) -> bool {
    let mut inside = false;
    for ring in shapes.iter().flatten() {
        let mut a = ring.last();
        for b in ring {
            if let Some(a) = a {
                let (ax, ay) = (f64::from(a.x), f64::from(a.y));
                let (bx, by) = (f64::from(b.x), f64::from(b.y));
                if (ay > y) != (by > y) && x < ax + (bx - ax) * (y - ay) / (by - ay) {
                    inside = !inside;
                }
            }
            a = Some(b);
        }
    }
    inside
}

/// Paints picture `i` of the `n` in a [`Gpu::strip`] at `at`, that strong.
#[expect(clippy::cast_precision_loss, reason = "a few layers")]
pub(super) fn of_the_strip(
    ui: &egui::Ui,
    all: egui::TextureId,
    (i, n): (usize, usize),
    at: Rect,
    strong: f32,
) {
    let at = at.round_to_pixels(ui.ctx().pixels_per_point());
    let (top, bottom) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
    let uv = Rect::from_min_max(pos2(0.0, top), pos2(1.0, bottom));
    let ink = Color32::WHITE.gamma_multiply(strong);
    ui.painter_at(at).image(all, at, uv, ink);
}

/// How the mark of something the checks found is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    /// One of so many that they'd hide the pattern.
    Small,
    Pin,
    /// It's the one under the mouse.
    Near,
}

impl Mark {
    /// For one of `n`.
    pub(super) fn of(n: usize) -> Self {
        if n > CROWD { Self::Small } else { Self::Pin }
    }

    /// Which of the marks at `places` the mouse is on, at `p`: the nearest
    /// within reach.
    pub(super) fn under(self, places: impl Iterator<Item = Pos2>, p: Pos2) -> Option<usize> {
        let reach = if self == Self::Small { 8.0 } else { 11.0 };
        let far = places.map(|at| at.distance(p)).enumerate();
        far.filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k)
    }

    /// Paints it at `at`: an error's small one is a diamond, a note's a dot.
    pub(super) fn paint(self, painter: &egui::Painter, at: Pos2, tone: Tone, c: &theme::Colors) {
        let color = tone.color(c);
        let r = match self {
            Self::Small => {
                let edge = Stroke::new(1.0, c.raised);
                if tone == Tone::Error {
                    let corners = [(0.0, -5.5), (5.5, 0.0), (0.0, 5.5), (-5.5, 0.0)];
                    let corners = corners.map(|(x, y)| at + vec2(x, y));
                    painter.add(Shape::convex_polygon(corners.to_vec(), color, edge));
                } else {
                    painter.circle(at, 3.5, color, edge);
                }
                return;
            }
            Self::Pin => 10.0,
            Self::Near => 12.0,
        };
        painter.circle(at, r, c.raised, Stroke::new(1.5, color));
        let icon = Rect::from_center_size(at, Vec2::splat(r * 1.5));
        tone.icon().paint(painter, icon, color);
    }
}

/// Where a view's picture is on the screen and what it's made of, in
/// points.
pub(super) struct Picture {
    pub(super) rect: Rect,
    /// Behind it all.
    pub(super) ground: Color32,
    pub(super) items: Vec<Item>,
    /// Points per µm.
    pub(super) scale: f32,
    /// Between levels, points.
    pub(super) pitch: f32,
    /// A small one, drawn finer than the screen is, so that it looks like
    /// the ones [`pictures`] makes.
    pub(super) small: bool,
}

/// Words in the middle of an empty canvas: a heading, and a line about it.
pub(super) fn nothing_yet(ui: &egui::Ui, rect: Rect, name: &str, about: &str) {
    let c = colors(ui);
    let mut job = egui::text::LayoutJob {
        halign: egui::Align::Center,
        ..Default::default()
    };
    job.wrap.max_width = (rect.width() - 48.0).clamp(80.0, 460.0);
    for (words, style, ink) in [
        (name.to_owned(), TextStyle::Heading, c.text),
        (format!("\n{about}"), TextStyle::Body, c.secondary),
    ] {
        if words.len() > 1 {
            let format = egui::TextFormat::simple(style.resolve(ui.style()), ink);
            job.append(&words, 0.0, format);
        }
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, c.canvas);
    let words = painter.layout_job(job);
    let top = rect.center().y - words.size().y / 2.0;
    painter.galley(pos2(rect.center().x, top), words, c.text);
}

impl App {
    pub(super) fn canvas(&mut self, ui: &mut egui::Ui) {
        self.piece_keys();
        let rect = ui.available_rect_before_wrap();
        self.notices.lie_over(rect);
        match self.view {
            View::Stack | View::Exploded | View::Sheets => {
                let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                self.zoom_pan(ui, &resp);
                match self.view {
                    View::Stack => self.canvas_stack(ui, &resp),
                    View::Exploded => self.canvas_exploded(ui, &resp),
                    _ => self.canvas_sheets(ui, &resp),
                }
            }
            View::CutIt => self.cut_it(ui),
            View::Render3D => self.canvas_3d(ui, rect),
            View::Variations => {
                self.variations(ui, rect);
                return;
            }
        }
        self.toolbar(ui, rect);
    }

    /// Which view, and the zoom, over the bottom of the canvas.
    fn toolbar(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let words = rect.width() > 680.0;
        floating(ui, "toolbar", rect, Align2::CENTER_BOTTOM, |ui| {
            let mut to = self.view;
            for (view, icon, name, about, key) in [
                (
                    View::Stack,
                    Icon::STACK,
                    "Stack",
                    "The layers stacked, seen from the front",
                    None,
                ),
                (
                    View::Exploded,
                    Icon::SQUARES_FOUR,
                    "Exploded",
                    "Every layer side by side",
                    Some(keys::EXPLODED),
                ),
                (
                    View::Render3D,
                    Icon::CUBE,
                    "3D",
                    "The assembled piece in 3D: drag to turn it",
                    Some(keys::SOLID),
                ),
                (
                    View::Sheets,
                    Icon::FILES,
                    "Sheets",
                    "The sheets as they will be cut",
                    None,
                ),
                (
                    View::CutIt,
                    Icon::LIST_CHECKS,
                    "Cut it",
                    "The cutting guide: settings and steps",
                    None,
                ),
            ] {
                let on = to == view;
                let r = if words {
                    ui.add(egui::Button::selectable(
                        on,
                        (icon.atom(crate::controls::BESIDE), name),
                    ))
                } else {
                    ui.add(IconButton::new(icon, name).on(on))
                };
                let about = match key {
                    Some(k) => keys::with(ui.ctx(), about, &k),
                    None => about.to_owned(),
                };
                if r.tip(about).clicked() {
                    to = view;
                }
            }
            self.view = to;
            ui.separator();
            // Always there, so the views' buttons keep their places.
            let zooms = to != View::CutIt;
            ui.add_enabled_ui(zooms, |ui| self.zoom_buttons(ui));
            ui.separator();
            let name = if self.alone {
                "Show the panels"
            } else {
                "Hide the panels"
            };
            let panels = IconButton::new(Icon::SIDEBAR, name).on(self.alone);
            let about = keys::with(ui.ctx(), name, &keys::ALONE);
            if ui.add(panels).tip(about).clicked() {
                self.toggle_panels();
            }
        });
    }

    /// How close the view is, and closer, further and fit.
    pub(super) fn zoom_buttons(&mut self, ui: &mut egui::Ui) {
        let keys = keys::zoom_words(ui.ctx());
        if ui
            .add(IconButton::new(Icon::MINUS, "Zoom out"))
            .tip(keys.1)
            .clicked()
        {
            self.zoom_by(0.8);
        }
        let percent = format!("{:.0}%", self.zoom_now() * 100.0);
        let size = vec2(44.0, ui.spacing().interact_size.y);
        let r = ui.add_sized(size, egui::Label::new(theme::small(percent, ui)));
        r.tip("100% fits the piece. Scroll or pinch to zoom, drag to move, double-click to fit");
        if ui
            .add(IconButton::new(Icon::PLUS, "Zoom in"))
            .tip(keys.0)
            .clicked()
        {
            self.zoom_by(1.25);
        }
        if ui
            .add(IconButton::new(Icon::CORNERS_OUT, "Fit"))
            .tip(keys.2)
            .clicked()
        {
            self.zoom_fit();
        }
    }

    fn zoom_now(&self) -> f32 {
        if self.view == View::Render3D {
            self.view3d.view.zoom
        } else {
            self.zoom
        }
    }

    /// Zooms the view about its middle.
    pub(super) fn zoom_by(&mut self, factor: f32) {
        if self.view == View::Render3D {
            let z = &mut self.view3d.view.zoom;
            *z = (*z * factor).clamp(0.5, 8.0);
        } else if self.view != View::Variations {
            let z = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
            self.pan *= z / self.zoom;
            self.zoom = z;
        }
    }

    /// The whole piece in view again.
    pub(super) fn zoom_fit(&mut self) {
        if self.view == View::Render3D {
            self.view3d.view.zoom = 1.0;
        } else {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }
    }

    /// Zoom (about the mouse) and pan from `resp`'s input.
    pub(super) fn zoom_pan(&mut self, ui: &egui::Ui, resp: &egui::Response) {
        if resp.double_clicked() {
            self.zoom_fit();
            return;
        }
        if resp.dragged() {
            self.pan += dragged(resp);
        }
        if let Some(p) = resp.hover_pos() {
            let (dy, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * libm::expf(dy * 0.0015);
            if (factor - 1.0).abs() > 1e-4 {
                let z = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
                let c = resp.rect.center();
                // The point under the mouse stays put.
                self.pan = (p - c) - (p - c - self.pan) * (z / self.zoom);
                self.zoom = z;
            }
        }
    }

    /// A point laid out for the canvas `rect` at zoom 1, zoomed and panned.
    fn view_pos(&self, rect: Rect, p: Pos2) -> Pos2 {
        rect.center() + (p - rect.center()) * self.zoom + self.pan
    }

    fn view_rect(&self, rect: Rect, r: Rect) -> Rect {
        Rect::from_min_max(self.view_pos(rect, r.min), self.view_pos(rect, r.max))
    }

    /// Works the sheet plan and its parts' shapes out again when the piece
    /// changed.
    pub(super) fn update_parts(&mut self) {
        let kerf = self.eval.as_ref().map_or(150, |e| e.2.setup.kerf_release);
        let stock = self.stock();
        let key = (
            self.rev,
            self.thickness(),
            self.sheet(),
            self.copies,
            stock.map_or_else(Vec::new, |s| s.of_layer().to_vec()),
            kerf,
        );
        if self.canvas.parts.as_ref().is_some_and(|p| p.key == key) {
            return;
        }
        let piece = &self.doc.project.piece;
        let plan = if piece.layers.len() == 1 {
            ll_engine::export::plan_copies(piece, self.sheet(), self.copies)
        } else {
            ll_engine::export::plan_sheets_woods(piece, self.thickness(), self.sheet(), &[], &key.4)
                .map(|p| p.parts)
        };
        let outline = ll_engine::scene::outline_shape(piece).unwrap_or_default();
        let (w, h) = self.sheet();
        let sheet = Mesh2D {
            vertices: vec![[0, 0], [w, 0], [w, h], [0, h]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let mut meshes = vec![ll_mesh::triangulate(&outline), sheet];
        let mut kinds = Vec::new();
        for (kind, shape) in
            ll_engine::export::part_shapes(piece, self.sheet(), self.thickness(), kerf)
                .unwrap_or_default()
        {
            kinds.push((kind, meshes.len()));
            meshes.push(ll_mesh::triangulate(&shape));
        }
        let mut scored = Vec::new();
        for (kind, lines) in
            ll_engine::export::part_marks(piece, self.sheet(), self.thickness(), kerf)
                .unwrap_or_default()
        {
            scored.push((kind, meshes.len()));
            meshes.push(ll_mesh::face::burnt(&[], &lines));
        }
        self.canvas.parts = Some(Parts {
            key,
            plan,
            meshes,
            kinds,
            scored,
        });
    }

    /// Every part and where it's cut; `None` when they don't fit the sheet.
    pub(super) fn plan(&self) -> Option<Vec<PlannedPart>> {
        let parts = self.canvas.parts.as_ref()?;
        parts.plan.as_ref().ok().cloned()
    }

    /// Each of `n` layers' own colour (its wood, stained by the plan),
    /// linear.
    fn tones(&self, n: usize) -> Vec<[f32; 3]> {
        let mut tones = self.stock().map_or_else(Vec::new, |s| stock::tones(&s));
        // (For a moment there can be layers here that the piece has no more.)
        tones.resize(n, self.wood_color(&self.material));
        tones
    }

    /// Where on its sheet each layer is cut, mm: its grain's place.
    fn grains(&self, n: usize) -> Vec<[f32; 2]> {
        let plan = self
            .canvas
            .parts
            .as_ref()
            .and_then(|p| p.plan.as_ref().ok());
        let mut out = front::any_grain(n);
        for p in plan.into_iter().flatten() {
            if let PartKind::Layer(i) = p.kind
                && let Some(g) = out.get_mut(i)
            {
                let (x, y) = (p.x + p.w / 2, p.y + p.h / 2);
                // The sheets lie side by side, as in the 3D view.
                *g = [
                    p.sheet as f32 * 401.8 + x as f32 / 1_000.0,
                    p.sheet as f32 * 365.8 + y as f32 / 1_000.0,
                ];
            }
        }
        out
    }

    /// Paints `p`, of the open piece, over the canvas.
    fn show(&mut self, ui: &egui::Ui, p: Picture) {
        let along = !self.shell.grain_y;
        let (Some((rev, lod, e)), Canvas { gpu, parts }) = (&self.eval, &mut self.canvas) else {
            return;
        };
        let Some(parts) = parts else {
            return;
        };
        let whose = Whose::Piece((*rev, *lod), parts.key.clone());
        let all = meshes(parts, e);
        gpu.show(ui, self.render_state.as_ref(), (whose, &all), p, along);
    }

    /// Shows what a tool made (the `number`th of them) side by side in
    /// `rect`, with what's burnt into it.
    pub(super) fn show_things(&mut self, ui: &egui::Ui, rect: Rect, things: &[Thing], number: u64) {
        let free = Rect::from_min_max(rect.min, rect.max - vec2(0.0, TOOLBAR));
        let largest = things.iter().fold((1.0_f32, 1.0_f32), |l, t| {
            (l.0.max(t.size[0]), l.1.max(t.size[1]))
        });
        let grid = Cells::new(free, things.len(), largest);
        let scale = grid.scale * self.zoom;
        let (mut all, mut items, mut places) = (Vec::new(), Vec::new(), Vec::new());
        for (k, t) in things.iter().enumerate() {
            let there = self.view_rect(rect, grid.thing(k));
            let origin = there.center() - Vec2::from(t.mid) * scale;
            for (mesh, color) in &t.parts {
                items.push(Item {
                    mesh: all.len(),
                    at: (origin - rect.min).into(),
                    level: 1,
                    color: *color,
                    skin: Skin::Wood,
                    grain: [all.len() as f32 * 397.0, all.len() as f32 * 211.0],
                });
                all.push(mesh);
            }
            if let Some(wood) = items.last().filter(|_| !t.parts.is_empty()) {
                items.push(front::marks(*wood, all.len()));
                all.push(&t.dark);
            }
            places.push((t, there, origin));
        }
        let p = Picture {
            rect,
            ground: colors(ui).canvas,
            items,
            scale,
            pitch: (self.thickness() as f32 * scale * 0.8).clamp(1.5, 24.0),
            small: false,
        };
        let (rs, along) = (self.render_state.as_ref(), !self.shell.grain_y);
        let gpu = &mut self.canvas.gpu;
        gpu.show(ui, rs, (Whose::Made(number), &all), p, along);
        let painter = ui.painter_at(rect);
        for (t, there, origin) in places {
            let wood = t.parts.first().map_or([0.5; 3], |p| p.1);
            let burnt = paint(ll_render::burnt(wood));
            // As wide as they are, and never too fine to see.
            let wide = (ll_mesh::face::LINE as f32 * scale).clamp(0.8, 4.0);
            let pen = Stroke::new(wide, burnt);
            for l in &t.lines {
                let on = l.iter().map(|p| origin + Vec2::from(*p) * scale);
                painter.add(egui::Shape::line(on.collect(), pen));
            }
            if things.len() > 1 {
                name_under(&painter, ui, there, &t.name, colors(ui).secondary);
            }
        }
    }

    /// The small pictures of every layer, `side` points square, one under
    /// another from the back; `None` without wgpu, where
    /// [`Self::layer_picture`] draws each itself.
    pub(super) fn layer_pictures(&mut self, ui: &egui::Ui, side: f32) -> Option<egui::TextureId> {
        self.eval.as_ref()?;
        self.update_parts();
        let n = self.eval.as_ref().map_or(0, |e| e.2.layers.len());
        let tones = self.tones(n);
        let of = |i: usize| (self.layer_mesh(i), Some(self.burnt_mesh(i)), tones[i]);
        let layers: Vec<_> = (0..n).map(of).collect();
        let size = (side, self.small_scale(side));
        let grain_along_x = !self.shell.grain_y;
        let rs = self.render_state.as_ref()?;
        let (rev, lod, e) = self.eval.as_ref()?;
        let Canvas { gpu, parts } = &mut self.canvas;
        let parts = parts.as_ref()?;
        let whose = Whose::Piece((*rev, *lod), parts.key.clone());
        let ppp = ui.ctx().pixels_per_point();
        gpu.strip(
            rs,
            (whose, &meshes(parts, e)),
            &layers,
            size,
            (ppp, grain_along_x),
        )
    }

    /// Points per µm that fit the piece in a small picture.
    fn small_scale(&self, side: f32) -> f32 {
        let (w, h) = self.doc.project.piece.outline.size();
        side * 0.94 / (w.max(h).max(1)) as f32
    }

    /// Paints layer `i`'s small picture at `at`, faint when it's hidden.
    pub(super) fn layer_picture(
        &self,
        ui: &egui::Ui,
        all: Option<egui::TextureId>,
        i: usize,
        at: Rect,
        shown: bool,
    ) {
        let Some((_, _, e)) = &self.eval else {
            return;
        };
        let n = e.layers.len();
        if i >= n {
            return;
        }
        let painter = ui.painter_at(at);
        let k = if shown { 1.0 } else { 0.35 };
        if let Some(id) = all {
            of_the_strip(ui, id, (i, n), at, k);
        } else if let Some(m) = &e.layers[i].mesh {
            let (face, tone) = (m.face(), self.tones(n)[i]);
            let scale = self.small_scale(at.width());
            for (mesh, color) in [(&face.wood, tone), (&face.burnt, ll_render::burnt(tone))] {
                let color = paint(color).gamma_multiply(k);
                flat_mesh(&painter, mesh, at.center(), scale, color);
            }
        }
    }

    /// The mesh of layer `i`, in what [`Self::show`] draws from.
    fn layer_mesh(&self, i: usize) -> usize {
        self.canvas.parts.as_ref().map_or(0, |p| p.meshes.len()) + i
    }

    /// The mesh of what's burnt into layer `i`.
    fn burnt_mesh(&self, i: usize) -> usize {
        self.layer_mesh(i) + self.eval.as_ref().map_or(0, |e| e.2.layers.len())
    }

    /// "Generating…" in the middle, before there's anything to show.
    fn waiting(&self, ui: &egui::Ui, rect: Rect) -> bool {
        if self.eval.is_some() {
            return false;
        }
        nothing_yet(ui, rect, "Generating…", "");
        true
    }

    /// The open piece in the square `rect` as [`super::pictures`] draws one:
    /// the whole of it, whatever the zoom and the hidden layers. Whether
    /// there's anything to show yet.
    pub(super) fn picture_of_it(&mut self, ui: &egui::Ui, rect: Rect) -> bool {
        let Some((_, _, e)) = &self.eval else {
            return false;
        };
        let e = std::sync::Arc::clone(e);
        self.update_parts();
        let piece = std::sync::Arc::clone(&self.doc.project.piece);
        let (w, h) = piece.outline.size();
        let scale = rect.width() * pictures::FILLS / w.max(h).max(1) as f32;
        let n = e.layers.len();
        let (tones, grains) = (self.tones(n), front::any_grain(n));
        let front = Front {
            outline: OUTLINE,
            back: self.layer_mesh(0),
            burnt: self.burnt_mesh(0),
            tones: &tones,
            grains: &grains,
        };
        let at = [rect.width() * pictures::MIDDLE; 2];
        let shown = |i: usize| e.layers[i].mesh.is_some();
        let picture = Picture {
            rect,
            ground: colors(ui).canvas,
            items: front.items(piece.make.backlit, at, shown),
            scale,
            pitch: pictures::pitch(&piece, self.thickness(), scale, rect.width()),
            small: true,
        };
        self.show(ui, picture);
        true
    }

    fn canvas_stack(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let rect = resp.rect;
        if self.waiting(ui, rect) {
            return;
        }
        self.update_parts();
        let Some((_, _, e)) = &self.eval else {
            return;
        };
        let e = std::sync::Arc::clone(e);
        let piece = std::sync::Arc::clone(&self.doc.project.piece);
        let (ow, oh) = piece.outline.size();
        // The piece fits above the toolbar.
        let free = Rect::from_min_max(rect.min, rect.max - vec2(0.0, TOOLBAR));
        let fit = (free.width() / ow as f32).min(free.height() / oh as f32) * 0.92;
        if let Some(p) = self.look_to.take() {
            // The place goes to the middle, near enough to see.
            self.zoom = self.zoom.max(LOOK);
            let p = vec2(p.x as f32, p.y as f32) * fit * self.zoom;
            self.pan = (free.center() - rect.center()) * (1.0 - self.zoom) - p;
        }
        let scale = fit * self.zoom;
        let centre = self.view_pos(rect, free.center());
        let n = e.layers.len();
        let (tones, grains) = (self.tones(n), self.grains(n));
        let front = Front {
            outline: OUTLINE,
            back: self.layer_mesh(0),
            burnt: self.burnt_mesh(0),
            tones: &tones,
            grains: &grains,
        };
        let at = (centre - rect.min).into();
        let mut items = front.items(piece.make.backlit, at, |i| {
            let id = piece.layers.get(i).map(|l| l.id);
            e.layers[i].mesh.is_some() && id.is_none_or(|id| self.layer_shown(id))
        });
        // The layer under the mouse in Layers, tinted to find it.
        if let Some(i) = self.hover_layer.filter(|_| n > 1) {
            let its = [self.layer_mesh(i), self.burnt_mesh(i)];
            front::bring_out(&mut items, its, linear(colors(ui).accent[0]));
        }
        self.show(
            ui,
            Picture {
                rect,
                ground: colors(ui).canvas,
                items,
                scale,
                pitch: front::pitch(&piece, self.thickness(), scale),
                small: false,
            },
        );
        self.pins(ui, resp, &e, centre, scale);
    }

    /// The checks' pins on the Stack, those of the layers that show, and
    /// what a click on it selects: a pin's layer and its check, or the layer
    /// you see there. So many that they'd hide the pattern are drawn small,
    /// an error's a diamond and a note's a dot, until you zoom in.
    fn pins(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        e: &Evaluation,
        centre: Pos2,
        scale: f32,
    ) {
        let c = colors(ui);
        let painter = ui.painter_at(resp.rect);
        let place = |p: ll_core::geom::Point| centre + vec2(p.x as f32, p.y as f32) * scale;
        let ids: Vec<LayerId> = self.doc.project.piece.layers.iter().map(|l| l.id).collect();
        let shown = |i: usize| ids.get(i).is_none_or(|id| self.layer_shown(*id));
        let mut pins = Vec::new();
        for issue in e.issues.iter().filter(|i| shown(i.index)) {
            let at = place(issue.finding.at);
            if !resp.rect.expand(12.0).contains(at) {
                continue;
            }
            let tone = match issue.finding.code.severity() {
                // About the layer as a whole: the Checks tell it.
                Severity::Info => continue,
                Severity::Hard => Tone::Error,
                Severity::Advisory if self.accepted(&issue.id) => Tone::Ok,
                Severity::Advisory => Tone::Warning,
            };
            pins.push((issue, at, tone));
        }
        let usual = Mark::of(pins.len());
        let under = resp.hover_pos().and_then(|p| {
            let places = pins.iter().map(|pin| pin.1);
            usual.under(places, p).map(|k| pins[k].0)
        });
        // The one under the mouse and the one that's looked at go on top.
        let near = |id: IssueId| under.is_some_and(|u| u.id == id);
        let picked = |id: IssueId| self.looking == Some(id);
        pins.sort_by_key(|(issue, ..)| (near(issue.id), picked(issue.id)));
        for (issue, at, tone) in pins {
            let how = match (near(issue.id), picked(issue.id)) {
                (true, _) => Mark::Near,
                (false, true) => Mark::Pin,
                _ => usual,
            };
            if picked(issue.id) {
                painter.circle_stroke(at, 17.0, Stroke::new(2.0, c.accent[0]));
            }
            how.paint(&painter, at, tone, c);
        }
        if let Some(issue) = under {
            resp.clone().on_hover_ui_at_pointer(|ui| {
                let code = issue.finding.code;
                ui.label(format!("Layer {}: {}", issue.index + 1, code.words()));
            });
        }
        let Some(p) = resp
            .clicked()
            .then(|| resp.interact_pointer_pos())
            .flatten()
        else {
            return;
        };
        if let Some(issue) = under {
            self.selected = issue.index;
            self.looking = Some(issue.id);
            self.show_checks();
            return;
        }
        let q = (p - centre) / scale;
        let q = (f64::from(q.x), f64::from(q.y));
        let seen = (0..e.layers.len())
            .rev()
            .find(|&i| shown(i) && on(&e.layers[i].geom.layer().material, q));
        if let Some(i) = seen {
            self.selected = i;
        }
    }

    fn canvas_exploded(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let rect = resp.rect;
        if self.waiting(ui, rect) {
            return;
        }
        self.update_parts();
        let Some((_, _, e)) = &self.eval else {
            return;
        };
        let e = std::sync::Arc::clone(e);
        let n = e.layers.len().max(1);
        let free = Rect::from_min_max(rect.min, rect.max - vec2(0.0, TOOLBAR));
        let (ow, oh) = self.doc.project.piece.outline.size();
        let grid = Cells::new(free, n, (ow as f32, oh as f32));
        let scale = grid.scale * self.zoom;
        let ids: Vec<LayerId> = self.doc.project.piece.layers.iter().map(|l| l.id).collect();
        let (tones, grains) = (self.tones(n), self.grains(n));
        let click = resp
            .clicked()
            .then(|| resp.interact_pointer_pos())
            .flatten();
        let (mut items, mut names) = (Vec::with_capacity(n), Vec::with_capacity(n));
        for (i, layer) in e.layers.iter().enumerate() {
            let there = self.view_rect(rect, grid.thing(i));
            if click.is_some_and(|p| there.expand(ROUND).contains(p)) {
                self.selected = i;
            }
            let shown = ids.get(i).is_none_or(|id| self.layer_shown(*id));
            if layer.mesh.is_some() && shown {
                let wood = Item {
                    mesh: self.layer_mesh(i),
                    at: (there.center() - rect.min).into(),
                    level: 1,
                    color: tones[i],
                    skin: Skin::Wood,
                    grain: grains[i],
                };
                items.extend([wood, front::marks(wood, self.burnt_mesh(i))]);
            }
            names.push((there, i, shown));
        }
        self.show(
            ui,
            Picture {
                rect,
                ground: colors(ui).canvas,
                items,
                scale,
                pitch: (self.thickness() as f32 * scale * 0.8).clamp(1.5, 24.0),
                small: false,
            },
        );
        let c = colors(ui);
        let painter = ui.painter_at(rect);
        for (there, i, shown) in names {
            let chosen = i == self.selected;
            let hidden = if shown { "" } else { " (hidden)" };
            let own = self.doc.project.piece.layers.get(i);
            let own = own.and_then(|l| l.name.as_deref());
            let name = own.unwrap_or_else(|| place_word(i, n));
            let name = format!("{} {name}{hidden}", i + 1);
            let ink = if chosen { c.text } else { c.secondary };
            let all = name_under(&painter, ui, there, &name, ink);
            if chosen {
                let ring = Stroke::new(2.0, c.accent[0]);
                painter.rect_stroke(all, 8.0, ring, egui::StrokeKind::Inside);
            }
        }
    }

    fn canvas_sheets(&mut self, ui: &mut egui::Ui, resp: &egui::Response) {
        let rect = resp.rect;
        if self.waiting(ui, rect) {
            return;
        }
        self.update_parts();
        let c = colors(ui);
        let (plan, kinds, scored) = match &self.canvas.parts {
            Some(Parts {
                plan: Ok(plan),
                kinds,
                scored,
                ..
            }) => (plan.clone(), kinds.clone(), scored.clone()),
            Some(Parts { plan: Err(why), .. }) => {
                let mut why = format!("{why}. Its size, and the sheet's, are under Design.");
                if let Some(first) = why.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                nothing_yet(ui, rect, "It doesn't fit the sheet", &why);
                return;
            }
            None => return,
        };
        let sheets = plan.iter().map(|p| p.sheet + 1).max().unwrap_or(1);
        let free = Rect::from_min_max(rect.min, rect.max - vec2(0.0, TOOLBAR));
        let grid = Cells::new(free, sheets, (self.sheet().0 as f32, self.sheet().1 as f32));
        let scale = grid.scale * self.zoom;
        let n = self.doc.project.piece.layers.len();
        let w = self.doc.project.piece.outline.size().0;
        let Some(stock) = self.stock() else {
            return;
        };
        // Bare, as it's cut: the stain comes after.
        let bare: Vec<[f32; 3]> = stock.woods().iter().map(stock::tone).collect();
        let (own, grains) = (bare[0], self.grains(n));
        let corner = |k: usize| self.view_pos(rect, grid.thing(k).min) - rect.min;
        let mut items = Vec::with_capacity(plan.len() * 2 + sheets);
        let mut names = Vec::with_capacity(sheets);
        for k in 0..sheets {
            let on_it = plan.iter().filter(|p| p.sheet == k).map(|p| p.kind);
            let (_, contents, wood) = self.sheet_of(&stock, k, &on_it.collect::<Vec<_>>());
            names.push(format!("Sheet {}: {contents}", k + 1));
            // The sheet is of the wood of what's on it, dimmed: what's left
            // over once the parts are out.
            let wood = bare[wood];
            let left_over = wood.map(|v| v * 0.4);
            let (sx, sy) = (k as f32 * 401.8, k as f32 * 365.8);
            items.push(Item {
                mesh: SHEET,
                at: corner(k).into(),
                level: 1,
                color: left_over,
                skin: Skin::Wood,
                grain: [sx, sy],
            });
            for p in plan.iter().filter(|p| p.sheet == k) {
                let mid = [p.x + p.w / 2, p.y + p.h / 2].map(|v| v as f32);
                let at = corner(k) + vec2(mid[0], mid[1]) * scale;
                let part = |mesh, level, color, grain| Item {
                    mesh,
                    at: at.into(),
                    level,
                    color,
                    skin: Skin::Wood,
                    grain,
                };
                let here = [sx + mid[0] / 1_000.0, sy + mid[1] / 1_000.0];
                let of = |all: &[(PartKind, usize)], kind| {
                    all.iter().find(|(k, _)| *k == kind).map(|(_, m)| *m)
                };
                let (find, marked) = (|kind| of(&kinds, kind), of(&scored, p.kind));
                if let PartKind::Layer(i) = p.kind {
                    // The hold-down marks are beside it, on the sheet.
                    if let Some(m) = marked {
                        items.push(front::marks(part(SHEET, 1, left_over, here), m));
                    }
                    // A box with room round the layer: a ring is cut there.
                    if p.w > w
                        && let Some(ring) = find(PartKind::Fence(0))
                    {
                        items.push(part(ring, 2, own.map(|v| v * 0.8), here));
                    }
                    let grain = if self.copies > 1 { here } else { grains[i] };
                    let layer = part(self.layer_mesh(i), 3, wood, grain);
                    items.extend([layer, front::marks(layer, self.burnt_mesh(i))]);
                } else if let Some(m) = find(p.kind) {
                    let whole = part(m, 3, own, here);
                    items.push(whole);
                    items.extend(marked.map(|m| front::marks(whole, m)));
                }
            }
        }
        let marks: Vec<Rect> = (0..sheets)
            .map(|k| self.view_rect(rect, grid.thing(k)))
            .collect();
        self.show(
            ui,
            Picture {
                rect,
                ground: c.canvas,
                items,
                scale,
                // A kerf wide: they're still in the sheet.
                pitch: (400.0 * scale).clamp(0.8, 6.0),
                small: false,
            },
        );
        let painter = ui.painter_at(rect);
        for (there, name) in marks.into_iter().zip(names) {
            name_under(&painter, ui, there, &name, c.secondary);
        }
    }
}

/// `n` things of one size laid out in a grid, as large as `area` holds
/// them and in its middle, with room for a name under each.
struct Cells {
    /// The first one's place, and from one to the next.
    first: Rect,
    step: Vec2,
    cols: usize,
    /// Points per µm.
    scale: f32,
}

/// Round each thing in its cell.
const ROUND: f32 = 10.0;

#[expect(clippy::cast_precision_loss, reason = "a few dozen cells")]
impl Cells {
    fn new(area: Rect, n: usize, (w, h): (f32, f32)) -> Self {
        let n = n.max(1);
        let around = vec2(2.0 * ROUND, 2.0 * ROUND + NAME);
        let fit = |cols: usize| {
            let rows = n.div_ceil(cols);
            let room = area.size() / vec2(cols as f32, rows as f32) - around;
            (room.x / w).min(room.y / h).max(1e-7)
        };
        let (mut cols, mut scale) = (1, fit(1));
        for k in 2..=n {
            if fit(k) > scale {
                (cols, scale) = (k, fit(k));
            }
        }
        let size = vec2(w, h) * scale;
        let step = size + around;
        let all = step * vec2(cols as f32, n.div_ceil(cols) as f32);
        let first = area.center() - all / 2.0 + Vec2::splat(ROUND);
        Self {
            first: Rect::from_min_size(first, size),
            step,
            cols,
            scale,
        }
    }

    /// Where the `i`th thing is.
    fn thing(&self, i: usize) -> Rect {
        let (c, r) = (i % self.cols, i / self.cols);
        self.first.translate(self.step * vec2(c as f32, r as f32))
    }
}

/// A name under the thing at `at` on the screen, as much of it as that's
/// wide; the box round both.
fn name_under(painter: &egui::Painter, ui: &egui::Ui, at: Rect, name: &str, ink: Color32) -> Rect {
    let words = elided(ui, name, &TextStyle::Body, ink, at.width());
    let left = at.center().x - words.size().x / 2.0;
    painter.galley(pos2(left, at.bottom() + 5.0), words, ink);
    let low = at.max + vec2(0.0, NAME);
    Rect::from_min_max(at.min, low).expand(ROUND * 0.7)
}

/// One mesh in one colour, with egui's own triangles: `scale` points a µm,
/// its origin at `at`.
#[expect(clippy::cast_precision_loss, reason = "sizes on a sheet, in µm")]
pub(super) fn flat_mesh(painter: &egui::Painter, m: &Mesh2D, at: Pos2, scale: f32, color: Color32) {
    let vertices = m
        .vertices
        .iter()
        .map(|v| egui::epaint::Vertex {
            pos: at + vec2(v[0] as f32, v[1] as f32) * scale,
            uv: egui::epaint::WHITE_UV,
            color,
        })
        .collect();
    painter.add(egui::Shape::mesh(egui::Mesh {
        vertices,
        indices: m.indices.clone(),
        ..Default::default()
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Point;

    #[test]
    fn a_grid_uses_the_canvas_it_has() {
        let wide = Rect::from_min_size(Pos2::ZERO, vec2(1_000.0, 300.0));
        let tall = Rect::from_min_size(Pos2::ZERO, vec2(300.0, 1_000.0));
        assert_eq!(Cells::new(wide, 3, (100.0, 100.0)).cols, 3);
        assert_eq!(Cells::new(tall, 3, (100.0, 100.0)).cols, 1);
        for (area, n) in [(wide, 5), (tall, 5), (wide, 1), (tall, 12)] {
            let g = Cells::new(area, n, (100.0, 140.0));
            let all: Vec<Rect> = (0..n).map(|i| g.thing(i)).collect();
            for (i, a) in all.iter().enumerate() {
                assert!((a.width() - 100.0 * g.scale).abs() < 0.01);
                // Its name fits under it too.
                let named = Rect::from_min_max(a.min, a.max + vec2(0.0, NAME));
                assert!(area.contains_rect(named), "{a:?} in {area:?}");
                assert!(all[..i].iter().all(|b| !b.intersects(named)));
            }
            // As much room on the left as on the right.
            let used = all.iter().fold(all[0], |u, r| u.union(*r));
            let (l, r) = (used.left() - area.left(), area.right() - used.right());
            assert!((l - r).abs() < 0.5, "{l} left, {r} right");
        }
    }

    #[test]
    fn a_point_in_a_hole_is_not_on_the_layer() {
        let square = |r: i32| {
            vec![
                Point::new(-r, -r),
                Point::new(r, -r),
                Point::new(r, r),
                Point::new(-r, r),
            ]
        };
        let plate = vec![vec![square(100), square(40)]];
        assert!(on(&plate, (70.0, 5.0)));
        assert!(!on(&plate, (5.0, 5.0)));
        assert!(!on(&plate, (170.0, 5.0)));
    }
}
