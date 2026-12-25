//! The New piece window (UI_DESIGN §4.2): the styles as pictures on the
//! left; on the right the piece itself, live, over what there is to choose
//! about it. Opened from Home, the Project menu and Ctrl N; dropping a
//! photo or an SVG on the window opens it with that file filled in.

use super::document::{Opening, Want};
use super::pictures::{self, Of};
use super::preview::Preview;
use super::tools::file_row;
use super::wood::sheet_words;
use super::{App, Style, cost, made_document, scrolled, stain_for, stock, um};
use crate::controls::{Controls, Primary, Tone, amount, floating, tally};
use crate::theme::{self, colors};
use crate::{dialogs, io};
use eframe::egui;
use egui::{
    Align2, ComboBox, Frame, Key, Label, Margin, Rect, RichText, ScrollArea, Sense, Stroke, Ui,
    UiBuilder, Vec2, pos2, vec2,
};
use ll_gen::photo::{DEPTH_DETAIL, PHOTO_MAX, with_depth, with_subject};
use ll_gen::recipe::Wood;
use ll_gen::texture::Kind;
use ll_gen::topo::Heights;
use ll_model::project::Document;
use ll_model::recipe::Recipe;
use std::path::Path;
use std::sync::Arc;

/// The sizes a new piece can have, in mm: an ornament's small.
pub(super) fn sizes(style: Style) -> core::ops::RangeInclusive<i32> {
    if style == Style::Ornament {
        50..=150
    } else {
        120..=290
    }
}

/// What a new piece is cut to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Round,
    /// Upright, 3 to 4.
    Rectangle,
    /// The largest closed shape in an SVG.
    Drawing,
}

/// A photo's subject: how likely each spot is part of it. (The same mask
/// only if it's the very same: they're a quarter of a million numbers.)
#[derive(Clone, Debug)]
pub(super) struct Mask(pub(super) Arc<Heights>);

impl PartialEq for Mask {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What a new piece starts from. All of it is as it was picked: looking at a
/// style that goes no further than four layers doesn't make the next one's
/// four ([`New::measures`]).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct New {
    pub(super) style: Style,
    pub(super) mm: i32,
    /// Of wood: a diffuser comes on top.
    pub(super) layers: u32,
    pub(super) shape: Shape,
    /// The file its shape is in, and the one its photo is.
    pub(super) drawing: String,
    pub(super) photo: String,
    /// The photo laid out by how near things are (`ll_io::depth`).
    pub(super) depth: bool,
    /// What a photo is of, picked in the Subject window: that photo's path,
    /// and the mask.
    pub(super) subject: Option<(String, Mask)>,
    pub(super) glued: bool,
    pub(super) backlit: bool,
    pub(super) dots: bool,
    pub(super) texture: Option<Kind>,
}

impl Default for New {
    fn default() -> Self {
        Self {
            style: Style::Lace,
            mm: 260,
            layers: 5,
            shape: Shape::Round,
            drawing: String::new(),
            photo: String::new(),
            depth: false,
            subject: None,
            glued: false,
            backlit: false,
            dots: false,
            texture: None,
        }
    }
}

impl New {
    /// Its size in mm and its layers of wood: as picked, or the nearest its
    /// style goes to.
    pub(super) fn measures(&self) -> (i32, u32) {
        let mm = sizes(self.style);
        let (layers, _) = self.style.wooden_layers(self.backlit);
        (
            self.mm.clamp(*mm.start(), *mm.end()),
            self.layers.clamp(*layers.start(), *layers.end()),
        )
    }

    /// One layer has nothing to hold together, light or engrave behind it.
    fn single(&self) -> bool {
        self.style == Style::Ornament
    }

    /// Making it takes a few seconds: how near everything in the photo is
    /// has to be estimated first.
    fn slow(&self) -> bool {
        self.style == Style::Photo && self.depth && !self.photo.trim().is_empty()
    }
}

