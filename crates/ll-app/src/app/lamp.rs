//! The lamp shade (PLAN §5.0, M2f): its shape, size, bulb and mount; the
//! shade wrapped round as a line drawing, and in 3D by day and at night
//! (M2c: the light it throws on the room).

use super::App;
use super::tools::{Made, Not, um};
use crate::controls::{Controls, amount, floating, tally};
use crate::theme::colors;
use eframe::egui;
use eframe::egui_wgpu::{RenderState, wgpu};
use egui::{Align2, ComboBox, Pos2, Rect, Sense, Stroke, TextEdit, Ui, vec2};
use ll_engine::lamp::{self, Lamp, Mount, ShadeKind, StrokeKind, bulb, make};
use ll_render::{Finish, Instance, Renderer, View};

/// The shade's shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Shape {
    #[default]
    Cylinder,
    Frustum,
    Prism,
}

const MOUNTS: [(Mount, &str, &str); 4] = [
    (
        Mount::Uno,
        "Table, socket ring",
        "The bottom ring sits on a lamp holder's shade ring",
    ),
    (
        Mount::Harp,
        "Table, harp",
        "The top ring sits on the harp's finial",
    ),
    (
        Mount::Pendant,
        "Pendant",
        "Hung by the top ring from a cord set's socket",
    ),
    (
        Mount::Puck(0),
        "LED puck",
        "A low-voltage puck on the bottom ring's hub",
    ),
];

/// Its settings, mm.
pub(super) struct LampState {
    shape: Shape,
    diameter: f64,
    top: f64,
    sides: u32,
    fold: f64,
    height: f64,
    link: f64,
    bulb: String,
    mount: Mount,
    puck: f64,
    /// A brittle wood's flexure risk accepted (after its bend test).
    accept_risk: bool,
    /// Finger-jointed seams instead of seam strips.
    fingers: bool,
    look: Look,
    /// A clear (filament) bulb in the 3D view.
    clear: bool,
    gl: Lamp3d,
}

impl Default for LampState {
    fn default() -> Self {
        Self {
            shape: Shape::Cylinder,
            diameter: 200.0,
            top: 150.0,
            sides: 6,
            fold: 20.0,
            height: 180.0,
            link: 1.5,
            bulb: "A19".to_owned(),
            mount: Mount::Uno,
            puck: 70.0,
            accept_risk: false,
            fingers: false,
            look: Look::Wrap,
            clear: false,
            gl: Lamp3d::default(),
        }
    }
}

impl LampState {
    pub(super) fn key(&self) -> String {
        let size = (self.diameter, self.top, self.sides, self.fold, self.height);
        let light = (&self.bulb, self.mount, self.puck);
        let how = (self.link, self.accept_risk, self.fingers);
        format!("{:?}", (self.shape, size, light, how))
    }
}

impl App {
    /// The shade the settings describe, in the current wood.
    fn lamp_spec(&self) -> Result<Lamp, String> {
        let s = &self.lamp;
        let k = self.own_profiles()?.kerf();
        let stock = self.profiles.as_ref().and_then(|b| {
            let m = b.material(&self.material)?;
            let diode = b
                .machine(&m.machine)
                .is_some_and(|mp| mp.source == ll_model::profiles::LaserSource::BlueDiode);
            Some(lamp::Stock {
                accepted: s.accept_risk,
                ..lamp::Stock::of(m, diode)
            })
        });
        Ok(Lamp {
            diameter: um(s.diameter),
            top: (s.shape == Shape::Frustum).then(|| um(s.top)),
            sides: (s.shape == Shape::Prism).then_some(s.sides),
            fold: um(s.fold),
            window: None,
            mount: match s.mount {
                Mount::Puck(_) => Mount::Puck(um(s.puck)),
                m => m,
            },
            height: um(s.height),
            thickness: self.thickness(),
            link: um(s.link),
            bulb: bulb(s.bulb.trim())
                .ok_or("The bulb is A19, A21, G25, G30, G40 or its diameter in mm.")?,
            socket_hole: None,
            sheet: self.sheet(),
            kerf: ((k.release.0 + k.release.1) / 2, (k.inner.0 + k.inner.1) / 2),
            stock: stock.unwrap_or_default(),
            fingers: s.fingers && s.shape != Shape::Frustum,
        })
    }

