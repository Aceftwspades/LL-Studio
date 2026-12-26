//! The controls every screen is built from (UI_DESIGN §5): boxes for numbers
//! and words, ticks, choices side by side, icon buttons, rows with a label,
//! sections that fold and coloured notices. Each has a name for screen
//! readers and shows the keyboard's focus.

use crate::icon::Icon;
use crate::theme::{self, Colors, colors};
use eframe::egui;
use egui::collapsing_header::CollapsingState;
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Button, Color32, ComboBox, CornerRadius, DragValue, Frame, Galley, Id,
    InnerResponse, Label, Layout, Margin, Rect, Response, RichText, Role, Sense, Stroke,
    StrokeKind, TextEdit, TextStyle, TextWrapMode, Ui, UiBuilder, Vec2, Widget, WidgetInfo,
    WidgetText, vec2,
};
use std::sync::Arc;

/// The width of a row's label.
pub(crate) const LABEL: f32 = 112.0;
/// The icon in a toolbar's button, and beside words.
const TOOL: f32 = 18.0;
pub(crate) const BESIDE: f32 = 16.0;

/// What a notice is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    /// All well.
    Ok,
    /// To know.
    Info,
    /// To look at.
    Warning,
    /// To fix.
    Error,
}

impl Tone {
    pub(crate) fn icon(self) -> Icon {
        match self {
            Self::Ok => Icon::CHECK_CIRCLE,
            Self::Info => Icon::INFO,
            Self::Warning => Icon::WARNING,
            Self::Error => Icon::X_CIRCLE,
        }
    }

    pub(crate) fn color(self, c: &Colors) -> Color32 {
        match self {
            Self::Ok => c.ok,
            Self::Info => c.secondary,
            Self::Warning => c.warning,
            Self::Error => c.error,
        }
    }
}

/// Draws the controls in `add` as boxes to fill in: the field's own ground
/// and an outline.
fn boxed<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let c = colors(ui);
        let w = &mut ui.visuals_mut().widgets;
        for (x, line) in [
            (&mut w.inactive, c.border),
            (&mut w.hovered, c.text),
            (&mut w.open, c.accent[0]),
        ] {
            x.weak_bg_fill = c.field;
            x.bg_stroke = Stroke::new(1.0, line);
        }
        w.active.weak_bg_fill = c.field;
        add(ui)
    })
    .inner
}

/// Lays `add` out in a part of `ui` whose controls are known by `name`
/// alone. egui otherwise counts what came before them, so something that
/// appears above a control takes the drag or the typing away from it.
pub(crate) fn known_by<R>(
    ui: &mut Ui,
    name: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    #[cfg(debug_assertions)]
    known_once(ui, &name);
    let id = ui.scope_id().with(name);
    ui.scope_builder(UiBuilder::new().scope_id(id), add).inner
}

/// Two parts known by one name would take each other's clicks.
#[cfg(debug_assertions)]
fn known_once(ui: &Ui, name: &(impl std::hash::Hash + std::fmt::Debug)) {
    let id = ui.scope_id().with(name);
    let pass = ui.ctx().cumulative_pass_nr();
    let first = ui.data_mut(|d| {
        let key = Id::unique("known by name");
        let (at, seen) = d.get_temp_mut_or_default::<(u64, std::collections::BTreeSet<u64>)>(key);
        if *at != pass {
            *at = pass;
            seen.clear();
        }
        seen.insert(id.value())
    });
    debug_assert!(first, "two parts of a panel are known by {name:?}");
}

