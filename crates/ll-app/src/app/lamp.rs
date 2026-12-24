//! The lamp-shade window (PLAN §5.0, M2f): the shade's shape, size, bulb
//! and mount, its CPU 2D wrap preview, its 3D view by day and at night (M2c:
//! the light it throws on the room), and Export.

use super::App;
use crate::io;
use eframe::egui;
use eframe::egui_wgpu::{RenderState, wgpu};
use egui::{Color32, Pos2, Stroke};
use ll_engine::lamp::{Lamp, Made, Mount, ShadeKind, StrokeKind, bulb, make};
use ll_engine::pipeline::ProfilesIn;
use ll_render::{Finish, Instance, Renderer, View};

/// The shade's shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Shape {
    #[default]
    Cylinder,
    Frustum,
    Prism,
}

/// The window's settings, mm.
pub(super) struct LampState {
    pub(super) open: bool,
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
    /// A brittle wood's flexure risk acknowledged (after its bend test).
    accept_risk: bool,
    /// Finger-jointed seams instead of seam strips.
    fingers: bool,
    message: String,
    /// The preview: the wrap, or the shade in 3D by day or at night.
    look: Look,
    /// A clear (filament) bulb in the 3D view.
    clear: bool,
    gl: Lamp3d,
}

impl Default for LampState {
    fn default() -> Self {
        Self {
            open: false,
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
            message: String::new(),
            look: Look::Wrap,
            clear: false,
            gl: Lamp3d::default(),
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "a shade's size in µm")]
fn um(mm: f64) -> i32 {
    (mm * 1_000.0).round() as i32
}

impl App {
    /// The shade the window describes, with the current wood's kerf.
    fn lamp_spec(&self) -> Result<Lamp, String> {
        let s = &self.lamp;
        let kerf = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map_or((0, 0), |m| {
                let k = ProfilesIn::new(m, self.thickness()).kerf();
                ((k.release.0 + k.release.1) / 2, (k.inner.0 + k.inner.1) / 2)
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
                .ok_or("the bulb is A19, A21, G25, G30, G40 or a size in mm")?,
            socket_hole: None,
            sheet: super::STOCK,
            kerf,
            stock: self
                .profiles
                .as_ref()
                .and_then(|b| {
                    let m = b.material(&self.material)?;
                    let diode = b
                        .machine(&m.machine)
                        .is_some_and(|mp| mp.source == ll_model::profiles::LaserSource::BlueDiode);
                    Some(ll_engine::lamp::Stock {
                        accepted: s.accept_risk,
                        ..ll_engine::lamp::Stock::of(m, diode)
                    })
                })
                .unwrap_or_default(),
            fingers: s.fingers && s.shape != Shape::Frustum,
        })
    }

