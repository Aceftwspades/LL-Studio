//! The Piece section (M11): the open piece's style, shape, size, layer
//! count, assembly and light, changed live. A piece made from a style is
//! rebuilt from its recipe as you drag ([`Edit::Remake`], one undo step),
//! also after it's saved and opened again (the project keeps the recipe);
//! what you chose in Make (frame, combs, LEDs, …) and the gap depths
//! stay. A piece made by one of Home's other windows, or by an LL Studio
//! that didn't keep the recipe, keeps its pattern: its assembly still
//! changes here, and its layers in the Layers panel.

use super::{App, Style, um};
use crate::controls::Controls;
use eframe::egui;
use egui::{ComboBox, DragValue, Ui};
use ll_engine::coordinator::Msg;
use ll_engine::document::GestureId;
use ll_gen::texture::Kind;
use ll_gen::words;
use ll_model::edit::Edit;
use ll_model::project::Assembly;
use ll_model::recipe::{Fill, Recipe};
use std::sync::Arc;

impl App {
    /// A drag on `resp` is one undo step: opens the gesture on the drag's
    /// start and closes it on its end.
    pub(super) fn track_gesture(&mut self, resp: &egui::Response) {
        if resp.drag_started() {
            self.gesture = Some(GestureId(self.next_gesture));
            self.next_gesture += 1;
        }
        if resp.drag_stopped()
            && let Some(g) = self.gesture.take()
        {
            self.engine.send(Msg::GestureEnd(g));
        }
    }

    /// Sends one edit, in the open gesture if there is one.
    pub(super) fn send_edit(&mut self, edit: Edit) {
        if self.newer_only("change") {
            return;
        }
        self.notices.changed();
        if std::mem::take(&mut self.work.export_waits) {
            self.tell("Not exported: the piece changed first.");
        }
        self.seq += 1;
        self.engine.send(Msg::Edit {
            seq: self.seq,
            edit,
            gesture: self.gesture,
        });
    }

    /// Makes the open piece again from `recipe`, keeping its Make options,
    /// gap depths and assembly.
    pub(super) fn rebuild(&mut self, recipe: Recipe) {
        let now = Arc::clone(&self.doc.project.piece);
        let Some(mut piece) = ll_gen::style::make(&recipe, self.wood()) else {
            return;
        };
        let backlit = piece.make.backlit;
        piece.make = now.make.clone();
        piece.make.backlit = backlit;
        let n = piece.layers.len();
        piece
            .make
            .printed_layers
            .retain(|l| usize::try_from(l.layer).is_ok_and(|k| k < n));
        piece
            .make
            .led_rings
            .retain(|r| usize::try_from(r.gap).is_ok_and(|k| k + 1 < n));
        if now.gaps.len() + 1 == n {
            piece.gaps.clone_from(&now.gaps);
        }
        piece.assembly = now.assembly;
        // The front stays selected through a change of layer count.
        self.selected = if self.selected + 1 >= now.layers.len() {
            n.saturating_sub(1)
        } else {
            self.selected.min(n.saturating_sub(1))
        };
        self.hidden.clear();
        self.solo = None;
        let name = self.name_after(&recipe);
        self.send_edit(Edit::Remake {
            piece: Arc::new(piece),
            recipe: Arc::new(recipe),
            name,
        });
    }

    /// The Piece section: what the whole piece is.
    pub(super) fn piece_section(&mut self, ui: &mut Ui) {
        // A style this version doesn't know keeps its pattern as it is.
        let old = self
            .doc
            .project
            .recipe
            .clone()
            .filter(|r| Style::from_id(&r.style).is_some());
        let mut next = old.as_deref().cloned();
        let mut again = false;
        if let Some(m) = next.as_mut() {
            again = self.recipe_rows(ui, m);
        }
        self.assembly_rows(ui);
        if let Some(m) = next.as_mut() {
            regions_rows(ui, m);
        } else {
            ui.weak("This piece wasn't made from a style, so there's no recipe to change. Its layers and their patterns are on the right.");
        }
        if let Some(m) = next
            && (again || old.as_deref() != Some(&m))
        {
            self.rebuild(m);
        }
    }

