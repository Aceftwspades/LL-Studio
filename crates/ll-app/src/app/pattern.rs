//! The Pattern section (UI_DESIGN §4.3): what there is to choose about the
//! style's pattern as a whole, a lock on each choice, and Shuffle, which
//! draws again whatever isn't locked. The recipe keeps the choices, so a
//! draw is like any other change: one undo step, saved with the project.

use super::notices::Do;
use super::{App, Style, View, keys};
use crate::controls::{BESIDE, Controls, IconButton, Tone, hover};
use crate::icon::Icon;
use crate::io;
use crate::theme::colors;
use eframe::egui;
use egui::{Align, Button, ComboBox, Key, Layout, TextEdit, TextStyle, Ui};
use ll_gen::choice::{self, Choice, Leap, Of};
use ll_gen::family::by_chance;
use ll_gen::words::Unit;
use ll_model::again::Keep;
use ll_model::edit::{Applied, Edit, apply};
use ll_model::history::Design;
use ll_model::project::{ParamValue, Piece};
use ll_model::recipe::Recipe;
use ll_model::words::count;

/// How a setting's number is shown: how many of it make one, and its unit.
pub(super) const fn shown(unit: Unit) -> (f64, &'static str) {
    match unit {
        Unit::Angle => (1_000.0, "°"),
        Unit::Percent => (10.0, " %"),
        Unit::Decimal => (1_000.0, ""),
        Unit::Length => (1_000.0, " mm"),
        Unit::Count | Unit::Switch | Unit::Name => (1.0, ""),
    }
}

/// Another draw of the piece.
pub(super) struct Drawn {
    /// The change that makes it.
    pub(super) edit: Edit,
    /// What the piece is then.
    pub(super) design: Design,
    /// What's different, a few words each.
    pub(super) words: Vec<String>,
}

/// Why there's no other draw of a piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stuck {
    /// Every choice about its pattern is locked.
    Pattern,
    /// The choices that aren't change nothing in it.
    Same,
    /// They'd only change layers that are locked.
    Layers,
    /// So is every layer that's drawn by chance, in a piece without choices.
    Chance,
    /// Nothing in it is drawn by chance.
    Nothing,
    /// It's a photo.
    Photo,
}

impl Stuck {
    /// That in words: what to unlock `to` do it, or that there's `none`.
    pub(super) fn words(self, to: &str, none: &str) -> String {
        match self {
            Self::Pattern => {
                format!("Everything under Pattern is locked. Unlock some of it {to}.")
            }
            Self::Same => format!(
                "What isn't locked under Pattern changes nothing here. Unlock more of it {to}."
            ),
            Self::Layers => {
                format!("Every layer that would change is locked. Unlock one under Layers {to}.")
            }
            Self::Chance => format!(
                "Every layer that's drawn by chance is locked. Unlock one under Layers {to}."
            ),
            Self::Nothing => format!("Nothing here is drawn by chance, so there's {none}."),
            Self::Photo => format!("A photo is cut as it is, so there's {none}."),
        }
    }
}

/// The first few of `list`, and how many more there are.
pub(super) fn few(list: &[String]) -> String {
    const MOST: usize = 3;
    let more = list.len().saturating_sub(MOST);
    // "and 1 more" says no less than the one it stands for.
    if more < 2 {
        return list.join(", ");
    }
    format!("{} and {more} more", list[..MOST].join(", "))
}

impl App {
    /// Whether there's something to choose about the open piece's pattern.
    pub(super) fn has_choices(&self) -> bool {
        self.recipe().is_some_and(|r| !choice::open(&r).is_empty())
    }

