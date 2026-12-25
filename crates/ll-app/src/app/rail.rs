//! Narrow windows (UI_DESIGN §3.2): a side panel folds into a strip of
//! icons at its edge, and opens over the canvas from there.

use super::layers::PICTURE;
use super::{App, bars, ground, place_word, scrolled};
use crate::controls::{IconButton, Tone};
use crate::icon::Icon;
use crate::theme::colors;
use eframe::egui;
use egui::{Area, Frame, Id, Order, Panel, Popup, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};

/// In a window narrower than these, points, a panel is a strip: the left
/// one's, then the right one's.
const LEFT: f32 = 900.0;
const RIGHT: f32 = 1_100.0;
/// How wide a strip is, and a panel opened from one.
const STRIP: f32 = PICTURE + 12.0;
const OPEN: f32 = 320.0;

/// Which side's panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
}

impl App {
    /// Whether `side`'s panel is a strip in this window.
    pub(super) fn folded(&self, side: Side) -> bool {
        let least = match side {
            Side::Left => LEFT,
            Side::Right => RIGHT,
        };
        self.ctx.content_rect().width() < least
    }

    /// Brings `side`'s panel into view, if it's folded or put away.
    pub(super) fn unfold(&mut self, side: Side) {
        self.alone = false;
        if self.folded(side) {
            self.unfolded = Some(side);
        }
    }

    /// Puts both panels away, to give the canvas the room, or back.
    pub(super) fn toggle_panels(&mut self) {
        self.alone = !self.alone;
        self.unfolded = None;
    }

    /// The left strip: the workspaces, each opening its settings.
    pub(super) fn left_strip(&mut self, ui: &mut Ui) {
        strip(ui, "design_strip", true).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for (w, icon, name, about) in bars::WORKSPACES {
                let on = self.unfolded == Some(Side::Left) && self.workspace == w;
                let b = IconButton::new(icon, name).on(on);
                let r = ui.vertical_centered(|ui| ui.add(b)).inner;
                if r.on_hover_text(format!("{name}: {about}")).clicked() {
                    self.go_to(w);
                    self.unfolded = (!on).then_some(Side::Left);
                }
            }
        });
    }

    /// The right strip: the layers, the front one at the top.
    pub(super) fn right_strip(&mut self, ui: &mut Ui) {
        strip(ui, "layers_strip", false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let on = self.unfolded == Some(Side::Right);
            let b = IconButton::new(Icon::STACK, "Show the layers").on(on);
            let r = ui.vertical_centered(|ui| ui.add(b)).inner;
            let about = "Layers: their patterns and settings, and what the checks found";
            if r.on_hover_text(about).clicked() {
                self.unfolded = (!on).then_some(Side::Right);
            }
            if on {
                return; // the panel beside it has them, larger
            }
            self.hover_layer = None;
            let n = self.doc.project.piece.layers.len();
            let all = self.layer_pictures(ui, PICTURE);
            egui::ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    for i in (0..n).rev() {
                        if self.small_layer(ui, i, all) {
                            self.selected = i;
                            self.unfolded = Some(Side::Right);
                        }
                    }
                });
        });
    }

    /// Layer `i` on the strip: its picture, and a dot if the checks found
    /// something on it; true when it's clicked.
    fn small_layer(&mut self, ui: &mut Ui, i: usize, all: Option<egui::TextureId>) -> bool {
        let c = colors(ui);
        let (rect, r) = ui.allocate_exact_size(vec2(PICTURE, PICTURE + 4.0), Sense::click());
        let layers = &self.doc.project.piece.layers;
        let mut name = format!("Layer {} · {}", i + 1, place_word(i, layers.len()));
        if let Some(own) = layers.get(i).and_then(|l| l.name.as_deref()) {
            name.push_str(&format!(", {own}"));
        }
        let chosen = self.selected == i;
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, &name));
        if r.hovered() {
            self.hover_layer = Some(i);
        }
        let back = match (chosen, r.hovered() || r.has_focus()) {
            (true, _) => c.selection,
            (false, true) => c.button[1],
            _ => c.panel,
        };
        ui.painter().rect_filled(rect, 6.0, back);
        let shown = self
            .doc
            .project
            .piece
            .layers
            .get(i)
            .is_some_and(|l| self.layer_shown(l.id));
        let at = Rect::from_center_size(rect.center(), vec2(PICTURE, PICTURE));
        self.layer_picture(ui, all, i, at, shown);
        let tone = match self.found_on(i) {
            (0, 0) => None,
            (0, _) => Some(Tone::Warning),
            _ => Some(Tone::Error),
        };
        if let Some(t) = tone {
            let at = rect.right_top() + vec2(-4.0, 5.0);
            ui.painter().circle_filled(at, 5.0, back);
            ui.painter().circle_filled(at, 3.5, t.color(c));
        }
        r.on_hover_text(name).clicked()
    }

    /// The panel that was opened from a strip, over `canvas`: Esc or a click
    /// on what's under it folds it away again.
    pub(super) fn open_strip(&mut self, canvas: Rect) {
        let Some(side) = self.unfolded.filter(|s| self.folded(*s)) else {
            self.unfolded = None;
            return;
        };
        let ctx = self.ctx.clone();
        let wide = OPEN.min(canvas.width() - 40.0);
        let left = match side {
            Side::Left => canvas.left(),
            Side::Right => canvas.right() - wide,
        };
        let rect = Rect::from_min_size(pos2(left, canvas.top()), vec2(wide, canvas.height()));
        let r = Area::new(Id::unique("unfolded"))
            .order(Order::Middle)
            .fixed_pos(rect.min)
            .constrain(false)
            .show(&ctx, |ui| {
                let shadow = ui.visuals().window_shadow;
                Frame::new()
                    .fill(colors(ui).panel)
                    .shadow(shadow)
                    .show(ui, |ui| {
                        ui.set_min_size(rect.size());
                        ui.set_max_size(rect.size());
                        match side {
                            Side::Left => {
                                scrolled(ui, "design_scroll", |ui| self.design_panel(ui));
                            }
                            Side::Right => {
                                scrolled(ui, "layers_scroll", |ui| self.layers_panel(ui));
                            }
                        }
                    });
            })
            .response;
        ctx.accesskit_node_builder(r.id, |n| n.set_role(Role::Group));
        let pressed = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()));
        let beside = pressed
            .flatten()
            .is_some_and(|p| canvas.contains(p) && !rect.contains(p));
        if (beside && !Popup::is_any_open(&ctx)) || self.esc() {
            self.unfolded = None;
        }
    }
}