    pub(super) fn lamp_settings(&mut self, ui: &mut Ui) {
        const MM: (usize, &str) = (1, " mm");
        let s = &mut self.lamp;
        ui.section("Shade", true, |ui| {
            ui.row("Shape", |ui, _| {
                ui.choose(
                    &mut s.shape,
                    &[
                        (Shape::Cylinder, None, "Round", "The same width all the way up"),
                        (Shape::Frustum, None, "Tapered", "Narrower or wider at the top"),
                        (Shape::Prism, None, "Sided", "Flat sides with rounded corners"),
                    ],
                );
            });
            let (across, about) = match s.shape {
                Shape::Cylinder => ("Diameter", "The shade's outside size"),
                Shape::Frustum => ("Bottom", "Its outside diameter at the bottom"),
                Shape::Prism => ("Across", "Its outside size from corner to corner"),
            };
            amount(ui, (across, about), &mut s.diameter, 80.0..=600.0, MM);
            if s.shape == Shape::Frustum {
                let top = ("Top", "Its outside diameter at the top");
                amount(ui, top, &mut s.top, 80.0..=600.0, MM);
            }
            if s.shape == Shape::Prism {
                tally(ui, ("Sides", ""), &mut s.sides, 3..=16);
                let fold = (
                    "Corners",
                    "How tightly they bend, measured at the middle of the ply: try it on your bend test",
                );
                amount(ui, fold, &mut s.fold, 3.0..=60.0, MM);
            }
            amount(ui, ("Height", ""), &mut s.height, 40.0..=290.0, MM);
        });
        ui.section("Light", true, |ui| {
            ui.row("Mount", |ui, id| {
                let same =
                    |m: Mount| std::mem::discriminant(&m) == std::mem::discriminant(&s.mount);
                let now = MOUNTS.iter().find(|m| same(m.0)).map_or("", |m| m.1);
                let combo = ComboBox::from_id_salt("lamp-mount").selected_text(now);
                let r = ui.pick(combo, |ui| {
                    let mut to = None;
                    for (m, name, about) in MOUNTS {
                        let r = ui.selectable_label(same(m), name);
                        if r.on_hover_text(about).clicked() {
                            to = Some(m);
                        }
                    }
                    to
                });
                r.response.labelled_by(id);
                if let Some(Some(m)) = r.inner {
                    s.mount = m;
                }
            });
            if matches!(s.mount, Mount::Puck(_)) {
                let puck = ("Puck", "Its diameter");
                amount(ui, puck, &mut s.puck, 20.0..=200.0, MM);
            } else {
                ui.row("Bulb", |ui, id| {
                    ui.field(TextEdit::singleline(&mut s.bulb).desired_width(90.0))
                        .labelled_by(id)
                        .on_hover_text("A19, A21, G25, G30, G40 or its diameter in mm. LED only");
                });
            }
        });
        ui.section("Bending", true, |ui| {
            let link = (
                "Link",
                "How wide the wood between the slots is: what passed your T8b bend test",
            );
            amount(ui, link, &mut s.link, 0.8..=3.0, (2, " mm"));
            if s.shape != Shape::Frustum {
                ui.check(&mut s.fingers, "Finger-jointed seams")
                    .on_hover_text("The panels' ends lock into each other, instead of meeting over a glued strip");
            }
            ui.check(&mut s.accept_risk, "It passed the bend test in this wood")
                .on_hover_text("Oak, padauk and purpleheart crack when they bend: tick this only after your T8b bend test in that wood");
        });
    }