    /// The Pattern section: a row for each choice, and Shuffle.
    pub(super) fn pattern_section(&mut self, ui: &mut Ui) {
        let Some(now) = self.recipe() else {
            return;
        };
        let mut next = (*now).clone();
        for c in choice::open(&now) {
            self.choice_row(ui, &mut next, c);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let shuffle = Button::new((Icon::SHUFFLE.atom(BESIDE), "Shuffle"));
            if ui
                .add(shuffle)
                .on_hover_text(keys::with(
                    ui.ctx(),
                    "Another draw of whatever isn't locked, here and in Layers",
                    &keys::SHUFFLE,
                ))
                .clicked()
            {
                self.shuffle();
            }
            let on = self.view == View::Variations;
            let vary = (Icon::GRID_NINE.atom(BESIDE), "Variations");
            if ui
                .add(Button::selectable(on, vary).frame_when_inactive(true))
                .on_hover_text(keys::with(
                    ui.ctx(),
                    "Eight other draws side by side, each a step away from this one",
                    &keys::VARIATIONS,
                ))
                .clicked()
            {
                self.toggle_variations();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let own = IconButton::new(Icon::ARROW_COUNTER_CLOCKWISE, "The style's own");
                if ui
                    .add_enabled(!now.choices.is_empty(), own)
                    .on_hover_text("Puts every choice back to the style's own")
                    .on_disabled_hover_text("It's all the style's own")
                    .clicked()
                {
                    next.choices.clear();
                }
            });
        });
        if next != *now {
            self.rebuild(&next, Keep::YOURS);
        }
    }

    /// The row of `c`, one of the choices in `r`.
    fn choice_row(&mut self, ui: &mut Ui, r: &mut Recipe, c: &'static Choice) {
        let now = c.read(&r.choices);
        let words = &c.words;
        let to = ui.row(words.name, |ui, id| {
            // The lock has its place at the right end of every row.
            let button = BESIDE + 8.0 + ui.spacing().item_spacing.x;
            let room = ui.available_width() - button;
            ui.spacing_mut().combo_width = room;
            ui.spacing_mut().interact_size.x = room;
            let to = match (c.of, &now) {
                (Of::Number(span), v) => {
                    let v = (v.number().unwrap_or(span.own), Some(span.range));
                    let to = self.number_box(ui, id, words.about, v, shown(words.unit));
                    to.map(|v| c.value(v))
                }
                (Of::Roll, v) => {
                    ui.spacing_mut().interact_size.x = room - button;
                    let v = v.number().unwrap_or(0);
                    let typed = self.number_box(ui, id, words.about, (v, None), (1.0, ""));
                    let dice = IconButton::new(Icon::DICE_FIVE, "Roll again").small();
                    let r = ui
                        .add(dice)
                        .on_hover_text("Another drawing of the same kind");
                    let rolled = r.clicked().then(|| choice::roll(io::now_ms(), v));
                    rolled.or(typed).map(|v| ParamValue::Int(v.max(0)))
                }
                // However long the name is.
                (Of::Name(list) | Of::Words(list, _), v) => {
                    let pick = |ui: &mut Ui| {
                        ui.set_max_width(room);
                        pick(ui, id, c, list, v)
                    };
                    ui.scope(pick).inner
                }
            };
            if !c.stays {
                lock(ui, r, c);
            }
            to
        });
        let to = match c.of {
            Of::Words(list, example) => {
                if to.is_some() {
                    self.own_words = None;
                }
                to.or_else(|| self.own_words(ui, c, &now, (list, example)))
            }
            _ => to,
        };
        if let Some(v) = to.filter(|v| *v != now) {
            c.set(&mut r.choices, v);
        }
    }

    /// A box for words of your own in place of one of the names in `list`:
    /// a draft while you type, taken on Enter or on leaving the box unless
    /// something's wrong with it. Emptied, it's the style's own again.
    fn own_words(
        &mut self,
        ui: &mut Ui,
        c: &'static Choice,
        now: &ParamValue,
        (list, example): (choice::Names, &str),
    ) -> Option<ParamValue> {
        let own = match now {
            ParamValue::Text(t) if list.iter().all(|n| n.0 != t) => t.as_str(),
            _ => "",
        };
        let draft = self.own_words.take().filter(|(k, _)| *k == c.key);
        let drafted = draft.is_some();
        let mut text = draft.map_or_else(|| own.to_owned(), |d| d.1);
        let e = TextEdit::singleline(&mut text)
            .font(TextStyle::Monospace)
            .hint_text(example)
            .desired_width(f32::INFINITY);
        let r = ui.field(e);
        let name = format!("{} of your own", c.words.name);
        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        // As they were, or left with Esc: nothing to take.
        let left = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape));
        if left || !(drafted || r.changed()) {
            return None;
        }
        let wrong = c.problem(&text).filter(|_| !text.trim().is_empty());
        if r.has_focus() || wrong.is_some() {
            if let Some(why) = wrong.filter(|_| !r.has_focus()) {
                ui.notice(Tone::Warning, why);
            }
            self.own_words = Some((c.key, text));
            return None;
        }
        match text.trim() {
            "" if own.is_empty() => None,
            "" => Some(c.own()),
            t => Some(ParamValue::Text(t.to_owned())),
        }
    }

    /// Draws the pattern again: a change that shows, or a word on why there
    /// is none.
    pub(super) fn shuffle(&mut self) {
        match self.draws(Leap::All, 1, io::now_ms()) {
            Ok(drawn) => {
                for d in drawn {
                    if self.send_draw(d.edit, &d.design) {
                        self.offer(format!("Shuffled: {}", few(&d.words)), Do::Undo);
                    }
                }
            }
            Err(why) => self.tell(why.words("to shuffle", "nothing to shuffle")),
        }
    }

    /// Up to `most` other draws of the piece, each `leap` away from it, no
    /// two the same and none what it is now. The same `roll`, the same draws.
    pub(super) fn draws(&self, leap: Leap, most: usize, roll: u64) -> Result<Vec<Drawn>, Stuck> {
        let Some(now) = self.recipe().filter(|_| self.has_choices()) else {
            return self.by_chance(most, roll);
        };
        if choice::loose(&now).is_empty() {
            return Err(Stuck::Pattern);
        }
        let keep = match leap {
            Leap::All => Keep::shuffled(roll),
            Leap::Step => Keep::VARIED,
        };
        let was = &self.newest().piece.layers;
        let mut found: Vec<Drawn> = Vec::new();
        // As many as are asked for will do, unless some only change what a
        // locked layer would be.
        for n in [most, (3 * most).max(8)] {
            found.clear();
            for r in choice::others(&now, leap, n, roll, self.walls()) {
                let Some((edit, project)) = self.remade(&r, keep) else {
                    continue;
                };
                let mut seen = found.iter().map(|d| &d.design.piece.layers);
                let shows = project.piece.layers != *was;
                if shows && seen.all(|l| *l != project.piece.layers) {
                    found.push(Drawn {
                        edit,
                        design: project.design(),
                        words: choice::differs(&now, &r),
                    });
                }
                if found.len() == most {
                    return Ok(found);
                }
            }
        }
        if !found.is_empty() {
            return Ok(found);
        }
        Err(if self.newest().piece.locks.is_empty() {
            Stuck::Same
        } else {
            Stuck::Layers
        })
    }

    /// [`Self::draws`] of a piece whose recipe has nothing to choose, or
    /// that has none: another draw of each pattern that's drawn by chance.
    fn by_chance(&self, most: usize, roll: u64) -> Result<Vec<Drawn>, Stuck> {
        let by_chance = |p: &Piece| -> Vec<u64> {
            let bands = p.layers.iter().flat_map(|l| &l.bands);
            let these = bands.filter(|b| by_chance(&b.family));
            these.map(|b| b.seed).collect()
        };
        let seeds = by_chance(&self.newest().piece);
        if seeds.is_empty() {
            let photo = self.recipe().is_some_and(|r| r.style == Style::Photo.id());
            return Err(if photo { Stuck::Photo } else { Stuck::Nothing });
        }
        let drawn = |salt: u64| {
            let edit = Edit::Shuffle { salt };
            let Ok(Applied::Changed(p)) = apply(self.newest(), &edit) else {
                return None;
            };
            let after = by_chance(&p.piece);
            let changed = seeds.iter().zip(&after).filter(|(a, b)| a != b).count();
            (changed > 0).then(|| Drawn {
                edit,
                design: p.design(),
                words: vec![format!("another draw of {}", count(changed, "pattern"))],
            })
        };
        // One of them can be the draw it has now.
        let salts = (0..).map(|k| roll.wrapping_add(k)).take(2 * most);
        let found: Vec<Drawn> = salts.filter_map(drawn).take(most).collect();
        if found.is_empty() {
            return Err(Stuck::Chance);
        }
        Ok(found)
    }
}

