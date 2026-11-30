//! The lamp-shade window (PLAN §5.0, M2f): the shade's shape, size, bulb
//! and mount, its CPU 2D wrap preview, and Export.

use super::App;
use crate::io;
use eframe::egui;
use egui::{Color32, Pos2, Stroke};
use ll_engine::lamp::{Lamp, Made, Mount, StrokeKind, bulb, make};
use ll_engine::pipeline::ProfilesIn;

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
                            .on_hover_text("Write the panels, rings and the wrap preview to the export folder")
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
                            preview(ui, m);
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
        let mut n = 0;
        for (name, doc) in &m.sheets {
            let stem = name.strip_suffix(".svg").unwrap_or(name).to_owned();
            for (suffix, d) in ll_export::adapter::files(doc, self.software) {
                let file = if suffix.is_empty() {
                    name.clone()
                } else {
                    format!("{stem}_{suffix}.svg")
                };
                if let Err(e) = io::write_sheet(&self.export_dir, &file, &d) {
                    return e;
                }
                n += 1;
            }
        }
        if let Err(e) = io::write_text(&self.export_dir, "lamp_wrap-preview.svg", &m.preview) {
            return e;
        }
        format!(
            "Wrote {n} cut file(s) and lamp_wrap-preview.svg (a preview, not a cut file) to {}",
            self.export_dir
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