    pub(super) fn lamp_window(&mut self, ctx: &egui::Context) {
        if !self.lamp.open {
            return;
        }
        let made: Result<Made, String> = self.lamp_spec().and_then(|l| make(&l));
        // For the 3D view: the wood's tone, and a key for the shade drawn.
        let wood = self
            .profiles
            .as_ref()
            .and_then(|b| b.material(&self.material))
            .map_or_else(|| self.material.clone(), |m| format!("{} {}", m.id, m.name));
        let key = {
            let s = &self.lamp;
            let text = format!(
                "{:?} {:?}",
                (
                    s.shape, s.diameter, s.top, s.sides, s.fold, s.height, s.link
                ),
                (
                    &s.bulb,
                    s.mount,
                    s.puck,
                    s.fingers,
                    s.clear,
                    &wood,
                    self.thickness()
                )
            );
            text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            })
        };
        let rs = self.render_state.clone();
        let mut open = true;
        let mut export = false;
        egui::Window::new("Lamp shade")
            .open(&mut open)
            .default_width(720.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(260.0);
                        let s = &mut self.lamp;
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.shape, Shape::Cylinder, "Cylinder");
                            ui.selectable_value(&mut s.shape, Shape::Frustum, "Frustum");
                            ui.selectable_value(&mut s.shape, Shape::Prism, "Prism");
                        });
                        let num = |ui: &mut egui::Ui, label: &str, v: &mut f64, r: (f64, f64), hover: &str| {
                            ui.horizontal(|ui| {
                                let l = ui.label(label).id;
                                ui.add(egui::DragValue::new(v).range(r.0..=r.1).speed(1.0).suffix(" mm"))
                                    .labelled_by(l)
                                    .on_hover_text(hover);
                            });
                        };
                        let across = if s.shape == Shape::Prism { "Across corners" } else if s.shape == Shape::Frustum { "Bottom Ø" } else { "Diameter" };
                        num(ui, across, &mut s.diameter, (80.0, 600.0), "The shade's outside size at the bottom");
                        if s.shape == Shape::Frustum {
                            num(ui, "Top Ø", &mut s.top, (80.0, 600.0), "The outside diameter at the top: smaller for a tapered shade, larger for a flared one");
                        }
                        if s.shape == Shape::Prism {
                            ui.horizontal(|ui| {
                                let l = ui.label("Sides").id;
                                ui.add(egui::DragValue::new(&mut s.sides).range(3..=16)).labelled_by(l);
                            });
                            num(ui, "Fold radius", &mut s.fold, (3.0, 60.0), "The corners' bend radius at the ply's middle: check it on your bend test");
                        }
                        num(ui, "Height", &mut s.height, (40.0, 290.0), "The shade's height");
                        ui.horizontal(|ui| {
                            let l = ui.label("Link").id;
                            ui.add(egui::DragValue::new(&mut s.link).range(0.8..=3.0).speed(0.05).suffix(" mm"))
                                .labelled_by(l)
                                .on_hover_text("The hinge link width that passed your T8b bend test");
                        });
                        ui.horizontal(|ui| {
                            let l = ui.label("Mount").id;
                            egui::ComboBox::from_id_salt("lamp-mount")
                                .selected_text(match s.mount {
                                    Mount::Uno => "Table (socket ring)",
                                    Mount::Harp => "Table (harp)",
                                    Mount::Pendant => "Pendant",
                                    Mount::Puck(_) => "LED puck",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut s.mount, Mount::Uno, "Table (socket ring)");
                                    ui.selectable_value(&mut s.mount, Mount::Harp, "Table (harp)");
                                    ui.selectable_value(&mut s.mount, Mount::Pendant, "Pendant");
                                    ui.selectable_value(&mut s.mount, Mount::Puck(0), "LED puck");
                                })
                                .response
                                .labelled_by(l);
                        });
                        if matches!(s.mount, Mount::Puck(_)) {
                            num(ui, "Puck Ø", &mut s.puck, (20.0, 200.0), "The LED puck's diameter");
                        } else {
                            ui.horizontal(|ui| {
                                let l = ui.label("Bulb").id;
                                ui.add(egui::TextEdit::singleline(&mut s.bulb).desired_width(60.0))
                                    .labelled_by(l)
                                    .on_hover_text("A19, A21, G25, G30, G40 or its diameter in mm: LED only");
                            });
                        }
                        if s.shape != Shape::Frustum {
                            ui.checkbox(&mut s.fingers, "Finger-jointed seams")
                                .on_hover_text("The panels' ends interlock instead of meeting over glued seam strips");
                        }
                        ui.checkbox(&mut s.accept_risk, "Bend test passed in this wood")
                            .on_hover_text("Oak, padauk and purpleheart crack in flexures: tick this only after your T8b bend test in that wood passed");
                        ui.add_space(6.0);
                        if ui
                            .add_enabled(made.is_ok(), egui::Button::new("Export"))
                            .on_hover_text("Write the panels, rings and the wrap preview to a folder of its own in the LL Studio folder")
                            .clicked()
                        {
                            export = true;
                        }
                        if !s.message.is_empty() {
                            ui.label(&s.message);
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| match &made {
                        Ok(m) => {
                            let s = &mut self.lamp;
                            ui.horizontal(|ui| {
                                ui.selectable_value(&mut s.look, Look::Wrap, "Wrap")
                                    .on_hover_text("The shade wrapped round, drawn in lines");
                                ui.selectable_value(&mut s.look, Look::Day, "By day")
                                    .on_hover_text("The shade assembled, in daylight; drag to turn it");
                                ui.selectable_value(&mut s.look, Look::Night, "At night")
                                    .on_hover_text("The bulb on and the room dark: the light the shade throws on the wall, ceiling and table");
                                if s.look != Look::Wrap {
                                    ui.checkbox(&mut s.clear, "Clear bulb").on_hover_text(
                                        "A clear filament bulb throws the cuts' shadows sharp; a frosted one's glow blurs them",
                                    );
                                }
                            });
                            if s.look == Look::Wrap {
                                preview(ui, m);
                            } else {
                                lamp_3d(ui, m, &mut s.gl, s.look, s.clear, rs.as_ref(), &wood, key);
                            }
                            for line in &m.lines {
                                ui.label(line);
                            }
                        }
                        Err(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                    });
                });
            });
        if export && let Ok(m) = &made {
            self.lamp.message = self.write_lamp(m);
        }
        self.lamp.open = open;
    }

    /// Writes the cut files (as the laser software wants them) and the
    /// preview; returns what happened.
    fn write_lamp(&self, m: &Made) -> String {
        // Named after its shape and size: another shade gets its own folder.
        let s = &self.lamp;
        let shape = match s.shape {
            Shape::Cylinder => "round".to_owned(),
            Shape::Frustum => format!("tapered to {}", s.top),
            Shape::Prism => format!("{}-sided", s.sides),
        };
        let title = format!("Lamp shade {} × {} mm, {shape}", s.diameter, s.height);
        let mut out = io::export_for(&self.export_dir, &title);
        let mut n = 0;
        for (name, doc) in &m.sheets {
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
        if let Err(e) = out.write("lamp_wrap-preview.svg", m.preview.as_bytes()) {
            return e;
        }
        io::finished(
            out,
            &format!("Wrote {n} cut file(s) and lamp_wrap-preview.svg (a preview, not a cut file)"),
        )
    }
}

