//! The 3D view (PLAN §9.1, M2c): the assembled piece rendered by
//! `ll-render` into a texture egui shows, with an exploded view, one layer
//! solo, a cut-away and Save picture.

use super::App;
use super::canvas::nothing_yet;
use super::notices::Do;
use super::stock;
use crate::controls::{Controls, floating};
use crate::io;
use eframe::egui;
use eframe::egui_wgpu::wgpu;
use ll_engine::key::Lod;
use ll_engine::pipeline::Up;
use ll_engine::scene::{Role, drawn, scene_woods};
use ll_engine::stock::Stock;
use ll_mesh::face::Face;
use ll_model::ids::ModelRev;
use ll_render::{Finish, Instance, Renderer, View};

/// The view's state, kept across frames.
pub(super) struct View3D {
    renderer: Option<Renderer>,
    /// The egui texture showing the output, and the size it was bound at.
    texture: Option<(egui::TextureId, [u32; 2])>,
    /// What the scene was built from, how many have been built, and what was
    /// last rendered.
    built: Option<SceneKey>,
    number: u64,
    shown: Option<(u64, [u32; 2], [u32; 10])>,
    pub(super) view: View,
    /// Parts drawn and the stack's depth, mm, for the caption.
    caption: String,
    /// Time per frame, ms (rendered and waited for), smoothed.
    frame_ms: Option<f32>,
}

/// What the 3D scene is made from.
#[derive(PartialEq)]
struct SceneKey {
    layers: (ModelRev, Lod),
    thickness: i32,
    sheet: (i32, i32),
    stock: Stock,
    /// Which layers show.
    shown: Vec<bool>,
    /// Whether its lights are on.
    night: bool,
}

impl View3D {
    /// Forgets the piece it shows: another one is opening.
    pub(super) fn forget(&mut self) {
        self.built = None;
        self.shown = None;
        self.caption.clear();
    }
}

impl Default for View3D {
    fn default() -> Self {
        Self {
            renderer: None,
            texture: None,
            built: None,
            number: 0,
            shown: None,
            view: View {
                yaw: 20f32.to_radians(),
                pitch: 14f32.to_radians(),
                ..View::default()
            },
            caption: String::new(),
            frame_ms: None,
        }
    }
}

/// The view as bits, to tell when it changed.
fn bits(v: &View) -> [u32; 10] {
    [
        v.yaw.to_bits(),
        v.pitch.to_bits(),
        v.zoom.to_bits(),
        v.explode.to_bits(),
        v.solo.map_or(u32::MAX, |s| s),
        v.cut.map_or(u32::MAX, f32::to_bits),
        u32::from(v.wall)
            | (u32::from(v.grain_along_x) << 1)
            | (u32::from(v.transparent) << 2)
            | (u32::from(v.night) << 3),
        v.exposure.to_bits(),
        v.halo.to_bits(),
        v.contact.to_bits(),
    ]
}

/// Instances for the drawn parts: each layer in its colour from `tones`
/// (back to front; missing: `own`), the spacers and frame in `own` (they're
/// cut from the piece's own wood), each part's grain where it was cut, and
/// what's burnt into the layers. At night (`night`: whether a forward ring's
/// band glows) the LEDs glow.
pub(super) fn instances(
    d: &ll_engine::scene::Drawn,
    own: [f32; 3],
    tones: &[[f32; 3]],
    night: Option<bool>,
) -> Vec<Instance> {
    d.all()
        .map(|(q, burnt)| {
            let (color, layer, finish) = match q.role {
                Role::Layer(i) => (
                    tones.get(i).copied().unwrap_or(own),
                    u32::try_from(i).ok(),
                    if burnt { Finish::Burnt } else { Finish::Wood },
                ),
                Role::Diffuser if night == Some(true) => (
                    ll_render::LED_WARM.map(|c| c * 0.16),
                    None,
                    Finish::Emissive,
                ),
                Role::Diffuser => ([0.86, 0.86, 0.84], None, Finish::Acrylic),
                // The LEDs' face: a warm white band, glowing at night.
                Role::LedStrip if night.is_some() => (ll_render::LED_WARM, None, Finish::Emissive),
                Role::LedStrip => ([0.95, 0.9, 0.78], None, Finish::Plain),
                // Black PLA (sRGB #000000 reads as a hole; a print's sheen
                // is a little lighter).
                Role::Comb | Role::PrintedFrame | Role::Baffle => {
                    ([0.05, 0.05, 0.05], None, Finish::Plain)
                }
                Role::Spacer | Role::FrameRing | Role::FrameLip | Role::FrameBack => {
                    (own.map(|c| c * 0.92), None, Finish::Wood)
                }
            };
            Instance {
                mesh: q.slab,
                at: q.at,
                color,
                layer,
                finish,
                grain: q.grain,
            }
        })
        .collect()
}

