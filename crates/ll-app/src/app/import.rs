//! The Import layers window (PLAN M6, UI_DESIGN §4.2): a layered piece from
//! the user's own drawing, live as it's set up ([`Preview`]). Choose or drop
//! the SVG, say which of its layers are cut and in what order, how large it
//! is and what its edge is; what the checks find is marked on it and told
//! under it. Saved again in the drawing program, it changes here too. The
//! piece opens in the editor, cut as it's drawn.

use super::canvas::{Gpu, Mark, Whose, flat_mesh, of_the_strip, paint};
use super::checks::{grouped, in_words, tone_of};
use super::document::{Opening, Want};
use super::layers::{MOST, PICTURE, ROW, drop_on};
use super::preview::{Preview, Problem, Settings, Stamp, kept, placed, stamp};
use super::{App, THICKNESS, document_of, place_word, stock, um};
use crate::controls::{BESIDE, Check, Controls, IconButton, Tip, Tone, amount, elided, way_back};
use crate::icon::Icon;
use crate::theme::{self, colors};
use crate::{dialogs, io};
use eframe::egui;
use egui::{
    Align, Align2, Button, Frame, Label, Layout, Margin, Pos2, Rect, ScrollArea, Sense, Stroke,
    TextEdit, TextStyle, Ui, UiBuilder, pos2, vec2,
};
use ll_core::geom::Point;
use ll_core::ops::even_odd;
use ll_engine::byo::{self, DrawnLayer};
use ll_engine::pipeline::{Evaluation, LayerIssue};
use ll_io::svg_layers::{self, Dpi, How, LayerIn, Layers, finer};
use ll_mesh::Mesh2D;
use ll_model::issue::{IssueCode, Severity};
use ll_model::project::{Assembly, Document};
use ll_model::words::{count, tenths};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How large a drawing can be made, mm.
const SIZES: core::ops::RangeInclusive<f64> = 20.0..=600.0;

/// The files are looked at again after this long (ms).
const LOOK_AGAIN: u64 = 1_000;

/// How tall the strip under the piece is, that tells about it.
const STRIP: f32 = 124.0;

/// A layer of the drawing is known by its name, and by which of those called
/// so it is.
type Which = (String, usize);

/// A layer's place among the others, by the order of these; and whether it's
/// used.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    layer: Which,
    on: bool,
}

/// The layer that's being dragged to another place: its place now.
struct Moving(usize);

/// The window's settings, and the piece they make.
#[derive(Default)]
pub(super) struct ImportState {
    /// The files, one to a line: one with all the layers, or one for each,
    /// back first.
    pub(super) paths: String,
    /// The files that what's below is for.
    of: Vec<String>,
    /// The same when they were last looked at, and when that was (Unix ms).
    seen: (Vec<Stamp>, u64),
    /// How large a px is and how wide the piece, µm, where that isn't left to
    /// the drawing.
    px: Option<Dpi>,
    across: Option<i32>,
    /// The layers as they were put, back first; none while they're as drawn.
    order: Vec<Place>,
    /// A solid border over the drawing's own edge.
    border: bool,
    /// Loose pieces tied back with bars.
    bridge: bool,
    glued: bool,
    pub(super) preview: Option<Preview<Drawing>>,
    /// The layers' small pictures.
    small: Gpu,
    /// What the mouse is on: a layer of the piece that's shown, or one kind of
    /// finding on it.
    over: Option<(usize, Option<IssueCode>)>,
}

/// What a piece is made from.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Drawing {
    files: Vec<Stamp>,
    px: Option<Dpi>,
    across: Option<i32>,
    order: Vec<Place>,
    border: bool,
    bridge: bool,
    glued: bool,
}

/// One of the drawing's layers as read.
struct Sheet {
    which: Which,
    /// Its cut lines, µm.
    rings: Vec<Vec<(i32, i32)>>,
    hidden: bool,
    /// Its wood round the middle of the whole drawing.
    mesh: Mesh2D,
}

/// A drawing as read.
pub(super) struct Read {
    layers: Vec<Sheet>,
    notes: Vec<String>,
    /// How large a px was taken to be, if its size goes by that.
    px: Option<Dpi>,
    /// How wide it all is, µm, for the small pictures.
    wide: i32,
    /// They're told apart from others by this.
    number: u64,
}

/// What a piece was made of, and what there's to say about it.
pub(super) struct Drawn {
    files: Vec<String>,
    read: Arc<Read>,
    /// Those of its layers that the piece's are, back first.
    used: Vec<usize>,
    /// How wide they are as drawn, µm.
    own: i32,
    /// The layer whose edge the others are cut to.
    edge: Option<usize>,
}

/// What a reading is known by: the files as they were, how large a px was to
/// be, and how much finer than usual it was read (the number's bits).
type Reading = (Vec<Stamp>, Option<Dpi>, u64);

/// What was read last, and read finer for a larger piece.
#[derive(Default)]
pub(super) struct Shelf {
    read: Option<(Reading, Arc<Read>)>,
    fine: Option<(Reading, Vec<LayerIn>)>,
}

/// A file's name without its folder and ending.
fn stem(path: &str) -> String {
    let stem = Path::new(path).file_stem();
    stem.map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned())
}

/// Puts files in the order of their names, 2 before 10.
fn by_name(paths: &mut [String]) {
    let key = |path: &String| {
        let mut parts: Vec<(u64, String)> = Vec::new();
        let mut digits = false;
        for c in stem(path).to_lowercase().chars() {
            if let Some(d) = c.to_digit(10) {
                if !digits {
                    parts.push((0, String::new()));
                }
                if let Some(p) = parts.last_mut() {
                    p.0 = p.0.saturating_mul(10).saturating_add(u64::from(d));
                }
            } else {
                if digits || parts.is_empty() {
                    parts.push((0, String::new()));
                }
                if let Some(p) = parts.last_mut() {
                    p.1.push(c);
                }
            }
            digits = c.is_ascii_digit();
        }
        parts
    };
    paths.sort_by_cached_key(key);
}

