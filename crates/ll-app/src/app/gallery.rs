//! The styles as pictures, in groups, with a box to find one by a word
//! (UI_DESIGN §4.2). The arrow keys go from picture to picture, and typing
//! goes to the box, whether or not it was clicked first.

use super::Style;
use super::pictures::{Of, Pictures};
use crate::controls::{Controls, IconButton, elided, grid};
use crate::icon::Icon;
use crate::theme::{self, colors, over};
use eframe::egui;
use egui::{
    Align2, EventFilter, Id, Key, Margin, Modifiers, Rect, Response, Role, Sense, Stroke,
    StrokeKind, TextEdit, TextStyle, Ui, Vec2, WidgetInfo, pos2, vec2,
};

/// Every style once, by what it's like.
const GROUPS: [(&str, &[Style]); 5] = [
    (
        "Mandalas",
        &[
            Style::Lace,
            Style::Rosette,
            Style::Islamic,
            Style::Guilloche,
            Style::Voronoi,
            Style::Sunflower,
            Style::Apollonian,
            Style::Quasicrystal,
            Style::Folk,
            Style::Tracery,
            Style::Deco,
            Style::Aligned,
            Style::Ornament,
        ],
    ),
    (
        "Weaves and tilings",
        &[
            Style::Knot,
            Style::Kolam,
            Style::Maze,
            Style::Kumiko,
            Style::Hyperbolic,
            Style::Isohedral,
            Style::RegionFill,
        ],
    ),
    (
        "Nature",
        &[
            Style::Growth,
            Style::Reaction,
            Style::Lsystem,
            Style::Ripple,
            Style::Chladni,
        ],
    ),
    (
        "Depth and illusion",
        &[
            Style::Vortex,
            Style::Doyle,
            Style::Julia,
            Style::Fractal,
            Style::Moire,
            Style::OpArt,
            Style::Bokeh,
            Style::Shape,
        ],
    ),
    (
        "Scenes and pictures",
        &[Style::Landscape, Style::Topo, Style::Photo],
    ),
];

/// Other words that find a style.
const fn also(style: Style) -> &'static str {
    match style {
        Style::Lace => "web net doily",
        Style::Rosette => "flower rose petals",
        Style::Islamic => "girih moroccan geometric arabic tile",
        Style::Guilloche => "wave rope spirograph",
        Style::Voronoi => "bubbles foam honeycomb giraffe",
        Style::Sunflower => "fibonacci golden angle flower seeds phyllotaxis",
        Style::Apollonian => "bubbles gasket round",
        Style::Quasicrystal => "penrose geometric stars",
        Style::Folk => "flower wycinanki papercut paper cut",
        Style::Tracery => "church cathedral stained glass gothic",
        Style::Deco => "fan sunburst gatsby",
        Style::Aligned => "glued flat straight simple",
        Style::Ornament => "christmas snowflake bauble gift tree small",
        Style::Knot => "irish celtic braid interlace weave",
        Style::Kolam => "rangoli dots indian",
        Style::Maze => "labyrinth puzzle",
        Style::Kumiko => "asanoha hexagon japan lattice grid star",
        Style::Hyperbolic => "poincare disk circle limit",
        Style::Isohedral => "tessellation tile puzzle",
        Style::RegionFill => "doodle patches parts",
        Style::Growth => "tree branch root coral leaves plant",
        Style::Reaction => "turing brain coral zebra stripes",
        Style::Lsystem => "tree branch fern plant forest",
        Style::Ripple => "water pond drops waves",
        Style::Chladni => "sound vibration music cymatics",
        Style::Vortex => "spiral tunnel twist hexagon",
        Style::Doyle => "spiral shell holes round",
        Style::Julia => "fractal swirl mandelbrot",
        Style::Fractal => "sierpinski carpet square",
        Style::Moire => "lines stripes illusion",
        Style::OpArt => "optical checker illusion chess",
        Style::Bokeh => "halftone dots light lamp",
        Style::Shape => "formula heart star outline",
        Style::Landscape => "mountain sea sun forest bird scene",
        Style::Topo => "map island terrain height contour",
        Style::Photo => "picture portrait face dog cat",
    }
}

/// Between pictures.
const GAP: f32 = 8.0;
/// How narrow a card gets.
const LEAST: f32 = 116.0;
/// Under its picture: its name.
const NAME: f32 = 24.0;

