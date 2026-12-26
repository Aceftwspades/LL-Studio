//! The app's windows (UI_DESIGN §5): one at a time, in the middle until
//! it's dragged by its name, put away with its cross or Esc. A window
//! opened from another gives way to it again when it's closed.

use super::App;
use crate::controls::{IconButton, Primary, Tip, dragged};
use crate::icon::Icon;
use crate::theme::{self, colors};
use eframe::egui;
use egui::{
    Align2, Area, Context, Frame, Id, Key, Label, Margin, Order, Pos2, Rect, Role, ScrollArea,
    Sense, Stroke, Ui, UiBuilder, UiKind, Vec2, pos2, vec2,
};

/// Kept free round a window.
const EDGE: f32 = 12.0;
/// How tall a window's name is, and its row of buttons.
const HEAD: f32 = 46.0;
const FOOT: f32 = 52.0;

/// A window over the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Window {
    /// What a new piece starts from.
    NewPiece,
    /// What a new piece's photo is of.
    Subject,
    /// A piece from a street map.
    StreetMap,
    /// A piece from a drawing.
    Import,
    Preferences,
    /// What a test cut measured.
    Results,
    /// The keys, all of them.
    Keys,
}

impl Window {
    /// How wide it is, if there's room.
    fn width(self) -> f32 {
        match self {
            Self::Preferences => 500.0,
            Self::Results => 560.0,
            Self::StreetMap | Self::Import => 900.0,
            Self::Keys => 640.0,
            Self::Subject => 660.0,
            Self::NewPiece => 1_080.0,
        }
    }

    /// How tall its body is, for one that lays it out and scrolls it
    /// itself; the others are as tall as what's in them.
    fn height(self) -> Option<f32> {
        match self {
            Self::NewPiece => Some(700.0),
            Self::StreetMap | Self::Import => Some(520.0),
            _ => None,
        }
    }

    /// Whether it has a row of buttons.
    fn has_foot(self) -> bool {
        !matches!(self, Self::Preferences | Self::Keys)
    }
}

/// The windows that are open, and where the top one is.
#[derive(Default)]
pub(super) struct Windows {
    /// Only the last one shows.
    open: Vec<Window>,
    /// The middle of its top edge, once it has been laid out.
    at: Option<Pos2>,
    /// The frames it has been shown for.
    age: u8,
    /// What had the keyboard's focus before it opened.
    opener: Option<Id>,
}

impl Windows {
    /// The one that shows.
    pub(super) fn top(&self) -> Option<Window> {
        self.open.last().copied()
    }

    /// Whether `w` is open, if only behind another.
    pub(super) fn holds(&self, w: Window) -> bool {
        self.open.contains(&w)
    }

    /// Puts them all away.
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// The next one starts in the middle.
    fn afresh(&mut self) {
        (self.at, self.age) = (None, 0);
    }
}

impl App {
    /// Opens a window over what's there.
    pub(super) fn open_window(&mut self, w: Window) {
        let s = &mut self.windows;
        if s.top() == Some(w) {
            return;
        }
        if s.open.is_empty() {
            s.opener = self.ctx.memory(egui::Memory::focused);
        }
        s.open.retain(|x| *x != w);
        s.open.push(w);
        s.afresh();
    }