/// One of the names in `list`; the one that was picked.
fn pick(
    ui: &mut Ui,
    label: egui::Id,
    c: &Choice,
    list: choice::Names,
    now: &ParamValue,
) -> Option<ParamValue> {
    let ParamValue::Text(now) = now else {
        return None;
    };
    let name = list.iter().find(|n| n.0 == now).map(|n| n.1);
    let combo = ComboBox::from_id_salt(("choice", c.key)).selected_text(name.unwrap_or("Your own"));
    let mut to = None;
    let r = ui.pick(combo, |ui| {
        for (id, name) in list {
            if ui.selectable_label(id == now, *name).clicked() {
                to = Some(ParamValue::Text((*id).to_owned()));
            }
        }
    });
    hover(r.response.labelled_by(label), c.words.about);
    to
}

/// The lock on a choice.
fn lock(ui: &mut Ui, r: &mut Recipe, c: &Choice) {
    let on = r.kept.contains(c.key);
    let hues = colors(ui);
    let (icon, name, about, hue) = if on {
        (
            Icon::LOCK_SIMPLE,
            format!("Unlock {}", c.words.name),
            "Shuffle and Variations leave it as it is. Click to unlock it",
            hues.text,
        )
    } else {
        (
            Icon::LOCK_SIMPLE_OPEN,
            format!("Lock {}", c.words.name),
            "Lock it: Shuffle and Variations leave it as it is",
            hues.secondary,
        )
    };
    let b = IconButton::new(icon, &name).small().color(hue);
    if ui.add(b).on_hover_text(about).clicked() && !r.kept.remove(c.key) {
        r.kept.insert(c.key.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::testing::{Window, click, piece_window, type_in, until};
    use crate::app::um;
    use egui::{Modifiers, Role};
    use egui_kittest::kittest::Queryable as _;
    use ll_engine::key::Lod;
    use ll_model::project::{LockTarget, Project};
    use std::sync::Arc;

    fn open(style: Style) -> Window {
        let layers = (*style.layers().start()).max(3).min(*style.layers().end());
        let size = if style == Style::Ornament { 100 } else { 160 };
        piece_window(Recipe::new(style.id(), layers, um(size * 1_000)))
    }

    fn project(h: &Window) -> Arc<Project> {
        Arc::clone(&h.state().doc.project)
    }

    fn chosen(h: &Window, key: &str) -> Option<ParamValue> {
        let p = project(h);
        p.recipe.as_ref().unwrap().choices.get(key).cloned()
    }

    fn text(words: &str) -> ParamValue {
        ParamValue::Text(words.to_owned())
    }

    /// Presses the notice's Undo, not the one in the bar.
    fn take_back(h: &mut Window) {
        h.get_all_by_label("Undo").last().unwrap().click();
        h.run_steps(3);
    }

    #[test]
    fn a_choice_changes_the_whole_piece_as_one_undo_step() {
        let mut h = open(Style::Lace);
        let was = project(&h);
        type_in(&mut h, "Cells", "14");
        until(&mut h, "bigger cells", |a| {
            a.doc.project.piece.layers != was.piece.layers
        });
        assert_eq!(chosen(&h, "cell"), Some(ParamValue::Len(um(14_000))));
        let made = |h: &Window| h.state().doc.project.made.is_none();
        assert!(made(&h), "it's the recipe's, not a change by hand");
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        until(&mut h, "undone", |a| a.doc.project == was);
        // Back to the style's own, all at once.
        type_in(&mut h, "Cells", "14");
        type_in(&mut h, "Lean", "50");
        until(&mut h, "two choices", |a| {
            let r = a.doc.project.recipe.as_ref().unwrap();
            r.choices.len() == 2
        });
        click(&mut h, "The style's own");
        until(&mut h, "none", |a| a.doc.project.piece == was.piece);
        assert_eq!(chosen(&h, "cell"), None);
    }

    /// With the engine busy (an export takes it a moment, and a slow
    /// computer longer), what's done shows at once and none of it is lost.
    #[test]
    fn changes_made_while_the_engine_is_busy_all_count() {
        let mut h = open(Style::Lace);
        let checked = |a: &App| {
            let done = a
                .eval
                .as_ref()
                .is_some_and(|e| (e.0, e.1) == (a.rev, Lod::Full));
            done && a.eval.as_ref().unwrap().2.layers.len() == 3
        };
        until(&mut h, "checked", checked);
        let was = project(&h);
        h.state().engine.hold();
        type_in(&mut h, "Cells", "14");
        let cells = Some(ParamValue::Len(um(14_000)));
        assert_eq!(chosen(&h, "cell"), cells, "shown at once");
        assert_ne!(project(&h).piece.layers, was.piece.layers);
        click(&mut h, "Lock Cells");
        type_in(&mut h, "Lean", "50");
        assert_eq!(project(&h).recipe.as_ref().unwrap().choices.len(), 2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        assert_eq!(chosen(&h, "twist"), None, "undone at once too");
        type_in(&mut h, "Size", "200");
        h.state_mut().send_edit(Edit::Rename("For Leo".to_owned()));
        h.run_steps(2);
        let here = project(&h);
        let r = here.recipe.as_ref().unwrap();
        assert_eq!((r.size, r.choices.len()), (um(200_000), 1));
        assert!(r.kept.contains("cell"));
        assert_eq!(here.name, "For Leo");
        assert_eq!(h.state().now.depth(), (4, 0));
        assert_eq!(h.state().eval.as_ref().unwrap().0.0, 1, "still busy");
        // Then the engine gets to it all, and comes to the same.
        h.state().engine.go_on();
        until(&mut h, "checked again", checked);
        let now = project(&h);
        assert!(here == now && !Arc::ptr_eq(&here, &now), "its answer");
        assert_eq!(h.state().now.depth(), (4, 0));
    }

    #[test]
    fn shuffle_shows_a_change_and_keeps_what_is_locked() {
        let mut h = open(Style::Lace);
        type_in(&mut h, "Cells", "12");
        click(&mut h, "Lock Cells");
        until(&mut h, "locked", |a| {
            let r = a.doc.project.recipe.as_ref().unwrap();
            r.kept.contains("cell") && r.choices.len() == 1
        });
        for _ in 0..4 {
            let was = project(&h);
            click(&mut h, "Shuffle");
            until(&mut h, "another draw", |a| {
                a.doc.project.piece.layers != was.piece.layers
            });
            assert_eq!(chosen(&h, "cell"), Some(ParamValue::Len(um(12_000))));
            let said = h.state().notices.last().to_owned();
            assert!(
                said.starts_with("Shuffled: ") && !said.contains("Cells"),
                "{said}"
            );
            // One undo step, from the notice too.
            take_back(&mut h);
            until(&mut h, "taken back", |a| a.doc.project == was);
            click(&mut h, "Shuffle");
            until(&mut h, "on again", |a| {
                a.doc.project.piece.layers != was.piece.layers
            });
        }
        // The lock comes off where it went on.
        click(&mut h, "Unlock Cells");
        until(&mut h, "unlocked", |a| {
            a.doc.project.recipe.as_ref().unwrap().kept.is_empty()
        });
    }

    /// Every style either shows another piece or says why it can't.
    #[test]
    fn shuffle_does_something_on_every_style() {
        for style in Style::ALL.into_iter().filter(|s| *s != Style::Photo) {
            let mut h = open(style);
            let was = project(&h);
            h.state_mut().shuffle();
            let said = h.state().notices.last().to_owned();
            assert!(said.starts_with("Shuffled: "), "{style:?}: {said}");
            until(&mut h, "another draw", |a| {
                a.doc.project.piece.layers != was.piece.layers
            });
        }
    }

    #[test]
    fn shuffle_says_why_when_it_can_change_nothing() {
        // Every choice locked.
        let mut h = open(Style::Kumiko);
        for c in Style::Kumiko.choices() {
            click(&mut h, &format!("Lock {}", c.words.name));
        }
        until(&mut h, "all locked", |a| {
            a.doc.project.recipe.as_ref().unwrap().kept.len() == Style::Kumiko.choices().len()
        });
        click(&mut h, "Shuffle");
        let said = h.state().notices.last().to_owned();
        assert!(said.contains("under Pattern is locked"), "{said}");
        // Every layer locked.
        let mut h = open(Style::Rosette);
        let n = project(&h).piece.layers.len();
        for k in 0..n {
            click(&mut h, &format!("Lock layer {}", k + 1));
        }
        until(&mut h, "all locked", |a| {
            let locks = a.doc.project.piece.locks.iter();
            locks.filter(|l| matches!(l, LockTarget::Seed(_))).count() == n
        });
        click(&mut h, "Shuffle");
        let said = h.state().notices.last().to_owned();
        assert!(said.contains("under Layers"), "{said}");
        // A photo is what it is.
        let mut h = piece_window(Recipe {
            photo: Some(ll_gen::photo::sample_portrait().encode().into()),
            ..Recipe::new(Style::Photo.id(), 3, um(160_000))
        });
        h.state_mut().shuffle();
        let said = h.state().notices.last().to_owned();
        assert!(said.contains("A photo is cut as it is"), "{said}");
    }

    #[test]
    fn words_of_your_own_are_taken_once_theyre_right() {
        let mut h = open(Style::Julia);
        let was = project(&h);
        let own = "Set of your own";
        let write = |h: &mut Window, words: &str| {
            h.get_by_label(own).click();
            h.run_steps(2);
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.event(egui::Event::Text(words.to_owned()));
            h.key_press(Key::Enter);
            h.run_steps(3);
        };
        // Wrong: it says so, stays to be mended, and changes nothing.
        write(&mut h, "0.3; 9");
        let set = &Style::Julia.choices()[0];
        let why = set.problem("0.3; 9").unwrap();
        assert!(h.query_by_label(&why).is_some(), "{why}");
        let shown = |h: &Window| h.get_by_label(own).value().unwrap_or_default();
        assert_eq!(shown(&h), "0.3; 9");
        assert!(chosen(&h, "set").is_none());
        write(&mut h, "-0.12, 0.74");
        until(&mut h, "taken", |a| a.doc.project.piece != was.piece);
        assert_eq!(chosen(&h, "set"), Some(text("-0.12, 0.74")));
        assert_eq!(shown(&h), "-0.12, 0.74");
        // Left with Esc, what was typed goes.
        h.get_by_label(own).click();
        h.run_steps(2);
        h.event(egui::Event::Text("7".to_owned()));
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert_eq!(shown(&h), "-0.12, 0.74");
        // Emptied, it's the style's own again.
        h.get_by_label(own).click();
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.key_press(Key::Backspace);
        h.key_press(Key::Enter);
        until(&mut h, "its own", |a| a.doc.project.piece == was.piece);
        assert_eq!(shown(&h), "");
    }

    #[test]
    fn every_choices_name_fits_its_column() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        crate::theme::one_frame(&ctx);
        let font = TextStyle::Body.resolve(&ctx.global_style());
        let wide = |t: &str| {
            let ink = egui::Color32::WHITE;
            ctx.fonts_mut(|f| f.layout_no_wrap(t.to_owned(), font.clone(), ink).size().x)
        };
        let mut long = std::collections::BTreeSet::new();
        for c in Style::ALL.iter().flat_map(|s| s.choices()) {
            if wide(c.words.name) > crate::controls::LABEL {
                long.insert(c.words.name);
            }
            // A name cut short in the list's box still tells it from the
            // others.
            let (Of::Name(list) | Of::Words(list, _)) = c.of else {
                continue;
            };
            let cut = |n: &'static str| {
                let ends = n.char_indices().map(|(k, _)| k).chain([n.len()]);
                let fits = ends.filter(|&k| k == n.len() || wide(&n[..k]) < 120.0);
                fits.filter(|&k| wide(&n[..k]) < 132.0)
                    .max()
                    .map(|k| &n[..k])
            };
            let mut seen = std::collections::BTreeSet::new();
            long.extend(list.iter().map(|n| n.1).filter(|n| !seen.insert(cut(n))));
        }
        assert!(long.is_empty(), "{long:?}");
    }

    /// The numbers a choice is given here are the ones the recipe has.
    #[test]
    fn a_choice_shows_what_the_recipe_has() {
        let mut r = Recipe::new(Style::Lace.id(), 3, um(160_000));
        r.choices
            .insert("cell".to_owned(), ParamValue::Len(um(12_500)));
        r.kept.insert("twist".to_owned());
        let h = piece_window(r);
        let cells = h.get_by_role_and_label(Role::SpinButton, "Cells");
        assert_eq!(cells.value().unwrap_or_default(), "12.5 mm");
        assert!(h.query_by_label("Unlock Lean").is_some());
    }
}