/// What's looked for, and what to bring into view.
#[derive(Default)]
pub(super) struct Gallery {
    find: String,
    /// Bring the chosen one into view.
    reveal: bool,
}

/// Which way an arrow goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Way {
    pub(super) const KEYS: [(Key, Self); 4] = [
        (Key::ArrowLeft, Self::Left),
        (Key::ArrowRight, Self::Right),
        (Key::ArrowUp, Self::Up),
        (Key::ArrowDown, Self::Down),
    ];
}

impl Gallery {
    /// Shows the chosen one next, whatever was looked for.
    pub(super) fn reveal(&mut self) {
        self.find.clear();
        self.reveal = true;
    }

    /// Shows every style again; false when it does already.
    pub(super) fn show_all(&mut self) -> bool {
        let searched = !self.find.is_empty();
        if searched {
            self.reveal();
        }
        searched
    }

    /// The styles, group by group. When one's looked for, those that match,
    /// without their groups: the ones it's in the name of come first.
    fn found(&self) -> Vec<(&'static str, Vec<Style>)> {
        let words = self.find.to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        if words.is_empty() {
            return GROUPS.iter().map(|(g, s)| (*g, s.to_vec())).collect();
        }
        let has = |text: &str| {
            let text = text.to_lowercase();
            words.iter().all(|w| text.contains(w))
        };
        let (mut named, mut other) = (Vec::new(), Vec::new());
        for (group, styles) in GROUPS {
            for &s in styles {
                if has(s.name()) {
                    named.push(s);
                } else if has(&[s.name(), s.id(), s.about(), also(s), group].join(" ")) {
                    other.push(s);
                }
            }
        }
        named.append(&mut other);
        if named.is_empty() {
            return Vec::new();
        }
        vec![("", named)]
    }

    /// Chooses `to` and shows it.
    fn go(&mut self, style: &mut Style, to: Style) {
        *style = to;
        self.reveal = true;
    }

    /// The box to find a style by a word. Typing goes to it while nothing
    /// else has the keyboard (`free`).
    pub(super) fn search(&mut self, ui: &mut Ui, style: &mut Style, free: bool) {
        let id = Id::unique("find_style");
        let focus = ui.memory(egui::Memory::focused);
        let typed = ui.input(|i| {
            let word = |e: &egui::Event| matches!(e, egui::Event::Text(t) if !t.trim().is_empty());
            i.events.iter().any(word)
        });
        if free && typed && (focus.is_none() || focus == Some(card_id(*style))) {
            // What's typed is a new search, not the end of the last one.
            self.find.clear();
            ui.memory_mut(|m| m.request_focus(id));
        }
        let first = self.found().first().and_then(|(_, s)| s.first().copied());
        // Down goes from the box to the pictures.
        if focus == Some(id) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
            ui.memory_mut(|m| m.surrender_focus(id));
            if let Some(s) = first {
                self.go(style, s);
            }
        }
        let e = TextEdit::singleline(&mut self.find)
            .id(id)
            .hint_text("Find a style")
            .margin(Margin {
                left: 28,
                right: 28,
                top: 5,
                bottom: 5,
            })
            .desired_width(f32::INFINITY);
        let r = ui.field(e);
        ui.ctx()
            .accesskit_node_builder(id, |n| n.set_label("Find a style"));
        let c = colors(ui);
        let glass = Rect::from_center_size(
            pos2(r.rect.left() + 15.0, r.rect.center().y),
            Vec2::splat(15.0),
        );
        Icon::MAGNIFYING_GLASS.paint(ui.painter(), glass, c.secondary);
        if !self.find.is_empty() {
            let at = Rect::from_center_size(
                pos2(r.rect.right() - 15.0, r.rect.center().y),
                Vec2::splat(22.0),
            );
            let x = ui.put(at, IconButton::new(Icon::X, "Show every style").small());
            if x.on_hover_text("Show every style").clicked() {
                self.reveal();
            }
        }
        if r.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.reveal();
            } else if ui.input(|i| i.key_pressed(Key::Enter))
                && let Some(s) = first
            {
                // The one that's chosen, if that's among them.
                let here = self.found().iter().any(|(_, s)| s.contains(style));
                let to = if here { *style } else { s };
                self.go(style, to);
            }
        }
    }

    /// The pictures; `style` is the chosen one. The arrow keys go from one
    /// to the next while nothing else has the keyboard (`free`).
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        pictures: &mut Pictures,
        style: &mut Style,
        free: bool,
    ) {
        let mut places: Vec<(Style, Rect)> = Vec::new();
        let mut picked = None;
        let found = self.found();
        if found.is_empty() {
            ui.add_space(12.0);
            ui.weak(format!("No style matches “{}”.", self.find.trim()));
            ui.add_space(4.0);
            if ui.button("Show every style").clicked() {
                self.reveal();
            }
        }
        ui.spacing_mut().item_spacing.y = GAP;
        for (group, styles) in found {
            ui.add_space(6.0);
            if !group.is_empty() {
                ui.label(theme::strong(group));
            }
            let at = grid(ui, styles.len(), (LEAST, GAP), |_, w| w + NAME);
            for (s, at) in styles.into_iter().zip(at) {
                places.push((s, at));
                if card(ui, pictures, (s, at), s == *style).clicked() {
                    picked = Some(s);
                }
            }
        }
        if let Some(s) = picked {
            *style = s;
        }
        let focus = ui.memory(egui::Memory::focused);
        let on_card = focus == Some(card_id(*style));
        if on_card {
            keep_arrows(ui, card_id(*style));
        }
        if free && (focus.is_none() || on_card) {
            for (key, way) in Way::KEYS {
                if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key))
                    && let Some(to) = beside(&places, *style, way)
                {
                    self.go(style, to);
                    if on_card {
                        ui.memory_mut(|m| m.request_focus(card_id(to)));
                    }
                    ui.ctx().request_repaint();
                }
            }
        }
        if self.reveal
            && let Some((_, at)) = places.iter().find(|p| p.0 == *style)
        {
            self.reveal = false;
            // With the name of its group, when it's in the first row.
            let at = Rect::from_min_max(at.min - vec2(0.0, 34.0), at.max + vec2(0.0, GAP));
            ui.scroll_to_rect_animation(at, None, egui::style::ScrollAnimation::none());
        }
    }
}