    /// The recipe's rows; changes go into `m`. Whether to make the piece
    /// again even if they change nothing in it.
    fn recipe_rows(&mut self, ui: &mut Ui, m: &mut Recipe) -> bool {
        const REBUILD: &str = "Changing it makes the pattern again, as one undo step. Changes of your own to the layers' patterns go with it, and come back with Undo";
        let style = Style::from_id(&m.style).unwrap_or(Style::Lace);
        let ornament = style == Style::Ornament;
        if !ornament && m.photo.is_none() {
            ui.row("Style", |ui, id| {
                let combo = ComboBox::from_id_salt("piece_style")
                    .selected_text(style.name())
                    .height(520.0);
                let mut to = None;
                let r = ui.pick(combo, |ui| {
                    ui.set_min_width(340.0);
                    let all: Vec<Style> = Style::ALL
                        .into_iter()
                        .filter(|s| !matches!(s, Style::Ornament | Style::Photo))
                        .collect();
                    let (first, second) = all.split_at(all.len().div_ceil(2));
                    ui.columns_const(|[left, right]| {
                        for (ui, list) in [(left, first), (right, second)] {
                            for st in list {
                                if ui.selectable_label(*st == style, st.name()).clicked() {
                                    to = Some(*st);
                                }
                            }
                        }
                    });
                });
                r.response.labelled_by(id).on_hover_text(REBUILD);
                if let Some(st) = to {
                    st.id().clone_into(&mut m.style);
                }
            });
        }
        if m.shape.is_none() && m.photo.is_none() {
            ui.row("Shape", |ui, _| {
                ui.choose(
                    &mut m.rect,
                    &[
                        (false, None, "Round", ""),
                        (true, None, "Rectangle", "Three wide to four high"),
                    ],
                );
            });
        }
        let range = if ornament { (50, 150) } else { (120, 290) };
        let about = if m.rect {
            "The height; the width is ¾ of it"
        } else {
            "Across the piece"
        };
        let now = i64::from(m.size.get() / 1_000);
        if let Some(to) = self.count_row(ui, ("Size", about), now, range, " mm") {
            m.size = um(i32::try_from(to * 1_000).unwrap_or(i32::MAX));
        }
        if ornament {
            return false;
        }
        // What it has now, with layers of your own and without the ones you
        // took out: another number makes the recipe's own again.
        let (range, more) = style.wooden_layers(m.backlit);
        let mut again = false;
        if range.start() < range.end() {
            let now = i64::try_from(self.doc.project.piece.layers.len()).unwrap_or(0);
            let range = (i64::from(*range.start()), i64::from(*range.end()));
            if let Some(to) = self.count_row(ui, ("Layers", REBUILD), now, range, "") {
                m.layers = u32::try_from(to).map_or(m.layers, |n| n + more);
                again = true;
            }
        }
        ui.row("Light", |ui, _| {
            ui.check(&mut m.backlit, "Backlit").on_hover_text(
                "No back layer: a diffuser stands behind the piece and light comes through it. The Stack view glows where it passes straight through every layer",
            );
            ui.check(&mut m.dots, "Dots").on_hover_text(
                "A ring of small holes through every layer's rim, lined up: lit from behind, a halo of dots",
            );
        });
        ui.row("Back texture", |ui, id| {
            let now = m.texture.as_deref().and_then(Kind::parse);
            let mut to = now;
            let combo = ComboBox::from_id_salt("piece_texture").selected_text(texture_name(now));
            let r = ui.pick(combo, |ui| {
                ui.selectable_value(&mut to, None, texture_name(None));
                for k in Kind::ALL {
                    ui.selectable_value(&mut to, Some(k), texture_name(Some(k)));
                }
            });
            r.response.labelled_by(id).on_hover_text(
                "Engraves the back layer where the layers in front let it show. Run the engrave layer before the cuts",
            );
            if to != now {
                m.texture = to.map(|k| k.name().to_owned());
            }
        });
        again
    }

    /// A whole number's row; the number when it changed.
    fn count_row(
        &mut self,
        ui: &mut Ui,
        (label, about): (&str, &str),
        now: i64,
        range: (i64, i64),
        suffix: &str,
    ) -> Option<i64> {
        ui.row(label, |ui, id| {
            ui.spacing_mut().interact_size.x = ui.available_width();
            self.number_box(ui, id, about, (now, Some(range)), (1.0, suffix))
        })
    }

    /// Spaced (with its gap) or glued: an edit of its own, no rebuild.
    fn assembly_rows(&mut self, ui: &mut Ui) {
        if self.doc.project.piece.layers.len() < 2 {
            return;
        }
        let now = self.doc.project.piece.assembly;
        let mut spaced = matches!(now, Assembly::Spaced { .. });
        let changed = ui.row("Assembly", |ui, _| {
            ui.choose(
                &mut spaced,
                &[
                    (
                        true,
                        None,
                        "Spaced",
                        "Layers held apart, a gap between each",
                    ),
                    (
                        false,
                        None,
                        "Glued",
                        "Layers face to face, with pins and glue zones",
                    ),
                ],
            )
        });
        if changed {
            self.send_edit(Edit::SetAssembly(if spaced {
                Assembly::Spaced { gap: um(6_000) }
            } else {
                Assembly::Glued
            }));
        } else if let Assembly::Spaced { gap } = now {
            let about = "Between one layer and the next (each gap can have a depth of its own under Make, Lights)";
            if let Some(to) = self.mm_row(ui, ("Gap", about), gap.get(), 1_000..=40_000) {
                self.send_edit(Edit::SetAssembly(Assembly::Spaced { gap: um(to) }));
            }
        }
    }
}