/// Lays `add` out and, where there's something to put back, a small button
/// at the end of its line that does: by its name and what it says on hover.
/// Whether that was pressed. `known` is what it's all known by.
pub(crate) fn way_back<R>(
    ui: &mut Ui,
    known: impl std::hash::Hash + std::fmt::Debug,
    back: Option<(&str, &str)>,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let side = BESIDE + 8.0;
    let right = ui.max_rect().right();
    known_by(ui, known, |ui| {
        // A control that's being dragged keeps its width: the button waits
        // for the end of the drag.
        let id = ui.scope_id().with("way back");
        let held = ui.input(|i| i.pointer.any_down());
        let before = ui.data(|d| d.get_temp::<bool>(id));
        let room = before.filter(|_| held).unwrap_or(back.is_some());
        ui.data_mut(|d| d.insert_temp(id, room));
        let got = ui.scope(|ui| {
            if room {
                let less = side + ui.spacing().item_spacing.x;
                ui.set_max_width(ui.available_width() - less);
            }
            add(ui)
        });
        let mut pressed = false;
        if let Some((name, about)) = back.filter(|_| room) {
            let tall = ui.spacing().interact_size.y;
            let line = got.response.rect;
            // A row's label and box are at the top of what may be more.
            let mid = line.top() + line.height().min(tall) / 2.0;
            let at = egui::pos2(right - side / 2.0, mid);
            let at = Rect::from_center_size(at, vec2(side, tall));
            let b = IconButton::new(Icon::ARROW_COUNTER_CLOCKWISE, name)
                .small()
                .color(colors(ui).accent[0]);
            let mut end = ui.new_child(UiBuilder::new().id_salt("button").max_rect(at));
            pressed = end.add(b).tip(about).clicked();
        }
        (got.inner, pressed)
    })
}

/// On or off, with its words beside it.
pub(crate) struct Check<'a> {
    on: &'a mut bool,
    words: &'a str,
    /// What it's called; its words if they're shown.
    name: &'a str,
}

impl<'a> Check<'a> {
    pub(crate) fn new(on: &'a mut bool, words: &'a str) -> Self {
        Self {
            on,
            words,
            name: words,
        }
    }

    /// The box alone, beside what says what it's for; `name` is what screen
    /// readers call it.
    pub(crate) fn bare(on: &'a mut bool, name: &'a str) -> Self {
        Self {
            on,
            words: "",
            name,
        }
    }
}

impl Widget for Check<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let mut r = marked(ui, *self.on, (self.words, self.name), Role::CheckBox);
        if r.clicked() {
            *self.on = !*self.on;
            r.mark_changed();
        }
        r
    }
}

/// One of a list, with its words beside it.
pub(crate) struct Radio<'a>(pub(crate) bool, pub(crate) &'a str);

impl Widget for Radio<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        marked(ui, self.0, (self.1, self.1), Role::RadioButton)
    }
}

/// Words beside a square with a tick in it while they're `on`, or, for one
/// of a list, a circle with a dot; all of it known as `name`.
fn marked(ui: &mut Ui, on: bool, (words, name): (&str, &str), role: Role) -> Response {
    let side = ui.spacing().icon_width;
    let gap = if words.is_empty() { 0.0 } else { 8.0 };
    let room = (ui.available_width() - side - gap).max(40.0);
    let galley =
        WidgetText::from(words).into_galley(ui, Some(TextWrapMode::Wrap), room, TextStyle::Body);
    let size = vec2(
        side + gap + galley.size().x,
        galley.size().y.max(ui.spacing().interact_size.y),
    );
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    // Drawn as the click leaves it.
    let on = if resp.clicked() {
        role == Role::RadioButton || !on
    } else {
        on
    };
    resp.widget_info(|| WidgetInfo::selected(role, ui.is_enabled(), on, name));
    if ui.is_rect_visible(rect) {
        let c = colors(ui);
        let over = resp.hovered();
        let at = Rect::from_min_size(
            egui::pos2(rect.left(), rect.center().y - side / 2.0),
            Vec2::splat(side),
        );
        let p = ui.painter();
        let one_of = role == Role::RadioButton;
        let radius = if one_of { side / 2.0 } else { 4.0 };
        if on {
            p.rect_filled(at, radius, c.accent[usize::from(over)]);
            if one_of {
                p.circle_filled(at.center(), side * 0.2, c.on_accent);
            } else {
                Icon::CHECK.paint(p, at.shrink(1.5), c.on_accent);
            }
        } else {
            let line = Stroke::new(1.0, if over { c.text } else { c.border });
            p.rect(at, radius, c.field, line, StrokeKind::Inside);
        }
        if resp.has_focus() {
            ring(ui, at, if one_of { 8 } else { 4 });
        }
        let words = egui::pos2(at.right() + gap, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(words, galley, c.text);
    }
    resp
}

/// The focus ring round `rect`, with a gap so it also shows on the accent.
fn ring(ui: &Ui, rect: Rect, radius: u8) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        CornerRadius::same(radius + 2),
        Stroke::new(2.0, colors(ui).accent[0]),
        StrokeKind::Outside,
    );
}