pub(super) fn card_id(style: Style) -> Id {
    Id::unique(("style", style.id()))
}

/// The arrows are for the pictures while the one called `id` has the
/// keyboard, not for going to whatever stands beside it.
pub(super) fn keep_arrows(ui: &Ui, id: Id) {
    let arrows = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..EventFilter::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
}

/// The picture `way` from `from`: left and right as in reading, up and down
/// to the nearest in the next row.
pub(super) fn beside<T: Copy + PartialEq>(places: &[(T, Rect)], from: T, way: Way) -> Option<T> {
    let Some(k) = places.iter().position(|p| p.0 == from) else {
        // The chosen one isn't shown: any arrow starts at the first.
        return places.first().map(|p| p.0);
    };
    let here = places[k].1;
    match way {
        Way::Left => places.get(k.checked_sub(1)?).map(|p| p.0),
        Way::Right => places.get(k + 1).map(|p| p.0),
        Way::Up | Way::Down => {
            let past = |r: &Rect| {
                if way == Way::Down {
                    r.top() - here.top()
                } else {
                    here.top() - r.top()
                }
            };
            let next = places.iter().filter(|p| past(&p.1) > 1.0);
            let off = |r: &Rect| (r.left() - here.left()).abs();
            next.min_by(|a, b| {
                let (a, b) = (&a.1, &b.1);
                past(a).total_cmp(&past(b)).then(off(a).total_cmp(&off(b)))
            })
            .map(|p| p.0)
        }
    }
}

