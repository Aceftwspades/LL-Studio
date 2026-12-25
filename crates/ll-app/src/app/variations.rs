//! Variations (UI_DESIGN §4.3): other draws of the open piece in place of
//! the canvas, beside the piece as it is, each a step away from it. What's
//! locked stays in all of them. Taking one is one undo step. Under them
//! stand the designs there were before: those a draw replaced and those it
//! led to, and the ones you gave a star, which are saved with the piece.

use super::canvas::nothing_yet;
use super::gallery::{Way, beside, keep_arrows};
use super::notices::Do;
use super::pattern::{Drawn, Stuck, few};
use super::pictures::{Of, in_a_few_words};
use super::{App, Style, View, Workspace, stock};
use crate::controls::{BESIDE, IconButton, across};
use crate::icon::Icon;
use crate::io;
use crate::theme::{self, colors, over};
use eframe::egui;
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align, Button, Color32, FocusDirection, Id, Label, Layout, Modifiers, Painter, Rect, Response,
    Role, ScrollArea, Sense, Stroke, StrokeKind, TextFormat, TextStyle, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use ll_engine::document::Change;
use ll_engine::pipeline::Profiles;
use ll_engine::stock::Board;
use ll_gen::choice::{self, Leap};
use ll_model::edit::Edit;
use ll_model::history::{Design, HistoryEntry};
use ll_model::project::{Piece, Project};
use std::sync::Arc;

/// How many other draws there are beside the piece.
const MANY: usize = 8;
/// Round the page, and between its cards.
const EDGE: f32 = 16.0;
const GAP: f32 = 8.0;
/// Round a card's picture, and under it: two lines of words.
const PAD: f32 = 6.0;
const WORDS: f32 = 34.0;
/// How small and how large a picture gets.
const SIDES: (f32, f32) = (104.0, 400.0);
/// An earlier design's picture, and all there is of them at the bottom.
const SMALL: f32 = 68.0;
const EARLIER: f32 = 24.0 + SMALL + 2.0 * PAD + 12.0;
/// A star's sides.
const STAR: f32 = 24.0;

/// What the page shows. It's kept while the page is closed: one that was
/// taken and undone is still among the same eight.
#[derive(Default)]
pub(super) struct Variations {
    /// The view it was opened from.
    from: Option<View>,
    /// Another number, another eight.
    roll: u64,
    /// What they were drawn from.
    of: Option<Basis>,
    drawn: Vec<Drawn>,
    /// Why there are none.
    none: Option<Stuck>,
    looks: Looks,
}

/// What decides which draws there are.
struct Basis {
    project: Arc<Project>,
    /// What the woods ask of the layers.
    limits: Option<Profiles>,
    roll: u64,
}

impl Basis {
    /// Whether the draws from the two are the same.
    fn same(&self, other: &Self) -> bool {
        let (a, b) = (&self.project, &other.project);
        self.limits == other.limits
            && self.roll == other.roll
            && (Arc::ptr_eq(a, b)
                || a.design().same(&b.design())
                    && (&a.recipe, &a.made, &a.piece.locks) == (&b.recipe, &b.made, &b.piece.locks))
    }
}

/// How the designs look, each worked out once.
#[derive(Default)]
struct Looks {
    dress: Option<Dress>,
    all: Vec<(Arc<Piece>, Of)>,
}

/// What decides how they look, besides what they are: they're cut from the
/// woods the piece is cut from, and stained as it is.
#[derive(Clone)]
struct Dress {
    project: Arc<Project>,
    board: Board,
    /// The usual wood, and which reading of the profiles it's from.
    usual: (String, u64),
}

impl PartialEq for Dress {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.project, &other.project)
            && (self.board, &self.usual) == (other.board, &other.usual)
    }
}

/// A place on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// The piece as it is.
    Now,
    /// One of the draws.
    Drawn(usize),
    /// An earlier design, by its id in the history.
    Earlier(u32),
}

impl Place {
    fn id(self) -> Id {
        Id::unique(("variation", self))
    }
}

/// What was pressed.
enum Press {
    Close,
    /// Another eight.
    Again,
    Take(Place),
    Star(Design, bool),
}

/// Where the cards go: how many across, how large their pictures are, and a
/// card's size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    across: usize,
    side: f32,
    card: Vec2,
}

impl Plan {
    /// For `n` cards in `room`: as many across as makes them largest. In too
    /// little room they're as small as they get, and there's more to scroll.
    #[expect(clippy::cast_precision_loss, reason = "a few cards")]
    fn new(n: usize, room: Vec2) -> Self {
        let around = vec2(2.0 * PAD, 2.0 * PAD + WORDS);
        let side = |across: usize| {
            let rows = n.div_ceil(across) as f32;
            let each = (room + Vec2::splat(GAP)) / vec2(across as f32, rows) - Vec2::splat(GAP);
            (each - around).min_elem()
        };
        // The fewest across, of those that come to the same.
        let largest = (1..=n).fold((1, side(1)), |best, k| {
            let here = side(k);
            if here > best.1 { (k, here) } else { best }
        });
        let (across, side) = if largest.1 < SIDES.0 {
            let fit = across(room.x, (SIDES.0 + around.x, GAP));
            (fit.min(n), SIDES.0)
        } else {
            (largest.0, largest.1.min(SIDES.1))
        };
        // Wider than its picture where there's room, for the words.
        let most = (room.x + GAP) / across as f32 - GAP;
        let wide = (side * 1.3 + around.x).min(most).max(side + around.x);
        Self {
            across,
            side,
            card: vec2(wide, side + around.y),
        }
    }