/// The wrap preview, scaled to fit 420 × 360 points.
fn preview(ui: &mut egui::Ui, m: &Made) {
    let (resp, painter) = ui.allocate_painter(egui::vec2(420.0, 360.0), egui::Sense::hover());
    let r = resp.rect;
    painter.rect_filled(r, 4.0, ui.visuals().extreme_bg_color);
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in m
        .drawn
        .iter()
        .filter(|s| s.kind != StrokeKind::Cut)
        .flat_map(|s| &s.points)
    {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    if x1 <= x0 {
        return;
    }
    let k =
        ((f64::from(r.width()) - 20.0) / (x1 - x0)).min((f64::from(r.height()) - 20.0) / (y1 - y0));
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    #[expect(clippy::cast_possible_truncation, reason = "screen points")]
    let at = |(x, y): (f64, f64)| {
        Pos2::new(
            r.center().x + ((x - cx) * k) as f32,
            r.center().y + ((y - cy) * k) as f32,
        )
    };
    let ink = ui.visuals().text_color();
    for s in &m.drawn {
        let stroke = match s.kind {
            StrokeKind::Edge => Stroke::new(1.2, ink),
            StrokeKind::Hidden => Stroke::new(0.8, ink.gamma_multiply(0.35)),
            StrokeKind::Seam => Stroke::new(1.0, Color32::from_rgb(0xcc, 0x88, 0x00)),
            StrokeKind::Cut => Stroke::new(0.6, ink.gamma_multiply(0.8)),
        };
        let mut pts: Vec<Pos2> = s.points.iter().copied().map(at).collect();
        if s.closed
            && let Some(&p) = pts.first()
        {
            pts.push(p);
        }
        painter.add(egui::Shape::line(pts, stroke));
    }
}

/// What the window's preview shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Look {
    /// The CPU 2D wrap preview.
    #[default]
    Wrap,
    /// The shade in 3D, by day.
    Day,
    /// The shade in 3D at night, its bulb lighting the room through it.
    Night,
}

/// The window's 3D view (PLAN §9.1, M2c: the wrapped shade and its
/// shadow).
pub(super) struct Lamp3d {
    renderer: Option<Renderer>,
    texture: Option<(egui::TextureId, [u32; 2])>,
    /// The shade the scene was built for.
    built: Option<u64>,
    /// What's on screen: the shade, the size, the look and the turn.
    shown: Option<(u64, [u32; 2], [u32; 3])>,
    yaw: f32,
    pitch: f32,
    caption: String,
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
            caption: String::new(),
        }
    }
}

/// The 3D view of `m`'s shade in `wood` (its tone), `key` naming the
/// shade, at `look`; drag to turn it.
#[expect(clippy::too_many_arguments, reason = "the view's settings")]
fn lamp_3d(
    ui: &mut egui::Ui,
    m: &Made,
    gl: &mut Lamp3d,
    look: Look,
    clear: bool,
    rs: Option<&RenderState>,
    wood: &str,
    key: u64,
) {
    let (resp, painter) = ui.allocate_painter(egui::vec2(420.0, 360.0), egui::Sense::drag());
    let r = resp.rect;
    if resp.dragged() {
        let d = resp.drag_delta();
        gl.yaw = (gl.yaw + d.x * 0.008).clamp(-1.3, 1.3);
        gl.pitch = (gl.pitch + d.y * 0.008).clamp(-0.6, 1.2);
    }
    let Some(rs) = rs else {
        painter.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            "The 3D view needs the wgpu renderer.",
            egui::FontId::proportional(14.0),
            ui.visuals().weak_text_color(),
        );
        return;
    };
    let renderer = gl
        .renderer
        .get_or_insert_with(|| Renderer::new(&rs.device, 2_048));
    if gl.built != Some(key) {
        let d = m.shade.to_3d();
        let tone = ll_render::wood_tone(wood);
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
        gl.caption = if clear {
            "The wall 500 mm behind the bulb; a clear bulb's filament throws the shadows sharp."
                .to_owned()
        } else {
            "The wall 500 mm behind the bulb; a frosted bulb's glow blurs fine cuts into a glow."
                .to_owned()
        };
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
        [
            gl.yaw.to_bits(),
            gl.pitch.to_bits(),
            u32::from(look == Look::Night),
        ],
    );
    if gl.shown != Some(state) {
        let view = View {
            yaw: gl.yaw,
            pitch: gl.pitch,
            zoom: 0.5,
            night: look == Look::Night,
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
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
    ui.label(&gl.caption);
}