    /// Puts the top window away: the one it was opened from shows again.
    pub(super) fn close_window(&mut self) {
        let s = &mut self.windows;
        match s.open.pop() {
            Some(Window::Subject) => self.picker = None,
            Some(Window::Results) => self.results = None,
            _ => {}
        }
        s.afresh();
        if s.open.is_empty()
            && let Some(id) = s.opener.take()
        {
            self.ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    /// Takes Esc if it was pressed with nothing nearer to take it: a list
    /// that's open, a question, or a box that's being typed in.
    pub(super) fn esc(&self) -> bool {
        let ctx = &self.ctx;
        !self.typing
            && !egui::Popup::is_any_open(ctx)
            && ctx.memory(egui::Memory::top_modal_layer).is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
    }

    /// Nothing over the windows has the keyboard: no question, list or the
    /// commands.
    pub(super) fn keys_free(&self) -> bool {
        let ctx = &self.ctx;
        self.work.asking.is_none()
            && !self.palette_open
            && !egui::Popup::is_any_open(ctx)
            && ctx.memory(|m| m.top_modal_layer().is_none())
    }

    pub(super) fn show_window(&mut self) {
        let Some(w) = self.windows.top() else {
            return;
        };
        let ctx = self.ctx.clone();
        let mut close = self.esc();
        if close && w == Window::NewPiece {
            // The styles that a search hid come back first.
            close = !self.gallery.show_all();
        }
        let mut drag = Vec2::ZERO;
        let name = self.window_name(w);
        let screen = ctx.content_rect().shrink(EDGE);
        let wide = w.width().min(screen.width());
        let foot = if w.has_foot() { FOOT } else { 0.0 };
        let tall = (screen.height() - HEAD - foot).max(120.0);
        let id = Id::unique(("window", w));
        let (pivot, at) = match self.windows.at {
            Some(at) => (Align2::CENTER_TOP, at),
            None => (Align2::CENTER_CENTER, screen.center()),
        };
        let r = Area::new(id)
            .kind(UiKind::Window)
            .order(Order::Middle)
            .pivot(pivot)
            .fixed_pos(at)
            .constrain_to(screen)
            .show(&ctx, |ui| {
                Frame::window(ui.style()).inner_margin(0).show(ui, |ui| {
                    ui.set_width(wide);
                    // Not last frame's height, which the list would be held to.
                    ui.set_max_height(screen.height());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let head = header(ui, &name);
                    (drag, close) = (head.0, close || head.1);
                    if let Some(h) = w.height() {
                        let size = vec2(wide, h.min(tall));
                        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                        let all = UiBuilder::new().max_rect(rect);
                        ui.scope_builder(all, |ui| self.window_body(w, ui));
                    } else {
                        ScrollArea::vertical()
                            .id_salt("body")
                            .max_height(tall)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                Frame::new().inner_margin(Margin::symmetric(16, 12)).show(
                                    ui,
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 6.0;
                                        self.window_body(w, ui);
                                    },
                                );
                            });
                    }
                    if w.has_foot() {
                        line(ui);
                        Frame::new()
                            .inner_margin(Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| self.window_foot(w, ui));
                            });
                    }
                });
            });
        ctx.accesskit_node_builder(r.response.id, |n| {
            n.set_role(Role::Window);
            n.set_label(name);
        });
        // What's in it may have closed it, or opened another.
        if self.windows.top() != Some(w) {
            return;
        }
        let s = &mut self.windows;
        s.age = s.age.saturating_add(1);
        // It grows and shrinks downwards from where it first stood; its
        // first frames only find out how tall it is.
        if s.age > 2 {
            let was = s.at.unwrap_or_else(|| r.response.rect.center_top());
            s.at = Some(was + drag);
        }
        if close {
            self.close_window();
        }
    }

    /// Enter was pressed, and what has the keyboard has no use of its own for
    /// it, as a box has for what's typed in it. To be asked before that's laid
    /// out: it lets the keyboard go when it takes the key.
    fn enter_is_free(&self, ui: &Ui) -> bool {
        let pressed = ui.input(|i| i.key_pressed(Key::Enter));
        pressed && self.keys_free() && ui.memory(|m| m.focused().is_none())
    }

    /// The body of a window that shows what it makes as it's set up
    /// ([`super::preview`]): its `settings` on the left, in line with the
    /// window's name and its button, and the `picture` on the right, which is
    /// told whether Enter makes it now.
    pub(super) fn halves(
        &mut self,
        ui: &mut Ui,
        settings: impl FnOnce(&mut Self, &mut Ui),
        picture: impl FnOnce(&mut Self, &mut Ui, (Rect, bool)),
    ) {
        let enter = self.enter_is_free(ui);
        let all = ui.max_rect();
        let beside = (all.width() * 0.44).clamp(340.0, 392.0);
        let (left, right) = all.split_left_right_at_x(all.left() + beside);
        let c = colors(ui);
        let ink = Stroke::new(1.0, theme::over(c.raised, c.line, 0.8));
        ui.painter().vline(left.right(), all.y_range(), ink);
        ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
            ScrollArea::vertical()
                .id_salt("settings")
                .auto_shrink(false)
                .show(ui, |ui| {
                    let margin = Margin::symmetric(16, 12);
                    Frame::new().inner_margin(margin).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        settings(self, ui);
                    });
                });
        });
        let right = right.with_min_x(right.left() + 1.0);
        ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
            picture(self, ui, (right, enter));
        });
    }

    fn window_name(&self, w: Window) -> String {
        match w {
            Window::NewPiece => "New piece".to_owned(),
            Window::Subject => "Subject".to_owned(),
            Window::StreetMap => "Street map".to_owned(),
            Window::Import => "Import layers".to_owned(),
            Window::Preferences => "Preferences".to_owned(),
            Window::Keys => "Keyboard shortcuts".to_owned(),
            Window::Results => {
                let wood = self.results.as_ref().map(|(id, _)| self.wood_name(id));
                format!("Test-cut results · {}", wood.unwrap_or_default())
            }
        }
    }

    fn window_body(&mut self, w: Window, ui: &mut Ui) {
        match w {
            Window::NewPiece => self.new_piece_body(ui),
            Window::Subject => self.subject_body(ui),
            Window::StreetMap => self.map_body(ui),
            Window::Import => self.import_body(ui),
            Window::Preferences => self.prefs_body(ui),
            Window::Results => self.results_body(ui),
            Window::Keys => self.keys_body(ui),
        }
    }

    fn window_foot(&mut self, w: Window, ui: &mut Ui) {
        match w {
            Window::NewPiece => self.new_piece_foot(ui),
            Window::Subject => self.subject_foot(ui),
            Window::StreetMap => self.map_foot(ui),
            Window::Import => self.import_foot(ui),
            Window::Preferences | Window::Keys => {}
            Window::Results => self.results_foot(ui),
        }
    }
}

