//! Notices (UI_DESIGN §5): what just happened, said over the bottom of the
//! canvas for a few seconds, with a button where there's something to do
//! about it. What went wrong stays until it's closed.

use super::canvas::TOOLBAR;
use super::{App, Screen};
use crate::controls::{BESIDE, IconButton, Tone};
use crate::icon::Icon;
use crate::io;
use crate::theme::colors;
use eframe::egui;
use egui::{Align2, Area, Frame, Id, Label, Margin, Order, Rect, Sense, Ui, Vec2, pos2};
use ll_engine::coordinator::Msg;
use std::path::PathBuf;
use std::time::Duration;

/// The most there are at a time: the oldest goes first.
const MOST: usize = 3;

/// What a notice's button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Do {
    /// Takes back the change it's about.
    Undo,
    /// Shows a file in its folder.
    Show(PathBuf),
    /// Shows the work the last session left unsaved.
    Recover,
}

struct Notice {
    id: u64,
    tone: Tone,
    words: String,
    does: Option<Do>,
    /// When it goes, on the window's clock; set the first time it's drawn.
    until: Option<f64>,
}

impl Notice {
    /// How long it stays, in seconds: long enough to read, and to reach its
    /// button. `None`: until it's closed.
    fn stays(&self) -> Option<f64> {
        if self.tone == Tone::Error {
            return None;
        }
        let read = 4.0 + f64::from(u32::try_from(self.words.len()).unwrap_or(0)) / 40.0;
        Some(if self.does.is_some() {
            read.max(8.0)
        } else {
            read
        })
    }

    /// Draws it, `wide` at the most: whether its button was pressed, and
    /// whether it was closed.
    fn show(&self, ui: &mut Ui, wide: f32) -> (bool, bool) {
        let c = colors(ui);
        let (mut pressed, mut closed) = (false, false);
        Frame::new()
            .fill(c.raised)
            .stroke(ui.visuals().window_stroke)
            .corner_radius(8)
            .shadow(ui.visuals().popup_shadow)
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (at, _) = ui.allocate_exact_size(Vec2::splat(BESIDE + 2.0), Sense::hover());
                    self.tone.icon().paint(ui.painter(), at, self.tone.color(c));
                    let buttons = if self.does.is_some() { 130.0 } else { 60.0 };
                    ui.scope(|ui| {
                        ui.set_max_width(wide - buttons);
                        ui.add(Label::new(&self.words).wrap());
                    });
                    match &self.does {
                        Some(Do::Undo) => pressed = ui.button("Undo").clicked(),
                        Some(Do::Show(_)) => {
                            let r = ui.button("Show").on_hover_text("Open its folder");
                            pressed = r.clicked();
                        }
                        Some(Do::Recover) => {
                            let r = ui
                                .button("Show")
                                .on_hover_text("Bring it back, or discard it");
                            pressed = r.clicked();
                        }
                        None => {}
                    }
                    closed = ui.add(IconButton::new(Icon::X, "Close").small()).clicked();
                });
            });
        (pressed, closed)
    }
}

/// What's being said.
pub(super) struct Notices {
    list: Vec<Notice>,
    next: u64,
    /// The canvas, which they lie over.
    over: Rect,
}

impl Default for Notices {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            next: 0,
            over: Rect::NOTHING,
        }
    }
}

impl Notices {
    /// Adds one; the same words again only start its time anew.
    pub(super) fn add(&mut self, tone: Tone, words: String, does: Option<Do>) {
        self.list.retain(|n| n.words != words);
        if self.list.len() == MOST {
            self.list.remove(0);
        }
        self.next += 1;
        self.list.push(Notice {
            id: self.next,
            tone,
            words,
            does,
            until: None,
        });
    }

    /// The piece changed again: Undo would take back something else now.
    pub(super) fn changed(&mut self) {
        self.list.retain(|n| n.does != Some(Do::Undo));
    }

    /// Where the canvas is this frame.
    pub(super) fn lie_over(&mut self, canvas: Rect) {
        self.over = canvas;
    }

    /// The last thing said, while it's there to read.
    #[cfg(test)]
    pub(super) fn last(&self) -> &str {
        self.list.last().map_or("", |n| &n.words)
    }

    #[cfg(test)]
    pub(super) fn clear(&mut self) {
        self.list.clear();
    }
}

impl App {
    /// Says what was done.
    pub(super) fn say(&mut self, words: impl Into<String>) {
        self.notices.add(Tone::Ok, words.into(), None);
    }