/// The strip a panel folds into.
fn strip(ui: &Ui, id: &'static str, left: bool) -> Panel {
    let p = if left {
        Panel::left(id)
    } else {
        Panel::right(id)
    };
    p.resizable(false)
        .exact_size(STRIP)
        .frame(ground(colors(ui).panel, 6, 8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::document::Opening;
    use crate::app::{Style, View, new_document};
    use egui::{Key, Vec2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use ll_gen::recipe::Wood;

    fn editor(size: Vec2) -> Harness<'static, App> {
        let mut h = Harness::builder().with_size(size).build_eframe(|cc| {
            let mut app = App::new(&cc.egui_ctx);
            let doc = new_document(3, 160, Style::Lace, false, Wood::PLY);
            app.open_piece(Opening::made(doc));
            app
        });
        h.run_steps(4);
        h
    }

    #[test]
    fn panels_fold_as_the_window_narrows_and_open_from_their_strips() {
        // Wide: both are there.
        let h = editor(vec2(1440.0, 900.0));
        assert!(h.query_by_label("Style").is_some());
        assert!(h.query_by_label("Duplicate").is_some());
        // Middling: the right one is a strip.
        let mut h = editor(vec2(1_000.0, 700.0));
        assert!(h.query_by_label("Style").is_some());
        assert!(h.query_by_label("Duplicate").is_none());
        h.get_by_label("Layer 1 · Back").click();
        h.run_steps(4);
        assert!(h.query_by_label("Duplicate").is_some());
        assert_eq!(h.state().selected, 0);
        // Esc folds it away; so does a click on the canvas.
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(h.query_by_label("Duplicate").is_none());
        h.get_by_label("Show the layers").click();
        h.run_steps(3);
        assert!(h.query_by_label("Duplicate").is_some());
        let canvas = egui::pos2(420.0, 350.0);
        h.drag_at(canvas);
        h.drop_at(canvas);
        h.run_steps(3);
        assert!(h.query_by_label("Duplicate").is_none());
    }

    #[test]
    fn the_smallest_window_has_everything_in_reach() {
        let size = vec2(800.0, 500.0);
        let all = Rect::from_min_size(egui::Pos2::ZERO, size);
        let mut h = editor(size);
        assert!(h.query_by_label("Style").is_none() && h.query_by_label("Duplicate").is_none());
        for (name, inside, view) in [
            ("Design", "Style", View::Stack),
            ("Make", "Marks and tabs", View::Stack),
            ("Export", "Export sheets", View::Sheets),
        ] {
            h.get_by_label(name).click();
            h.run_steps(3);
            let at = h.get_by_label(inside).rect();
            assert!(all.contains_rect(at), "{name}: {at:?}");
            assert_eq!(h.state().view, view, "{name}");
        }
        // The same button folds it away again.
        h.get_by_label("Export").click();
        h.run_steps(3);
        assert!(h.query_by_label("Export sheets").is_none());
        // What the checks found opens the right one, wherever it's asked for.
        for _ in 0..2_000 {
            if h.query_by_label("Checked").is_some() {
                break;
            }
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        h.get_by_label("No errors or notes").click();
        h.run_steps(3);
        assert_eq!(h.state().unfolded, Some(Side::Right));
        for name in ["Undo", "Preferences", "Stack", "Cut it", "Save"] {
            let at = h.get_by_label(name).rect();
            assert!(all.contains_rect(at), "{name}: {at:?}");
        }
    }
}