/// A back texture's name.
fn texture_name(k: Option<Kind>) -> String {
    let name = k.map_or("none", Kind::name);
    let mut c = name.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// A silhouette's tagged regions (PLAN §8), each its own pattern on its own
/// layer: a window in the layers in front, the base pattern behind.
fn regions_rows(ui: &mut Ui, m: &mut Recipe) {
    let Some(shape) = &m.shape else {
        return;
    };
    let mut names: Vec<String> = shape.regions.iter().map(|(n, _)| n.clone()).collect();
    names.dedup();
    if names.is_empty() || m.style == Style::Ornament.id() {
        return;
    }
    ui.add_space(4.0);
    ui.label(crate::theme::strong("Regions")).on_hover_text(
        "The shapes in the SVG with an id: each can have a pattern of its own on one layer, with a window in the layers in front of it. Where two overlap, the later one wins",
    );
    for name in &names {
        let at = m.fills.iter().position(|f| f.region == *name);
        let mut fill = at.map_or_else(
            || Fill {
                region: name.clone(),
                family: String::new(),
                layer: m.layers,
            },
            |k| m.fills[k].clone(),
        );
        ui.row(name, |ui, id| {
            region_pick(ui, id, name, &mut fill.family);
            if !fill.family.is_empty() {
                let v = DragValue::new(&mut fill.layer)
                    .range(1..=m.layers)
                    .prefix("on layer ");
                ui.num(v).labelled_by(id);
            }
        });
        match at {
            Some(k) if fill.family.is_empty() => {
                m.fills.remove(k);
            }
            Some(k) => m.fills[k] = fill,
            None if !fill.family.is_empty() => m.fills.push(fill),
            None => {}
        }
    }
}

/// A pick of the pattern (or none) that fills a region.
pub(super) fn region_pick(ui: &mut Ui, label: egui::Id, name: &str, family: &mut String) {
    let word = |f: &str| match f {
        "" => "None".to_owned(),
        f => words::family(f).unwrap_or(f).to_owned(),
    };
    let combo = ComboBox::from_id_salt(("region", name)).selected_text(word(family));
    ui.pick(combo, |ui| {
        for f in REGION_FAMILIES {
            ui.selectable_value(family, f.to_owned(), word(f));
        }
    })
    .response
    .labelled_by(label);
}

/// The families a region can be filled with ("" = none).
const REGION_FAMILIES: [&str; 15] = [
    "",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::new_document;
    use egui::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use ll_gen::recipe::Wood;

    /// Types `n` into the number called `label`.
    fn type_in(h: &mut Harness<'_, App>, label: &str, n: &str) {
        h.get_by_role_and_label(Role::SpinButton, label).click();
        h.run_steps(2);
        h.event(egui::Event::Text(n.to_owned()));
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
    }

    #[test]
    fn layers_is_what_the_piece_has() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(1_440.0, 900.0))
            .build_eframe(|cc| {
                let mut app = App::new(&cc.egui_ctx);
                let doc = new_document(5, 160, Style::Lace, false, Wood::PLY);
                app.open_piece(crate::app::document::Opening::made(doc));
                app
            });
        let layers = |h: &Harness<'_, App>| h.state().doc.project.piece.layers.len();
        let until = |h: &mut Harness<'_, App>, n: usize| {
            for _ in 0..500 {
                h.step();
                if layers(h) == n {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            panic!("{} layers, not {n}", layers(h));
        };
        let says = |h: &Harness<'_, App>| {
            let node = h.get_by_role_and_label(Role::SpinButton, "Layers");
            node.value().unwrap_or_default()
        };
        until(&mut h, 5);
        // One taken out by hand: it says so, and its number makes all five
        // again, though the recipe always said five.
        h.get_by_label("Delete").click();
        until(&mut h, 4);
        h.run_steps(2);
        assert_eq!(says(&h), "4");
        type_in(&mut h, "Layers", "5");
        until(&mut h, 5);
        // A diffuser takes the back layer's place.
        h.get_by_label("Backlit").click();
        until(&mut h, 4);
        h.run_steps(2);
        assert_eq!(says(&h), "4");
        type_in(&mut h, "Layers", "6");
        until(&mut h, 6);
        assert!(h.state().doc.project.piece.make.backlit);
    }

    #[test]
    fn a_region_offers_patterns_by_their_names() {
        for f in REGION_FAMILIES {
            assert!(f.is_empty() || words::family(f).is_some(), "{f}");
        }
        assert_eq!(texture_name(None), "None");
        assert!(
            Kind::ALL
                .iter()
                .all(|k| { texture_name(Some(*k)).starts_with(char::is_uppercase) })
        );
    }
}