/// The scene's LEDs as the renderer takes them, in warm white.
fn render_leds(l: &ll_engine::scene::Lights) -> Vec<ll_render::Led> {
    l.leds
        .iter()
        .map(|p| ll_render::Led {
            at: p.at,
            dir: p.dir,
            color: ll_render::LED_WARM.map(|c| c * ll_render::LED_POWER),
        })
        .collect()
}

/// The surface behind the stack, as the renderer takes it.
fn plane((z, from_behind): (f32, bool)) -> ll_render::Plane {
    ll_render::Plane { z, from_behind }
}

impl App {
    /// The 3D view's own controls, over the top of the canvas.
    fn controls_3d(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        floating(ui, "controls_3d", rect, egui::Align2::CENTER_TOP, |ui| {
            let v = &mut self.view3d.view;
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.spacing_mut().slider_width = 90.0;
            let l = ui.label("Exploded").id;
            ui.add(egui::Slider::new(&mut v.explode, 0.0..=1.0).show_value(false))
                .labelled_by(l)
                .on_hover_text("Spread the layers apart to see how the piece goes together");
            let mut cut = v.cut.is_some();
            ui.check(&mut cut, "Cut away")
                .on_hover_text("Slice the piece to see its layers in section");
            if cut {
                let mut c = v.cut.unwrap_or(0.5);
                let r = ui.add(egui::Slider::new(&mut c, 0.0..=1.0).show_value(false));
                r.accessible_name("Cut away at");
                v.cut = Some(c);
            } else {
                v.cut = None;
            }
            ui.check(&mut v.wall, "Wall")
                .on_hover_text("The wall the piece hangs on, and its shadow on it");
            let make = &self.doc.project.piece.make;
            let lit = !make.led_rings.is_empty()
                || make.front_wash.is_some()
                || make.back_wash.is_some()
                || make.front_ring.is_some()
                || make.backlight_strip.is_some();
            if lit {
                ui.check(&mut v.night, "Lit")
                    .on_hover_text("At night with the LEDs on in warm white: each ring lights the layers behind it and throws the lace in front onto them, a light board lights the diffuser, an edge-lit back the back panel");
            } else {
                v.night = false;
            }
            let mut smoke = v.halo > 0.0;
            if ui
                .check(&mut smoke, "Smoke stain")
                .on_hover_text("The tan stain the laser's smoke leaves round the cuts on the face it enters; untick it for masked work")
                .changed()
            {
                v.halo = if smoke { View::default().halo } else { 0.0 };
            }
            if ui
                .button("Save picture")
                .on_hover_text("A 2400 × 1800 px PNG of this view, in the piece's own folder")
                .clicked()
            {
                match self.save_picture() {
                    Ok(path) => self.offer("Saved the picture", Do::Show(path.into())),
                    Err(e) => self.fail(e),
                }
            }
        });
    }

    /// The parts drawn and the depth, small in the corner; under the mouse,
    /// the time a frame takes.
    fn caption_3d(&self, ui: &egui::Ui, rect: egui::Rect) {
        let v = &self.view3d;
        if v.caption.is_empty() {
            return;
        }
        // It lies over the wall, which is light in either theme.
        let at = ui.painter_at(rect).text(
            // Above the toolbar, which can be as wide as the canvas.
            rect.left_bottom() + egui::vec2(12.0, -super::canvas::TOOLBAR),
            egui::Align2::LEFT_BOTTOM,
            &v.caption,
            egui::TextStyle::Small.resolve(ui.style()),
            egui::Color32::from_black_alpha(190),
        );
        if let Some(ms) = v.frame_ms {
            let id = ui.scope_id().with("caption");
            ui.interact(at, id, egui::Sense::hover())
                .on_hover_text(format!("{ms:.0} ms a frame on this computer"));
        }
    }

    pub(super) fn canvas_3d(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        // Solo is the Layers panel's (S on a layer).
        self.view3d.view.solo = self.solo.and_then(|id| {
            let k = self
                .doc
                .project
                .piece
                .layers
                .iter()
                .position(|l| l.id == id)?;
            u32::try_from(k).ok()
        });
        let response = ui.allocate_rect(rect, egui::Sense::drag());
        self.picture_3d(ui, &response);
        self.controls_3d(ui, rect);
    }