/// A window's name, to drag it by, and its cross: how far it was dragged,
/// and whether the cross was pressed.
fn header(ui: &mut Ui, name: &str) -> (Vec2, bool) {
    let size = vec2(ui.available_width(), HEAD);
    let (rect, r) = ui.allocate_exact_size(size, Sense::drag());
    let words = Rect::from_min_max(rect.min + vec2(16.0, 0.0), rect.max - vec2(52.0, 0.0));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(words)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| ui.add(Label::new(theme::strong(name).size(17.0)).truncate()),
    );
    let at = Rect::from_center_size(
        pos2(rect.right() - 26.0, rect.center().y),
        Vec2::splat(28.0),
    );
    let cross = ui
        .put(at, IconButton::new(Icon::X, "Close"))
        .tip("Close (Esc)");
    line(ui);
    (dragged(&r), cross.clicked())
}

/// A line across, where the window's parts meet.
fn line(ui: &Ui) {
    let c = colors(ui);
    let y = ui.cursor().top();
    let ink = Stroke::new(1.0, theme::over(c.raised, c.line, 0.8));
    ui.painter().hline(ui.max_rect().x_range(), y, ink);
}

/// Asks to choose one of `buttons`: its place in them, or `None` until it's
/// answered. The first is the default (Enter presses it when the question
/// opens); Esc is the last.
pub(super) fn choice(
    ctx: &Context,
    title: &str,
    lines: &[&str],
    buttons: &[&str],
    fresh: bool,
) -> Option<usize> {
    let mut answer = None;
    let away = dialog(ctx, title, |ui| {
        for l in lines {
            ui.label(*l);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (k, b) in buttons.iter().enumerate() {
                let r = if k == 0 {
                    ui.add(Primary(b))
                } else {
                    ui.button(*b)
                };
                if fresh && k == 0 {
                    r.request_focus();
                }
                if r.clicked() {
                    answer = Some(k);
                }
            }
        });
    });
    answer.or_else(|| away.then(|| buttons.len() - 1))
}

/// A question in the middle of the screen, the rest dimmed; true when it was
/// put away with Esc or a click outside.
pub(super) fn dialog(ctx: &Context, title: &str, add: impl FnOnce(&mut Ui)) -> bool {
    modal(ctx, title, add).should_close()
}

/// A question that a click outside doesn't put away: true at Esc.
pub(super) fn dialog_that_stays(ctx: &Context, title: &str, add: impl FnOnce(&mut Ui)) -> bool {
    let m = modal(ctx, title, add);
    // Asked first: it takes the key press.
    m.should_close() && !m.backdrop_response.clicked()
}

/// A list in a question. It scrolls when the screen has no room for all of
/// it, so the buttons under it stay in reach.
pub(super) fn list(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    // What the question's name, a line of words, its buttons and its margins
    // take, and a little of what it lies over.
    let room = ui.ctx().content_rect().height() - 170.0;
    ScrollArea::vertical()
        .max_height(room.max(64.0))
        .show(ui, add);
}