    /// How much room `n` cards take.
    #[expect(clippy::cast_precision_loss, reason = "a few cards")]
    fn size(&self, n: usize) -> Vec2 {
        let rows = n.div_ceil(self.across) as f32;
        (self.card + Vec2::splat(GAP)) * vec2(self.across as f32, rows) - Vec2::splat(GAP)
    }

    /// Where the `n` cards are, in the middle of `area`.
    #[expect(clippy::cast_precision_loss, reason = "a few cards")]
    fn cards(&self, n: usize, area: Rect) -> Vec<Rect> {
        let all = Rect::from_center_size(area.center(), self.size(n));
        let step = self.card + Vec2::splat(GAP);
        (0..n)
            .map(|k| {
                let at = vec2((k % self.across) as f32, (k / self.across) as f32) * step;
                Rect::from_min_size((all.min + at).round(), self.card)
            })
            .collect()
    }
}

/// A card: what it is, the words under its picture, and what it says when
/// the mouse is over it.
struct Card<'a> {
    what: String,
    words: &'a str,
    about: String,
    /// It's the piece as it is.
    here: bool,
    starred: bool,
}

impl App {
    /// Opens the page, or closes it.
    pub(super) fn toggle_variations(&mut self) {
        if self.view == View::Variations {
            self.close_variations();
            return;
        }
        // What was drawn last can be taken back here as well, and the
        // notice that offers it would lie over the earlier designs.
        self.notices.changed();
        // From the sheets it goes back to the piece: it'll be another.
        let files = matches!(self.view, View::Sheets | View::CutIt);
        self.vary.from = (!files).then_some(self.view);
        // What it draws from, and the locks on that, are under Design.
        self.workspace = Workspace::Design;
        self.view = View::Variations;
    }

    /// Back to the view it was opened from.
    pub(super) fn close_variations(&mut self) {
        self.view = self.vary.from.unwrap_or(View::Stack);
    }