/// An icon on its own; `name` is what screen readers call it.
pub(crate) struct IconButton<'a> {
    icon: Icon,
    name: &'a str,
    size: f32,
    on: Option<bool>,
    color: Option<Color32>,
}

impl<'a> IconButton<'a> {
    pub(crate) fn new(icon: Icon, name: &'a str) -> Self {
        Self {
            icon,
            name,
            size: TOOL,
            on: None,
            color: None,
        }
    }

    /// Smaller, for a list's rows.
    pub(crate) fn small(mut self) -> Self {
        self.size = BESIDE;
        self
    }

    /// Stays pressed while `on`.
    pub(crate) fn on(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }

    pub(crate) fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
}

impl Widget for IconButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let side = self.size + 8.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
        resp.widget_info(|| match self.on {
            Some(on) => WidgetInfo::selected(Role::Button, ui.is_enabled(), on, self.name),
            None => WidgetInfo::labeled(Role::Button, ui.is_enabled(), self.name),
        });
        if ui.is_rect_visible(rect) {
            let c = colors(ui);
            let on = self.on == Some(true);
            let v = ui.style().interact(&resp);
            let ground = if resp.is_pointer_button_down_on() {
                c.button[2]
            } else if resp.hovered() {
                c.button[1]
            } else if on {
                c.selection
            } else {
                Color32::TRANSPARENT
            };
            let ink = match self.color {
                Some(k) => k,
                None if on && !resp.hovered() => c.on_selection,
                None if resp.hovered() || resp.has_focus() => c.text,
                None => c.secondary,
            };
            ui.painter().rect_filled(rect, v.corner_radius, ground);
            self.icon
                .paint(ui.painter(), rect.shrink((side - self.size) / 2.0), ink);
            if resp.has_focus() {
                ui.painter().rect_stroke(
                    rect,
                    v.corner_radius,
                    Stroke::new(2.0, c.accent[0]),
                    StrokeKind::Inside,
                );
            }
        }
        resp
    }
}

/// The button for what you most likely want here: one to a screen.
pub(crate) struct Primary<'a>(pub(crate) &'a str);

impl Widget for Primary<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        PrimaryWith(None, self.0).ui(ui)
    }
}

/// [`Primary`] with an icon before its words.
pub(crate) struct PrimaryWith<'a>(pub(crate) Option<Icon>, pub(crate) &'a str);

impl Widget for PrimaryWith<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let c = colors(ui);
        let words = theme::strong(self.1);
        let button = match self.0 {
            Some(i) => Button::new((i.atom(BESIDE), words)),
            None => Button::new(words),
        };
        let resp = ui
            .scope(|ui| {
                let w = &mut ui.visuals_mut().widgets;
                for (x, k) in [
                    (&mut w.inactive, 0),
                    (&mut w.hovered, 1),
                    (&mut w.active, 2),
                ] {
                    x.weak_bg_fill = c.accent[k];
                    x.fg_stroke.color = c.on_accent;
                    x.bg_stroke = Stroke::NONE;
                }
                ui.spacing_mut().button_padding = vec2(14.0, 5.0);
                ui.add(button.min_size(vec2(72.0, 30.0)))
            })
            .inner;
        if resp.has_focus() {
            ring(ui, resp.rect, 6);
        }
        resp
    }
}

/// What a widget says while the pointer rests on it.
pub(crate) trait Tip {
    /// Says `about`. (egui's own `on_hover_text` goes on saying it for as
    /// long as the pointer is where the widget is, whatever has opened over
    /// it.)
    fn tip(self, about: impl Into<egui::WidgetText>) -> Self;
}

impl Tip for Response {
    fn tip(self, about: impl Into<egui::WidgetText>) -> Self {
        let on_top = |r: &Self| r.ctx.rect_contains_pointer(r.layer_id, r.rect);
        if self.is_tooltip_open() && !on_top(&self) {
            return self;
        }
        self.on_hover_text(about)
    }
}

/// How far `r` was dragged since the last frame. Its `drag_delta` has the way
/// the pointer came, too, when it was pressed in the same frame, and never
/// the bit that told a drag from a click.
pub(crate) fn dragged(r: &Response) -> Vec2 {
    if !r.drag_started() {
        return r.drag_delta();
    }
    let ends = r
        .ctx
        .input(|i| i.pointer.press_origin().zip(i.pointer.latest_pos()));
    ends.map_or(Vec2::ZERO, |(from, to)| to - from)
}

