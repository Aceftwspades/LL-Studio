//! The Layers panel (M11, UI_DESIGN §3.2): the stack front to back, each
//! layer with its pattern, its checks, and an eye (hide it in the views),
//! solo (show it alone) and lock (Shuffle leaves its pattern alone); add a
//! copy, delete, and move up or down; and below, the inspector for the
//! selected layer: its pattern, settings, Re-roll and lock.

use super::{App, place_word};
use eframe::egui;
use egui::Color32;
use ll_model::edit::Edit;
use ll_model::ids::{ElementPath, LayerId, PathSeg};
use ll_model::issue::Severity;
use ll_model::project::{Layer, LockTarget, ParamKey, ParamValue};
use std::sync::Arc;

/// Error red and note amber (the status bar's colours).
const ERROR: Color32 = Color32::from_rgb(0xd0, 0x30, 0x30);
const NOTE: Color32 = Color32::from_rgb(0xc0, 0x80, 0x10);

/// The families a layer's pattern can switch to in the inspector (the
/// ones that need nothing from the recipe that made the piece).
const FAMILIES: [&str; 14] = [
    "lace",
    "web",
    "rosette",
    "islamic",
    "voronoi",
    "sunflower",
    "apollonian",
    "doyle",
    "dotfield",
    "kumiko",
    "truchet",
    "penrose",
    "flow",
    "solid",
];

/// A layer's band seed locks.
fn seed_locks(layer: &Layer) -> Vec<LockTarget> {
    layer
        .bands
        .iter()
        .map(|b| {
            LockTarget::Seed(
                ElementPath::root()
                    .child(PathSeg::Layer(layer.id))
                    .child(PathSeg::Band(b.id)),
            )
        })
        .collect()
}

impl App {
    /// Whether layer `id` shows in the views.
    pub(super) fn layer_shown(&self, id: LayerId) -> bool {
        match self.solo {
            Some(s) => s == id,
            None => !self.hidden.contains(&id),
        }
    }

    /// Whether every band of `layer` keeps its seed through Shuffle.
    fn locked(&self, layer: &Layer) -> bool {
        let locks = seed_locks(layer);
        !locks.is_empty()
            && locks
                .iter()
                .all(|t| self.doc.project.piece.locks.contains(t))
    }

    fn set_locked(&mut self, layer: &Layer, on: bool) {
        let g = ll_engine::document::GestureId(self.next_gesture);
        self.next_gesture += 1;
        self.gesture = Some(g);
        for t in seed_locks(layer) {
            self.send_edit(Edit::SetLock {
                target: t,
                locked: on,
            });
        }
        self.gesture = None;
        self.engine.send(ll_engine::coordinator::Msg::GestureEnd(g));
    }

    pub(super) fn layers_panel(&mut self, ui: &mut egui::Ui) {
        let layers = self.doc.project.piece.layers.clone();
        let n = layers.len();
        self.selected = self.selected.min(n.saturating_sub(1));
        self.hover_layer = None;
        ui.horizontal(|ui| {
            ui.heading("Layers");
            ui.weak(format!("{n}, front at the top"));
        });
        for (i, layer) in layers.iter().enumerate().rev() {
            self.layer_row(ui, i, n, layer);
        }
        ui.horizontal(|ui| {
            let sel = layers.get(self.selected).cloned();
            if ui
                .add_enabled(n < 12, egui::Button::new("Duplicate"))
                .on_hover_text("A copy of the selected layer, just in front of it")
                .clicked()
                && let Some(l) = &sel
            {
                self.send_edit(Edit::DuplicateLayer { layer: l.id });
                self.selected += 1;
            }
            if ui
                .add_enabled(n > 1, egui::Button::new("Delete"))
                .on_hover_text("Remove the selected layer (Undo brings it back)")
                .clicked()
                && let Some(l) = &sel
            {
                self.send_edit(Edit::RemoveLayer { layer: l.id });
                self.hidden.remove(&l.id);
                self.selected = self.selected.saturating_sub(1);
            }
            if ui
                .add_enabled(self.selected + 1 < n, egui::Button::new("Forward"))
                .on_hover_text("Move the selected layer one place toward the front")
                .clicked()
                && let Some(l) = &sel
            {
                self.send_edit(Edit::MoveLayer {
                    layer: l.id,
                    index: self.selected + 1,
                });
                self.selected += 1;
            }
            if ui
                .add_enabled(self.selected > 0, egui::Button::new("Back"))
                .on_hover_text("Move the selected layer one place toward the back")
                .clicked()
                && let Some(l) = &sel
            {
                self.send_edit(Edit::MoveLayer {
                    layer: l.id,
                    index: self.selected - 1,
                });
                self.selected -= 1;
            }
        });
        if self.solo.is_some() || !self.hidden.is_empty() {
            ui.horizontal(|ui| {
                ui.weak("Some layers are hidden in the views (the files have them all).");
                if ui.small_button("Show all").clicked() {
                    self.hidden.clear();
                    self.solo = None;
                }
            });
        }
        ui.separator();
        if let Some(layer) = layers.get(self.selected).cloned() {
            self.inspector(ui, self.selected, n, &layer);
        }
        self.issues_panel(ui);
    }