    /// The page, over the whole of `rect`.
    pub(super) fn variations(&mut self, ui: &mut Ui, rect: Rect) {
        let mut vary = std::mem::take(&mut self.vary);
        let ready = self.draw_again(&mut vary);
        self.dress(&mut vary.looks);
        let page = rect.shrink2(vec2(EDGE, 10.0));
        let (top, body) = page.split_top_bottom_at_y(page.top() + 32.0);
        let mut press = None;
        ui.scope_builder(UiBuilder::new().max_rect(top), |ui| {
            press = header(ui, vary.none.is_none());
        });
        let body = Rect::from_min_max(body.min + vec2(0.0, 8.0), body.max);
        let mut places = Vec::new();
        ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
            ScrollArea::vertical()
                .id_salt("variations")
                .auto_shrink(false)
                .show(ui, |ui| {
                    // It's laid out to fill the room it has.
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let earlier = !self.now.document().history.entries.is_empty();
                    let under = if earlier { EARLIER } else { 0.0 };
                    let room = vec2(ui.available_width(), body.height() - under);
                    if let Some(p) = self.draws_in(ui, &mut vary, (room, ready), &mut places) {
                        press = Some(p);
                    }
                    if earlier && let Some(p) = self.earlier(ui, &mut vary.looks, &mut places) {
                        press = Some(p);
                    }
                });
        });
        if self.keys_free() && self.windows.top().is_none() {
            go_beside(ui, &places);
        }
        self.vary = vary;
        let Some(press) = press else {
            return;
        };
        match press {
            Press::Close | Press::Take(Place::Now) => self.close_variations(),
            Press::Again => self.vary.roll = io::now_ms(),
            Press::Take(Place::Drawn(k)) => self.take_drawn(k),
            Press::Take(Place::Earlier(id)) => self.take_earlier(id),
            Press::Star(design, on) => {
                if !self.newer_only("change") {
                    self.change(Change::Star { design, on });
                }
            }
        }
        // It shows with the next frame.
        ui.ctx().request_repaint();
    }

    /// Draws again if the piece is another than the draws were made from.
    /// Not in the middle of a drag: then they aren't `ready`.
    fn draw_again(&self, vary: &mut Variations) -> bool {
        let basis = Basis {
            project: Arc::clone(self.newest()),
            limits: self.limits(),
            roll: vary.roll,
        };
        let same = vary.of.as_ref().is_some_and(|of| of.same(&basis));
        if !same {
            if self.gesture.is_some() {
                return false;
            }
            (vary.drawn, vary.none) = match self.draws(Leap::Step, MANY, vary.roll) {
                Ok(drawn) => (drawn, None),
                Err(why) => (Vec::new(), Some(why)),
            };
        }
        vary.of = Some(basis);
        true
    }

    /// Forgets how the designs look when they're cut from something else.
    fn dress(&self, looks: &mut Looks) {
        let dress = Some(Dress {
            project: Arc::clone(self.newest()),
            board: self.board(),
            usual: (self.material.clone(), self.profiles_number),
        });
        // Far more than there are on a page: old ones.
        if looks.dress != dress || looks.all.len() > 256 {
            looks.all.clear();
        }
        looks.dress = dress;
    }

    /// How `design` looks once it's taken, or `None` without a wood to cut
    /// it from.
    fn look_of(&self, looks: &mut Looks, design: &Design) -> Option<Of> {
        let piece = &design.piece;
        if let Some((_, of)) = looks.all.iter().find(|(p, _)| Arc::ptr_eq(p, piece)) {
            return Some(of.clone());
        }
        let stock = self.stock_after(piece, design.recipe.as_deref())?;
        let limits = stock.profiles(self.board().of(stock.own()), piece);
        let of = Of::design(piece, limits, stock::tones(&stock));
        looks.all.push((Arc::clone(piece), of.clone()));
        Some(of)
    }

    /// The piece as it is and the draws, in `room`. While they aren't
    /// `ready` they're pale, and can't be taken.
    fn draws_in(
        &mut self,
        ui: &mut Ui,
        vary: &mut Variations,
        (room, ready): (Vec2, bool),
        places: &mut Vec<(Place, Rect)>,
    ) -> Option<Press> {
        if let Some(why) = vary.none {
            let (area, _) = ui.allocate_exact_size(room.max(vec2(0.0, 120.0)), Sense::hover());
            let words = why.words("to see others", "nothing else to show");
            nothing_yet(ui, area, "No variations", &words);
            return None;
        }
        let n = vary.drawn.len() + 1;
        let plan = Plan::new(n, room);
        let size = vec2(room.x, plan.size(n).y.max(room.y));
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let mut at = plan.cards(n, area).into_iter();
        let mut press = None;
        let history = self.now.document().history.clone();
        let starred = |d: &Design| history.find(d).is_some_and(|e| e.starred);
        if let Some(at) = at.next() {
            let design = self.newest().design();
            let card = Card {
                what: "The piece as it is".to_owned(),
                words: "As it is",
                about: "Click to go back to it".to_owned(),
                here: true,
                starred: starred(&design),
            };
            let picture = picture_in(at, plan.side);
            let r = card.show(ui, Place::Now, at, |ui| {
                if !self.picture_of_it(ui, picture) {
                    ui.painter().text(
                        picture.center(),
                        egui::Align2::CENTER_CENTER,
                        "Generating…",
                        TextStyle::Small.resolve(ui.style()),
                        colors(ui).secondary,
                    );
                }
            });
            places.push((Place::Now, at));
            press = press.or(r.press(Place::Now, design));
        }
        ui.add_enabled_ui(ready, |ui| {
            for (k, at) in at.enumerate() {
                let d = &vary.drawn[k];
                let words = capital(&few(&d.words));
                let card = Card {
                    what: format!("Variation {}", k + 1),
                    words: &words,
                    about: format!("{}\nClick to take it", d.words.join("\n")),
                    here: false,
                    starred: starred(&d.design),
                };
                let of = self.look_of(&mut vary.looks, &d.design);
                let place = Place::Drawn(k);
                let r = card.show(ui, place, at, |ui| {
                    if let Some(of) = &of {
                        self.pictures.show(ui, of, 0, picture_in(at, plan.side));
                    }
                });
                places.push((place, at));
                let taken = r.press(place, d.design.clone());
                if taken.is_some() {
                    press = taken;
                }
            }
        });
        press
    }

    /// The earlier designs, the last one first.
    fn earlier(
        &mut self,
        ui: &mut Ui,
        looks: &mut Looks,
        places: &mut Vec<(Place, Rect)>,
    ) -> Option<Press> {
        let entries = self.now.document().history.entries.clone();
        let now = self.newest().design();
        let mut press = None;
        ui.horizontal(|ui| {
            ui.set_height(24.0);
            ui.label(theme::small("Earlier", ui)).on_hover_text(
                "What Shuffle and Variations drew and what was there before, the last one first. Those with a star are saved with the piece, and the last hundred others stay until you close it",
            );
        });
        ScrollArea::horizontal()
            .id_salt("earlier")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.horizontal(|ui| {
                    for (k, e) in entries.iter().rev().enumerate() {
                        let size = Vec2::splat(SMALL + 2.0 * PAD);
                        let (at, _) = ui.allocate_exact_size(size, Sense::hover());
                        let place = Place::Earlier(e.id);
                        places.push((place, at));
                        if !ui.is_rect_visible(at) && ui.memory(|m| !m.has_focus(place.id())) {
                            continue;
                        }
                        let design = e.design();
                        let about = what_it_is(&now, &design);
                        let card = Card {
                            what: format!("Earlier design {}, {}", k + 1, about[0]),
                            words: "",
                            about: about.join("\n"),
                            here: design.same(&now),
                            starred: e.starred,
                        };
                        let of = self.look_of(looks, &design);
                        let r = card.show(ui, place, at, |ui| {
                            if let Some(of) = &of {
                                self.pictures.show(ui, of, 0, picture_in(at, SMALL));
                            }
                        });
                        let taken = r.press(place, design);
                        if taken.is_some() {
                            press = taken;
                        }
                    }
                });
            });
        press
    }

    /// Takes draw `k`.
    fn take_drawn(&mut self, k: usize) {
        let Some(d) = self.vary.drawn.get(k) else {
            return;
        };
        let (edit, design, words) = (d.edit.clone(), d.design.clone(), few(&d.words));
        self.close_variations();
        if self.send_draw(edit, &design) {
            self.offer(format!("Variation: {words}"), Do::Undo);
        }
    }

    /// Takes an earlier design back, by its id.
    fn take_earlier(&mut self, id: u32) {
        let all = &self.now.document().history.entries;
        let Some(design) = all.iter().find(|e| e.id == id).map(HistoryEntry::design) else {
            return;
        };
        self.close_variations();
        if design.same(&self.newest().design()) {
            return;
        }
        let name = design.recipe.as_ref().and_then(|r| self.name_after(r));
        let edit = Edit::Restore {
            design: design.clone(),
            name,
            stain: self.stain_after(design.recipe.as_deref()),
        };
        if self.send_draw(edit, &design) {
            self.offer("Back to an earlier design", Do::Undo);
        }
    }
}