    /// Says what was done, with a button to do something about it.
    pub(super) fn offer(&mut self, words: impl Into<String>, does: Do) {
        self.notices.add(Tone::Ok, words.into(), Some(does));
    }

    /// Says something to know.
    pub(super) fn tell(&mut self, words: impl Into<String>) {
        self.notices.add(Tone::Info, words.into(), None);
    }

    /// Says what went wrong: it stays until it's closed.
    pub(super) fn fail(&mut self, words: impl Into<String>) {
        self.notices.add(Tone::Error, words.into(), None);
    }

    /// Takes the last change back.
    pub(super) fn undo(&mut self) {
        self.notices.changed();
        self.engine.send(Msg::Undo);
    }

    /// Makes the change that was taken back last again.
    pub(super) fn redo(&mut self) {
        self.notices.changed();
        self.engine.send(Msg::Redo);
    }

    /// Draws the notices, the newest at the bottom, over everything else.
    pub(super) fn show_notices(&mut self) {
        const GAP: f32 = 6.0;
        let ctx = self.ctx.clone();
        let now = ctx.input(|i| i.time);
        self.notices
            .list
            .retain(|n| n.until.is_none_or(|t| t > now));
        let (over, clear) = match self.screen {
            Screen::Editor if self.notices.over.is_positive() => (self.notices.over, TOOLBAR),
            _ => (ctx.content_rect(), 16.0),
        };
        let wide = (over.width() - 32.0).clamp(240.0, 520.0);
        let mut bottom = over.bottom() - clear;
        let (mut done, mut to_do) = (Vec::new(), None);
        for n in self.notices.list.iter_mut().rev() {
            let r = Area::new(Id::unique(("notice", n.id)))
                .order(Order::Tooltip)
                .pivot(Align2::CENTER_BOTTOM)
                .fixed_pos(pos2(over.center().x, bottom))
                .show(&ctx, |ui| n.show(ui, wide));
            ctx.accesskit_node_builder(r.response.id, |node| {
                node.set_live(egui::accesskit::Live::Polite);
            });
            bottom = r.response.rect.top() - GAP;
            let (pressed, closed) = r.inner;
            if pressed {
                to_do.clone_from(&n.does);
            }
            if pressed || closed {
                done.push(n.id);
            }
            if let Some(stays) = n.stays() {
                let until = n.until.get_or_insert(now + stays);
                // Not from under the mouse.
                if r.response.contains_pointer() {
                    *until = until.max(now + 2.0);
                }
                ctx.request_repaint_after(Duration::from_secs_f64((*until - now).max(0.05)));
            }
        }
        self.notices.list.retain(|n| !done.contains(&n.id));
        match to_do {
            Some(Do::Undo) => self.undo(),
            Some(Do::Show(path)) => {
                if let Err(e) = io::reveal(&path) {
                    self.fail(e);
                }
            }
            Some(Do::Recover) => self.offers_wait = false,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(n: &Notices) -> Vec<&str> {
        n.list.iter().map(|n| n.words.as_str()).collect()
    }

    #[test]
    fn the_same_thing_isnt_said_twice_and_only_three_at_a_time() {
        let mut n = Notices::default();
        for words in ["a", "b", "a"] {
            n.add(Tone::Info, words.to_owned(), None);
        }
        assert_eq!(said(&n), ["b", "a"]);
        for words in ["c", "d"] {
            n.add(Tone::Error, words.to_owned(), None);
        }
        assert_eq!(said(&n), ["a", "c", "d"]);
    }

    #[test]
    fn undo_goes_with_the_next_change() {
        let mut n = Notices::default();
        n.add(Tone::Ok, "Deleted layer 3".to_owned(), Some(Do::Undo));
        n.add(Tone::Ok, "Saved".to_owned(), None);
        n.changed();
        assert_eq!(said(&n), ["Saved"]);
    }

    #[test]
    fn errors_stay_and_the_rest_can_be_read() {
        let mut n = Notices::default();
        n.add(Tone::Error, "e".to_owned(), None);
        n.add(Tone::Ok, "Saved".to_owned(), None);
        n.add(Tone::Ok, "Deleted".to_owned(), Some(Do::Undo));
        let stays: Vec<_> = n.list.iter().map(Notice::stays).collect();
        assert_eq!(stays[0], None);
        assert!(stays[1].is_some_and(|s| (4.0..5.0).contains(&s)));
        assert!(stays[2].is_some_and(|s| s >= 8.0));
    }
}