    fn layer_row(&mut self, ui: &mut egui::Ui, i: usize, n: usize, layer: &Arc<Layer>) {
        let (mut errs, mut notes) = (0, 0);
        if let Some((_, _, e)) = &self.eval {
            for issue in e.issues.iter().filter(|x| x.index == i) {
                match issue.finding.code.severity() {
                    Severity::Hard => errs += 1,
                    Severity::Advisory if !self.doc.acks.contains_key(&issue.id) => notes += 1,
                    _ => {}
                }
            }
        }
        let pattern = layer
            .bands
            .iter()
            .map(|b| b.family.as_str())
            .filter(|f| !matches!(*f, "dots" | "texture" | "window"))
            .collect::<Vec<_>>()
            .join(" + ");
        ui.horizontal(|ui| {
            let mut shown = !self.hidden.contains(&layer.id);
            if icon_toggle(ui, Icon::Eye, &mut shown, "Show")
                .on_hover_text("Show this layer in the views (the files always have it)")
                .changed()
            {
                if shown {
                    self.hidden.remove(&layer.id);
                } else {
                    self.hidden.insert(layer.id);
                }
            }
            let mut solo = self.solo == Some(layer.id);
            if icon_toggle(ui, Icon::Solo, &mut solo, "Solo")
                .on_hover_text("Solo: show only this layer")
                .changed()
            {
                self.solo = solo.then_some(layer.id);
            }
            let locked = self.locked(layer);
            let mut lock = locked;
            if !layer.bands.is_empty() {
                icon_toggle(ui, Icon::Lock, &mut lock, "Lock")
                    .on_hover_text("Lock: Shuffle leaves this layer's pattern as it is");
            }
            if lock != locked {
                self.set_locked(layer, lock);
            }
            let text = format!("{} {}  {}", i + 1, place_word(i, n), pattern);
            let r = ui.selectable_label(self.selected == i, text).on_hover_text(
                "Select it (its pattern shows below); it lights up in the Stack view",
            );
            if r.clicked() {
                self.selected = i;
            }
            if r.hovered() {
                self.hover_layer = Some(i);
            }
            badge(ui, errs, ERROR, "errors to fix before cutting (see Checks)");
            badge(ui, notes, NOTE, "notes to look at (see Checks)");
        });
    }

    /// Switches a band to `family` and writes out the new family's
    /// settings at their defaults (so the inspector shows them all), as one
    /// undo step.
    fn switch_family(&mut self, layer: LayerId, band: &ll_model::project::Band, family: String) {
        let mut next = band.clone();
        next.family.clone_from(&family);
        next.params.retain(|k, _| k.0 == "rim");
        let ctx = ll_gen::family::Ctx {
            min_gap: self.wood().min_gap,
            tol: 50,
            cover: None,
            grain: self.grain(),
        };
        let found = ll_gen::family::settings(&next, &self.doc.project.piece.outline, &ctx);
        let g = ll_engine::document::GestureId(self.next_gesture);
        self.next_gesture += 1;
        self.gesture = Some(g);
        self.send_edit(Edit::SetFamily {
            layer,
            band: band.id,
            family,
        });
        for (key, value) in found {
            if key.0 != "rim" {
                self.send_edit(Edit::SetParam {
                    layer,
                    band: band.id,
                    key,
                    value,
                });
            }
        }
        self.gesture = None;
        self.engine.send(ll_engine::coordinator::Msg::GestureEnd(g));
    }