/// What `design` is, and what's different about it from the piece as it is
/// `now`: a line each.
fn what_it_is(now: &Design, design: &Design) -> Vec<String> {
    let style = design
        .recipe
        .as_ref()
        .and_then(|r| Style::from_id(&r.style));
    let what = in_a_few_words(&design.piece);
    let mut lines = vec![match style {
        Some(s) => format!("{}, {what}", s.name()),
        None => what,
    }];
    if design.same(now) {
        lines.push("The piece as it is".to_owned());
        return lines;
    }
    if let (Some(a), Some(b)) = (&now.recipe, &design.recipe)
        && a.style == b.style
    {
        lines.extend(choice::differs(a, b));
    }
    lines.push("Click to take it back".to_owned());
    lines
}

/// The page's name, what it's about, and its two buttons; `more` when there
/// are others to be had.
fn header(ui: &mut Ui, more: bool) -> Option<Press> {
    let mut press = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let x = ui.add(IconButton::new(Icon::X, "Back to the piece"));
        if x.on_hover_text("Back to the piece (Esc)").clicked() {
            press = Some(Press::Close);
        }
        let again = Button::new((Icon::DICE_FIVE.atom(BESIDE), "Another eight"));
        let r = ui.add_enabled(more, again);
        if r.on_hover_text("Eight others of the piece as it is")
            .clicked()
        {
            press = Some(Press::Again);
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.label(theme::strong("Variations").size(17.0));
            if !more {
                return;
            }
            ui.add_space(6.0);
            let about = "Each is a step away from the piece as it is. What's locked stays.";
            let ink = colors(ui).secondary;
            ui.add(Label::new(egui::RichText::new(about).color(ink)).truncate());
        });
    });
    press
}

/// The picture on the card `at`.
fn picture_in(at: Rect, side: f32) -> Rect {
    let min = pos2(at.center().x - side / 2.0, at.top() + PAD);
    Rect::from_min_size(min, Vec2::splat(side))
}

/// How a card was pressed: itself, or its star, to be on or off.
struct Pressed {
    taken: bool,
    star: Option<bool>,
}

impl Pressed {
    /// What that comes to, for the `design` at `place`.
    fn press(self, place: Place, design: Design) -> Option<Press> {
        match self.star {
            Some(on) => Some(Press::Star(design, on)),
            None => self.taken.then_some(Press::Take(place)),
        }
    }
}

impl Card<'_> {
    /// The card `at` its `place`, with what `paint` puts on it.
    fn show(&self, ui: &mut Ui, place: Place, at: Rect, paint: impl FnOnce(&Ui)) -> Pressed {
        let r = ui.interact(at, place.id(), Sense::click());
        let name = match place {
            Place::Drawn(_) => format!("{}: {}", self.what, self.words),
            _ => self.what.clone(),
        };
        r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), self.here, &name));
        if r.has_focus() {
            keep_arrows(ui, place.id());
        }
        if r.gained_focus() {
            ui.scroll_to_rect(at, None);
        }
        let c = colors(ui);
        let over_it = ui.rect_contains_pointer(at) && ui.is_enabled();
        if over_it || r.has_focus() {
            let ground = over(c.canvas, c.text, 0.07);
            ui.painter().rect_filled(at, 8.0, ground);
        }
        paint(ui);
        if !self.words.is_empty() {
            let bold = if self.here || over_it {
                c.text
            } else {
                c.secondary
            };
            let words = caption(ui, self.words, bold, at.width() - 2.0 * PAD);
            let top = at.bottom() - WORDS - 1.0;
            ui.painter().galley(pos2(at.center().x, top), words, bold);
        }
        if self.here || r.has_focus() {
            let line = Stroke::new(if r.has_focus() { 3.0 } else { 2.0 }, c.accent[0]);
            ui.painter().rect_stroke(at, 8.0, line, StrokeKind::Inside);
        }
        let star = self.star(ui, place, at, over_it || r.has_focus());
        let r = r.on_hover_text(&self.about);
        Pressed {
            taken: r.clicked(),
            star: star.clicked().then_some(!self.starred),
        }
    }

    /// Its star, in the corner: seen when it has one, or `near` it.
    fn star(&self, ui: &Ui, place: Place, card: Rect, near: bool) -> Response {
        let at = Rect::from_min_size(
            pos2(card.right() - STAR - 3.0, card.top() + 3.0),
            Vec2::splat(STAR),
        );
        let r = ui.interact(at, place.id().with("star"), Sense::click());
        let on = self.starred;
        let name = format!("{}, starred", self.what);
        r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), on, &name));
        if on || near || r.hovered() || r.has_focus() {
            let c = colors(ui);
            let p = ui.painter();
            // On wood it needs a ground of its own.
            let ground = if r.hovered() { c.button[1] } else { c.canvas };
            p.circle_filled(at.center(), STAR / 2.0, ground.gamma_multiply(0.9));
            let ink = match (on, r.hovered()) {
                (true, _) => c.accent[0],
                (false, true) => c.text,
                (false, false) => c.secondary,
            };
            star(p, at.shrink(4.0), ink, on);
            if r.has_focus() {
                p.circle_stroke(at.center(), STAR / 2.0, Stroke::new(2.0, c.accent[0]));
            }
        }
        r.on_hover_text(if on {
            "Take its star away"
        } else {
            "Give it a star: it stays under Earlier, and is saved with the piece"
        })
    }
}