/// The layers in `files`: one file's, or one for each.
fn read(files: &[Stamp], how: How) -> Result<Layers, String> {
    let texts = files.iter().map(|(f, _)| Ok((stem(f), io::read_text(f)?)));
    let texts: Vec<(String, String)> = texts.collect::<Result<_, String>>()?;
    if let [(name, text)] = texts.as_slice() {
        return svg_layers::read(text, name, how).map_err(|e| format!("{name}: {e}"));
    }
    let texts: Vec<(&str, &str)> = (texts.iter())
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect();
    svg_layers::read_files(&texts, how).map_err(|e| e.to_string())
}

impl Read {
    fn new(from: Layers) -> Self {
        static READS: AtomicU64 = AtomicU64::new(1);
        let all = from.layers.iter().flat_map(|l| l.rings.iter().flatten());
        let (x0, y0, x1, y1) = all.fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, &(x, y)| {
            (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y))
        });
        let middle = (i32::midpoint(x0, x1), i32::midpoint(y0, y1));
        let mut layers: Vec<Sheet> = Vec::with_capacity(from.layers.len());
        for l in from.layers {
            let at = |&(x, y): &(i32, i32)| Point::new(x - middle.0, y - middle.1);
            let rings: Vec<Vec<Point>> = (l.rings.iter())
                .map(|r| r.iter().map(at).collect())
                .collect();
            // (A picture less if it's too large to work out.)
            let wood = even_odd(&rings).unwrap_or_default();
            let so_far = layers.iter().filter(|s| s.which.0 == l.name).count();
            layers.push(Sheet {
                which: (l.name, so_far),
                rings: l.rings,
                hidden: l.hidden,
                mesh: ll_mesh::triangulate(&wood),
            });
        }
        Self {
            layers,
            notes: from.notes,
            px: from.px,
            wide: (x1 - x0).max(y1 - y0),
            number: READS.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Its layers in the order they're used in, back first, and which are:
    /// as `mine` has them. One that isn't in there comes in front of the one
    /// it's in front of in the drawing, left out if it's hidden there.
    fn arranged(&self, mine: &[Place]) -> Vec<(usize, bool)> {
        let find = |which: &Which| self.layers.iter().position(|l| l.which == *which);
        let mine = mine.iter().filter_map(|p| Some((find(&p.layer)?, p.on)));
        let mut list: Vec<(usize, bool)> = mine.collect();
        for (i, l) in self.layers.iter().enumerate() {
            if list.iter().all(|x| x.0 != i) {
                let of = |k: usize| list.iter().position(|x| x.0 == k);
                let behind = (0..i).rev().find_map(of);
                list.insert(behind.map_or(0, |p| p + 1), (i, !l.hidden));
            }
        }
        list
    }
}

impl Drawing {
    /// What the piece is called: as its file is, or as all its files' names
    /// begin.
    fn name(&self) -> String {
        let names: Vec<String> = self.files.iter().map(|f| stem(&f.0)).collect();
        let Some((first, others)) = names.split_first() else {
            return String::new();
        };
        if others.is_empty() {
            return first.clone();
        }
        let like = |o: &String| {
            let pairs = first.chars().zip(o.chars());
            pairs.take_while(|(a, b)| a == b).count()
        };
        let n = others.iter().map(like).min().unwrap_or(0);
        let start: String = first.chars().take(n).collect();
        let start = start.trim_end_matches(|c: char| !c.is_alphabetic());
        if start.chars().count() < 3 {
            "Imported drawing".to_owned()
        } else {
            start.to_owned()
        }
    }
}

impl Settings for Drawing {
    type Kept = Shelf;
    type Also = Drawn;

    fn make(&self, shelf: &mut Shelf) -> Result<(Document, Drawn), Problem> {
        if self.files.is_empty() {
            return Err(Problem::Missing("Choose your drawing, or drop it here."));
        }
        let (files, dpi) = (self.files.clone(), self.px);
        let of = |larger: f64| (files.clone(), dpi, larger.to_bits());
        let sheets = kept(&mut shelf.read, of(1.0), || {
            let how = How { dpi, larger: 1.0 };
            Ok(Arc::new(Read::new(read(&files, how)?)))
        })?;
        let used = sheets.arranged(&self.order);
        let used: Vec<usize> = used.iter().filter(|x| x.1).map(|x| x.0).collect();
        if used.is_empty() {
            return Err(Problem::Missing("Tick the layers it's to be made from."));
        }
        if used.len() > MOST {
            let n = used.len();
            let words = format!("A piece has {MOST} layers at most, and {n} are ticked.");
            return Err(Problem::Wrong(words));
        }
        let name = |i: usize| sheets.layers[i].which.0.clone();
        let mut layers: Vec<DrawnLayer> = (used.iter())
            .map(|&i| (name(i), sheets.layers[i].rings.clone()))
            .collect();
        let own = byo::drawn_size(&layers).map_or(0, |(w, h)| w.max(h));
        let larger = self.across.map_or(1.0, |across| finer(own, across));
        if larger > 1.0 {
            let fine = kept(&mut shelf.fine, of(larger), || {
                Ok(read(&files, How { dpi, larger })?.layers)
            })?;
            for (l, &i) in layers.iter_mut().zip(&used) {
                if let Some(f) = fine.get(i) {
                    l.1.clone_from(&f.rings);
                }
            }
        }
        let assembly = if self.glued {
            Assembly::Glued
        } else {
            Assembly::Spaced {
                gap: um(2 * THICKNESS),
            }
        };
        let opts = byo::Opts {
            frame: if self.border {
                byo::Frame::Border
            } else {
                byo::Frame::Drawn
            },
            bridge: if self.bridge {
                byo::Bridge::All
            } else {
                byo::Bridge::None
            },
            across: self.across,
        };
        let built = byo::piece(&layers, assembly, opts)?;
        let drawn = Drawn {
            files: files.into_iter().map(|f| f.0).collect(),
            read: Arc::clone(sheets),
            used,
            own,
            edge: built.edge,
        };
        Ok((document_of(built.piece, &self.name()), drawn))
    }
}

impl ImportState {
    fn files(&self) -> Vec<String> {
        let lines = self.paths.lines().map(str::trim);
        lines.filter(|l| !l.is_empty()).map(str::to_owned).collect()
    }

    /// These files instead of any there are.
    pub(super) fn choose(&mut self, mut paths: Vec<String>) {
        by_name(&mut paths);
        self.paths = paths.join("\n");
    }

