//! The Piece section (M11): the open piece's style, shape, size, layer
//! count, assembly and light, changed live. A piece made from a style is
//! made again from its recipe as you drag ([`Edit::Remake`], one undo
//! step), also after it's saved and opened again (the project keeps the
//! recipe). What you changed in its layers by hand stays
//! ([`ll_model::again`]), and so do the gap depths and what you chose in
//! Make (frame, combs, LEDs, …). A piece made by one of Home's other
//! windows, or by an LL Studio that didn't keep the recipe, keeps its
//! pattern: its assembly still changes here, and its layers in the Layers
//! panel.

use super::notices::Do;
use super::{App, Style, um};
use crate::controls::{Controls, known_by};
use eframe::egui;
use egui::{ComboBox, DragValue, Ui};
use ll_engine::coordinator::Msg;
use ll_engine::document::{Change, EditOutcome, GestureId, Timeline};
use ll_gen::texture::Kind;
use ll_gen::words;
use ll_model::again::Keep;
use ll_model::edit::Edit;
use ll_model::history::Design;
use ll_model::ids::LayerId;
use ll_model::project::{Assembly, Piece, Project};
use ll_model::recipe::{Fill, Recipe};
use std::panic::{AssertUnwindSafe, catch_unwind};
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
        if self.may_change() {
            let gesture = self.gesture;
            self.change(Change::Edit { edit, gesture });
        }
    }

    /// Whether the piece can be changed (a newer LL Studio's can't, which is
    /// said). What was said about it as it was goes.
    fn may_change(&mut self) -> bool {
        if self.newer_only("change") {
            return false;
        }
        // Undo takes back a whole drag, whatever was said along the way.
        if self.gesture.is_none() || self.gesture != self.changed_in {
            self.notices.changed();
        }
        self.changed_in = self.gesture;
        if std::mem::take(&mut self.work.export_waits) {
            self.tell("Not exported: the piece changed first.");
        }
        true
    }

    /// Makes a change to the document: here at once, where the next frame
    /// shows it and the next change builds on it, and in the engine, whose
    /// answer takes this one's place. So changes made quickly after each
    /// other all count, also while the engine is busy with something else.
    pub(super) fn change(&mut self, change: Change) {
        if let Some((_, next)) = self.after(&change) {
            self.now = next;
            self.behind = true;
            // It may have another wood now.
            self.tell_the_engine();
            self.ctx.request_repaint();
        }
        self.seq += 1;
        let seq = self.seq;
        self.engine.send(Msg::Change { seq, change });
    }

    /// How `change` would end, and the document with it. `None` for one that
    /// goes wrong: it does so in the engine too, which says so and leaves
    /// the document as it was.
    fn after(&self, change: &Change) -> Option<(EditOutcome, Timeline)> {
        let mut next = self.now.clone();
        let outcome = catch_unwind(AssertUnwindSafe(|| next.change(change))).ok()?;
        Some((outcome, next))
    }

    /// The project with every change made so far.
    pub(super) fn newest(&self) -> &Arc<Project> {
        &self.now.document().project
    }

    /// The open piece's recipe. One of a style this version doesn't know
    /// isn't followed: the piece keeps its pattern as it is.
    pub(super) fn recipe(&self) -> Option<Arc<Recipe>> {
        let r = self.newest().recipe.as_ref()?;
        Style::from_id(&r.style).map(|_| Arc::clone(r))
    }

    /// The change that makes the open piece again from `recipe`, and the
    /// project it leads to; `None` if it can't be made.
    pub(super) fn remade(&self, recipe: &Recipe, keep: Keep) -> Option<(Edit, Arc<Project>)> {
        let edit = Edit::Remake {
            piece: Arc::new(self.piece_of(recipe)?),
            recipe: Arc::new(recipe.clone()),
            name: self.name_after(recipe),
            stain: self.stain_after(Some(recipe)),
            keep,
        };
        let gesture = self.gesture;
        let change = Change::Edit { edit, gesture };
        let (outcome, next) = self.after(&change)?;
        let project = Arc::clone(&next.document().project);
        match (outcome, change) {
            (EditOutcome::Applied(_) | EditOutcome::NoOp, Change::Edit { edit, .. }) => {
                Some((edit, project))
            }
            _ => None,
        }
    }

    /// Makes the open piece again from `recipe`, with what `keep` says of
    /// what you changed by hand.
    pub(super) fn rebuild(&mut self, recipe: &Recipe, keep: Keep) {
        if let Some((edit, next)) = self.remade(recipe, keep) {
            self.mind_the_layers(&next.piece);
            self.send_edit(edit);
        }
    }

    /// Sends `edit`, which puts the design `next` in this one's place; both
    /// are there to go back to. Whether it could.
    pub(super) fn send_draw(&mut self, edit: Edit, next: &Design) -> bool {
        let may = self.may_change();
        if may {
            self.mind_the_layers(&next.piece);
            self.change(Change::Draw(edit));
        }
        may
    }

    /// What's selected and hidden, as the piece is about to be `next`.
    fn mind_the_layers(&mut self, next: &Piece) {
        let ids = |p: &Piece| -> Vec<LayerId> { p.layers.iter().map(|l| l.id).collect() };
        let (was, now) = (ids(&self.newest().piece), ids(next));
        // The front stays selected through a change of layer count.
        let front = self.selected + 1 >= was.len();
        let last = now.len().saturating_sub(1);
        self.selected = if front { last } else { self.selected.min(last) };
        // What's hidden stays hidden while they're the same layers.
        if was != now {
            self.hidden.clear();
            self.solo = None;
        }
    }

    /// Makes the piece again from `m`, changed in the Piece section; `anew`
    /// when the number of layers was asked for, and the stack is the
    /// style's own again.
    pub(super) fn change_piece(&mut self, m: &Recipe, anew: bool) {
        let p = self.newest();
        let another = p.recipe.as_ref().is_some_and(|r| r.style != m.style);
        let (keep, gone) = if another {
            let gone = p.made.is_some();
            self.hidden.clear();
            self.solo = None;
            (
                Keep::NOTHING,
                gone.then_some("What you'd changed in the layers went with the old style."),
            )
        } else if anew {
            let keep = Keep {
                stack: false,
                ..Keep::YOURS
            };
            (
                keep,
                p.own_stack().then_some(
                    "The layers you'd added, moved or taken out are as the style makes them again.",
                ),
            )
        } else {
            (Keep::YOURS, None)
        };
        self.rebuild(m, keep);
        if let Some(words) = gone {
            self.offer(words, Do::Undo);
        }
    }

    /// The Piece section: what the whole piece is.
    pub(super) fn piece_section(&mut self, ui: &mut Ui) {
        let old = self.recipe();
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
            self.change_piece(&m, again);
        }
    }

    /// The recipe's rows; changes go into `m`. Whether to make the piece
    /// again even if they change nothing in it.
    fn recipe_rows(&mut self, ui: &mut Ui, m: &mut Recipe) -> bool {
        const STYLE: &str = "Another style makes every layer anew. What you changed in them by hand goes, and comes back with Undo";
        const LAYERS: &str = "What you changed in a layer by hand stays. Layers you added, moved or took out go back to the style's own";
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
                r.response.labelled_by(id).on_hover_text(STYLE);
                if let Some(st) = to.filter(|st| *st != style) {
                    st.id().clone_into(&mut m.style);
                    // Those were this one's.
                    m.choices.clear();
                    m.kept.clear();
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
            if let Some(to) = self.count_row(ui, ("Layers", LAYERS), now, range, "") {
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
    // The drawing's names for them may be any words, the panel's own too.
    known_by(ui, "regions", |ui| {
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
    });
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
    use crate::app::testing::{piece_window, type_in, until};
    use egui::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable as _;
    use ll_gen::recipe::Wood;
    use ll_model::project::ParamKey;

    /// What you change by hand stays through every change to the piece it
    /// can stay through, and it says so when it can't.
    #[test]
    fn what_you_changed_by_hand_outlives_the_recipe() {
        let recipe = Recipe::new(Style::Lace.id(), 4, um(200_000));
        let mut h = piece_window(recipe);
        until(&mut h, "its settings", |a| a.eval.is_some());
        type_in(&mut h, "Corner radius", "3");
        let round = |a: &App| -> Vec<Option<i64>> {
            let key = ParamKey("corner".to_owned());
            let layers = a.doc.project.piece.layers.iter();
            layers
                .map(|l| l.bands[0].params.get(&key)?.number())
                .collect()
        };
        until(&mut h, "rounder", |a| round(a).last() == Some(&Some(3_000)));
        // Another size (it grows with the piece), another number of layers,
        // other choices.
        type_in(&mut h, "Size", "240");
        until(&mut h, "bigger", |a| {
            a.doc.project.piece.outline.size().0 == 240_000
        });
        assert_eq!(round(h.state()).last(), Some(&Some(3_600)));
        type_in(&mut h, "Layers", "6");
        until(&mut h, "six", |a| a.doc.project.piece.layers.len() == 6);
        assert_eq!(round(h.state()).last(), Some(&Some(3_600)));
        assert!(round(h.state())[..5].iter().all(Option::is_none));
        type_in(&mut h, "Cells", "13");
        until(&mut h, "other cells", |a| {
            let r = a.doc.project.recipe.as_ref().unwrap();
            r.choices.len() == 1
        });
        assert_eq!(round(h.state()).last(), Some(&Some(3_600)));
        assert!(!h.state().notices.last().contains("went with"));
        // Another style is another piece: it says what went, with a way back.
        let was = Arc::clone(&h.state().doc.project);
        let next = Recipe {
            style: Style::Vortex.id().to_owned(),
            ..(**was.recipe.as_ref().unwrap()).clone()
        };
        h.state_mut().change_piece(&next, false);
        until(&mut h, "a vortex", |a| {
            a.doc.project.piece.layers[5].bands[0].family == "vortex"
        });
        assert!(h.state().doc.project.made.is_none());
        let said = h.state().notices.last();
        assert!(said.contains("went with the old style"), "{said}");
        h.get_all_by_label("Undo").last().unwrap().click();
        until(&mut h, "back", |a| a.doc.project == was);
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