/// Why there's no piece.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Problem {
    /// There's something to choose first.
    Missing(&'static str),
    Wrong(String),
}

impl From<String> for Problem {
    fn from(e: String) -> Self {
        Self::Wrong(e)
    }
}

/// A file as it was at that time.
type Stamp = (String, u64);

fn stamp(path: &str) -> Stamp {
    (path.to_owned(), io::modified_ms(Path::new(path)))
}

/// What's been read for the last piece: reading a photo, or estimating its
/// depth, takes longer than everything else about the next.
#[derive(Default)]
pub(super) struct Kept {
    light: Option<(Stamp, Heights)>,
    depth: Option<(Stamp, Heights)>,
    drawing: Option<((Stamp, i32), Arc<ll_model::recipe::Shape>)>,
}

/// What `slot` holds for `key`, read now if it's something else's.
fn kept<K: PartialEq, T>(
    slot: &mut Option<(K, T)>,
    key: K,
    read: impl FnOnce() -> Result<T, String>,
) -> Result<&T, String> {
    if slot.as_ref().is_none_or(|(k, _)| *k != key) {
        *slot = Some((key, read()?));
    }
    slot.as_ref()
        .map(|(_, v)| v)
        .ok_or_else(|| "It couldn't be kept.".to_owned())
}

impl Kept {
    /// The photo, laid out in depth.
    fn photo(&mut self, new: &New) -> Result<Arc<str>, Problem> {
        let path = new.photo.trim();
        if path.is_empty() {
            return Err(Problem::Missing(
                "Choose a photo first, or drop one on the window.",
            ));
        }
        let at = stamp(path);
        let mut photo = kept(&mut self.light, at.clone(), || {
            let bytes = io::read_bytes(path)?;
            let (w, h, v) = ll_io::photo::brightness(&bytes).map_err(|e| format!("{path}: {e}"))?;
            Heights::from_samples(w, h, v, PHOTO_MAX)
                .ok_or_else(|| format!("{path}: the picture is too small"))
        })?
        .clone();
        if new.depth {
            let depth = kept(&mut self.depth, at, || photo_depth(path))?;
            photo = with_depth(&photo, depth, DEPTH_DETAIL);
        }
        if let Some((p, mask)) = &new.subject
            && p == path
        {
            photo = with_subject(&photo, &mask.0);
        }
        Ok(photo.encode().into())
    }

    /// The shape in the drawing at `path`, `mm` along its longer side.
    fn drawing(&mut self, path: &str, mm: i32) -> Result<Arc<ll_model::recipe::Shape>, Problem> {
        let path = path.trim();
        if path.is_empty() {
            return Err(Problem::Missing(
                "Choose a drawing (.svg) first, or drop one on the window.",
            ));
        }
        let size = mm * 1_000;
        let shape = kept(&mut self.drawing, (stamp(path), mm), || {
            let text = io::read_text(path)?;
            let ((points, w, h), regions) = ll_io::svg_import::silhouette_regions(&text, size)
                .map_err(|e| format!("{path}: {e}"))?;
            Ok(Arc::new(ll_model::recipe::Shape {
                points,
                w: um(w),
                h: um(h),
                regions,
                at: um(size),
            }))
        })?;
        Ok(Arc::clone(shape))
    }
}