    /// Files dropped on the window: layers beside those that are there, if
    /// they've a file each; else another drawing.
    pub(super) fn take(&mut self, mut paths: Vec<String>) {
        let files = self.files();
        let made = self.made(&files);
        let beside = made.is_some_and(|m| files.len() > 1 || m.read.layers.len() == 1);
        if !beside {
            self.choose(paths);
            return;
        }
        by_name(&mut paths);
        paths.retain(|p| !files.contains(p));
        self.paths = files
            .into_iter()
            .chain(paths)
            .collect::<Vec<_>>()
            .join("\n");
    }

    /// What was made of `files`, if they could be read.
    fn made(&self, files: &[String]) -> Option<&Drawn> {
        let made = self.preview.as_ref()?.newest()?;
        (made.also.files == files).then_some(&made.also)
    }

    /// What the settings ask for, with the files as they are now.
    fn drawing(&mut self) -> Drawing {
        let files = self.files();
        if files != self.of {
            if !self.of.iter().any(|f| files.contains(f)) {
                // Another drawing: it has a size and layers of its own.
                (self.px, self.across) = (None, None);
                self.order.clear();
            }
            self.of = files;
            self.seen.1 = 0;
        }
        let now = io::now_ms();
        if now.saturating_sub(self.seen.1) >= LOOK_AGAIN {
            self.seen = (self.of.iter().map(|f| stamp(f)).collect(), now);
        }
        Drawing {
            files: self.seen.0.clone(),
            px: self.px,
            across: self.across,
            order: self.order.clone(),
            border: self.border,
            bridge: self.bridge,
            glued: self.glued,
        }
    }
}

impl App {
    /// The window's body: what there's to choose on the left, the piece and
    /// what the checks find on the right.
    pub(super) fn import_body(&mut self, ui: &mut Ui) {
        self.halves(ui, Self::import_settings, Self::import_picture);
    }