/// A bar that lies over `area`, at the middle of its top or bottom edge, as
/// wide as what's in it.
pub(crate) fn floating<R>(
    ui: &mut Ui,
    name: &str,
    area: Rect,
    at: Align2,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    const EDGE: f32 = 10.0;
    let c = colors(ui);
    let id = ui.scope_id().with(name);
    // Where it goes depends on its size: last frame's, and when that has
    // changed, this frame again.
    let last = ui
        .data(|d| d.get_temp::<Vec2>(id))
        .unwrap_or(vec2(area.width() / 2.0, 40.0));
    let place = at.align_size_within_rect(last, area.shrink(EDGE));
    let room = Rect::from_min_max(place.min, area.max - Vec2::splat(EDGE));
    let r = ui.scope_builder(
        UiBuilder::new()
            .id_salt(name)
            .max_rect(room)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            Frame::new()
                .fill(c.raised)
                .stroke(ui.visuals().window_stroke)
                .corner_radius(10)
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::symmetric(6, 5))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        add(ui)
                    })
                    .inner
                })
        },
    );
    let now = r.inner.response.rect.size();
    if (now - last).length() > 0.5 {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_discard("a floating bar changed size");
    }
    r.inner.inner
}

/// How many cards go side by side in `wide`, each at least `least` wide and
/// `gap` from the next.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a few cards to a row"
)]
pub(crate) fn across(wide: f32, (least, gap): (f32, f32)) -> usize {
    ((wide + gap) / (least + gap)).floor().max(1.0) as usize
}

/// Room for `n` cards in rows as wide as there's room ([`across`]), as tall
/// as `tall` says once it's told how wide they are.
#[expect(clippy::cast_precision_loss, reason = "a few rows of a few cards")]
pub(crate) fn grid(
    ui: &mut Ui,
    n: usize,
    (least, gap): (f32, f32),
    tall: impl FnOnce(&Ui, f32) -> f32,
) -> Vec<Rect> {
    let wide = ui.available_width();
    let across = across(wide, (least, gap));
    let each = (wide + gap) / across as f32 - gap;
    let size = vec2(each, tall(ui, each));
    let rows = n.div_ceil(across) as f32;
    let all = vec2(wide, (rows * (size.y + gap) - gap).max(0.0));
    let (all, _) = ui.allocate_exact_size(all, Sense::hover());
    let step = size + Vec2::splat(gap);
    (0..n)
        .map(|k| {
            let at = vec2((k % across) as f32, (k / across) as f32) * step;
            Rect::from_min_size(all.min + at, size)
        })
        .collect()
}