/// The depth of the photo at `path` (near 1), estimated by the model that
/// comes with the install (`ll_io::depth`).
fn photo_depth(path: &str) -> Result<Heights, String> {
    use ll_io::depth;
    let places = depth::default_locations();
    let model = depth::find(&places).ok_or_else(|| {
        format!(
            "Depth planes need the depth model ({}), which comes with the install, and it wasn't found beside LL Studio. Reinstall, or put the file in {}.",
            depth::MODEL_FILE,
            places
                .last()
                .and_then(|p| p.parent())
                .map_or_else(|| "the models folder".to_owned(), |p| p.display().to_string())
        )
    })?;
    let net = depth::Model::load(&model)?;
    let bytes = io::read_bytes(path)?;
    let (w, h, px) = ll_io::photo::rgb(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let (n, d) = net.depth(w, h, &px)?;
    Heights::from_levels(n, n, d, PHOTO_MAX).ok_or_else(|| "the depth came back empty".to_owned())
}

/// The piece that `new` describes, in `wood`; or why there's none.
pub(super) fn make(new: &New, wood: Wood, kept: &mut Kept) -> Result<Document, Problem> {
    let (mm, layers) = new.measures();
    let many = !new.single();
    let photo = if new.style == Style::Photo {
        Some(kept.photo(new)?)
    } else {
        None
    };
    let shape = if new.shape == Shape::Drawing {
        Some(kept.drawing(&new.drawing, mm)?)
    } else {
        None
    };
    // A diffuser takes a layer's place.
    let (_, more) = new.style.wooden_layers(new.backlit);
    let recipe = Recipe {
        rect: new.shape == Shape::Rectangle,
        backlit: many && new.backlit,
        dots: many && new.dots,
        texture: new.texture.filter(|_| many).map(|t| t.name().to_owned()),
        shape,
        photo,
        ..Recipe::new(new.style.id(), layers + more, um(mm * 1_000))
    };
    made_document(recipe, many && new.glued, wood)
        .ok_or_else(|| Problem::Wrong("That picture couldn't be read.".to_owned()))
}

impl App {
    /// The window's body, all of it: its columns scroll on their own.
    pub(super) fn new_piece_body(&mut self, ui: &mut Ui) {
        let free = self.keys_free();
        self.enter_creates(ui, free);
        let all = ui.max_rect();
        // (No narrower than its widest row, the shapes.)
        let beside = (all.width() * 0.4).clamp(376.0, 430.0);
        let (styles, piece) = all.split_left_right_at_x(all.right() - beside);
        let c = colors(ui);
        let ink = Stroke::new(1.0, theme::over(c.raised, c.line, 0.8));
        ui.painter().vline(piece.left(), all.y_range(), ink);
        ui.scope_builder(UiBuilder::new().max_rect(styles), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 16,
                    top: 12,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    self.gallery.search(ui, &mut self.new.style, free);
                });
            ScrollArea::vertical()
                .id_salt("styles")
                .auto_shrink(false)
                .show(ui, |ui| {
                    // The bar has a strip of its own beside them.
                    let margin = Margin {
                        left: 16,
                        right: 6,
                        top: 0,
                        bottom: 14,
                    };
                    Frame::new().inner_margin(margin).show(ui, |ui| {
                        let (all, style) = (&mut self.pictures, &mut self.new.style);
                        self.gallery.show(ui, all, style, free);
                    });
                });
        });
        ui.scope_builder(UiBuilder::new().max_rect(piece), |ui| {
            let tall = (piece.height() * 0.46).clamp(140.0, piece.width());
            let mut picture = piece;
            picture.min.x += 1.0;
            picture.set_height(tall);
            self.new_picture(ui, picture);
            let rest = Rect::from_min_max(pos2(piece.left() + 1.0, picture.bottom()), piece.max);
            ui.scope_builder(UiBuilder::new().max_rect(rest), |ui| {
                scrolled(ui, "new_settings", |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    self.new_facts(ui);
                    ui.add_space(6.0);
                    self.new_settings(ui);
                });
            });
        });
    }

    /// Enter makes the piece, unless whatever has the keyboard has its own
    /// use for it: it ends a number that's being typed, or presses a button.
    fn enter_creates(&mut self, ui: &Ui, free: bool) {
        let focus = ui.memory(egui::Memory::focused);
        let ours = focus.is_none() || focus == Some(super::gallery::card_id(self.new.style));
        if free
            && ours
            && ui.input(|i| i.key_pressed(Key::Enter))
            && let Some(p) = &mut self.preview
        {
            p.want();
        }
    }

    /// The piece itself, kept up with what's chosen. Until there's anything
    /// of it to see, its style's own picture.
    fn new_picture(&mut self, ui: &mut Ui, rect: Rect) {
        let ground = colors(ui).canvas;
        ui.painter().rect_filled(rect, 0.0, ground);
        let ctx = ui.ctx().clone();
        let (wood, limits) = (self.usual_walls(), self.usual_limits());
        let style = self.new.style;
        let asking = self.work.asking.is_some();
        let preview = self.preview.get_or_insert_with(|| Preview::new(&ctx));
        // (Not while there's a question over it: the answer may put it away.)
        if !asking {
            preview.follow(&self.new, wood, limits, &ctx);
        }
        let n = preview
            .piece()
            .map_or(0, |p| p.0.project.piece.layers.len());
        let stock = self.usual_stock(n, stain_for(style));
        let tones = stock.map_or_else(Vec::new, |s| stock::tones(&s));
        let (thickness, along_x) = (self.thickness(), !self.shell.grain_y);
        let missing = match &self.preview {
            Some(p) => {
                let gpu = (&mut self.preview_gpu, self.render_state.as_ref());
                let seen =
                    p.is_of(style) && p.show(ui, gpu, (rect, ground), &tones, (thickness, along_x));
                if !seen {
                    self.pictures.show(ui, &Of::Style(style.id()), 0, rect);
                }
                if p.working() {
                    let at = Rect::from_center_size(
                        rect.right_top() + vec2(-20.0, 20.0),
                        Vec2::splat(18.0),
                    );
                    ui.put(at, egui::Spinner::new().size(18.0))
                        .on_hover_text("Working it out");
                }
                matches!(p.problem(), Some(Problem::Missing(_)))
            }
            None => false,
        };
        if missing && dialogs::SYSTEM {
            let (words, want) = if style == Style::Photo && self.new.photo.trim().is_empty() {
                ("Choose a photo…", Want::Photo)
            } else {
                ("Choose a drawing…", Want::Shape)
            };
            let pressed = floating(ui, "choose_file", rect, Align2::CENTER_BOTTOM, |ui| {
                ui.button(words).clicked()
            });
            if pressed {
                self.want_file(want);
            }
        }
    }

    /// The style in words, and what the piece takes to make.
    fn new_facts(&mut self, ui: &mut Ui) {
        let c = colors(ui);
        let style = self.new.style;
        ui.label(theme::strong(style.name()).size(16.0));
        let about = RichText::new(style.about()).color(c.secondary);
        ui.add(Label::new(about).wrap());
        let sheet = self.sheet();
        let job = self.usual_stock(0, None).map(|s| cost::Job {
            stock: sheet,
            copies: 1,
            woods: s.for_export(),
            software: self.software,
            cuts: s.cuts(),
            motion: self.motion(),
        });
        let known = self.preview.as_ref().filter(|p| p.is_of(style));
        let Some((doc, whole)) = known.and_then(Preview::piece) else {
            // As much room as it will take.
            ui.label(theme::small(" ", ui));
            return;
        };
        let piece = Arc::clone(&doc.project.piece);
        let whole = whole.map(Arc::clone).zip(job);
        let mut words = pictures::in_a_few_words(&piece);
        let mut too_big = false;
        if let Some(p) = &mut self.preview {
            let takes = match whole {
                Some((e, job)) => p.costs.of(ui.ctx(), &piece, &e, job),
                None => None,
            };
            match takes {
                Some(cost::Takes::Cut(cost)) => {
                    words.push_str(" · ");
                    words.push_str(&cost.words());
                }
                Some(cost::Takes::TooBig) => too_big = true,
                Some(cost::Takes::Unknown) | None => {}
            }
        }
        ui.add(Label::new(theme::small(words, ui)).wrap());
        if too_big {
            let sheet = sheet_words(sheet);
            ui.notice(
                Tone::Warning,
                format!("It doesn't fit {sheet} sheets. Make it smaller, or set your sheets' size under Design."),
            );
        }
    }

    /// What there is to choose, as far as the style has a use for it.
    fn new_settings(&mut self, ui: &mut Ui) {
        let mut want = None;
        if self.new.style == Style::Photo {
            let words = (
                "Photo",
                "a picture (.png or .jpg)",
                "Its light and shade cut in layers: bright parts at the front, shadows deep. Strong, simple lighting cuts best; crop it so the subject fills the circle",
            );
            if file_row(ui, words, &mut self.new.photo) {
                want = Some(Want::Photo);
            }
            self.photo_rows(ui);
        }
        ui.row("Shape", |ui, _| {
            ui.choose(
                &mut self.new.shape,
                &[
                    (Shape::Round, None, "Round", ""),
                    (
                        Shape::Rectangle,
                        None,
                        "Rectangle",
                        "Upright, 3 to 4; its size is its height",
                    ),
                    (
                        Shape::Drawing,
                        None,
                        "Drawing",
                        "The largest closed shape in an SVG file, its longer side the size: the pattern fills it inside a solid frame. You can also drop an .svg on the window",
                    ),
                ],
            );
        });
        if self.new.shape == Shape::Drawing {
            let words = (
                "SVG file",
                "a drawing (.svg)",
                "The shape the piece is cut to",
            );
            if file_row(ui, words, &mut self.new.drawing) {
                want = Some(Want::Shape);
            }
        }
        let (mm, layers) = self.new.measures();
        let range = sizes(self.new.style);
        let range = f64::from(*range.start())..=f64::from(*range.end());
        let mut mm = f64::from(mm);
        let words = ("Size", "Its diameter, or its longer side");
        if amount(ui, words, &mut mm, range, (0, " mm")) {
            #[expect(clippy::cast_possible_truncation, reason = "50 to 290")]
            let mm = mm.round() as i32;
            self.new.mm = mm;
        }
        let (range, _) = self.new.style.wooden_layers(self.new.backlit);
        let mut n = layers;
        if range.start() < range.end() && tally(ui, ("Layers", "Of wood"), &mut n, range) {
            self.new.layers = n;
        }
        self.wood_row(ui);
        if !self.new.single() {
            self.new_options(ui);
        }
        if let Some(w) = want {
            self.want_file(w);
        }
    }

    /// How a photo is laid out in depth, and what it's of.
    fn photo_rows(&mut self, ui: &mut Ui) {
        ui.row("Depth", |ui, _| {
            ui.check(&mut self.new.depth, "Depth planes")
                .on_hover_text("Lay the photo out by how near things are instead: the nearest share of the picture on the front layer, each layer behind it the next share back, light and shade breaking each plane's edge. LL Studio estimates the depth on this computer (Depth Anything V2 Small, which comes with the install); it takes a few seconds");
        });
        ui.row("Subject", |ui, _| {
            let path = self.new.photo.trim();
            let picked = self.new.subject.as_ref().is_some_and(|(p, _)| p == path);
            let words = if picked { "Change…" } else { "Pick it…" };
            let pick = ui
                .add_enabled(!path.is_empty(), egui::Button::new(words))
                .on_hover_text("Click on what the photo is of, and it comes forward onto the front layers while the rest is set back. LL Studio picks it out on this computer (MobileSAM, which comes with the install)")
                .on_disabled_hover_text("Choose a photo first");
            if pick.clicked() {
                self.pick_subject();
            }
            if !picked {
                ui.weak("The whole photo");
            } else if ui.button("Clear").clicked() {
                self.new.subject = None;
            }
        });
    }

    fn new_options(&mut self, ui: &mut Ui) {
        let new = &mut self.new;
        ui.row("Assembly", |ui, _| {
            ui.choose(
                &mut new.glued,
                &[
                    (
                        false,
                        None,
                        "Spaced",
                        "On stacks of spacers, a gap between each",
                    ),
                    (
                        true,
                        None,
                        "Glued",
                        "Flat, face to face, with pins and glue zones",
                    ),
                ],
            );
        });
        ui.row("Light", |ui, _| {
            ui.check(&mut new.backlit, "Backlit").on_hover_text(
                "No back layer: a diffuser stands behind the piece and light comes through",
            );
            ui.check(&mut new.dots, "Dots").on_hover_text(
                "A ring of small holes through every layer's rim, lined up: backlit, a halo of light dots",
            );
        });
        ui.row("Back texture", |ui, id| {
            let name = |t: Option<Kind>| t.map_or("None", Kind::name);
            let combo = ComboBox::from_id_salt("new_texture").selected_text(name(new.texture));
            let r = ui.pick(combo, |ui| {
                ui.selectable_value(&mut new.texture, None, name(None));
                for k in Kind::ALL {
                    ui.selectable_value(&mut new.texture, Some(k), name(Some(k)));
                }
            });
            r.response
                .labelled_by(id)
                .on_hover_text("Engraved on the back layer where the layers in front let it show");
        });
    }

    /// Create, and what stands in its way.
    pub(super) fn new_piece_foot(&mut self, ui: &mut Ui) {
        let slow = self.new.slow();
        let Some(p) = &mut self.preview else {
            return;
        };
        let missing = matches!(p.problem(), Some(Problem::Missing(_)));
        let create = ui.add_enabled(!missing && !p.wanted(), Primary("Create"));
        if create
            .on_hover_text("Make the piece and open it (Enter)")
            .clicked()
        {
            p.want();
        }
        let c = colors(ui);
        match p.problem() {
            _ if p.wanted() => {
                ui.spinner();
                ui.label(if slow {
                    "Estimating how near everything in the photo is…"
                } else {
                    "Making it…"
                });
            }
            Some(Problem::Missing(words)) => {
                ui.add(Label::new(theme::small(*words, ui)).wrap());
            }
            Some(Problem::Wrong(words)) => {
                let (at, _) = ui.allocate_exact_size(Vec2::splat(17.0), Sense::hover());
                Tone::Error.icon().paint(ui.painter(), at, c.error);
                ui.add(Label::new(RichText::new(words).color(c.error)).wrap());
            }
            None => {
                let words = "Everything here can be changed afterwards, as you watch.";
                ui.add(Label::new(theme::small(words, ui)).wrap());
            }
        }
        // The window closes once the piece is open: an unsaved one asks
        // first, and can be kept.
        if let Some((doc, worked)) = p.take() {
            self.open_piece(Opening::made(doc).worked_out(worked));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing;
    use super::super::window::Window;
    use super::*;
    use egui::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use ll_engine::key::Lod;

    type Screen = Harness<'static, App>;

    fn window() -> Screen {
        let mut h = Harness::builder()
            .with_size(vec2(1_440.0, 900.0))
            .build_eframe(|cc| {
                let mut app = App::new(&cc.egui_ctx);
                app.open_window(Window::NewPiece);
                app
            });
        h.run_steps(3);
        h
    }

    fn until(h: &mut Screen, what: &str, ok: impl Fn(&Screen) -> bool) {
        for _ in 0..3_000 {
            if ok(h) {
                return;
            }
            h.run_steps(1);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{what} never happened");
    }

    fn pick(h: &mut Screen, style: Style) {
        // The gallery scrolls: from further down than the window shows.
        h.get_by_role_and_label(Role::RadioButton, style.name())
            .click_accesskit();
        h.run_steps(3);
    }

    fn says(h: &Screen, what: &str) -> Option<String> {
        h.query_by_role_and_label(Role::SpinButton, what)
            .map(|n| n.value().unwrap_or_default())
    }

    /// Looking at a style with fewer layers, or at the small ornaments,
    /// doesn't change what the next one starts from.
    #[test]
    fn what_was_picked_stays_picked_from_style_to_style() {
        let mut h = window();
        let mut look = |style: Style, layers: Option<&str>, size: &str| {
            pick(&mut h, style);
            assert_eq!(says(&h, "Layers").as_deref(), layers, "{}", style.name());
            assert_eq!(says(&h, "Size").as_deref(), Some(size), "{}", style.name());
        };
        look(Style::Lace, Some("5"), "260 mm");
        look(Style::Moire, Some("4"), "260 mm");
        look(Style::OpArt, None, "260 mm");
        look(Style::Ornament, None, "150 mm");
        look(Style::Lace, Some("5"), "260 mm");
        // A backlit piece has as many layers of wood as it says.
        h.get_by_label("Backlit").click();
        h.run_steps(2);
        assert_eq!(says(&h, "Layers").as_deref(), Some("5"));
        h.get_by_label("Create").click();
        until(&mut h, "the piece", |h| h.state().windows.top().is_none());
        let piece = &h.state().doc.project.piece;
        assert!(piece.make.backlit && piece.layers.len() == 5);
    }

    /// The piece that Create opens is the one that was there to see,
    /// worked out already.
    #[test]
    fn create_opens_the_piece_that_was_shown() {
        let mut h = window();
        pick(&mut h, Style::Vortex);
        until(&mut h, "the whole piece", |h| {
            h.state().preview.as_ref().is_some_and(Preview::settled)
        });
        let shown = h.state().preview.as_ref().and_then(Preview::piece);
        let (doc, e) = shown.unwrap();
        let (doc, e) = (Arc::clone(doc), Arc::clone(e.unwrap()));
        h.key_press(Key::Enter);
        h.run_steps(2);
        let app = h.state();
        assert!(app.windows.top().is_none() && app.preview.is_none());
        assert!(Arc::ptr_eq(&app.doc.project.piece, &doc.project.piece));
        // All there at once: not one layer is worked out anew.
        let (rev, lod, now) = app.eval.as_ref().unwrap();
        assert_eq!((*rev, *lod), (app.rev, Lod::Full));
        assert_eq!(now.layers.len(), e.layers.len());
        let mut layers = now.layers.iter().zip(&e.layers);
        assert!(layers.all(|(a, b)| Arc::ptr_eq(&a.geom.value, &b.geom.value)));
    }

    /// While it waits to hear whether the open piece is to be saved, nothing
    /// is being worked out, and nothing says so.
    #[test]
    fn nothing_spins_behind_the_question() {
        let mut h = testing::window();
        testing::new_piece(&mut h, "Mine");
        h.state_mut().open_window(Window::NewPiece);
        h.run_steps(3);
        until(&mut h, "the whole piece", |h| {
            h.state().preview.as_ref().is_some_and(Preview::settled)
        });
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert!(h.query_by_label("Don't save").is_some());
        std::thread::sleep(std::time::Duration::from_millis(500));
        h.run_steps(3);
        assert!(!h.state().preview.as_ref().unwrap().working());
    }

    /// Every control is whole in the smallest window, side to side.
    #[test]
    fn nothing_is_cut_off_in_a_small_window() {
        let mut h = window();
        h.set_size(vec2(800.0, 500.0));
        h.run_steps(4);
        h.get_by_label("Drawing").click_accesskit();
        h.run_steps(4);
        for words in ["Close", "Drawing", "Glued", "Dots", "SVG file"] {
            let at = h.get_by_label(words).rect();
            assert!(at.left() > 12.0 && at.right() < 788.0, "{words}: {at}");
        }
        for words in ["Size", "Layers"] {
            let at = h.get_by_role_and_label(Role::SpinButton, words).rect();
            assert!(at.left() > 12.0 && at.right() < 788.0, "{words}: {at}");
        }
    }

    /// The arrows go from picture to picture, and typing finds one; Enter
    /// takes the first it found, and only the next one makes it.
    #[test]
    fn the_keyboard_alone_will_do() {
        let mut h = window();
        h.key_press(Key::ArrowRight);
        h.run_steps(2);
        assert_eq!(h.state().new.style, Style::Rosette);
        h.key_press(Key::ArrowLeft);
        h.run_steps(2);
        assert_eq!(h.state().new.style, Style::Lace);
        for t in ["l", "eaf"] {
            h.event(egui::Event::Text(t.to_owned()));
            h.run_steps(2);
        }
        let shown = |h: &Screen, s: Style| {
            h.query_by_role_and_label(Role::RadioButton, s.name())
                .is_some()
        };
        assert!(shown(&h, Style::Growth) && !shown(&h, Style::Maze));
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().new.style, Style::Growth);
        assert_eq!(h.state().windows.top(), Some(Window::NewPiece));
        // Esc shows them all again.
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(shown(&h, Style::Maze));
        assert_eq!(h.state().windows.top(), Some(Window::NewPiece));
        // What's typed next is another search.
        h.event(egui::Event::Text("knot".to_owned()));
        h.run_steps(3);
        assert!(shown(&h, Style::Knot) && !shown(&h, Style::Growth));
        // Esc does the same from the box; only the next one leaves.
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(shown(&h, Style::Maze));
        assert_eq!(h.state().windows.top(), Some(Window::NewPiece));
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert_eq!(h.state().windows.top(), None);
        assert!(h.state().preview.is_none(), "nothing goes on behind it");
    }

    /// Enter in a number box ends the number: the piece isn't made yet.
    #[test]
    fn enter_in_a_box_only_ends_what_was_typed() {
        let mut h = window();
        h.get_by_role_and_label(Role::SpinButton, "Size").click();
        h.run_steps(2);
        h.event(egui::Event::Text("200".to_owned()));
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run_steps(3);
        assert_eq!(h.state().new.mm, 200);
        assert_eq!(h.state().windows.top(), Some(Window::NewPiece));
        h.key_press(Key::Enter);
        until(&mut h, "the piece", |h| h.state().windows.top().is_none());
        assert_eq!(h.state().doc.project.piece.outline.size().0, 200_000);
    }

    #[test]
    fn a_photo_is_asked_for_and_a_bad_one_is_named() {
        let mut h = window();
        pick(&mut h, Style::Photo);
        until(&mut h, "the question", |h| {
            h.query_by_label("Choose a photo first, or drop one on the window.")
                .is_some()
        });
        assert!(h.get_by_label("Create").accesskit_node().is_disabled());
        h.state_mut().new.photo = "/nowhere/dog.png".to_owned();
        until(&mut h, "why not", |h| {
            h.query_by_label_contains("/nowhere/dog.png").is_some()
                && !h.get_by_label("Create").accesskit_node().is_disabled()
        });
        assert_eq!(h.state().windows.top(), Some(Window::NewPiece));
    }

    /// What an ornament has no use for isn't asked, and isn't applied.
    #[test]
    fn an_ornament_has_no_light_behind_it() {
        let new = New {
            style: Style::Ornament,
            backlit: true,
            dots: true,
            glued: true,
            texture: Some(Kind::ALL[0]),
            ..New::default()
        };
        let doc = make(&new, Wood::PLY, &mut Kept::default()).unwrap();
        let plain = New {
            style: Style::Ornament,
            ..New::default()
        };
        let plain = make(&plain, Wood::PLY, &mut Kept::default()).unwrap();
        assert_eq!(doc, plain);
    }

    #[test]
    fn a_file_is_read_once_until_it_changes() {
        let mut slot = None;
        let mut reads = 0;
        for at in [1_u64, 1, 1, 2, 2] {
            let v = kept(&mut slot, at, || {
                reads += 1;
                Ok(at * 10)
            });
            assert_eq!(v, Ok(&(at * 10)));
        }
        assert_eq!(reads, 2);
        // One that can't be read isn't kept for the last one.
        assert!(kept(&mut slot, 3, || Err("gone".to_owned())).is_err());
        assert_eq!(kept(&mut slot, 2, || Err("gone".to_owned())), Ok(&20));
    }
}