    fn import_settings(&mut self, ui: &mut Ui) {
        self.import.over = None;
        ui.label("Your own drawing, cut as it's drawn: each layer of wood is a layer, a group or a file of its own.");
        self.drawing_row(ui);
        let s = &mut self.import;
        let made = s.made(&s.files());
        let of = made.map(|m| (Arc::clone(&m.read), m.own));
        if let Some((read, own)) = &of {
            s.size_rows(ui, read, *own);
        }
        ui.row("Edge", |ui, _| {
            ui.choose(
                &mut s.border,
                &[
                    (
                        false,
                        None,
                        "As drawn",
                        "The largest shape in the drawing is the piece's outline",
                    ),
                    (
                        true,
                        None,
                        "Solid border",
                        "Wood all round inside the outline, over the drawing's own edge: 18 mm wide, so that it hides the spacers and gives a frame something to sit on (6 mm on a piece of one layer)",
                    ),
                ],
            );
        });
        let list = of.as_ref().map(|(read, _)| read.arranged(&s.order));
        // A single layer isn't assembled. (The row stays while there are
        // others to tick, so that those below don't move under the mouse.)
        if list.as_ref().is_none_or(|l| l.len() > 1) {
            let used = list.iter().flatten().filter(|x| x.1).count();
            ui.row("Assembly", |ui, _| {
                ui.add_enabled_ui(used != 1, |ui| {
                    ui.choose(
                        &mut s.glued,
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
            });
        }
        ui.row("Bars", |ui, _| {
            ui.check(&mut s.bridge, "Bridge loose pieces")
                .tip("Tie what would fall out back with bars, and hold what hangs by too little with more: behind the layer in front, where they can hide");
        });
        if let (Some((read, _)), Some(list)) = (of, list) {
            self.drawn_layers(ui, &read, list);
        }
    }

    /// The drawing's files: a button with their names that chooses others;
    /// where there's no system dialog, a box for their paths.
    fn drawing_row(&mut self, ui: &mut Ui) {
        const ABOUT: &str = "Save it as an SVG from Inkscape, Illustrator, Affinity Designer… You can also drop it on the window";
        let files = self.import.files();
        let choose = ui.row("Drawing", |ui, id| {
            if !dialogs::SYSTEM {
                let e = TextEdit::multiline(&mut self.import.paths)
                    .hint_text("an SVG file, or one to a line")
                    .desired_rows(1);
                ui.field(e).labelled_by(id).tip(ABOUT);
                return false;
            }
            let words = match files.as_slice() {
                [] => "Choose a file…".to_owned(),
                [one] => file_name(one),
                many => count(many.len(), "file"),
            };
            let hover = if files.is_empty() {
                ABOUT.to_owned()
            } else {
                format!("{}\n{ABOUT}", files.join("\n"))
            };
            let b = Button::new((Icon::FOLDER_OPEN.atom(BESIDE), words));
            let size = vec2(ui.available_width(), 0.0);
            let r = ui.add(b.truncate().min_size(size));
            r.labelled_by(id).tip(hover).clicked()
        });
        if choose {
            self.want_file(Want::Drawing);
        }
    }

    /// The layers of the drawing that was `read`, the front on top: which are
    /// used, and in what order (`list`, back first).
    fn drawn_layers(&mut self, ui: &mut Ui, read: &Arc<Read>, mut list: Vec<(usize, bool)>) {
        let before = list.clone();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading("Layers");
            if list.len() > 1 {
                ui.label(theme::small("the front on top", ui));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("Flip order")
                        .tip("The back to the front")
                        .clicked()
                    {
                        list.reverse();
                    }
                });
            }
        });
        let found = self.found_on_drawing(read);
        let pictures = self.drawn_pictures(ui, read);
        let mut rows = Vec::with_capacity(list.len());
        ui.spacing_mut().item_spacing.y = 2.0;
        for at in (0..list.len()).rev() {
            let found = found[list[at].0];
            rows.push(self.drawn_row(ui, read, (&mut list, at), found, pictures));
        }
        if let Some((from, to)) = drop_on(ui, &rows, |m: &Moving| Some(m.0)) {
            let layer = list.remove(from);
            list.insert(to, layer);
        }
        if list != before {
            let place = |&(i, on): &(usize, bool)| Place {
                layer: read.layers[i].which.clone(),
                on,
            };
            self.import.order = list.iter().map(place).collect();
            ui.ctx().request_repaint();
        }
    }

    /// For each layer of the drawing that was `read`: which of the shown
    /// piece's it is, if any, with the errors and the notes on it.
    fn found_on_drawing(&self, read: &Arc<Read>) -> Vec<Option<(usize, [usize; 2])>> {
        let mut found = vec![None; read.layers.len()];
        let shown = self.import.preview.as_ref().and_then(Preview::piece);
        let Some((of, whole)) = shown.filter(|p| Arc::ptr_eq(&p.0.also.read, read)) else {
            return found;
        };
        for (k, i) in of.also.used.iter().enumerate() {
            let issues = whole.iter().flat_map(|e| &e.issues);
            let mine = issues
                .filter(|x| x.index == k)
                .map(|x| x.finding.code.severity());
            let many = |s: Severity| mine.clone().filter(|x| *x == s).count();
            found[*i] = Some((k, [many(Severity::Hard), many(Severity::Advisory)]));
        }
        found
    }

    /// The small pictures of the layers as drawn, one under another;
    /// `None` without wgpu.
    fn drawn_pictures(&mut self, ui: &Ui, read: &Read) -> Option<egui::TextureId> {
        let rs = self.render_state.as_ref()?;
        let tone = stock::tone(self.usual()?);
        let meshes: Vec<&Mesh2D> = read.layers.iter().map(|l| &l.mesh).collect();
        let layers: Vec<_> = (0..meshes.len()).map(|i| (i, None, tone)).collect();
        let size = (PICTURE, small_scale(read));
        let screen = (ui.ctx().pixels_per_point(), !self.shell.grain_y);
        let whose = (Whose::Made(read.number), meshes.as_slice());
        self.import.small.strip(rs, whose, &layers, size, screen)
    }

    /// The row of the layer at `at` in the `list`, with what was `found` on
    /// it; where it is, for dropping another there.
    fn drawn_row(
        &mut self,
        ui: &mut Ui,
        read: &Read,
        (list, at): (&mut [(usize, bool)], usize),
        found: Option<(usize, [usize; 2])>,
        pictures: Option<egui::TextureId>,
    ) -> Rect {
        let c = colors(ui);
        let (i, mut on) = list[at];
        let sheet = &read.layers[i];
        let name = &sheet.which.0;
        let size = vec2(ui.available_width(), ROW);
        // (The tick beside it is what the keyboard gets to.)
        let (rect, row) = ui.allocate_exact_size(size, Sense::CLICK | Sense::DRAG);
        if list.len() > 1 {
            row.dnd_set_drag_payload(Moving(at));
        }
        let over = ui.rect_contains_pointer(rect);
        if over && let Some((k, _)) = found {
            self.import.over = Some((k, None));
        }
        let ground = if over { c.button[0] } else { c.raised };
        let p = ui.painter().clone();
        p.rect_filled(rect, 7.0, ground);

        let mut child = |from: f32, to: f32, layout: Layout| {
            let all = Rect::from_x_y_ranges(from..=to, rect.y_range());
            let of = UiBuilder::new().id_salt((from.to_bits(), &sheet.which));
            ui.new_child(of.max_rect(all).layout(layout))
        };
        let mut left = child(
            rect.left() + 6.0,
            rect.left() + 26.0,
            Layout::left_to_right(Align::Center),
        );
        let ticked = left.add(Check::bare(&mut on, name));
        let mut right = child(
            rect.right() - 54.0,
            rect.right() - 4.0,
            Layout::right_to_left(Align::Center),
        );
        let strong = if on { 1.0 } else { 0.35 };
        let ink = |k: egui::Color32| theme::over(ground, k, if on { 1.0 } else { 0.55 });

        let middle = pos2(rect.left() + 32.0 + PICTURE / 2.0, rect.center().y);
        let square = Rect::from_center_size(middle, vec2(PICTURE, PICTURE));
        if let Some(all) = pictures {
            of_the_strip(&right, all, (i, read.layers.len()), square, strong);
        } else {
            let color = paint([0.5; 3]).gamma_multiply(strong);
            flat_mesh(&p, &sheet.mesh, middle, small_scale(read), color);
        }

        // Its name and what the checks found on it, then its place.
        let y = rect.center().y;
        let x = square.right() + 9.0;
        let room = rect.right() - 58.0 - x;
        let cuts = count(sheet.rings.len(), "cut");
        let marks = found.filter(|_| on).map_or([0; 2], |f| f.1);
        let mut end = x + room;
        for (many, tone) in marks.into_iter().zip([Tone::Error, Tone::Warning]).rev() {
            if many > 0 {
                let hue = tone.color(c);
                let small = TextStyle::Small.resolve(right.style());
                let at = pos2(end, y - 9.0);
                let r = p.text(at, Align2::RIGHT_CENTER, many.to_string(), small, hue);
                let mark = pos2(r.left() - 9.0, y - 9.0);
                let mark = Rect::from_center_size(mark, vec2(14.0, 14.0));
                tone.icon().paint(&p, mark, hue);
                end = mark.left() - 7.0;
            }
        }
        let words = elided(&right, name, &TextStyle::Body, ink(c.text), end - x);
        p.galley(pos2(x, y - 9.0 - words.size().y / 2.0), words, c.text);
        let used = |list: &[(usize, bool)]| list.iter().filter(|x| x.1).count();
        let (place, n) = (used(&list[..at]), used(list));
        let is = match (on, sheet.hidden) {
            (true, _) => format!(
                "Layer {}, {} · {cuts}",
                place + 1,
                place_word(place, n).to_lowercase()
            ),
            (false, true) => "Hidden in the drawing".to_owned(),
            (false, false) => format!("Left out · {cuts}"),
        };
        let words = elided(&right, &is, &TextStyle::Small, ink(c.secondary), room);
        p.galley(pos2(x, y + 9.0 - words.size().y / 2.0), words, c.secondary);

        let mut to = at;
        if list.len() > 1 {
            right.spacing_mut().item_spacing.x = 1.0;
            for (icon, way, free, next) in [
                (
                    Icon::ARROW_DOWN,
                    "further back",
                    at > 0,
                    at.saturating_sub(1),
                ),
                (
                    Icon::ARROW_UP,
                    "further forward",
                    at + 1 < list.len(),
                    at + 1,
                ),
            ] {
                let words = format!("{name} {way}");
                let b = IconButton::new(icon, &words).small();
                if right
                    .add_enabled(free, b)
                    .tip(format!("Put it {way} (or drag it)"))
                    .clicked()
                {
                    to = next;
                }
            }
        }
        // A click anywhere on the row ticks it.
        if row.clicked() && !ticked.clicked() {
            on = !on;
        }
        list[at].1 = on;
        list.swap(at, to);
        rect
    }

    /// The piece, kept up with what's chosen, with the marks of what the
    /// checks find on it, and under it all there's to say about it; or what a
    /// drawing should be like.
    fn import_picture(&mut self, ui: &mut Ui, (all, enter): (Rect, bool)) {
        let ground = colors(ui).canvas;
        let ctx = ui.ctx().clone();
        let (drawing, limits) = (self.import.drawing(), self.usual_limits());
        let files = self.import.files();
        let asking = self.work.asking.is_some();
        let p = (self.import.preview).get_or_insert_with(|| Preview::new(&ctx));
        if !asking {
            p.follow(drawing, limits, &ctx);
        }
        if enter {
            p.want();
        }
        // One that can't be read isn't the drawing that's still shown.
        let shown = p.piece().filter(|(of, _)| {
            !files.is_empty() && (p.problem().is_none() || of.also.files == files)
        });
        let Some((of, whole)) = shown else {
            ui.painter().rect_filled(all, 0.0, ground);
            if files.is_empty() || p.problem().is_some() {
                self.how_to_draw_one(ui, all);
            } else {
                p.wheel(ui, all);
            }
            return;
        };
        let (piece, whole) = (Arc::clone(&of.doc.project.piece), whole.map(Arc::clone));
        let (rect, strip) = all.split_top_bottom_at_y(all.bottom() - STRIP);
        ui.painter().rect_filled(rect, 0.0, ground);
        self.told_strip(ui, strip, whole.as_deref());
        let Some(p) = &self.import.preview else {
            return;
        };
        let n = piece.layers.len();
        let stock = self.usual_stock(n, None);
        let tones = stock.map_or_else(Vec::new, |s| stock::tones(&s));
        let board = (self.thickness(), !self.shell.grain_y);
        let gpu = (&mut self.preview_gpu, self.render_state.as_ref());
        let out = self.import.over.map(|o| o.0).filter(|i| *i < n && n > 1);
        p.show(ui, gpu, (rect, ground), &tones, board, out);
        p.wheel(ui, rect);
        let r = ui.interact(rect, ui.scope_id().with("piece"), Sense::hover());
        ctx.accesskit_node_builder(r.id, |n| {
            n.set_role(egui::Role::Image);
            n.set_label("The piece");
        });
        if let Some(e) = whole {
            let (w, h) = piece.outline.size();
            self.drawn_marks(ui, &r, &e, placed(rect, w.max(h)));
        }
    }

    /// The marks of what the checks found: all of them, or those of the layer
    /// or the finding that the mouse is on.
    fn drawn_marks(
        &self,
        ui: &Ui,
        r: &egui::Response,
        e: &Evaluation,
        (middle, scale): (Pos2, f32),
    ) {
        let c = colors(ui);
        let over = self.import.over;
        #[expect(clippy::cast_precision_loss, reason = "µm on a piece")]
        let at = |p: Point| middle + vec2(p.x as f32, p.y as f32) * scale;
        let marks: Vec<_> = (e.issues.iter())
            .filter(|i| i.finding.code.severity() != Severity::Info)
            .filter(|i| {
                over.is_none_or(|(layer, code)| {
                    layer == i.index && code.is_none_or(|c| c == i.finding.code)
                })
            })
            .map(|i| (i, at(i.finding.at)))
            .collect();
        let usual = Mark::of(marks.len());
        let near = r
            .hover_pos()
            .and_then(|p| usual.under(marks.iter().map(|m| m.1), p));
        let painter = ui.painter_at(r.rect);
        let rest = (0..marks.len()).filter(|k| Some(*k) != near);
        for k in rest.chain(near) {
            let how = if Some(k) == near { Mark::Near } else { usual };
            let (issue, at) = marks[k];
            how.paint(&painter, at, tone_of(issue.finding.code), c);
        }
        if let Some(k) = near {
            let (issue, code) = (marks[k].0, marks[k].0.finding.code);
            let words = in_words(code, 1, self.usual_limits(), issue.finding.area);
            r.clone().on_hover_ui_at_pointer(|ui| {
                ui.label(format!("Layer {}: {words}", issue.index + 1));
            });
        }
    }

    /// Under the piece: what it takes to make, what the checks find on it
    /// (`e`), worst first, and what there's to know about its drawing.
    fn told_strip(&mut self, ui: &mut Ui, rect: Rect, e: Option<&Evaluation>) {
        let c = colors(ui);
        let line = Stroke::new(1.0, theme::over(c.raised, c.line, 0.8));
        ui.painter().hline(rect.x_range(), rect.top(), line);
        let rect = rect.with_min_y(rect.top() + 1.0);
        let (limits, job) = (self.usual_limits(), self.usual_job());
        let s = &mut self.import;
        let Some(p) = &mut s.preview else {
            return;
        };
        ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
            let all = ScrollArea::vertical().id_salt("told").auto_shrink(false);
            let within = Frame::new().inner_margin(Margin::symmetric(14, 9));
            let lines = |ui: &mut Ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                p.facts(ui, job);
                if let Some(e) = e {
                    let bad = |i: &LayerIssue| i.finding.code.severity() != Severity::Info;
                    if !e.issues.iter().any(bad) {
                        let words = "Nothing's too thin or loose: it can be cut as it's drawn.";
                        told(ui, Some(Tone::Ok), words);
                    }
                    let issues = e.issues.iter();
                    let found = issues.map(|i| (i.index, i.finding.code, i.id, i.finding.at));
                    for f in grouped(found) {
                        let first = f.places.first().map(|p| p.0);
                        let first = e.issues.iter().find(|i| Some(i.id) == first);
                        let area = first.map_or(0, |i| i.finding.area);
                        let n = f.places.len();
                        let places = if n > 1 {
                            format!(" ({n} places)")
                        } else {
                            String::new()
                        };
                        let words = in_words(f.code, n, limits, area);
                        let help = help(f.code, n, (s.bridge, s.border));
                        let words = format!("Layer {}{places}: {words}{help}", f.layer + 1);
                        let row = told(ui, Some(tone_of(f.code)), &words);
                        if ui.rect_contains_pointer(row) {
                            s.over = Some((f.layer, Some(f.code)));
                        }
                    }
                } else if p.problem().is_none() {
                    told(ui, None, "Checking it…");
                }
                let Some((of, _)) = p.piece() else {
                    return;
                };
                for n in &of.also.read.notes {
                    told(ui, Some(Tone::Info), n);
                }
                if let Some(i) = of.also.edge {
                    let words = format!(
                        "Cut to the edge of layer {}, the largest: they don't all have the same.",
                        i + 1
                    );
                    told(ui, Some(Tone::Info), &words);
                }
            };
            all.show(ui, |ui| within.show(ui, lines));
        });
    }

    /// In the piece's place while there's no drawing: what one should be
    /// like.
    fn how_to_draw_one(&mut self, ui: &mut Ui, rect: Rect) {
        let size = vec2((rect.width() - 48.0).min(330.0), 190.0);
        let at = Rect::from_center_size(rect.center(), size);
        let layout = Layout::top_down(Align::Center);
        let mut choose = false;
        ui.scope_builder(UiBuilder::new().max_rect(at).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            for words in [
                "Give each layer of wood a layer or a group of its own, one over the other as they'll lie.",
                "A closed line is a cut: wood inside it, and a hole where there's another inside that.",
                "Then save it as an SVG and drop it here.",
            ] {
                ui.add(Label::new(words).wrap());
            }
            choose = dialogs::SYSTEM && ui.button("Choose your drawing…").clicked();
        });
        if choose {
            self.want_file(Want::Drawing);
        }
    }

    pub(super) fn import_foot(&mut self, ui: &mut Ui) {
        let Some(p) = &mut self.import.preview else {
            return;
        };
        let button = ("Make the piece", "Open it in the editor (Enter)");
        let about = "The wood, the names, the order and the bars can be changed afterwards too; the drawing and its size only here.";
        p.foot(ui, button, "Making it…", about);
        // The window closes once the piece is open: an unsaved one asks
        // first, and can be kept.
        if let Some((fresh, worked)) = p.take() {
            let layers = count(fresh.doc.project.piece.layers.len(), "layer");
            let from = match fresh.also.files.as_slice() {
                [one] => file_name(one),
                many => count(many.len(), "file"),
            };
            let opening = Opening::made(fresh.doc.clone()).worked_out(worked);
            self.open_piece(opening.saying(format!("Made of {layers} from {from}.")));
        }
    }
}