/// A style's picture with its name under it.
fn card(ui: &Ui, pictures: &mut Pictures, (style, rect): (Style, Rect), chosen: bool) -> Response {
    // Tab goes to the chosen one, and the arrows on from there.
    let sense = if chosen { Sense::click() } else { Sense::CLICK };
    let r = ui.interact(rect, card_id(style), sense);
    r.widget_info(|| {
        WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), chosen, style.name())
    });
    if ui.is_rect_visible(rect) {
        let c = colors(ui);
        let p = ui.painter();
        if chosen {
            p.rect_filled(rect, 8.0, over(c.raised, c.accent[0], 0.16));
        } else if r.hovered() {
            p.rect_filled(rect, 8.0, over(c.raised, c.text, 0.07));
        }
        let side = rect.width() - 10.0;
        let picture = Rect::from_min_size(rect.min + vec2(5.0, 4.0), Vec2::splat(side));
        pictures.show(ui, &Of::Style(style.id()), 0, picture);
        let ink = if chosen || r.hovered() {
            c.text
        } else {
            c.secondary
        };
        let room = rect.width() - 6.0;
        let name = elided(ui, style.name(), &TextStyle::Small, ink, room);
        let at = pos2(rect.center().x, rect.bottom() - NAME * 0.5 - 1.0);
        let at = Align2::CENTER_CENTER.anchor_size(at, name.size());
        ui.painter().galley(at.min, name, ink);
        if chosen {
            let line = Stroke::new(if r.has_focus() { 3.0 } else { 2.0 }, c.accent[0]);
            ui.painter()
                .rect_stroke(rect, 8.0, line, StrokeKind::Inside);
        }
    }
    r.on_hover_text(style.about())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_style_is_in_one_group() {
        let all: Vec<&str> = GROUPS
            .iter()
            .flat_map(|g| g.1.iter().map(|s| s.id()))
            .collect();
        let each: BTreeSet<&str> = all.iter().copied().collect();
        assert_eq!(all.len(), Style::ALL.len());
        assert_eq!(each, Style::ALL.iter().map(|s| s.id()).collect());
    }

    fn found(words: &str) -> Vec<Style> {
        let g = Gallery {
            find: words.to_owned(),
            reveal: false,
        };
        g.found().into_iter().flat_map(|(_, s)| s).collect()
    }

    #[test]
    fn a_style_is_found_by_the_words_for_it() {
        assert_eq!(found("").len(), Style::ALL.len());
        assert_eq!(found("  ").len(), Style::ALL.len());
        for (words, style) in [
            ("leaf", Style::Growth),
            ("guilloche", Style::Guilloche),
            ("Guilloché", Style::Guilloche),
            ("japanese", Style::Kumiko),
            ("christmas", Style::Ornament),
            ("cathedral", Style::Tracery),
            ("portrait", Style::Photo),
            ("mount", Style::Landscape),
            ("paper cut", Style::Folk),
        ] {
            assert!(found(words).contains(&style), "{words}");
        }
        // The style with the word in its name, before those it's only said
        // of.
        assert_eq!(found("leaf")[0], Style::Growth);
        assert!(found("leaf").len() > 1);
        assert_eq!(found("star")[0], Style::Islamic);
        // Every word has to match, in any order.
        assert!(found("spiral shell").contains(&Style::Doyle));
        assert!(found("shell spiral").contains(&Style::Doyle));
        assert!(!found("spiral portrait").contains(&Style::Doyle));
        // A group's name finds all of it.
        assert_eq!(found("scenes").len(), 3);
        assert!(found("hologram").is_empty());
    }

    /// Two groups, of five and two, three to a row.
    fn places() -> Vec<(Style, Rect)> {
        let mut out = Vec::new();
        for (k, s) in Style::ALL.into_iter().take(7).enumerate() {
            let (row, column) = if k < 5 { (k / 3, k % 3) } else { (2, k - 5) };
            let gap = if row == 2 { 30.0 } else { 0.0 };
            #[expect(clippy::cast_precision_loss, reason = "a few cards")]
            let at = pos2(column as f32 * 100.0, row as f32 * 120.0 + gap);
            out.push((s, Rect::from_min_size(at, vec2(92.0, 112.0))));
        }
        out
    }

    #[test]
    fn the_arrows_go_to_the_nearest_picture() {
        let p = places();
        let from = |k: usize, way: Way| {
            let to = beside(&p, p[k].0, way)?;
            p.iter().position(|x| x.0 == to)
        };
        // As in reading, over the ends of the rows and the groups.
        assert_eq!(from(0, Way::Left), None);
        assert_eq!(from(2, Way::Right), Some(3));
        assert_eq!(from(4, Way::Right), Some(5));
        assert_eq!(from(6, Way::Right), None);
        assert_eq!(from(5, Way::Left), Some(4));
        // Straight down, or to the last one where the row is shorter.
        assert_eq!(from(1, Way::Down), Some(4));
        assert_eq!(from(2, Way::Down), Some(4));
        assert_eq!(from(3, Way::Down), Some(5));
        assert_eq!(from(5, Way::Down), None);
        assert_eq!(from(6, Way::Up), Some(4));
        assert_eq!(from(1, Way::Up), None);
        // One that isn't shown: the arrows start at the first.
        assert_eq!(beside(&p, Style::Photo, Way::Down), Some(p[0].0));
        assert_eq!(beside(&[], Style::Photo, Way::Down), None);
    }
}