    /// The selected layer's pattern and its settings.
    fn inspector(&mut self, ui: &mut egui::Ui, i: usize, n: usize, layer: &Arc<Layer>) {
        ui.strong(format!("Layer {} · {}", i + 1, place_word(i, n)));
        if layer.bands.is_empty() {
            ui.weak("No pattern: an uncut sheet in the piece's outline.");
            return;
        }
        {
            {
                for band in &layer.bands {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let l = ui.label("Pattern").id;
                        let mut fam = band.family.clone();
                        let offered = FAMILIES.contains(&fam.as_str());
                        if offered {
                            egui::ComboBox::from_id_salt(("family", band.id.get()))
                                .selected_text(fam.clone())
                                .show_ui(ui, |ui| {
                                    for f in FAMILIES {
                                        ui.selectable_value(&mut fam, f.to_owned(), f);
                                    }
                                })
                                .response
                                .labelled_by(l)
                                .on_hover_text(
                                    "Another pattern for this layer, with its own settings",
                                );
                        } else {
                            ui.label(&fam).labelled_by(l);
                        }
                        if fam != band.family {
                            self.switch_family(layer.id, band, fam);
                        }
                        if ui
                            .button("Re-roll")
                            .on_hover_text(
                                "A new seed for this pattern: the same settings, a different draw",
                            )
                            .clicked()
                        {
                            self.send_edit(Edit::RerollBand {
                                layer: layer.id,
                                band: band.id,
                                seed: crate::io::now_ms() ^ (u64::from(band.id.get()) << 40),
                            });
                        }
                    });
                    egui::Grid::new(("params", band.id.get()))
                        .num_columns(2)
                        .show(ui, |ui| {
                            // A Truchet band's choices show even when not yet set.
                            let mut rows: Vec<(ParamKey, ParamValue)> = band
                                .params
                                .iter()
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect();
                            if band.family == "truchet" {
                                for (k, d) in [("fill", "all"), ("bridges", "grid")] {
                                    let key = ParamKey(k.to_owned());
                                    if !band.params.contains_key(&key) {
                                        rows.push((key, ParamValue::Text(d.to_owned())));
                                    }
                                }
                            }
                            for (key, value) in &rows {
                                let label = ui.label(key.0.replace('_', " ")).id;
                                if let Some(v) =
                                    self.param_widget(ui, &band.family, key, value, label)
                                {
                                    self.send_edit(Edit::SetParam {
                                        layer: layer.id,
                                        band: band.id,
                                        key: key.clone(),
                                        value: v,
                                    });
                                }
                                ui.end_row();
                            }
                        });
                }
            }
        }
    }
}

/// The layer rows' icons (painted: the bundled font has no emoji).
#[derive(Clone, Copy)]
enum Icon {
    Eye,
    Solo,
    Lock,
}

/// A small toggle drawn as `icon`, named `name` for screen readers.
fn icon_toggle(ui: &mut egui::Ui, icon: Icon, on: &mut bool, name: &str) -> egui::Response {
    let size = egui::vec2(20.0, 18.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let now = *on;
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), now, name)
    });
    let v = ui.style().interact_selectable(&resp, now);
    let p = ui.painter();
    if now || resp.hovered() {
        p.rect_filled(rect, 3.0, v.weak_bg_fill);
    }
    let c = rect.center();
    let ink = if now {
        v.fg_stroke.color
    } else {
        ui.visuals().weak_text_color()
    };
    let st = egui::Stroke::new(1.4, ink);
    match icon {
        Icon::Eye => {
            // An almond with a pupil; struck through when hidden.
            let pts: Vec<egui::Pos2> = (0..=16)
                .map(|k| {
                    let t = k as f32 / 16.0 * std::f32::consts::TAU;
                    egui::pos2(c.x + 7.0 * libm::cosf(t), c.y + 4.0 * libm::sinf(t))
                })
                .collect();
            p.add(egui::Shape::closed_line(pts, st));
            p.circle_filled(c, 2.0, ink);
            if !now {
                p.line_segment([c + egui::vec2(-7.0, 5.0), c + egui::vec2(7.0, -5.0)], st);
            }
        }
        Icon::Solo => {
            p.text(
                c,
                egui::Align2::CENTER_CENTER,
                "S",
                egui::FontId::proportional(12.0),
                ink,
            );
        }
        Icon::Lock => {
            // A body and a shackle, open when unlocked.
            let body =
                egui::Rect::from_center_size(c + egui::vec2(0.0, 2.5), egui::vec2(10.0, 7.0));
            p.rect_stroke(body, 1.5, st, egui::StrokeKind::Inside);
            let lift = if now { 0.0 } else { 2.5 };
            let top = body.top() - lift;
            let shackle: Vec<egui::Pos2> = (0..=8)
                .map(|k| {
                    let t = std::f32::consts::PI * (1.0 + k as f32 / 8.0);
                    egui::pos2(c.x + 3.0 * libm::cosf(t), top - 1.0 + 3.5 * libm::sinf(t))
                })
                .collect();
            p.add(egui::Shape::line(shackle, st));
            p.line_segment(
                [egui::pos2(c.x - 3.0, top - 1.0), egui::pos2(c.x - 3.0, top)],
                st,
            );
            p.line_segment(
                [
                    egui::pos2(c.x + 3.0, top - 1.0),
                    egui::pos2(c.x + 3.0, body.top()),
                ],
                st,
            );
        }
    }
    resp
}

/// A count in a coloured dot (nothing when zero).
fn badge(ui: &mut egui::Ui, count: usize, color: Color32, what: &str) {
    if count == 0 {
        return;
    }
    let text = count.to_string();
    let w = 8.0 + 7.0 * text.len() as f32;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w.max(18.0), 18.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 9.0, color);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(12.0),
        Color32::WHITE,
    );
    resp.on_hover_text(format!("{count} {what}"));
}