/// `words` on one line, their end left off where they'd be wider than
/// `wide`.
pub(crate) fn elided(
    ui: &Ui,
    words: &str,
    style: &TextStyle,
    ink: Color32,
    wide: f32,
) -> Arc<Galley> {
    let format = TextFormat::simple(style.resolve(ui.style()), ink);
    let mut job = LayoutJob::single_section(words.to_owned(), format);
    job.wrap = TextWrapping {
        max_width: wide,
        max_rows: 1,
        break_anywhere: true,
        ..TextWrapping::default()
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// A number without the noughts it doesn't need, to `decimals` places.
fn trim(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if decimals == 0 {
        return s;
    }
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A shortcut as it's printed on the keys: "Ctrl+,", not "Ctrl+Comma".
pub(crate) fn keys_of(ctx: &egui::Context, keys: &egui::KeyboardShortcut) -> String {
    let told = ctx.format_shortcut(keys);
    let name = keys.logical_key.name();
    match (told.strip_suffix(name), keys.logical_key.symbol_or_name()) {
        (Some(held), sign) if sign != name => format!("{held}{sign}"),
        _ => told,
    }
}

/// `about` over `r`, if there's anything to say.
pub(crate) fn hover(r: Response, about: &str) -> Response {
    if about.is_empty() { r } else { r.tip(about) }
}

/// The number in what was typed into a box that shows `unit`. A comma may
/// stand for the point, and a length can be in inches or centimetres;
/// `None` for anything it can't be sure of.
fn typed(text: &str, unit: &str) -> Option<f64> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| {
            if c == '−' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let end = text.rfind(|c: char| c.is_ascii_digit())? + 1;
    let (number, after) = text.split_at(end);
    let times = match (after, unit.trim()) {
        ("" | ".", _) => 1.0,
        ("in" | "inch" | "inches" | "\"" | "″" | "”", "mm") => 25.4,
        ("cm", "mm") => 10.0,
        (own, unit) if own == unit => 1.0,
        _ => return None,
    };
    let number = match number.split_once(',') {
        None => number.to_owned(),
        // 1,220 or 1,220.5: it only groups the digits.
        Some((whole, rest))
            if rest.contains([',', '.'])
                || rest.len() == 3 && !whole.trim_start_matches('-').starts_with('0') =>
        {
            number.replace(',', "")
        }
        Some(_) => number.replace(',', "."),
    };
    let v = number.parse::<f64>().ok().filter(|v| v.is_finite())?;
    Some(v * times)
}

/// Adds `v`, which shows `unit`: what's typed into it counts once it's
/// left, except with Esc.
fn number_box(ui: &mut Ui, v: DragValue<'_>, unit: &str) -> Response {
    // egui takes a box for just left in two frames, and would take in what
    // was typed in the second, when the Esc is over.
    let id = ui.next_auto_id();
    let mark = id.with("escaped");
    if ui.memory(|m| m.has_focus(id)) {
        ui.data_mut(|d| d.remove::<bool>(mark));
    } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.data_mut(|d| d.insert_temp(mark, true));
    }
    let escaped = ui.data(|d| d.get_temp(mark)).unwrap_or(false);
    let unit = unit.to_owned();
    let v = v
        .update_while_editing(false)
        .custom_parser(move |text| (!escaped).then(|| typed(text, &unit)).flatten());
    ui.add(v)
}

/// A number to drag or type, named by `label`, its box filled as far as it
/// is through its range. `decimals` and the unit say how it's shown.
pub(crate) fn number(
    ui: &mut Ui,
    label: Id,
    about: &str,
    now: &mut f64,
    range: Option<(f64, f64)>,
    (decimals, unit): (usize, &str),
) -> Response {
    let mut about = about.to_owned();
    let mut share = None;
    if let Some((lo, hi)) = range {
        let limits = format!("{} to {}{unit}", trim(lo, decimals), trim(hi, decimals));
        about = [about.as_str(), limits.as_str()].join("\n");
        #[expect(clippy::cast_possible_truncation, reason = "a share, 0 to 1")]
        let through = |lo: f64, hi: f64| ((*now - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
        share = (hi > lo).then(|| through(lo, hi));
    }
    let mut v = DragValue::new(now)
        .suffix(unit)
        .clamp_existing_to_range(false)
        .max_decimals(decimals)
        .custom_formatter(|v, _| trim(v, decimals));
    v = match range {
        Some((lo, hi)) => v.range(lo..=hi).speed(((hi - lo) / 400.0).max(0.01)),
        None => v.speed(0.1),
    };
    hover(ui.gauge(v, unit, share).labelled_by(label), about.trim())
}

/// A number's row, as wide as there's room for: its name with a line about
/// it, its range, and how it's shown; true when it changed.
pub(crate) fn amount(
    ui: &mut Ui,
    (name, about): (&str, &str),
    now: &mut f64,
    range: core::ops::RangeInclusive<f64>,
    shown: (usize, &str),
) -> bool {
    ui.row(name, |ui, id| {
        ui.spacing_mut().interact_size.x = ui.available_width();
        number(
            ui,
            id,
            about,
            now,
            Some((*range.start(), *range.end())),
            shown,
        )
        .changed()
    })
}

/// [`amount`] for something counted.
pub(crate) fn tally(
    ui: &mut Ui,
    words: (&str, &str),
    now: &mut u32,
    range: core::ops::RangeInclusive<u32>,
) -> bool {
    let mut v = f64::from(*now);
    let range = f64::from(*range.start())..=f64::from(*range.end());
    let changed = amount(ui, words, &mut v, range, (0, ""));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "kept in its range"
    )]
    if changed {
        *now = v.round().max(0.0) as u32;
    }
    changed
}

/// What egui's `Ui` can do besides, in the app's own look.
pub(crate) trait Controls {
    /// A number: drag it, or click and type. What's typed counts once it's
    /// all there (Enter, Tab, or a click elsewhere): the 2 of 260 isn't a
    /// size of its own.
    fn num(&mut self, v: DragValue<'_>) -> Response;
    /// [`Self::num`], its box filled as far as the number is through its
    /// limits (`share`, 0 to 1).
    fn gauge(&mut self, v: DragValue<'_>, unit: &str, share: Option<f32>) -> Response;
    /// A box to type words in.
    fn field(&mut self, e: TextEdit<'_>) -> Response;
    /// One from a list.
    fn pick<R>(
        &mut self,
        c: ComboBox<'_>,
        list: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>>;
    /// On or off.
    fn check(&mut self, on: &mut bool, words: &str) -> Response;
    /// One of a list, a line to each: `now` when it's picked; true when it
    /// changed.
    fn one_of<T: PartialEq>(
        &mut self,
        now: &mut T,
        choices: impl IntoIterator<Item = (T, &'static str)>,
    ) -> bool;
    /// One of a few, side by side; true when it changed. Each choice has its
    /// value, icon, name and a line about it.
    fn choose<T: Copy + PartialEq>(
        &mut self,
        now: &mut T,
        choices: &[(T, Option<Icon>, &str, &str)],
    ) -> bool;
    /// A label on the left and its controls on the right, the lefts lined
    /// up from row to row. `add` is given the label's id to name them by.
    /// The controls are known by the label, whatever comes and goes above
    /// them: one that's being dragged or typed in stays so. No two rows of
    /// one `Ui` can have the same label.
    fn row<R>(&mut self, label: &str, add: impl FnOnce(&mut Ui, Id) -> R) -> R;
    /// A part of a panel under a name that folds it away.
    fn section<R>(&mut self, name: &str, open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R>;
    /// A line worth seeing, on a tint of its colour with its icon.
    fn notice(&mut self, tone: Tone, words: impl Into<WidgetText>) -> Response;
}

impl Controls for Ui {
    fn num(&mut self, v: DragValue<'_>) -> Response {
        boxed(self, |ui| number_box(ui, v, ""))
    }

    fn gauge(&mut self, v: DragValue<'_>, unit: &str, share: Option<f32>) -> Response {
        let c = colors(self);
        let under = self.painter().add(egui::Shape::Noop);
        let r = boxed(self, |ui| {
            let w = &mut ui.visuals_mut().widgets;
            for x in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                x.weak_bg_fill = Color32::TRANSPARENT;
            }
            number_box(ui, v, unit)
        });
        // While it's typed in, the box is a text field with its own ground.
        let mut ground = vec![egui::Shape::rect_filled(r.rect, 6.0, c.field)];
        if let Some(share) = share {
            let mut full = r.rect;
            full.set_width(full.width() * share);
            // Its left end is round like the box's, its right end straight.
            let round = CornerRadius {
                nw: 6,
                sw: 6,
                ..CornerRadius::ZERO
            };
            let hue = theme::over(c.field, c.accent[0], 0.28);
            ground.push(egui::Shape::rect_filled(full, round, hue));
        }
        self.painter().set(under, egui::Shape::Vec(ground));
        r
    }

    fn field(&mut self, e: TextEdit<'_>) -> Response {
        boxed(self, |ui| ui.add(e))
    }

    fn pick<R>(
        &mut self,
        c: ComboBox<'_>,
        list: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        boxed(self, |ui| {
            c.truncate()
                .icon(|ui, rect, v, _| {
                    Icon::CARET_DOWN.paint(ui.painter(), rect.shrink(1.0), v.fg_stroke.color);
                })
                .show_ui(ui, list)
        })
    }

    fn check(&mut self, on: &mut bool, words: &str) -> Response {
        self.add(Check::new(on, words))
    }

    fn one_of<T: PartialEq>(
        &mut self,
        now: &mut T,
        choices: impl IntoIterator<Item = (T, &'static str)>,
    ) -> bool {
        let mut changed = false;
        for (to, words) in choices {
            if self.add(Radio(*now == to, words)).clicked() && *now != to {
                *now = to;
                changed = true;
            }
        }
        changed
    }

    fn choose<T: Copy + PartialEq>(
        &mut self,
        now: &mut T,
        choices: &[(T, Option<Icon>, &str, &str)],
    ) -> bool {
        let c = colors(self);
        let before = *now;
        Frame::new()
            .fill(c.field)
            .stroke(Stroke::new(1.0, theme::over(c.field, c.border, 0.5)))
            .corner_radius(7)
            .inner_margin(Margin::same(1))
            .show(self, |ui| {
                // As tall as the other controls, its edges with it.
                ui.spacing_mut().interact_size.y = 22.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    ui.spacing_mut().button_padding = vec2(9.0, 2.0);
                    for (value, icon, name, about) in choices {
                        let on = *now == *value;
                        let b = match icon {
                            Some(i) => Button::selectable(on, (i.atom(BESIDE), *name)),
                            None => Button::selectable(on, *name),
                        };
                        let r = ui.add(b);
                        let r = if about.is_empty() { r } else { r.tip(*about) };
                        if r.clicked() {
                            *now = *value;
                        }
                    }
                });
            });
        *now != before
    }

    fn row<R>(&mut self, label: &str, add: impl FnOnce(&mut Ui, Id) -> R) -> R {
        known_by(self, ("row", label), |ui| {
            ui.horizontal_top(|ui| {
                let size = vec2(LABEL, ui.spacing().interact_size.y);
                let left = Layout::left_to_right(Align::Center);
                let id = ui
                    .allocate_ui_with_layout(size, left, |ui| {
                        ui.set_min_size(size);
                        let words = RichText::new(label).color(colors(ui).secondary);
                        ui.add(Label::new(words).truncate()).id
                    })
                    .inner;
                let room = vec2(ui.available_width(), size.y);
                ui.allocate_ui_with_layout(room, left.with_main_wrap(true), |ui| {
                    // A list or a text box alone takes the whole of its side.
                    ui.spacing_mut().combo_width = room.x;
                    ui.spacing_mut().text_edit_width = room.x;
                    ui.spacing_mut().interact_size.x = 72.0;
                    add(ui, id)
                })
                .inner
            })
            .inner
        })
    }

    fn section<R>(&mut self, name: &str, open: bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let id = self.make_persistent_id(("section", name));
        let mut state = CollapsingState::load_with_default_open(self.ctx(), id, open);
        let size = vec2(self.available_width(), 30.0);
        let (rect, resp) = self.allocate_exact_size(size, Sense::click());
        if resp.clicked() {
            state.toggle(self);
        }
        resp.widget_info(|| WidgetInfo::labeled(Role::DisclosureTriangle, self.is_enabled(), name));
        self.ctx()
            .accesskit_node_builder(resp.id, |node| node.set_expanded(state.is_open()));
        if self.is_rect_visible(rect) {
            let c = colors(self);
            let ink = if resp.hovered() { c.text } else { c.secondary };
            let caret = Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - 7.0),
                Vec2::splat(14.0),
            );
            let icon = if state.openness(self.ctx()) > 0.5 {
                Icon::CARET_DOWN
            } else {
                Icon::CARET_RIGHT
            };
            icon.paint(self.painter(), caret, ink);
            self.painter().text(
                egui::pos2(caret.right() + 6.0, rect.center().y),
                Align2::LEFT_CENTER,
                name,
                TextStyle::Heading.resolve(self.style()),
                c.text,
            );
            if resp.has_focus() {
                self.painter().rect_stroke(
                    rect,
                    6.0,
                    Stroke::new(2.0, c.accent[0]),
                    StrokeKind::Inside,
                );
            }
        }
        let got = state.show_body_unindented(self, |ui| {
            known_by(ui, ("in", name), |ui| {
                let got = add(ui);
                ui.add_space(6.0);
                got
            })
        });
        got.map(|r| r.inner)
    }

    fn notice(&mut self, tone: Tone, words: impl Into<WidgetText>) -> Response {
        let c = colors(self);
        let hue = tone.color(c);
        let under = self.visuals().panel_fill;
        Frame::new()
            .fill(theme::over(under, hue, 0.12))
            .stroke(Stroke::new(1.0, theme::over(under, hue, 0.4)))
            .corner_radius(6)
            .inner_margin(Margin::symmetric(8, 6))
            .show(self, |ui| {
                ui.horizontal_top(|ui| {
                    let (at, _) = ui.allocate_exact_size(Vec2::splat(BESIDE + 1.0), Sense::hover());
                    tone.icon().paint(ui.painter(), at, hue);
                    ui.add(Label::new(words).wrap());
                });
            })
            .response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[derive(Default)]
    struct State {
        on: bool,
        side: u8,
        opened: bool,
        icon: u32,
    }

    #[test]
    fn numbers_are_written_short() {
        let shown = [
            (12.0, 2),
            (2.5, 2),
            (0.0, 1),
            (100.0, 0),
            (60.0, 1),
            (1.25, 1),
        ];
        assert_eq!(
            shown.map(|(v, d)| trim(v, d)),
            ["12", "2.5", "0", "100", "60", "1.2"]
        );
    }

    #[test]
    fn typed_numbers_can_have_a_unit_and_a_comma() {
        for (text, unit, v) in [
            ("260", " mm", Some(260.0)),
            ("260 mm", " mm", Some(260.0)),
            (" 2.5mm ", " mm", Some(2.5)),
            ("12 in", " mm", Some(304.8)),
            ("0.5\"", " mm", Some(12.7)),
            ("1″", " mm", Some(25.4)),
            ("30 cm", " mm", Some(300.0)),
            ("2,5", " mm", Some(2.5)),
            ("0,125", " mm", Some(0.125)),
            ("1,220", " mm", Some(1_220.0)),
            ("1,220.5", " mm", Some(1_220.5)),
            ("−20", "°", Some(-20.0)),
            ("80%", "%", Some(80.0)),
            ("7.", "", Some(7.0)),
            // Not sure what's meant: left as it was.
            ("12 in", "°", None),
            ("3 kg", " mm", None),
            ("1/8", " mm", None),
            ("inf", " mm", None),
            ("", " mm", None),
        ] {
            let read = typed(text, unit);
            let same = match (read, v) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-9,
                (a, b) => a.is_none() && b.is_none(),
            };
            assert!(same, "{text:?} in a box of {unit:?}: {read:?}");
        }
    }

    #[test]
    fn esc_leaves_a_number_as_it_was() {
        let mut h = Harness::builder().with_size([400.0, 300.0]).build_ui_state(
            |ui, size: &mut f64| {
                theme::install(ui.ctx());
                amount(ui, ("Size", ""), size, 50.0..=400.0, (0, " mm"));
            },
            160.0,
        );
        h.run();
        let mut enter = |digits: &str, with: egui::Key| {
            h.get_by_role_and_label(egui::Role::SpinButton, "Size")
                .click();
            h.run();
            h.event(egui::Event::Text(digits.to_owned()));
            h.run();
            h.key_press(with);
            h.run_steps(6);
            *h.state()
        };
        let sizes = [
            enter("220", egui::Key::Escape),
            enter("200", egui::Key::Enter),
            enter("90", egui::Key::Escape),
            enter("10 in", egui::Key::Enter),
            enter("90", egui::Key::Tab),
        ];
        assert_eq!(
            sizes.map(|v| format!("{v:.1}")),
            ["160.0", "200.0", "200.0", "254.0", "90.0"]
        );
    }

    #[test]
    fn controls_answer_to_their_words() {
        let mut h = Harness::builder().with_size([400.0, 300.0]).build_ui_state(
            |ui, s: &mut State| {
                theme::install(ui.ctx());
                ui.check(&mut s.on, "Micro-tabs");
                ui.choose(
                    &mut s.side,
                    &[
                        (0, Some(Icon::STACK), "Spaced", ""),
                        (1, None, "Glued", "Face to face"),
                    ],
                );
                s.opened = ui
                    .section("Lights", false, |ui| ui.label("inside"))
                    .is_some();
                if ui.add(IconButton::new(Icon::TRASH, "Delete")).clicked() {
                    s.icon += 1;
                }
                ui.row("Size", |ui, id| {
                    ui.num(DragValue::new(&mut s.icon)).labelled_by(id);
                });
                ui.notice(Tone::Warning, "Two notes to look at");
            },
            State::default(),
        );
        h.run();
        h.get_by_label("Micro-tabs").click();
        h.get_by_label("Glued").click();
        h.get_by_label("Delete").click();
        h.get_by_label("Lights").click();
        h.run();
        let s = h.state();
        assert!(s.on && s.opened);
        assert_eq!((s.side, s.icon), (1, 1));
        h.get_by_label("inside");
        h.get_by_label("Two notes to look at");
        assert!(h.query_all_by_label("Size").count() >= 1);
    }
}