    /// The picture itself, turned and zoomed by `response`.
    fn picture_3d(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let rect = response.rect;
        let v = &mut self.view3d.view;
        // While turning or zooming, half the pixels (a slow GPU keeps up);
        // full size again once the view settles.
        let mut moving = response.dragged();
        if response.dragged() {
            let d = response.drag_delta();
            v.yaw = (v.yaw + d.x * 0.008).clamp(-1.3, 1.3);
            v.pitch = (v.pitch + d.y * 0.008).clamp(-1.3, 1.3);
        }
        if response.hovered() {
            let (dy, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch * libm::expf(dy * 0.002);
            if (factor - 1.0).abs() > 1e-4 {
                v.zoom = (v.zoom * factor).clamp(0.5, 8.0);
                moving = true;
            }
        }
        v.grain_along_x = !self.shell.grain_y;
        let painter = ui.painter_at(rect);
        let Some(rs) = self.render_state.clone() else {
            nothing_yet(ui, rect, "The 3D view needs the wgpu renderer.", "");
            return;
        };
        let ppp = ui.ctx().pixels_per_point();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a window's size in pixels, clamped"
        )]
        let size = {
            let k = if moving { 0.5 } else { 1.0 };
            [
                (rect.width() * ppp * k).clamp(16.0, 4096.0) as u32,
                (rect.height() * ppp * k).clamp(16.0, 4096.0) as u32,
            ]
        };
        if !self.build_scene(&rs.device, &rs.queue) {
            nothing_yet(ui, rect, "Generating…", "");
            return;
        }
        let state = (self.view3d.number, size, bits(&self.view3d.view));
        let v3 = &mut self.view3d;
        if v3.shown != Some(state) {
            let Some(r) = v3.renderer.as_mut() else {
                return;
            };
            let started = io::Stopwatch::start();
            let Some(out) = r.render(&rs.device, &rs.queue, size, &v3.view) else {
                return;
            };
            // How long the frame took, the GPU included (a wait here is
            // cheap next to the frame itself).
            let _ = rs.device.poll(wgpu::PollType::wait_indefinitely());
            let ms = started.ms();
            v3.frame_ms = Some(v3.frame_ms.map_or(ms, |m| m * 0.8 + ms * 0.2));
            let mut egui_r = rs.renderer.write();
            v3.texture = Some(match v3.texture {
                Some((id, s)) if s == size => (id, s),
                Some((id, _)) => {
                    egui_r.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        out,
                        wgpu::FilterMode::Linear,
                        id,
                    );
                    (id, size)
                }
                None => (
                    egui_r.register_native_texture(&rs.device, out, wgpu::FilterMode::Linear),
                    size,
                ),
            });
            v3.shown = Some(state);
        }
        if let Some((id, _)) = v3.texture {
            painter.image(
                id,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        self.caption_3d(ui, rect);
    }

    /// (Re)builds the scene when the design, thickness, wood or stain
    /// changed; false while there's nothing to show yet.
    fn build_scene(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let (Some((rev, lod, e)), Some(stock)) = (&self.eval, self.stock()) else {
            return false;
        };
        let n = e.layers.len();
        // Layers hidden in the Layers panel aren't drawn.
        let layers = &self.doc.project.piece.layers;
        let shown = (0..n)
            .map(|k| layers.get(k).is_none_or(|l| self.layer_shown(l.id)))
            .collect::<Vec<_>>();
        let key = SceneKey {
            layers: (*rev, *lod),
            thickness: self.thickness(),
            sheet: self.sheet(),
            stock,
            shown,
            night: self.view3d.view.night,
        };
        if self.view3d.built.as_ref() == Some(&key) && self.view3d.renderer.is_some() {
            return true;
        }
        let faces: Vec<Option<&Face>> = e
            .layers
            .iter()
            .enumerate()
            .map(|(k, l)| l.mesh.as_ref().map(Up::face).filter(|_| key.shown[k]))
            .collect();
        if faces.iter().all(Option::is_none) {
            return false;
        }
        let piece = &self.doc.project.piece;
        let of_layer = key.stock.of_layer();
        let sc = scene_woods(piece, self.thickness(), self.sheet(), of_layer);
        let d = drawn(&sc, &faces);
        let lights = self
            .view3d
            .view
            .night
            .then(|| ll_engine::scene::lights(piece, self.thickness(), self.sheet()));
        let own = stock::tone(key.stock.own());
        let tones = stock::tones(&key.stock);
        let inst = instances(&d, own, &tones, lights.as_ref().map(|l| l.band));
        let r = self
            .view3d
            .renderer
            .get_or_insert_with(|| Renderer::new(device, 2_048));
        r.set_scene(device, queue, &d.slabs, &inst);
        if let Some(l) = &lights {
            r.set_leds(device, queue, &render_leds(l), l.plane.map(plane));
        }
        self.view3d.caption = format!(
            "{} parts, {} mm deep",
            d.parts.len(),
            ll_export::svg::write::mm(sc.depth)
        );
        self.view3d.built = Some(key);
        self.view3d.number += 1;
        true
    }

    /// Renders this view at 2× of 2400 × 1800 with a 4096² shadow map, in
    /// tiles a modest GPU can hold, averages it down and writes a PNG into
    /// the piece's own folder; its path.
    pub(super) fn save_picture(&mut self) -> Result<String, String> {
        let Some(rs) = self.render_state.clone() else {
            return Err("Pictures need the wgpu renderer.".to_owned());
        };
        let (Some((_, _, e)), Some(stock)) = (&self.eval, self.stock()) else {
            return Err("There's nothing to picture yet.".to_owned());
        };
        let faces: Vec<Option<&Face>> = e
            .layers
            .iter()
            .map(|l| l.mesh.as_ref().map(Up::face))
            .collect();
        let (own, tones) = (stock::tone(stock.own()), stock::tones(&stock));
        let sc = scene_woods(
            &self.doc.project.piece,
            self.thickness(),
            self.sheet(),
            stock.of_layer(),
        );
        let d = drawn(&sc, &faces);
        let mut r = Renderer::new(&rs.device, 4_096);
        let lights = self.view3d.view.night.then(|| {
            ll_engine::scene::lights(&self.doc.project.piece, self.thickness(), self.sheet())
        });
        r.set_scene(
            &rs.device,
            &rs.queue,
            &d.slabs,
            &instances(&d, own, &tones, lights.as_ref().map(|l| l.band)),
        );
        if let Some(l) = &lights {
            r.set_leds(&rs.device, &rs.queue, &render_leds(l), l.plane.map(plane));
        }
        let Some((px, size)) = r.still(&rs.device, &rs.queue, [2_400, 1_800], 2, &self.view3d.view)
        else {
            return Err("The picture couldn't be drawn.".to_owned());
        };
        // Beside the piece's cut files. It isn't one of them: an export
        // without a picture leaves it there.
        let title = self.title();
        let to = io::export_for(&self.export_dir, &title);
        let name = format!("{} mock-up.png", ll_io::names::safe_name(&title));
        io::write_png(&to.dir().display().to_string(), &name, &px, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_engine::scene::scene;

    #[test]
    fn layers_take_their_colour_and_parts_their_finish() {
        let sq = ll_mesh::Mesh2D {
            vertices: vec![[0, 0], [10_000, 0], [10_000, 10_000], [0, 10_000]],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let mut p = ll_gen::recipe::mandala_piece(2, 120_000, 6_000, ll_gen::recipe::Wood::PLY);
        p.make.backlit = true;
        let sc = scene(&p, 3_000, (304_800, 304_800));
        let face = |burnt: &ll_mesh::Mesh2D| Face {
            wood: sq.clone(),
            burnt: burnt.clone(),
        };
        let (marked, plain) = (face(&sq), face(&ll_mesh::Mesh2D::default()));
        let d = drawn(&sc, &[Some(&marked), Some(&plain)]);
        let walnut = ll_render::wood_tone("walnut");
        let maple = ll_render::wood_tone("maple");
        let same = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        // A front layer in another wood takes its colour; the spacers stay
        // in the piece's own.
        let inst = instances(&d, walnut, &[walnut, maple], None);
        let front = inst.iter().find(|i| i.layer == Some(1)).unwrap();
        let back = inst.iter().find(|i| i.layer == Some(0)).unwrap();
        assert!(same(front.color, maple) && same(back.color, walnut));
        let spacer = inst
            .iter()
            .find(|i| i.layer.is_none() && i.finish == Finish::Wood)
            .unwrap();
        assert!(same(spacer.color, walnut.map(|c| c * 0.92)));
        assert!(
            inst.iter().any(|i| i.finish == Finish::Acrylic),
            "the diffuser"
        );
        // Solo-able: layers carry their index, other parts none.
        let layers = |i: &&Instance| i.layer.is_some() && i.finish == Finish::Wood;
        assert_eq!(inst.iter().filter(layers).count(), 2);
        // What's burnt into the back one is there with it, in its wood; it
        // comes after every part.
        let marks = inst.last().unwrap();
        assert_eq!(inst.iter().filter(|i| i.finish == Finish::Burnt).count(), 1);
        assert_eq!((marks.finish, marks.layer), (Finish::Burnt, Some(0)));
        assert!(same(marks.color, back.color) && same(marks.at, back.at));
        assert_ne!(marks.mesh, back.mesh);
        // Every part's grain is where it was cut: the two layers apart.
        let apart = (front.grain[0] - back.grain[0]).abs() + (front.grain[1] - back.grain[1]).abs();
        assert!(apart > 1.0, "{:?} {:?}", front.grain, back.grain);
    }
}