    pub(super) fn make_lamp(&self) -> Result<Made, Not> {
        let mut made = make(&self.lamp_spec()?)?;
        // Named after its shape and size: another shade, another folder.
        let s = &self.lamp;
        let shape = match s.shape {
            Shape::Cylinder => "round".to_owned(),
            Shape::Frustum => format!("tapered to {}", s.top),
            Shape::Prism => format!("{}-sided", s.sides),
        };
        let mut notes = std::mem::take(&mut made.lines);
        notes.push("lamp_wrap-preview.svg, beside the cut files, is only to look at.".to_owned());
        Ok(Made {
            title: format!("Lamp shade {} × {} mm, {shape}", s.diameter, s.height),
            sheets: std::mem::take(&mut made.sheets),
            more: vec![(
                "lamp_wrap-preview.svg".to_owned(),
                std::mem::take(&mut made.preview).into_bytes(),
            )],
            notes,
            lamp: Some(made),
            ..Made::default()
        })
    }

    /// The shade as `look` has it, and what it can be looked at as.
    pub(super) fn lamp_canvas(&mut self, ui: &mut Ui, rect: Rect, made: &lamp::Made) {
        let wood = self.wood_color(&self.material);
        let key = self.page.number;
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        ui.painter().rect_filled(rect, 0.0, colors(ui).canvas);
        let s = &mut self.lamp;
        let free = Rect::from_min_max(rect.min, rect.max - vec2(0.0, super::canvas::TOOLBAR));
        if s.look == Look::Wrap {
            wrapped(ui, free.shrink(28.0), made);
        } else {
            let night = s.look == Look::Night;
            let rs = self.render_state.as_ref();
            let as_seen = (night, s.clear);
            lamp_3d(ui, &resp, made, &mut s.gl, as_seen, rs, (wood, key));
        }
        floating(ui, "toolbar", rect, Align2::CENTER_BOTTOM, |ui| {
            ui.choose(
                &mut s.look,
                &[
                    (Look::Wrap, None, "Drawing", "The shade wrapped round, in lines"),
                    (
                        Look::Day,
                        None,
                        "By day",
                        "The shade put together, in daylight: drag to turn it",
                    ),
                    (
                        Look::Night,
                        None,
                        "At night",
                        "Its bulb on and the room dark: the light it throws on the wall 500 mm behind, the ceiling and the table",
                    ),
                ],
            );
            if s.look != Look::Wrap {
                ui.add_space(6.0);
                ui.check(&mut s.clear, "Clear bulb").on_hover_text(
                    "A clear bulb's filament throws the cuts' shadows sharp; a frosted one's glow blurs them",
                );
            }
        });
    }
}

/// The shade wrapped round, as a line drawing filling `rect`.
fn wrapped(ui: &Ui, rect: Rect, m: &lamp::Made) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let lines = m.drawn.iter().filter(|s| s.kind != StrokeKind::Cut);
    for &(x, y) in lines.flat_map(|s| &s.points) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let k = (f64::from(rect.width()) / (x1 - x0)).min(f64::from(rect.height()) / (y1 - y0));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let middle = rect.center();
    #[expect(clippy::cast_possible_truncation, reason = "screen points")]
    let at = |(x, y): (f64, f64)| middle + vec2(((x - cx) * k) as f32, ((y - cy) * k) as f32);
    let c = colors(ui);
    let painter = ui.painter_at(rect.expand(20.0));
    for s in &m.drawn {
        let pen = match s.kind {
            StrokeKind::Edge => Stroke::new(1.6, c.text),
            StrokeKind::Hidden => Stroke::new(1.0, c.text.gamma_multiply(0.3)),
            StrokeKind::Seam => Stroke::new(1.4, c.warning),
            StrokeKind::Cut => Stroke::new(1.0, c.text.gamma_multiply(0.75)),
        };
        let mut pts: Vec<Pos2> = s.points.iter().copied().map(at).collect();
        if s.closed {
            pts.extend(pts.first().copied());
        }
        painter.add(egui::Shape::line(pts, pen));
    }
}

/// What the shade is looked at as.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Look {
    /// The line drawing.
    #[default]
    Wrap,
    /// In 3D, by day.
    Day,
    /// In 3D at night, its bulb lighting the room through it.
    Night,
}