fn modal(ctx: &Context, title: &str, add: impl FnOnce(&mut Ui)) -> egui::ModalResponse<()> {
    let style = ctx.global_style();
    egui::Modal::new(Id::unique("question"))
        .frame(Frame::window(&style).inner_margin(Margin::symmetric(20, 16)))
        .show(ctx, |ui| {
            ui.set_min_width(300.0);
            ui.set_max_width(480.0_f32.min(ctx.content_rect().width() - 80.0));
            // Not last frame's height, which a list would be held to.
            ui.set_max_height(ctx.content_rect().height());
            ui.label(theme::strong(title).size(17.0));
            ui.add_space(4.0);
            add(ui);
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    type Screen = Harness<'static, App>;

    fn screen(size: Vec2, theme: &'static str) -> Screen {
        let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
            let mut app = App::new(&cc.egui_ctx);
            app.set_theme(theme);
            app
        });
        h.run_steps(2);
        h
    }

    fn open(h: &mut Screen, w: Window) {
        let app = h.state_mut();
        match w {
            Window::Results => app.enter_results(app.material.clone()),
            Window::Subject => {
                app.new.photo = "/nowhere/photo.png".to_owned();
                app.pick_subject();
            }
            w => app.open_window(w),
        }
        h.run_steps(5);
    }

    fn esc(h: &mut Screen) {
        h.key_press(Key::Escape);
        h.run_steps(3);
    }

    #[test]
    fn one_window_shows_and_esc_goes_back_through_them() {
        let mut h = screen(vec2(1440.0, 900.0), "dark");
        h.get_by_label("New piece…").focus();
        h.run_steps(2);
        open(&mut h, Window::NewPiece);
        assert!(h.query_by_label("Create").is_some());
        open(&mut h, Window::Preferences);
        assert!(h.query_by_label("Theme").is_some());
        assert!(h.query_by_label("Create").is_none(), "one at a time");
        // Opening it again changes nothing.
        open(&mut h, Window::Preferences);
        esc(&mut h);
        assert!(h.query_by_label("Create").is_some(), "the one behind it");
        esc(&mut h);
        assert!(h.state().windows.top().is_none());
        assert!(
            h.get_by_label("New piece…").is_focused(),
            "back where it was opened from"
        );
        // Its cross does the same.
        open(&mut h, Window::Import);
        h.get_by_label("Close").click();
        h.run_steps(3);
        assert!(h.state().windows.top().is_none());
    }

    #[test]
    fn esc_first_ends_typing_or_a_list() {
        let mut h = screen(vec2(1440.0, 900.0), "dark");
        open(&mut h, Window::Preferences);
        h.get_by_label("LL Studio folder").focus();
        h.run_steps(3);
        esc(&mut h);
        assert!(h.state().windows.top().is_some(), "it was being typed in");
        h.get_by_label("Interface size").click();
        h.run_steps(3);
        assert!(h.query_by_label("125 %").is_some());
        esc(&mut h);
        assert!(h.query_by_label("125 %").is_none(), "the list closes");
        assert!(h.state().windows.top().is_some());
        esc(&mut h);
        assert!(h.state().windows.top().is_none());
        // A question goes before the window under it.
        open(&mut h, Window::Preferences);
        h.state_mut().show_discarded();
        h.run_steps(3);
        esc(&mut h);
        assert!(h.state().work.asking.is_none());
        assert!(h.state().windows.top().is_some());
    }

    /// What a button says on hover goes when a window opens over it.
    #[test]
    fn no_tip_shows_through_a_window() {
        let mut h = screen(vec2(1440.0, 1_400.0), "dark");
        let under = h.get_by_label("Vortex").rect().center();
        h.hover_at(under);
        h.run_steps(12);
        let about = super::super::Style::Vortex.about();
        assert!(h.query_by_label(about).is_some());
        open(&mut h, Window::NewPiece);
        assert!(h.state().windows.top().is_some());
        assert!(h.query_by_label(about).is_none());
    }

    #[test]
    fn a_window_is_dragged_by_its_name() {
        let mut h = screen(vec2(1440.0, 900.0), "dark");
        open(&mut h, Window::StreetMap);
        let cross = |h: &Screen| h.get_by_label("Close").rect().center();
        let was = cross(&h);
        let head = was - vec2(120.0, 0.0);
        // Pressed as soon as the pointer gets there from far off: the way
        // there isn't part of it.
        h.hover_at(pos2(10.0, 10.0));
        h.run_steps(2);
        h.input_mut().events.push(egui::Event::PointerMoved(head));
        h.drag_at(head);
        h.run_steps(2);
        for k in 1..=4_u8 {
            h.hover_at(head + vec2(20.0, 10.0) * f32::from(k));
            h.run_steps(1);
        }
        h.drop_at(head + vec2(80.0, 40.0));
        h.run_steps(3);
        let moved = cross(&h) - was;
        assert!((moved - vec2(80.0, 40.0)).length() < 1.5, "{moved:?}");
    }

    /// On the smallest window the app has, in both themes: its cross and its
    /// main button are in reach however much is in it.
    #[test]
    fn every_window_fits_the_smallest_screen() {
        for theme in ["dark", "light"] {
            let size = vec2(800.0, 500.0);
            let all = Rect::from_min_size(Pos2::ZERO, size);
            let mut h = screen(size, theme);
            for (w, main) in [
                (Window::NewPiece, Some("Create")),
                (Window::Subject, Some("Use this subject")),
                (Window::StreetMap, Some("Make the map")),
                (Window::Import, Some("Make the piece")),
                (Window::Preferences, None),
                (Window::Results, Some("Cancel")),
            ] {
                open(&mut h, w);
                for name in ["Close"].into_iter().chain(main) {
                    let at = h.get_by_label(name).rect();
                    assert!(all.contains_rect(at), "{theme} {w:?}: {name} at {at:?}");
                }
                h.state_mut().close_window();
                h.run_steps(3);
                assert!(h.query_by_label("Close").is_none());
            }
        }
    }
}