/// A star, whole when it's `on`.
fn star(p: &Painter, rect: Rect, ink: Color32, on: bool) {
    if on {
        let mut m = egui::Mesh::default();
        let (c, far) = (rect.center() + vec2(0.0, 0.5), rect.width() * 0.4);
        m.colored_vertex(c, ink);
        for k in 0..10_u8 {
            let a = core::f32::consts::TAU * (f32::from(k) / 10.0 - 0.25);
            let r = if k % 2 == 0 { far } else { far * 0.5 };
            m.colored_vertex(c + vec2(libm::cosf(a), libm::sinf(a)) * r, ink);
        }
        for k in 0..10 {
            m.add_triangle(0, 1 + k, 1 + (k + 1) % 10);
        }
        p.add(m);
    }
    // Its edge, smooth.
    Icon::STAR.paint(p, rect, ink);
}

/// `words` with a capital.
fn capital(words: &str) -> String {
    let mut rest = words.chars();
    let first = rest.next().into_iter().flat_map(char::to_uppercase);
    first.chain(rest).collect()
}

/// `words` in the middle of at most two lines, `wide` at most.
fn caption(ui: &Ui, words: &str, ink: Color32, wide: f32) -> Arc<egui::Galley> {
    let format = TextFormat::simple(TextStyle::Small.resolve(ui.style()), ink);
    let mut job = LayoutJob::single_section(words.to_owned(), format);
    job.halign = Align::Center;
    job.wrap = TextWrapping {
        max_width: wide,
        max_rows: 2,
        ..TextWrapping::default()
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The arrow keys go from card to card, from the piece as it is while none
/// of them has the keyboard.
fn go_beside(ui: &Ui, places: &[(Place, Rect)]) {
    let focus = ui.memory(egui::Memory::focused);
    let on = places.iter().map(|p| p.0).find(|p| focus == Some(p.id()));
    if focus.is_some() && on.is_none() {
        return;
    }
    let from = on.unwrap_or(Place::Now);
    for (key, way) in Way::KEYS {
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key))
            && let Some(to) = beside(places, from, way)
        {
            ui.memory_mut(|m| {
                // egui would go on from there by one more.
                m.move_focus(FocusDirection::None);
                m.request_focus(to.id());
            });
            // The cards are drawn already: it shows with the next frame.
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::document::Opening;
    use super::super::testing::{
        Window, at, click, new_piece, piece_window, save_as, type_in, until, window,
    };
    use super::super::{made_document, um};
    use super::*;
    use egui::Key;
    use egui_kittest::kittest::{NodeT as _, Queryable};
    use ll_gen::recipe::Wood;
    use ll_model::project::LockTarget;
    use ll_model::recipe::Recipe;

    fn lace() -> Window {
        piece_window(Recipe::new(Style::Lace.id(), 3, um(160_000)))
    }

    fn press(h: &mut Window, key: Key) {
        h.key_press(key);
        h.run_steps(3);
    }

    /// The draws on the page, by their names.
    fn drawn(h: &Window) -> Vec<String> {
        h.query_all_by_label_contains("Variation ")
            .filter_map(|n| n.accesskit_node().label())
            .filter(|n| n.contains(':'))
            .collect()
    }

    fn earlier(h: &Window) -> Vec<String> {
        h.query_all_by_label_contains("Earlier design ")
            .filter_map(|n| n.accesskit_node().label())
            .filter(|n| !n.ends_with(", starred"))
            .collect()
    }

    /// Opens `o`, without saving what was open.
    fn open(h: &mut Window, o: Opening) {
        h.state_mut().open_piece(o);
        h.run_steps(3);
        if h.query_by_label("Don't save").is_some() {
            click(h, "Don't save");
        }
    }

    /// The name of the one that has the keyboard.
    fn on(h: &Window) -> Option<String> {
        let mut all = h.query_all_by_label_contains("Variation ");
        let n = all.find(egui_kittest::Node::is_focused)?;
        n.accesskit_node().label()
    }

    #[test]
    fn v_shows_eight_others_and_esc_goes_back() {
        let mut h = lace();
        press(&mut h, Key::V);
        assert_eq!(h.state().view, View::Variations);
        let names = drawn(&h);
        assert_eq!(names.len(), MANY, "{names:?}");
        let kinds: std::collections::BTreeSet<&str> =
            names.iter().filter_map(|n| n.split(": ").nth(1)).collect();
        assert_eq!(kinds.len(), MANY, "all different: {names:?}");
        assert!(h.query_by_label("The piece as it is").is_some());
        assert!(h.query_by_label("Exploded").is_none(), "no zoom and views");
        press(&mut h, Key::Escape);
        assert_eq!(h.state().view, View::Stack);
        // Back to where it was opened from, whichever way it's left.
        h.state_mut().view = View::Exploded;
        press(&mut h, Key::V);
        press(&mut h, Key::V);
        assert_eq!(h.state().view, View::Exploded);
        click(&mut h, "Variations");
        click(&mut h, "The piece as it is");
        assert_eq!(h.state().view, View::Exploded);
        // Nothing was changed, and they're still the same eight.
        press(&mut h, Key::V);
        assert_eq!(drawn(&h), names);
        assert_eq!(h.state().now.depth().0, 0);
        // Into 3D from here, and out of it to a view of the piece.
        press(&mut h, Key::D);
        assert_eq!(h.state().view, View::Render3D);
        press(&mut h, Key::D);
        assert_eq!(h.state().view, View::Stack);
    }

    #[test]
    fn taking_one_is_one_step() {
        let mut h = lace();
        let was = h.state().newest().design();
        press(&mut h, Key::V);
        let names = drawn(&h);
        click(&mut h, &names[2]);
        assert_eq!(h.state().view, View::Stack);
        assert!(!h.state().newest().design().same(&was));
        let words = names[2].split_once(": ").unwrap().1;
        assert_eq!(h.state().notices.last(), format!("Variation: {words}"));
        // It's settled, then taken back with the notice's Undo.
        until(&mut h, "taken in", |a| a.eval.is_some() && !a.behind);
        h.get_all_by_label("Undo").last().unwrap().click();
        h.run_steps(3);
        assert!(h.state().newest().design().same(&was));
        assert_eq!(h.state().now.depth().0, 0, "it was one step");
        // The eight are as they were, to take another.
        press(&mut h, Key::V);
        assert_eq!(drawn(&h), names);
        // The one that was taken is there to go back to, and so is the
        // piece itself.
        assert_eq!(earlier(&h).len(), 2);
    }

    #[test]
    fn another_eight_are_others() {
        let mut h = lace();
        press(&mut h, Key::V);
        let first = drawn(&h);
        click(&mut h, "Another eight");
        let second = drawn(&h);
        assert_eq!(second.len(), MANY);
        assert_ne!(first, second);
    }

    #[test]
    fn an_earlier_design_comes_back() {
        let mut h = lace();
        let first = h.state().newest().design();
        press(&mut h, Key::V);
        assert!(earlier(&h).is_empty());
        let name = drawn(&h).remove(0);
        click(&mut h, &name);
        let second = h.state().newest().design();
        // Its size is changed besides, which is no draw.
        type_in(&mut h, "Size", "200");
        click(&mut h, "Shuffle");
        press(&mut h, Key::V);
        let names = earlier(&h);
        assert_eq!(names.len(), 4, "{names:?}");
        assert!(names[0].contains("200 mm"), "the last one first: {names:?}");
        assert!(names[3].ends_with("3 layers, 160 mm"), "{names:?}");
        click(&mut h, &names[3]);
        assert_eq!(h.state().view, View::Stack);
        assert!(h.state().newest().design().same(&first));
        assert_eq!(h.state().notices.last(), "Back to an earlier design");
        // It goes on from there: the panel is the first one's again.
        let size = h.state().recipe().unwrap().size;
        assert_eq!(size, um(160_000));
        // Going back is no new design, and can be undone.
        press(&mut h, Key::V);
        let names = earlier(&h);
        assert_eq!(names.len(), 4);
        click(&mut h, &names[2]);
        assert!(h.state().newest().design().same(&second));
        for _ in 0..2 {
            h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
            h.run_steps(3);
        }
        let size = h.state().recipe().unwrap().size;
        assert_eq!(size, um(200_000));
        until(&mut h, "all taken in", |a| !a.behind);
    }

    #[test]
    fn a_star_is_saved_with_the_piece() {
        let mut h = window();
        new_piece(&mut h, "Mine");
        save_as(&mut h, "Mine");
        press(&mut h, Key::V);
        click(&mut h, "Variation 2, starred");
        assert_eq!(h.state().view, View::Variations, "it isn't taken");
        assert!(h.state().unsaved(), "it's something to save");
        assert_eq!(earlier(&h).len(), 1);
        let star = h.state().now.document().history.starred();
        click(&mut h, "Save");
        until(&mut h, "saved", |a| !a.unsaved());
        // Off and on again is as it was saved.
        click(&mut h, "Variation 2, starred");
        assert!(h.state().unsaved());
        click(&mut h, "Variation 2, starred");
        assert!(!h.state().unsaved());
        let path = at(&h, "Mine");
        new_piece(&mut h, "Another");
        assert!(h.state().now.document().history.entries.is_empty());
        assert!(h.state_mut().open_file(&path));
        h.run_steps(3);
        click(&mut h, "Don't save");
        assert_eq!(h.state().view, View::Stack);
        assert_eq!(h.state().now.document().history, star);
        press(&mut h, Key::V);
        assert_eq!(earlier(&h).len(), 1);
        assert!(!h.state().unsaved(), "looking changes nothing");
    }

    #[test]
    fn whats_locked_stays_in_all_of_them() {
        let mut h = lace();
        click(&mut h, "Lock Cells");
        click(&mut h, "Lock layer 1");
        press(&mut h, Key::V);
        let names = drawn(&h);
        assert!(!names.is_empty());
        assert!(names.iter().all(|n| !n.contains("Cells")), "{names:?}");
        let now = h.state().newest().design();
        for d in &h.state().vary.drawn {
            assert_eq!(d.design.piece.layers[0], now.piece.layers[0]);
            assert_ne!(d.design.piece.layers, now.piece.layers);
        }
        // Unlocking brings others.
        click(&mut h, "Unlock Cells");
        assert_ne!(drawn(&h), names);
    }

    #[test]
    fn it_says_why_there_are_none() {
        let mut h = lace();
        let locks: Vec<String> = h
            .query_all_by_label_contains("Lock ")
            .filter_map(|n| n.accesskit_node().label())
            .filter(|n| !n.contains("layer "))
            .collect();
        assert!(locks.len() > 3, "{locks:?}");
        for lock in locks {
            click(&mut h, &lock);
        }
        press(&mut h, Key::V);
        assert_eq!(h.state().vary.none, Some(Stuck::Pattern));
        let again = h.get_by_label("Another eight");
        assert!(again.accesskit_node().is_disabled());
        press(&mut h, Key::Escape);
        assert_eq!(h.state().view, View::Stack);
        for (why, says) in [
            (Stuck::Pattern, "Unlock some of it to see others."),
            (Stuck::Nothing, "so there's nothing else to show."),
            (Stuck::Photo, "so there's nothing else to show."),
        ] {
            let words = why.words("to see others", "nothing else to show");
            assert!(words.ends_with(says), "{words}");
        }
    }

    /// The layers of a piece that wasn't made from a style, or whose style
    /// has nothing to choose, are drawn again where chance draws them.
    #[test]
    fn a_piece_drawn_by_chance_has_others_too() {
        let mut h = piece_window(Recipe::new(Style::Maze.id(), 3, um(160_000)));
        // As a file from before there were recipes.
        let mut doc = h.state().now.document().clone();
        Arc::make_mut(&mut doc.project).recipe = None;
        Arc::make_mut(&mut doc.project).made = None;
        open(&mut h, Opening::made(doc));
        press(&mut h, Key::V);
        assert_eq!(drawn(&h).len(), MANY, "{:?}", h.state().vary.none);
        let name = drawn(&h).remove(4);
        click(&mut h, &name);
        assert_eq!(h.state().now.depth().0, 1);
        // All eight again, though one of them would be this one.
        press(&mut h, Key::V);
        assert_eq!(drawn(&h).len(), MANY);
        // With every layer locked there's nothing to draw.
        let app = h.state_mut();
        let paths = ll_model::project::band_paths(&app.newest().piece);
        for (path, _) in paths {
            let target = LockTarget::Seed(path);
            app.send_edit(Edit::SetLock {
                target,
                locked: true,
            });
        }
        h.run_steps(3);
        assert_eq!(h.state().vary.none, Some(Stuck::Chance));
    }

    /// The piece follows the mouse; the draws from it wait for its end.
    #[test]
    fn they_wait_for_the_end_of_a_drag() {
        let mut h = lace();
        press(&mut h, Key::V);
        let before = drawn(&h);
        let name = before[0].clone();
        let pale = |h: &Window, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
        assert!(!pale(&h, &name));
        let from = h
            .get_by_role_and_label(Role::SpinButton, "Cells")
            .rect()
            .center();
        h.drag_at(from);
        h.run_steps(2);
        for x in [8.0, 16.0, 30.0] {
            h.hover_at(from + vec2(x, 0.0));
            h.run_steps(2);
        }
        assert!(h.state().gesture.is_some());
        assert!(pale(&h, &name), "they're still the last ones");
        assert_eq!(drawn(&h), before);
        h.get_by_label(&name).click_accesskit();
        h.run_steps(2);
        assert_eq!(h.state().view, View::Variations);
        h.drop_at(from + vec2(30.0, 0.0));
        h.run_steps(4);
        assert!(h.state().gesture.is_none());
        let after = drawn(&h);
        assert_eq!(after.len(), MANY);
        assert!(!pale(&h, &after[0]));
        until(&mut h, "taken in", |a| !a.behind);
    }

    #[test]
    fn it_makes_way_for_anything_else() {
        let mut h = lace();
        press(&mut h, Key::V);
        click(&mut h, "Make");
        assert_eq!(h.state().view, View::Stack);
        // Its locks and choices are under Design.
        press(&mut h, Key::V);
        assert_eq!(h.state().workspace, Workspace::Design);
        click(&mut h, "Export");
        assert_eq!(h.state().view, View::Sheets);
        // From the sheets it goes back to the piece.
        press(&mut h, Key::V);
        press(&mut h, Key::Escape);
        assert_eq!(h.state().view, View::Stack);
        // Another piece starts afresh.
        press(&mut h, Key::V);
        click(&mut h, "Another eight");
        let name = drawn(&h).remove(0);
        click(&mut h, &name);
        press(&mut h, Key::V);
        let from = h.state().newest().design();
        let other = Recipe::new(Style::Vortex.id(), 4, um(200_000));
        let doc = made_document(other, false, Wood::PLY).unwrap();
        open(&mut h, Opening::made(doc));
        assert!(!h.state().newest().design().same(&from));
        assert_eq!(h.state().view, View::Stack);
        assert_eq!((h.state().vary.roll, h.state().vary.drawn.len()), (0, 0));
        press(&mut h, Key::V);
        assert!(earlier(&h).is_empty());
    }

    #[test]
    fn the_arrows_and_enter_take_one() {
        let mut h = lace();
        press(&mut h, Key::V);
        let names = drawn(&h);
        press(&mut h, Key::ArrowRight);
        assert_eq!(on(&h).as_ref(), Some(&names[0]));
        press(&mut h, Key::ArrowRight);
        assert_eq!(on(&h).as_ref(), Some(&names[1]));
        // Three to a row, the piece as it is the first of them.
        press(&mut h, Key::ArrowDown);
        assert_eq!(on(&h).as_ref(), Some(&names[4]));
        press(&mut h, Key::ArrowLeft);
        assert_eq!(on(&h).as_ref(), Some(&names[3]));
        press(&mut h, Key::Enter);
        assert_eq!(h.state().view, View::Stack);
        let words = names[3].split_once(": ").unwrap().1;
        assert_eq!(h.state().notices.last(), format!("Variation: {words}"));
    }

    /// Nor does it open under a window, or with Shift or Ctrl held.
    #[test]
    fn v_is_a_letter_while_you_type() {
        let mut h = lace();
        h.get_by_role_and_label(Role::SpinButton, "Size").click();
        h.run_steps(2);
        press(&mut h, Key::V);
        assert_eq!(h.state().view, View::Stack);
        press(&mut h, Key::Escape);
        h.key_press_modifiers(Modifiers::SHIFT, Key::V);
        h.run_steps(3);
        assert_eq!(h.state().view, View::Stack);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
        h.run_steps(3);
        assert!(h.state().windows.top().is_some(), "Preferences");
        press(&mut h, Key::V);
        assert_eq!(h.state().view, View::Stack);
        press(&mut h, Key::Escape);
        press(&mut h, Key::V);
        assert_eq!(h.state().view, View::Variations);
    }

    #[test]
    fn a_newer_ll_studios_piece_is_only_shown() {
        let mut h = lace();
        h.state_mut().work.newer = true;
        press(&mut h, Key::V);
        let was = h.state().newest().design();
        click(&mut h, "Variation 1, starred");
        assert!(h.state().now.document().history.entries.is_empty());
        let name = drawn(&h).remove(0);
        click(&mut h, &name);
        assert!(h.state().newest().design().same(&was));
        let said = h.state().notices.last().to_owned();
        assert!(said.contains("Update LL Studio to change it"), "{said}");
    }

    #[test]
    fn a_caption_has_a_capital() {
        let all = ["another draw", "Cells 14 mm", "épaisseur", ""];
        assert_eq!(
            all.map(capital),
            ["Another draw", "Cells 14 mm", "Épaisseur", ""]
        );
    }

    /// Whatever the room: as large as they'd go, inside it unless they'd be
    /// too small, and never one over another.
    #[test]
    fn the_cards_fill_their_room() {
        let two = 2.0 * PAD;
        for (wide, tall) in [
            (748.0, 780.0),
            (748.0, 660.0),
            (670.0, 370.0),
            (670.0, 254.0),
            (1_900.0, 1_300.0),
            (300.0, 900.0),
            (140.0, 200.0),
        ] {
            for n in [1, 2, 5, 9] {
                let room = vec2(wide, tall);
                let plan = Plan::new(n, room);
                assert!(plan.side >= SIDES.0 && plan.side <= SIDES.1, "{plan:?}");
                assert!(plan.card.x >= plan.side + two);
                let all = plan.size(n);
                assert!(all.x <= wide + 0.5, "{n} in {room:?}: {plan:?}");
                let fits = all.y <= tall + 0.5;
                assert!(fits || plan.side <= SIDES.0, "{n} in {room:?}: {plan:?}");
                let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(wide, all.y.max(tall)));
                let cards = plan.cards(n, area);
                for (k, a) in cards.iter().enumerate() {
                    assert!(area.expand(1.0).contains_rect(*a));
                    assert!(cards[k + 1..].iter().all(|b| !a.shrink(1.0).intersects(*b)));
                }
            }
        }
        // All nine on the page of the smallest window.
        assert!(Plan::new(9, vec2(670.0, 370.0)).size(9).y <= 370.5);
        assert_eq!(Plan::new(9, vec2(748.0, 780.0)).across, 3);
    }
}
