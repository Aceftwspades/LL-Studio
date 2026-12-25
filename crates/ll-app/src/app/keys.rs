//! The keys (UI_DESIGN §5). Those held with Ctrl or Cmd work anywhere in
//! the window. Those pressed on their own are for the open piece, while
//! nothing's being typed and nothing lies over it. F1 or ? shows them all;
//! the commands, the menus and the tooltips name them as this system writes
//! them.

use super::document::Leave;
use super::window::Window;
use super::{App, Screen, View, Workspace};
use crate::controls::keys_of;
use crate::theme::{self, colors, over};
use eframe::egui;
use egui::{
    Align, Context, Event, Frame, Key, KeyboardShortcut, Layout, Margin, Modifiers, Stroke, Ui,
};

const fn cmd(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND, key)
}

const fn shift_cmd(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), key)
}

const fn alt_cmd(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), key)
}

const fn alone(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

pub(super) const PALETTE: KeyboardShortcut = cmd(Key::K);
pub(super) const NEW: KeyboardShortcut = cmd(Key::N);
pub(super) const OPEN: KeyboardShortcut = cmd(Key::O);
pub(super) const SAVE: KeyboardShortcut = cmd(Key::S);
pub(super) const SAVE_AS: KeyboardShortcut = shift_cmd(Key::S);
pub(super) const CLOSE: KeyboardShortcut = cmd(Key::W);
pub(super) const EXPORT: KeyboardShortcut = cmd(Key::E);
pub(super) const PREFS: KeyboardShortcut = cmd(Key::Comma);
pub(super) const UNDO: KeyboardShortcut = cmd(Key::Z);
pub(super) const REDO: KeyboardShortcut = shift_cmd(Key::Z);
/// Redo as Windows has it.
const REDO_Y: KeyboardShortcut = cmd(Key::Y);
/// The canvas closer, further and back to the whole piece. + is on = where
/// that needs Shift.
pub(super) const ZOOM_IN: [KeyboardShortcut; 2] = [cmd(Key::Equals), cmd(Key::Plus)];
pub(super) const ZOOM_OUT: KeyboardShortcut = cmd(Key::Minus);
pub(super) const FIT: KeyboardShortcut = cmd(Key::Num0);
/// The whole interface larger, smaller and at its own size.
pub(super) const LARGER: [KeyboardShortcut; 2] = [alt_cmd(Key::Equals), alt_cmd(Key::Plus)];
pub(super) const SMALLER: KeyboardShortcut = alt_cmd(Key::Minus);
pub(super) const FULL_SIZE: KeyboardShortcut = alt_cmd(Key::Num0);
/// All of them; so does ?, wherever it is on the keyboard.
pub(super) const KEYS: KeyboardShortcut = alone(Key::F1);

pub(super) const SHUFFLE: KeyboardShortcut = alone(Key::R);
pub(super) const VARIATIONS: KeyboardShortcut = alone(Key::V);
pub(super) const EXPLODED: KeyboardShortcut = alone(Key::E);
pub(super) const SOLID: KeyboardShortcut = alone(Key::D);
/// The piece alone, without the panels.
pub(super) const ALONE: KeyboardShortcut = alone(Key::F);
/// Every layer; the first nine have their numbers, from the back.
pub(super) const EVERY_LAYER: KeyboardShortcut = alone(Key::Num0);
const LAYERS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

/// The key for layer `i` alone, from the back, if it has one.
pub(super) fn layer_key(i: usize) -> Option<KeyboardShortcut> {
    LAYERS.get(i).map(|k| alone(*k))
}

/// `about` with its keys behind it.
pub(super) fn with(ctx: &Context, about: &str, keys: &KeyboardShortcut) -> String {
    format!("{about} ({})", keys_of(ctx, keys))
}

/// The Save button's tooltip.
pub(super) fn save_words(ctx: &Context) -> String {
    with(ctx, "Save the project", &SAVE)
}

/// The zoom's tooltips: closer, further and fit.
pub(super) fn zoom_words(ctx: &Context) -> (String, String, String) {
    (
        with(ctx, "Zoom in", &ZOOM_IN[0]),
        with(ctx, "Zoom out", &ZOOM_OUT),
        format!(
            "Fit the whole piece ({}, or double-click)",
            keys_of(ctx, &FIT)
        ),
    )
}

/// Undo's and redo's keys as this system writes them, for the tooltips.
pub(super) fn undo_words(ctx: &Context) -> (String, String) {
    (with(ctx, "Undo", &UNDO), with(ctx, "Redo", &REDO))
}

/// How something's done: with keys, or something else.
enum By {
    Keys(KeyboardShortcut),
    Words(&'static str),
}

use By::{Keys, Words};

/// A part of the sheet: its name, and what there is to do and how.
type Part = (&'static str, &'static [(&'static str, By)]);

/// The sheet, in two columns.
const SHEET: [[Part; 2]; 2] = [
    [
        (
            "Look",
            &[
                ("Exploded, and back", Keys(EXPLODED)),
                ("3D, and back", Keys(SOLID)),
                ("Without the panels, and back", Keys(ALONE)),
                ("One layer alone, from the back", Words("1 – 9")),
                ("Every layer", Keys(EVERY_LAYER)),
                ("Closer, further", Words("Wheel or pinch")),
                ("Closer", Keys(ZOOM_IN[0])),
                ("Further", Keys(ZOOM_OUT)),
                ("The whole piece", Keys(FIT)),
                ("Move it, or turn it in 3D", Words("Drag")),
            ],
        ),
        (
            "Draw",
            &[
                ("Shuffle", Keys(SHUFFLE)),
                ("Variations, and back", Keys(VARIATIONS)),
                ("Choose one of them", Words("Arrows, Enter")),
                ("Undo", Keys(UNDO)),
                ("Redo", Keys(REDO)),
            ],
        ),
    ],
    [
        (
            "Projects",
            &[
                ("New piece", Keys(NEW)),
                ("Open", Keys(OPEN)),
                ("Save", Keys(SAVE)),
                ("Save as", Keys(SAVE_AS)),
                ("Export", Keys(EXPORT)),
                ("Close, back to Home", Keys(CLOSE)),
            ],
        ),
        (
            "LL Studio",
            &[
                ("Find a command", Keys(PALETTE)),
                ("Preferences", Keys(PREFS)),
                ("Everything larger", Keys(LARGER[0])),
                ("Everything smaller", Keys(SMALLER)),
                ("Its own size again", Keys(FULL_SIZE)),
                ("Put away what's on top", Words("Esc")),
                ("These keys", Words("F1 or ?")),
            ],
        ),
    ],
];

impl App {
    /// The keys that work anywhere in the window, unless it's asking
    /// something.
    pub(super) fn shortcuts(&mut self) {
        if self.work.asking.is_some() || self.dialog.is_some() {
            return;
        }
        let ctx = self.ctx.clone();
        self.press_ends_typing();
        let hit = |k: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&k));
        if hit(PALETTE) {
            if self.palette_open {
                self.palette_open = false;
            } else {
                self.open_palette();
            }
        }
        if self.palette_open || self.first_run_step != 0 {
            return;
        }
        if hit(KEYS) || self.asks() {
            if self.windows.top() == Some(Window::Keys) {
                self.close_window();
            } else {
                self.open_window(Window::Keys);
            }
        }
        if self.hit_once_typed(NEW) {
            self.open_window(Window::NewPiece);
        }
        if self.hit_once_typed(OPEN) {
            self.open();
        }
        if hit(PREFS) {
            self.open_window(Window::Preferences);
        }
        // The longer of two that start the same goes first, here and below.
        if hit(LARGER[0]) || hit(LARGER[1]) {
            self.resize_interface(1);
        }
        if hit(SMALLER) {
            self.resize_interface(-1);
        }
        if hit(FULL_SIZE) {
            self.resize_interface(0);
        }
        if self.screen == Screen::Home {
            return;
        }
        if hit(ZOOM_IN[0]) || hit(ZOOM_IN[1]) {
            self.zoom_by(1.25);
        }
        if hit(ZOOM_OUT) {
            self.zoom_by(0.8);
        }
        if hit(FIT) {
            self.zoom_fit();
        }
        // A window over the screen goes first.
        if self.hit_once_typed(CLOSE) {
            if self.windows.top().is_some() {
                self.close_window();
            } else {
                self.leave_for(Leave::Home);
            }
        }
        if self.screen != Screen::Editor {
            return;
        }
        if self.hit_once_typed(SAVE_AS) {
            self.save_as();
        }
        if self.hit_once_typed(SAVE) {
            self.save();
        }
        if self.hit_once_typed(EXPORT) {
            self.show_workspace(Workspace::Export);
        }
        // While you're typing, undo is the text's.
        if !ctx.text_edit_focused() {
            if hit(REDO) || hit(REDO_Y) {
                self.redo();
            }
            if hit(UNDO) {
                self.undo();
            }
        }
    }

    /// What's typed in a box goes in as the mouse goes down beside it, so
    /// it's there for the button that's clicked.
    fn press_ends_typing(&self) {
        let ctx = &self.ctx;
        let press = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()));
        let Some(at) = press.flatten().filter(|_| ctx.text_edit_focused()) else {
            return;
        };
        let typed = ctx
            .memory(egui::Memory::focused)
            .and_then(|id| ctx.read_response(id));
        if typed.is_some_and(|r| !r.rect.contains(at)) {
            ctx.memory_mut(egui::Memory::stop_text_input);
        }
    }

    /// Whether `k` was pressed. Pressed while something's typed, it counts
    /// in the next frame, when that has gone in: Save saves it too.
    fn hit_once_typed(&mut self, k: KeyboardShortcut) -> bool {
        if self.after_typing == Some(k) {
            self.after_typing = None;
            return true;
        }
        if !self.ctx.input_mut(|i| i.consume_shortcut(&k)) {
            return false;
        }
        if !self.ctx.text_edit_focused() {
            return true;
        }
        self.ctx.memory_mut(egui::Memory::stop_text_input);
        self.after_typing = Some(k);
        self.ctx.request_repaint();
        false
    }

    /// The keys pressed on their own: what the canvas shows, and other
    /// draws.
    pub(super) fn piece_keys(&mut self) {
        // A panel opened over the canvas goes first.
        let strip = self.unfolded.is_some_and(|s| self.folded(s));
        let page = self.view == View::Variations;
        if !strip && (page || self.alone) && self.esc() {
            if page {
                self.close_variations();
            } else {
                self.alone = false;
            }
            // The panels are laid out already: they follow with the next
            // frame.
            self.ctx.request_repaint();
        }
        if self.hit(SHUFFLE) {
            self.shuffle();
        }
        if self.hit(VARIATIONS) {
            self.toggle_variations();
        }
        if self.hit(ALONE) {
            self.toggle_panels();
        }
        if self.hit(EXPLODED) {
            let to = match self.view {
                View::Exploded => View::Stack,
                _ => View::Exploded,
            };
            self.show_view(to);
        }
        if self.hit(SOLID) {
            self.toggle_3d();
        }
        // Where there are layers to see.
        if !matches!(self.view, View::Stack | View::Exploded | View::Render3D) {
            return;
        }
        if self.hit(EVERY_LAYER) {
            self.show_every_layer();
        }
        for (i, key) in LAYERS.into_iter().enumerate() {
            if self.hit(alone(key)) {
                self.only_layer(i);
            }
        }
    }

    /// Into 3D, and back to the 2D view it came from.
    fn toggle_3d(&mut self) {
        if self.view == View::Render3D {
            self.view = self.view_2d;
            return;
        }
        if self.view != View::Variations {
            self.view_2d = self.view;
        }
        self.view = View::Render3D;
    }

    /// Whether nothing's being typed and nothing else has the keyboard.
    fn listens(&self) -> bool {
        self.keys_free() && self.dialog.is_none() && !self.ctx.text_edit_focused()
    }

    /// Whether `k`, a key on its own, was pressed just now (not held down),
    /// with nothing over the piece to take it.
    fn hit(&self, k: KeyboardShortcut) -> bool {
        let pressed = |e: &Event| match e {
            Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => *key == k.logical_key && modifiers.is_none(),
            _ => false,
        };
        self.ctx.input(|i| i.events.iter().any(pressed))
            && self.windows.top().is_none()
            && self.listens()
    }

    /// Whether ? was typed, though not into anything.
    fn asks(&self) -> bool {
        let typed = |e: &Event| matches!(e, Event::Text(t) if t == "?");
        self.ctx.input(|i| i.events.iter().any(typed)) && self.listens()
    }

    /// The sheet with all the keys.
    pub(super) fn keys_body(&self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 28.0;
        ui.columns_const(|columns: &mut [Ui; 2]| {
            for (ui, parts) in columns.iter_mut().zip(&SHEET) {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                for (k, (name, rows)) in parts.iter().enumerate() {
                    if k > 0 {
                        ui.add_space(12.0);
                    }
                    ui.label(theme::strong(*name));
                    ui.add_space(2.0);
                    for (what, by) in *rows {
                        let keys = match by {
                            Keys(k) => keys_of(ui.ctx(), k),
                            Words(w) => (*w).to_owned(),
                        };
                        row(ui, what, &keys);
                    }
                }
            }
        });
    }
}

/// What to do, and with what: its keys, as on their caps.
fn row(ui: &mut Ui, what: &str, keys: &str) {
    ui.horizontal(|ui| {
        ui.label(what);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let c = colors(ui);
            Frame::new()
                .fill(c.field)
                .stroke(Stroke::new(1.0, over(c.field, c.border, 0.5)))
                .corner_radius(5)
                .inner_margin(Margin::symmetric(7, 2))
                .show(ui, |ui| ui.label(theme::small(keys, ui).color(c.text)));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::super::Style;
    use super::super::document::Opening;
    use super::super::palette::COMMANDS;
    use super::super::testing::{Window as Screenful, click, new_piece, small, until, window};
    use super::*;
    use egui_kittest::kittest::Queryable;
    use ll_model::ids::LayerId;

    fn piece() -> Screenful {
        let mut h = window();
        new_piece(&mut h, "Mine");
        h
    }

    fn press(h: &mut Screenful, key: Key) {
        h.key_press(key);
        h.run_steps(3);
    }

    fn type_text(h: &mut Screenful, text: &str) {
        h.event(Event::Text(text.to_owned()));
        h.run_steps(3);
    }

    #[test]
    fn the_sheet_has_every_key() {
        let on_it: Vec<KeyboardShortcut> = SHEET
            .iter()
            .flatten()
            .flat_map(|part| part.1)
            .filter_map(|(_, by)| match by {
                Keys(k) => Some(*k),
                Words(_) => None,
            })
            .collect();
        for (cmd, name, _) in COMMANDS {
            // F1 is there in words, with the ? that does the same.
            if let Some(k) = cmd.keys().filter(|k| *k != KEYS) {
                assert!(on_it.contains(&k), "{name}");
            }
        }
        for (i, k) in on_it.iter().enumerate() {
            assert!(!on_it[..i].contains(k), "{k:?} does one thing");
        }
        assert_eq!(layer_key(0).map(|k| k.logical_key), Some(Key::Num1));
        assert_eq!(layer_key(9), None);
    }

    #[test]
    fn f1_or_a_question_mark_shows_them_anywhere() {
        let mut h = window();
        for piece in [false, true] {
            if piece {
                new_piece(&mut h, "Mine");
            }
            press(&mut h, Key::F1);
            assert_eq!(h.state().windows.top(), Some(Window::Keys));
            assert!(h.query_by_label("Without the panels, and back").is_some());
            press(&mut h, Key::F1);
            assert_eq!(h.state().windows.top(), None);
            type_text(&mut h, "?");
            assert_eq!(h.state().windows.top(), Some(Window::Keys));
            press(&mut h, Key::Escape);
            assert_eq!(h.state().windows.top(), None);
        }
        // Not where it's a letter like any other.
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_steps(3);
        type_text(&mut h, "?");
        assert_eq!(h.state().windows.top(), None);
        press(&mut h, Key::Escape);
        // A command shows them too.
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_steps(3);
        type_text(&mut h, "keyboard");
        press(&mut h, Key::Enter);
        assert_eq!(h.state().windows.top(), Some(Window::Keys));
    }

    #[test]
    fn a_key_shows_the_piece_another_way() {
        let mut h = piece();
        press(&mut h, Key::E);
        assert_eq!(h.state().view, View::Exploded);
        press(&mut h, Key::D);
        assert_eq!(h.state().view, View::Render3D);
        press(&mut h, Key::D);
        assert_eq!(h.state().view, View::Exploded, "back to where it was");
        press(&mut h, Key::E);
        assert_eq!(h.state().view, View::Stack);
        // From the sheets it leaves the Export panel, which is about them.
        click(&mut h, "Export");
        assert_eq!(h.state().view, View::Sheets);
        press(&mut h, Key::E);
        assert_eq!(h.state().view, View::Exploded);
        assert_eq!(h.state().workspace, Workspace::Design);
    }

    #[test]
    fn the_numbers_show_one_layer_alone() {
        let mut h = piece();
        let ids: Vec<LayerId> = h
            .state()
            .newest()
            .piece
            .layers
            .iter()
            .map(|l| l.id)
            .collect();
        let shown = |h: &Screenful| -> Vec<bool> {
            ids.iter().map(|id| h.state().layer_shown(*id)).collect()
        };
        press(&mut h, Key::Num1);
        assert_eq!(shown(&h), [true, false, false], "the back is 1");
        assert_eq!(h.state().selected, 0);
        press(&mut h, Key::Num3);
        assert_eq!(shown(&h), [false, false, true]);
        assert_eq!(h.state().selected, 2, "its settings with it");
        // Again, or 0: all of them.
        press(&mut h, Key::Num3);
        assert_eq!(shown(&h), [true; 3]);
        click(&mut h, "Hide layer 2");
        press(&mut h, Key::Num1);
        press(&mut h, Key::Num0);
        assert_eq!(shown(&h), [true; 3]);
        // There's no fourth, and on the sheets there are no layers to show.
        press(&mut h, Key::Num4);
        assert_eq!(shown(&h), [true; 3]);
        click(&mut h, "Export");
        press(&mut h, Key::Num1);
        assert_eq!(shown(&h), [true; 3]);
    }

    #[test]
    fn r_shuffles() {
        let mut h = piece();
        let was = h.state().newest().piece.layers.clone();
        press(&mut h, Key::R);
        assert_ne!(h.state().newest().piece.layers, was);
        let said = h.state().notices.last().to_owned();
        assert!(said.starts_with("Shuffled: "), "{said}");
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        assert_eq!(h.state().newest().piece.layers, was);
        until(&mut h, "taken in", |a| !a.behind);
    }

    #[test]
    fn f_puts_the_panels_away() {
        let mut h = piece();
        let there = |h: &Screenful| {
            let all = ["Style", "Duplicate"].map(|n| h.query_by_label(n).is_some());
            assert_eq!(all[0], all[1]);
            all[0]
        };
        assert!(there(&h));
        press(&mut h, Key::F);
        assert!(!there(&h));
        assert!(h.query_by_label("Exploded").is_some(), "the views stay");
        press(&mut h, Key::F);
        assert!(there(&h));
        // Esc brings them back too, after the page that's over the canvas.
        press(&mut h, Key::F);
        press(&mut h, Key::V);
        press(&mut h, Key::Escape);
        assert_eq!(h.state().view, View::Stack);
        assert!(!there(&h));
        press(&mut h, Key::Escape);
        assert!(there(&h));
        // And its button, and whatever's in them.
        click(&mut h, "Hide the panels");
        assert!(!there(&h));
        click(&mut h, "Show the panels");
        assert!(there(&h));
        for (name, setting) in [("Design", "Style"), ("Make", "Marks and tabs")] {
            click(&mut h, "Hide the panels");
            assert!(h.query_by_label(setting).is_none());
            click(&mut h, name);
            assert!(h.query_by_label(setting).is_some(), "{name}");
        }
        press(&mut h, Key::F);
        assert!(h.query_by_label("Duplicate").is_none());
        h.state_mut().show_checks();
        h.run_steps(3);
        assert!(h.query_by_label("Duplicate").is_some());
        // Another piece starts with them.
        press(&mut h, Key::F);
        let doc = super::super::new_document(4, 200, Style::Maze, false, ll_gen::recipe::Wood::PLY);
        h.state_mut().open_piece(Opening::made(doc));
        h.run_steps(3);
        click(&mut h, "Don't save");
        assert!(there(&h));
    }

    /// Typing, a list, the commands, a window or a question: whatever has
    /// the keyboard has all of it.
    #[test]
    fn they_wait_while_something_else_has_the_keyboard() {
        let mut h = piece();
        let same = |h: &Screenful, what: &str| {
            let a = h.state();
            assert_eq!(
                (a.view, a.alone, a.solo),
                (View::Stack, false, None),
                "{what}"
            );
            assert_eq!(a.now.depth().0, 0, "{what}");
        };
        let all = |h: &mut Screenful| {
            for key in [Key::R, Key::E, Key::D, Key::F, Key::V, Key::Num1] {
                press(h, key);
            }
        };
        h.get_by_role_and_label(egui::Role::SpinButton, "Size")
            .click();
        h.run_steps(2);
        all(&mut h);
        same(&h, "typing");
        press(&mut h, Key::Escape);
        h.get_by_label("Back texture").click();
        h.run_steps(3);
        all(&mut h);
        same(&h, "a list");
        press(&mut h, Key::Escape);
        h.key_press_modifiers(Modifiers::COMMAND, Key::K);
        h.run_steps(3);
        all(&mut h);
        same(&h, "the commands");
        press(&mut h, Key::Escape);
        press(&mut h, Key::F1);
        all(&mut h);
        same(&h, "a window");
        press(&mut h, Key::Escape);
        h.state_mut().open_piece(Opening::made(small()));
        h.run_steps(3);
        assert!(h.query_by_label("Don't save").is_some());
        all(&mut h);
        same(&h, "a question");
        click(&mut h, "Cancel");
        // Held down, a key counts once; with Ctrl it's another.
        h.key_press_modifiers(Modifiers::SHIFT, Key::E);
        h.run_steps(3);
        same(&h, "Shift E");
        press(&mut h, Key::E);
        assert_eq!(h.state().view, View::Exploded);
    }
}