/// A shade a scene is built for, and whether its bulb is clear.
type Shade = (u64, bool);

/// The 3D view (PLAN §9.1, M2c: the wrapped shade and its shadow).
struct Lamp3d {
    renderer: Option<Renderer>,
    texture: Option<(egui::TextureId, [u32; 2])>,
    /// What the scene was built for.
    built: Option<Shade>,
    /// What's on screen: the shade, the size, the look and the turn.
    shown: Option<(Shade, [u32; 2], [u32; 3])>,
    yaw: f32,
    pitch: f32,
}

impl Default for Lamp3d {
    fn default() -> Self {
        Self {
            renderer: None,
            texture: None,
            built: None,
            shown: None,
            yaw: 24f32.to_radians(),
            pitch: 10f32.to_radians(),
        }
    }
}

/// `m`'s shade in 3D where `resp` is, by day or at `night`, with a clear or
/// a frosted bulb; drag it to turn. `number` tells one shade from another.
fn lamp_3d(
    ui: &Ui,
    resp: &egui::Response,
    m: &lamp::Made,
    gl: &mut Lamp3d,
    (night, clear): (bool, bool),
    rs: Option<&RenderState>,
    (tone, number): ([f32; 3], u64),
) {
    let r = resp.rect;
    let painter = ui.painter_at(r);
    if resp.dragged() {
        let d = resp.drag_delta();
        gl.yaw = (gl.yaw + d.x * 0.008).clamp(-1.3, 1.3);
        gl.pitch = (gl.pitch + d.y * 0.008).clamp(-0.6, 1.2);
    }
    let Some(rs) = rs else {
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            "The 3D view needs the wgpu renderer.",
            egui::FontId::proportional(14.0),
            colors(ui).secondary,
        );
        return;
    };
    let renderer = gl
        .renderer
        .get_or_insert_with(|| Renderer::new(&rs.device, 2_048));
    let key = (number, clear);
    if gl.built != Some(key) {
        let d = m.shade.to_3d();
        let parts: Vec<Instance> = d
            .parts
            .iter()
            .map(|p| {
                let bulb = p.kind == ShadeKind::Bulb;
                Instance {
                    mesh: p.slab,
                    at: p.at,
                    color: if bulb { [0.92, 0.90, 0.86] } else { tone },
                    layer: None,
                    finish: if bulb { Finish::Emissive } else { Finish::Wood },
                    grain: p.grain,
                }
            })
            .collect();
        // The room: the wall 500 mm behind the bulb, the ceiling 450 mm
        // above the shade, a table 350 mm below.
        renderer.set_bulb(
            &rs.device,
            &rs.queue,
            Some(ll_render::Bulb {
                at: d.light.0,
                // A clear bulb's light comes from its filament.
                radius: if clear { d.light.1.min(7.5) } else { d.light.1 },
                shade: d.near,
                wall: d.light.0[2] - 500.0,
                ceiling: d.size.0 + 450.0,
                floor: -350.0,
            }),
        );
        renderer.set_scene(&rs.device, &rs.queue, &d.slabs, &parts);
        gl.built = Some(key);
        gl.shown = None;
    }
    let ppp = ui.ctx().pixels_per_point();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a preview's pixels"
    )]
    let size = [(r.width() * ppp) as u32, (r.height() * ppp) as u32];
    let state = (
        key,
        size,
        [gl.yaw.to_bits(), gl.pitch.to_bits(), u32::from(night)],
    );
    if gl.shown != Some(state) {
        let view = View {
            yaw: gl.yaw,
            pitch: gl.pitch,
            zoom: 0.5,
            night,
            ..View::default()
        };
        let Some(out) = renderer.render(&rs.device, &rs.queue, size, &view) else {
            return;
        };
        let mut egui_r = rs.renderer.write();
        gl.texture = Some(match gl.texture {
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
        gl.shown = Some(state);
    }
    if let Some((id, _)) = gl.texture {
        painter.image(
            id,
            r,
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}