/// A line in the strip under the piece, wrapped beside its icon; where it is.
fn told(ui: &mut Ui, tone: Option<Tone>, words: &str) -> Rect {
    let c = colors(ui);
    let line = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        if let Some(tone) = tone {
            let (at, _) = ui.allocate_exact_size(vec2(15.0, 17.0), Sense::hover());
            tone.icon().paint(ui.painter(), at, tone.color(c));
        }
        ui.add(Label::new(theme::small(words, ui)).wrap());
    });
    line.response.rect
}

/// What in the window would help against what was found at so `many` places,
/// unless it's chosen already.
fn help(code: IssueCode, many: usize, (bridge, border): (bool, bool)) -> String {
    let it = if many == 1 { "it" } else { "them" };
    match code {
        IssueCode::NotConnected | IssueCode::ThinBridge if !bridge => {
            format!(" Bridge loose pieces can hold {it}.")
        }
        IssueCode::FeatureVisible if !border => format!(" A solid border can hide {it}."),
        _ => String::new(),
    }
}

/// A file's name without its folder.
fn file_name(path: &str) -> String {
    let name = Path::new(path).file_name();
    name.map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// Points to a µm in the layers' small pictures.
#[expect(clippy::cast_precision_loss, reason = "a drawing's size, in µm")]
fn small_scale(read: &Read) -> f32 {
    PICTURE * 0.94 / read.wide.max(1) as f32
}

impl ImportState {
    /// How large the piece is: its longer side, `own` as drawn; and where
    /// that goes by the size of a px, how large one is.
    fn size_rows(&mut self, ui: &mut Ui, read: &Read, own: i32) {
        let mut mm = f64::from(self.across.unwrap_or(own)) / 1_000.0;
        let about = format!("As drawn: {} mm", tenths(own));
        let back = self.across.map(|_| ("Put back Size", about.as_str()));
        let size = (
            "Size",
            "Its longer side: all of it is made larger or smaller",
        );
        let (changed, put_back) = way_back(ui, "size", back, |ui| {
            amount(ui, size, &mut mm, SIZES, (1, " mm"))
        });
        if changed {
            #[expect(clippy::cast_possible_truncation, reason = "20 to 600 mm")]
            let across = (mm * 1_000.0).round() as i32;
            self.across = Some(across);
        }
        if put_back {
            self.across = None;
        }
        let Some(mut px) = read.px else {
            return;
        };
        let changed = ui.row("Px to the inch", |ui, _| {
            ui.choose(
                &mut px,
                &[
                    (Dpi::Css, None, "96", "As Inkscape and browsers have it"),
                    (
                        Dpi::OldInkscape,
                        None,
                        "90",
                        "As Inkscape had it before version 0.92, of 2017",
                    ),
                    (Dpi::Illustrator, None, "72", "As Illustrator has it"),
                ],
            )
        });
        if changed {
            (self.px, self.across) = (Some(px), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Screen;
    use super::super::testing::{self, click, until};
    use super::super::window::Window;
    use super::*;
    use egui::Role;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    /// Writes a drawing of these layers, each in Inkscape's way, in mm.
    fn saved(name: &str, wide: i32, layers: &[(&str, String)]) -> String {
        let ink = "http://www.inkscape.org/namespaces/inkscape";
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="{ink}" width="{wide}mm" height="{wide}mm" viewBox="0 0 {wide} {wide}">"#
        );
        for (name, inner) in layers {
            let hidden = if *name == "Guides" {
                "display:none"
            } else {
                ""
            };
            svg.push_str(&format!(
                r#"<g inkscape:groupmode="layer" inkscape:label="{name}" style="{hidden}">{inner}</g>"#
            ));
        }
        written(name, &(svg + "</svg>"))
    }

    fn written(name: &str, svg: &str) -> String {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/test-import");
        io::write_bytes(dir, name, svg.as_bytes()).unwrap()
    }

    fn disc(r: i32) -> String {
        format!(r#"<circle cx="60" cy="60" r="{r}"/>"#)
    }

    /// Discs of 120 mm: one with a hole, one with a larger one, and a sheet
    /// that's hidden.
    fn two(name: &str) -> String {
        let sheet = r#"<rect width="120" height="120"/>"#.to_owned();
        let layers = [
            ("Guides", sheet),
            ("Back", disc(60) + &disc(20)),
            ("Front", disc(60) + &disc(40)),
        ];
        saved(name, 120, &layers)
    }

    fn preview(app: &App) -> &Preview<Drawing> {
        app.import.preview.as_ref().unwrap()
    }

    fn rest(h: &mut testing::Window) {
        h.run_steps(1);
        until(h, "the piece", |a| preview(a).settled());
        h.run_steps(1);
    }

    fn window(path: String) -> testing::Window {
        let mut h = testing::window();
        h.state_mut().open_window(Window::Import);
        h.state_mut().import.take(vec![path]);
        rest(&mut h);
        h
    }

    /// The names of the piece's layers, back first.
    fn names(app: &App) -> String {
        let piece = &preview(app).piece().unwrap().0.doc.project.piece;
        let names = piece.layers.iter().filter_map(|l| l.name.as_deref());
        names.collect::<Vec<_>>().join(", ")
    }

    fn wide(app: &App) -> i32 {
        let piece = &preview(app).piece().unwrap().0.doc.project.piece;
        piece.outline.size().0
    }

    fn tick(h: &mut testing::Window, layer: &str) {
        h.get_by_role_and_label(Role::CheckBox, layer).click();
        h.run_steps(1);
    }

    #[test]
    fn the_import_window_makes_a_piece_from_a_drawing() {
        let mut h = window(two("two discs.svg"));
        assert!(
            h.query_by_label_contains("2 layers, 120 × 120 mm")
                .is_some()
        );
        let _ = h.get_by_label("Nothing's too thin or loose: it can be cut as it's drawn.");
        let _ = h.get_by_role_and_label(Role::CheckBox, "Guides");
        assert_eq!(names(h.state()), "Back, Front");
        click(&mut h, "Make the piece");
        let app = h.state();
        assert_eq!(app.screen, Screen::Editor);
        assert!(app.windows.top().is_none() && app.import.preview.is_none());
        // It's the one that was shown, all of it worked out.
        let (rev, lod, _) = app.eval.as_ref().unwrap();
        assert_eq!((*rev, *lod), (app.rev, ll_engine::key::Lod::Full));
        assert_eq!(app.doc.project.name, "two discs");
        let layers = app.doc.project.piece.layers.iter();
        let names: Vec<_> = layers.map(|l| l.name.as_deref()).collect();
        assert_eq!(names, [Some("Back"), Some("Front")]);
        // True size, less the curve flattening (within 0.01 mm).
        let (w, h) = app.doc.project.piece.outline.size();
        assert!((119_990..=120_000).contains(&w) && (119_990..=120_000).contains(&h));
        assert_eq!(app.notices.last(), "Made of 2 layers from two discs.svg.");
    }

    /// Layers are left out, brought in, moved and turned about, and the
    /// piece keeps up; with none there's nothing to make.
    #[test]
    fn the_layers_go_where_they_are_put() {
        let mut h = window(two("order.svg"));
        click(&mut h, "Front further back");
        rest(&mut h);
        assert_eq!(names(h.state()), "Front, Back");
        tick(&mut h, "Guides");
        rest(&mut h);
        assert_eq!(names(h.state()), "Guides, Front, Back");
        // The sheet's square: the discs are cut to its edge, not it to theirs.
        let edge = "Cut to the edge of layer 1, the largest: they don't all have the same.";
        assert!(h.query_by_label(edge).is_some());
        click(&mut h, "Flip order");
        rest(&mut h);
        assert_eq!(names(h.state()), "Back, Front, Guides");
        for layer in ["Guides", "Back", "Front"] {
            assert!(h.get_by_label("Glued").accesskit_node().is_disabled() == (layer == "Front"));
            tick(&mut h, layer);
            if layer != "Front" {
                rest(&mut h);
            }
        }
        until(&mut h, "nothing to make", |a| {
            matches!(preview(a).problem(), Some(Problem::Missing(_)))
        });
        h.run_steps(1);
        let make = h.get_by_label("Make the piece");
        assert!(make.accesskit_node().is_disabled());
        tick(&mut h, "Front");
        until(&mut h, "one layer", |a| preview(a).problem().is_none());
        rest(&mut h);
        assert_eq!(names(h.state()), "Front");
        // One layer isn't assembled.
        assert!(h.get_by_label("Glued").accesskit_node().is_disabled());
    }

    /// Dragged onto another's place, a layer goes there.
    #[test]
    fn a_layer_is_dragged_to_another_place() {
        let mut h = window(two("drag.svg"));
        let at = |h: &testing::Window, layer: &str| {
            let tick = h.get_by_role_and_label(Role::CheckBox, layer).rect();
            tick.center() + vec2(90.0, 0.0)
        };
        let (from, to) = (at(&h, "Front"), at(&h, "Guides") + vec2(0.0, 12.0));
        h.hover_at(from);
        h.drag_at(from);
        h.run_steps(2);
        for k in 1..=4_u8 {
            h.hover_at(from + (to - from) * (f32::from(k) / 4.0));
            h.run_steps(1);
        }
        h.drop_at(to);
        h.run_steps(2);
        let order: Vec<&str> = (h.state().import.order.iter())
            .map(|p| p.layer.0.as_str())
            .collect();
        assert_eq!(order, ["Front", "Guides", "Back"]);
        rest(&mut h);
        assert_eq!(names(h.state()), "Front, Back");
        assert_eq!(h.state().import.order.iter().filter(|p| p.on).count(), 2);
    }

    /// A size of its own, for which the curves are read finer; and the way
    /// back to the drawing's.
    #[test]
    fn a_drawing_is_made_larger_and_put_back() {
        let mut h = window(two("size.svg"));
        let points = |a: &App| {
            let piece = &preview(a).piece().unwrap().0.doc.project.piece;
            let rings = ll_model::imported::rings(&piece.layers[0].bands[0]).unwrap();
            rings[0].len()
        };
        let as_drawn = points(h.state());
        h.get_by_role_and_label(Role::SpinButton, "Size").click();
        h.run_steps(2);
        h.event(egui::Event::Text("240".to_owned()));
        h.run_steps(2);
        // (Enter ends the number: the piece isn't made yet.)
        h.key_press(egui::Key::Enter);
        rest(&mut h);
        assert_eq!(h.state().windows.top(), Some(Window::Import));
        assert_eq!(wide(h.state()), 240_000);
        assert!(points(h.state()) * 5 > as_drawn * 6, "{as_drawn}");
        click(&mut h, "Put back Size");
        rest(&mut h);
        assert!((119_990..=120_000).contains(&wide(h.state())));
        assert_eq!(points(h.state()), as_drawn);
        // Its size is in mm: how large a px is makes no difference.
        assert!(h.query_by_label("Px to the inch").is_none());
        h.key_press(egui::Key::Enter);
        until(&mut h, "the piece", |a| a.screen == Screen::Editor);
    }

    #[test]
    fn a_px_is_the_drawing_programs() {
        let svg = r#"<!-- Generator: Adobe Illustrator 28.6.0, SVG Export Plug-In . SVG Version: 1.2.0 Build 709)  --><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 612 792"><rect x="6" y="6" width="360" height="288"/></svg>"#;
        let mut h = window(written("ai.svg", svg));
        assert_eq!(wide(h.state()), 127_000);
        assert_eq!(
            preview(h.state()).newest().unwrap().also.read.px,
            Some(Dpi::Illustrator)
        );
        click(&mut h, "96");
        rest(&mut h);
        assert_eq!(wide(h.state()), 95_250);
        // Another drawing is at its own size again.
        h.state_mut().import.choose(vec![two("mm.svg")]);
        rest(&mut h);
        assert!(wide(h.state()) > 119_000 && h.state().import.px.is_none());
    }

    /// Saved again in the drawing program, it's read again, with the layers
    /// where they were put.
    #[test]
    fn a_drawing_thats_saved_again_changes_the_piece() {
        let layers = [("Back", disc(60)), ("Front", disc(60) + &disc(45))];
        let path = saved("again.svg", 120, &layers);
        let mut h = window(path);
        click(&mut h, "Flip order");
        rest(&mut h);
        assert_eq!(names(h.state()), "Front, Back");
        std::thread::sleep(std::time::Duration::from_millis(20));
        let layers = [
            ("Back", disc(60)),
            ("Between", disc(60) + &disc(30)),
            ("Front", disc(60) + &disc(45)),
        ];
        let _ = saved("again.svg", 120, &layers);
        // (Looked at once a second.)
        until(&mut h, "the new layer", |a| {
            preview(a).settled() && names(a).contains("Between")
        });
        assert_eq!(names(h.state()), "Front, Back, Between");
    }

    /// What would fall out is told in words, and holds once it's bridged.
    #[test]
    fn what_the_checks_find_is_told_beside_the_piece() {
        let square = r#"<rect x="50" y="50" width="20" height="20"/>"#;
        let layers = [("Back", disc(60)), ("Front", disc(60) + &disc(40) + square)];
        let mut h = window(saved("loose.svg", 120, &layers));
        let loose = "Layer 2: A piece would fall out (it isn't one connected sheet). Bridge loose pieces can hold it.";
        let found = |app: &App| {
            let read = &preview(app).newest().unwrap().also.read;
            app.found_on_drawing(read)
        };
        let _ = h.get_by_label(loose);
        assert_eq!(found(h.state()), [Some((0, [0, 0])), Some((1, [1, 0]))]);
        click(&mut h, "Bridge loose pieces");
        rest(&mut h);
        assert!(h.query_by_label(loose).is_none());
        assert_eq!(found(h.state()), [Some((0, [0, 0])), Some((1, [0, 0]))]);
        // Turned about, what's found stays with its layer.
        click(&mut h, "Bridge loose pieces");
        rest(&mut h);
        click(&mut h, "Flip order");
        rest(&mut h);
        assert_eq!(found(h.state()), [Some((1, [0, 0])), Some((0, [1, 0]))]);
    }

    #[test]
    fn files_go_by_their_names() {
        let mut s = ImportState::default();
        let of = |names: &[&str]| -> Vec<String> {
            names.iter().map(|n| format!("/a/{n}.svg")).collect()
        };
        s.choose(of(&["rose 10", "Rose 2", "rose 1"]));
        assert_eq!(s.files(), of(&["rose 1", "Rose 2", "rose 10"]));
        let name = |names: &[&str]| {
            let mut s = ImportState::default();
            s.choose(of(names));
            s.drawing().name()
        };
        assert_eq!(name(&["Rose window"]), "Rose window");
        assert_eq!(name(&["rose 1 back", "rose 2 front"]), "rose");
        assert_eq!(name(&["back", "front"]), "Imported drawing");
        assert_eq!(name(&[]), "");
        let none = s.drawing();
        let none = Drawing {
            files: Vec::new(),
            ..none
        };
        let made = none.make(&mut Shelf::default());
        assert!(matches!(made, Err(Problem::Missing(_))));
    }

    /// Dropped on a drawing with all the layers in it, a file is another
    /// drawing; on one that's a layer, it's one more.
    #[test]
    fn a_dropped_file_is_another_layer_or_another_drawing() {
        let one = |name: &str, r: i32| saved(name, 120, &[("Layer 1", disc(60) + &disc(r))]);
        let (first, second) = (one("leaf 1.svg", 20), one("leaf 2.svg", 40));
        let mut h = window(two("all.svg"));
        h.state_mut().import.take(vec![second.clone()]);
        rest(&mut h);
        assert_eq!(h.state().import.files(), std::slice::from_ref(&second));
        h.state_mut()
            .import
            .take(vec![first.clone(), second.clone()]);
        rest(&mut h);
        assert_eq!(h.state().import.files(), [second, first]);
        assert_eq!(names(h.state()), "leaf 2, leaf 1");
        // One that isn't there gives way to the next.
        h.state_mut()
            .import
            .choose(vec!["/nowhere/x.svg".to_owned()]);
        until(
            &mut h,
            "why not",
            |a| matches!(preview(a).problem(), Some(Problem::Wrong(w)) if w.contains("x.svg")),
        );
        let all = two("all.svg");
        h.state_mut().import.take(vec![all.clone()]);
        rest(&mut h);
        assert_eq!(h.state().import.files(), [all]);
    }
}
