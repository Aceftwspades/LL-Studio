//! The Layers panel (UI_DESIGN §3.2): the stack front to back, each layer
//! with its picture, its name or its pattern and what the checks found on
//! it; hide it, show it alone, lock it, or drag it to another place; and
//! below, the inspector: the selected layer's name, wood and pattern, and
//! every setting it has, in plain words and within what the pattern can
//! take.

use super::document::select_all;
use super::notices::Do;
use super::pattern::shown;
use super::{App, keys, place_word, wood};
use crate::controls::{Controls, IconButton, Tip, Tone, hover, number, way_back};
use crate::icon::Icon;
use crate::theme::{self, colors};
use eframe::egui;
use egui::{
    Align, Align2, ComboBox, Layout, Rect, Role, Sense, Stroke, StrokeKind, TextEdit, TextStyle,
    TextWrapMode, Ui, UiBuilder, WidgetInfo, WidgetText, pos2, vec2,
};
use ll_engine::coordinator::Msg;
use ll_engine::document::GestureId;
use ll_engine::pipeline::BandRead;
use ll_gen::choice::{self, Of};
use ll_gen::family::{Setting, by_chance};
use ll_gen::words::{self, Unit, Words};
use ll_model::again::Since;
use ll_model::drawing;
use ll_model::edit::{Edit, Part};
use ll_model::ids::{ElementPath, LayerId, PathSeg};
use ll_model::issue::Severity;
use ll_model::project::{Band, Layer, LockTarget, ParamKey, ParamValue};
use ll_model::units::Um;
use ll_model::words::{count, without_thickness};
use std::sync::Arc;

/// The most layers a piece can have.
pub(super) const MOST: usize = 12;
/// A row in the list, and the picture in it.
pub(super) const ROW: f32 = 46.0;
pub(super) const PICTURE: f32 = 38.0;

/// The settings that belong to the piece more than to its pattern: they
/// come last.
const LAST: [&str; 7] = [
    "turn",
    "centre_hole",
    "min_hole",
    "corner",
    "wall",
    "rim",
    "hang_hole",
];

/// The layer being dragged to another place in the list.
struct Moving(LayerId);

/// The rows for a pattern's settings.
struct Rows {
    /// The pattern they're for.
    family: String,
    /// Each setting with the value it has now: the layer's own, and then
    /// those of a drawing that it shares with other layers.
    list: Vec<Setting>,
    /// Where in the list those begin, and how many layers share them.
    shared: Option<(usize, usize)>,
    /// Whether they can be changed: once the pattern the layer has now has
    /// been drawn.
    live: bool,
}

/// A layer's band seed locks.
fn seed_locks(layer: &Layer) -> Vec<LockTarget> {
    layer
        .bands
        .iter()
        .map(|b| {
            LockTarget::Seed(
                ElementPath::root()
                    .child(PathSeg::Layer(layer.id))
                    .child(PathSeg::Band(b.id)),
            )
        })
        .collect()
}

/// The box with the name of `layer`, and where it's kept that it's to be
/// typed over.
fn name_box(layer: LayerId) -> (egui::Id, egui::Id) {
    let id = egui::Id::unique(("layer name", layer.get()));
    (id, id.with("asked"))
}

/// Where a layer dropped at `y` lands: its place in the stack (0: the back)
/// and the line to show, for the rows `rows` from the front down. `from` is
/// its place now.
fn landing(rows: &[Rect], from: usize, y: f32) -> (usize, f32) {
    let n = rows.len();
    let above = rows.iter().filter(|r| r.center().y < y).count();
    let line = match above.checked_sub(1) {
        Some(k) => rows[k].bottom() + 1.0,
        None => rows.first().map_or(y, |r| r.top() - 1.0),
    };
    // Counted from the top without the one that moves.
    let row = n - 1 - from.min(n - 1);
    let to = above - usize::from(row < above);
    (n - 1 - to.min(n - 1), line)
}

/// What's dragged over the list `rows`, from the front down, whose own place
/// `place` tells (0: the back): a line where it would go, and on letting go
/// its place and its new one.
pub(super) fn drop_on<T: std::any::Any + Send + Sync>(
    ui: &Ui,
    rows: &[Rect],
    place: impl FnOnce(&T) -> Option<usize>,
) -> Option<(usize, usize)> {
    let moving = egui::DragAndDrop::payload::<T>(ui.ctx())?;
    let (from, p) = (place(&moving)?, ui.ctx().pointer_interact_pos()?);
    let list = rows.first()?.union(*rows.last()?).expand(24.0);
    if !list.contains(p) {
        return None;
    }
    let (to, line) = landing(rows, from, p.y);
    if to != from {
        let stroke = Stroke::new(3.0, colors(ui).accent[0]);
        ui.painter()
            .hline(list.shrink(24.0).x_range(), line, stroke);
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    if !ui.input(|i| i.pointer.any_released()) {
        return None;
    }
    egui::DragAndDrop::clear_payload(ui.ctx());
    (to != from).then_some((from, to))
}

impl App {
    /// Whether layer `id` shows in the views.
    pub(super) fn layer_shown(&self, id: LayerId) -> bool {
        match self.solo {
            Some(s) => s == id,
            None => !self.hidden.contains(&id),
        }
    }

    /// Shows layer `i` alone, from the back, or all of them again, and its
    /// settings.
    pub(super) fn only_layer(&mut self, i: usize) {
        let Some(id) = self.newest().piece.layers.get(i).map(|l| l.id) else {
            return;
        };
        self.solo = (self.solo != Some(id)).then_some(id);
        self.selected = i;
    }

    pub(super) fn show_every_layer(&mut self) {
        self.hidden.clear();
        self.solo = None;
    }

    /// Whether every band of `layer` keeps its seed through Shuffle.
    fn locked(&self, layer: &Layer) -> bool {
        let locks = seed_locks(layer);
        !locks.is_empty()
            && locks
                .iter()
                .all(|t| self.doc.project.piece.locks.contains(t))
    }

    /// Runs `edits` as one undo step.
    pub(super) fn in_one_step(&mut self, edits: impl IntoIterator<Item = Edit>) {
        let g = GestureId(self.next_gesture);
        self.next_gesture += 1;
        self.gesture = Some(g);
        for e in edits {
            self.send_edit(e);
        }
        self.gesture = None;
        self.engine.send(Msg::GestureEnd(g));
    }

    /// The Layers panel, and the checks under it.
    pub(super) fn layers_panel(&mut self, ui: &mut Ui) {
        let layers = self.doc.project.piece.layers.clone();
        let n = layers.len();
        self.selected = self.selected.min(n.saturating_sub(1));
        self.hover_layer = None;
        self.layer_tools(ui, &layers);
        let picture = self.layer_pictures(ui, PICTURE);
        let mut rows = Vec::with_capacity(n);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (i, layer) in layers.iter().enumerate().rev() {
            rows.push(self.layer_row(ui, i, n, layer, picture));
        }
        self.drop_layer(ui, &layers, &rows);
        ui.spacing_mut().item_spacing.y = 6.0;
        if self.solo.is_some() || !self.hidden.is_empty() {
            ui.horizontal(|ui| {
                ui.label(theme::small(
                    "Some layers are hidden here, not in the files.",
                    ui,
                ));
                let about = keys::with(ui.ctx(), "Show every layer", &keys::EVERY_LAYER);
                if ui.link("Show all").tip(about).clicked() {
                    self.show_every_layer();
                }
            });
        }
        ui.add_space(4.0);
        ui.separator();
        if let Some(layer) = layers.get(self.selected).cloned() {
            self.inspector(ui, self.selected, n, &layer);
        }
        self.checks_panel(ui);
    }

    /// Takes layer `i` out and selects the one behind it; Undo brings it
    /// back.
    pub(super) fn delete_layer(&mut self, i: usize) {
        let Some(id) = self.doc.project.piece.layers.get(i).map(|l| l.id) else {
            return;
        };
        self.send_edit(Edit::RemoveLayer { layer: id });
        self.hidden.remove(&id);
        self.solo = self.solo.filter(|s| *s != id);
        self.selected = i.saturating_sub(1);
        self.offer(format!("Deleted layer {}", i + 1), Do::Undo);
    }

    /// The panel's name, and what can be done to the selected layer.
    fn layer_tools(&mut self, ui: &mut Ui, layers: &[Arc<Layer>]) {
        let n = layers.len();
        let i = self.selected;
        let Some(id) = layers.get(i).map(|l| l.id) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.heading("Layers");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if ui
                    .add_enabled(n > 1, IconButton::new(Icon::TRASH, "Delete"))
                    .tip("Delete the selected layer (Undo brings it back)")
                    .on_disabled_hover_text("A piece has at least one layer")
                    .clicked()
                {
                    self.delete_layer(i);
                }
                if ui
                    .add_enabled(n < MOST, IconButton::new(Icon::COPY, "Duplicate"))
                    .tip("A copy of the selected layer, just in front of it")
                    .on_disabled_hover_text(format!("A piece has at most {MOST} layers"))
                    .clicked()
                {
                    self.send_edit(Edit::DuplicateLayer { layer: id });
                    self.selected += 1;
                }
                let move_to = |app: &mut Self, index: usize| {
                    app.send_edit(Edit::MoveLayer { layer: id, index });
                    app.selected = index;
                };
                if ui
                    .add_enabled(i > 0, IconButton::new(Icon::ARROW_DOWN, "Move back"))
                    .tip("Move it one place back (or drag it in the list)")
                    .on_disabled_hover_text("It's the back layer")
                    .clicked()
                {
                    move_to(self, i - 1);
                }
                if ui
                    .add_enabled(i + 1 < n, IconButton::new(Icon::ARROW_UP, "Move forward"))
                    .tip("Move it one place forward (or drag it in the list)")
                    .on_disabled_hover_text("It's the front layer")
                    .clicked()
                {
                    move_to(self, i + 1);
                }
            });
        });
    }

    /// The errors, and the notes nobody has accepted, on layer `i`.
    pub(super) fn found_on(&self, i: usize) -> (usize, usize) {
        let (mut errors, mut notes) = (0, 0);
        if let Some((_, _, e)) = &self.eval {
            for issue in e.issues.iter().filter(|x| x.index == i) {
                match issue.finding.code.severity() {
                    Severity::Hard => errors += 1,
                    Severity::Advisory if !self.doc.acks.contains_key(&issue.id) => notes += 1,
                    _ => {}
                }
            }
        }
        (errors, notes)
    }

    /// One layer in the list; where it is, for dropping another there.
    fn layer_row(
        &mut self,
        ui: &mut Ui,
        i: usize,
        n: usize,
        layer: &Arc<Layer>,
        picture: Option<egui::TextureId>,
    ) -> Rect {
        let c = colors(ui);
        let size = vec2(ui.available_width(), ROW);
        let (rect, row) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let name = format!("{} {}", i + 1, place_word(i, n));
        // In full for who points at it or has it read out.
        let (mut is, mut whole) = (words::layer(layer), words::layer_in_full(layer));
        if let Some(wood) = self.doc.project.setup.stock_by_layer.get(&layer.id) {
            let wood = self.wood_name(wood);
            is.push_str(&format!(" · {}", without_thickness(&wood)));
            whole.push_str(&format!(", {wood}"));
        }
        let chosen = self.selected == i;
        row.widget_info(|| {
            let words = format!("{name}, {whole}");
            WidgetInfo::selected(Role::Button, ui.is_enabled(), chosen, words)
        });
        if row.clicked() || row.drag_started() {
            self.selected = i;
        }
        if n > 1 && row.double_clicked() {
            ui.data_mut(|d| d.insert_temp(name_box(layer.id).1, true));
        }
        if n > 1 {
            row.dnd_set_drag_payload(Moving(layer.id));
        }
        let over = ui.rect_contains_pointer(rect);
        if over {
            self.hover_layer = Some(i);
        }
        let shown = self.layer_shown(layer.id);
        let p = ui.painter().clone();
        let ground = match (chosen, over) {
            (true, _) => c.selection,
            (false, true) => c.button[0],
            _ => c.panel,
        };
        p.rect_filled(rect, 7.0, ground);
        if row.has_focus() {
            let ring = Stroke::new(2.0, c.accent[0]);
            p.rect_stroke(rect, 7.0, ring, StrokeKind::Inside);
        }
        let ink = |k: egui::Color32| {
            if shown {
                k
            } else {
                theme::over(ground, k, 0.5)
            }
        };
        let text = ink(if chosen { c.on_selection } else { c.text });
        let faint = ink(if chosen { c.on_selection } else { c.secondary });

        let at = Rect::from_center_size(
            pos2(rect.left() + 5.0 + PICTURE / 2.0, rect.center().y),
            vec2(PICTURE, PICTURE),
        );
        self.layer_picture(ui, picture, i, at, shown);

        // Right to left: the eye, only this one, the lock.
        let tools = Rect::from_min_max(
            pos2(rect.right() - 82.0, rect.top()),
            pos2(rect.right() - 4.0, rect.bottom()),
        );
        let mut right = ui.new_child(
            UiBuilder::new()
                .id_salt(("layer", layer.id.get()))
                .max_rect(tools)
                .layout(Layout::right_to_left(Align::Center)),
        );
        self.row_tools(&mut right, i, layer, (text, faint));

        // The place and what the checks found on it, then what it is.
        let left = at.right() + 9.0;
        let mut x = left;
        let y = rect.center().y;
        let bold = egui::FontId::new(14.0, theme::semibold());
        let r = p.text(pos2(x, y - 9.0), Align2::LEFT_CENTER, &name, bold, text);
        x = r.right() + 8.0;
        let (errors, notes) = self.found_on(i);
        let mut found = Vec::new();
        for (many, tone, what) in [
            (errors, Tone::Error, "error"),
            (notes, Tone::Warning, "note"),
        ] {
            if many == 0 {
                continue;
            }
            let hue = tone.color(c);
            let mark = Rect::from_center_size(pos2(x + 7.0, y - 9.0), vec2(14.0, 14.0));
            tone.icon().paint(&p, mark, hue);
            let small = TextStyle::Small.resolve(ui.style());
            let at = pos2(mark.right() + 2.0, y - 9.0);
            let r = p.text(at, Align2::LEFT_CENTER, many.to_string(), small, hue);
            x = r.right() + 7.0;
            found.push(count(many, what));
        }
        let since = self.doc.project.since_made(layer);
        if since != Since::Made {
            p.circle_filled(pos2(x + 4.0, y - 9.0), 3.5, ink(c.accent[0]));
        }
        let room = (tools.left() - left - 4.0).max(20.0);
        let words = WidgetText::from(egui::RichText::new(&is).small());
        let galley = words.into_galley(ui, Some(TextWrapMode::Truncate), room, TextStyle::Small);
        p.galley(pos2(left, y + 9.0 - galley.size().y / 2.0), galley, faint);
        // Galleys keep the colour they were laid out in unless it's left to
        // the painter, as here.
        let mut about = format!("{name}: {whole}");
        if !found.is_empty() {
            about.push_str(&format!("\n{} (see Checks below)", found.join(", ")));
        }
        about.push_str(match since {
            Since::Made => "",
            Since::Changed => "\nChanged by you: it stays so when the piece is made again",
            Since::Added => "\nAdded by you: it stays when the piece is made again",
        });
        if n > 1 {
            about.push_str("\nDrag it to another place in the stack, or double-click to name it");
        }
        row.tip(about);
        rect
    }

    /// The row's own buttons.
    fn row_tools(
        &mut self,
        ui: &mut Ui,
        i: usize,
        layer: &Arc<Layer>,
        (text, faint): (egui::Color32, egui::Color32),
    ) {
        ui.spacing_mut().item_spacing.x = 1.0;
        let k = i + 1;
        let hidden = self.hidden.contains(&layer.id);
        let (icon, name, about) = if hidden {
            (
                Icon::EYE_SLASH,
                format!("Show layer {k}"),
                "Show this layer again",
            )
        } else {
            (
                Icon::EYE,
                format!("Hide layer {k}"),
                "Hide this layer in the views (the files always have it)",
            )
        };
        let b = IconButton::new(icon, &name).small().color(faint);
        if ui.add(b).tip(about).clicked() && !self.hidden.remove(&layer.id) {
            self.hidden.insert(layer.id);
        }
        let solo = self.solo == Some(layer.id);
        let name = format!("Only layer {k}");
        let b = IconButton::new(Icon::TARGET, &name)
            .small()
            .on(solo)
            .color(if solo { text } else { faint });
        let about = if solo {
            "Show the others again"
        } else {
            "Show only this layer"
        };
        let about = match keys::layer_key(i) {
            Some(k) => keys::with(ui.ctx(), about, &k),
            None => about.to_owned(),
        };
        if ui.add(b).tip(about).clicked() {
            self.solo = (!solo).then_some(layer.id);
        }
        // Of a drawing of your own there's nothing that Shuffle could change.
        let ours = self.doc.project.recipe.is_some();
        if !layer.bands.iter().any(|b| ours || by_chance(&b.family)) {
            return;
        }
        let locked = self.locked(layer);
        let (icon, name, about) = if locked {
            (
                Icon::LOCK_SIMPLE,
                format!("Unlock layer {k}"),
                "Shuffle leaves this layer alone. Click to unlock it",
            )
        } else {
            (
                Icon::LOCK_SIMPLE_OPEN,
                format!("Lock layer {k}"),
                "Lock it: Shuffle leaves this layer's pattern as it is",
            )
        };
        let b = IconButton::new(icon, &name)
            .small()
            .color(if locked { text } else { faint });
        if ui.add(b).tip(about).clicked() {
            let locks = seed_locks(layer);
            self.in_one_step(locks.into_iter().map(|target| Edit::SetLock {
                target,
                locked: !locked,
            }));
        }
    }

    /// A layer dragged over the list: where it would go, and on letting go,
    /// there.
    fn drop_layer(&mut self, ui: &Ui, layers: &[Arc<Layer>], rows: &[Rect]) {
        let place = |m: &Moving| layers.iter().position(|l| l.id == m.0);
        if let Some((from, to)) = drop_on(ui, rows, place) {
            self.send_edit(Edit::MoveLayer {
                layer: layers[from].id,
                index: to,
            });
            self.selected = to;
        }
    }

    /// The selected layer's patterns and their settings.
    fn inspector(&mut self, ui: &mut Ui, i: usize, n: usize, layer: &Arc<Layer>) {
        let changed = self.doc.project.since_made(layer) == Since::Changed;
        let back = changed.then_some(Edit::PutBack {
            layer: layer.id,
            part: Part::Layer,
        });
        let what = format!("layer {}", i + 1);
        self.with_way_back(ui, (layer.id, "layer"), (back, &what), |_, ui| {
            ui.heading(format!("Layer {} · {}", i + 1, place_word(i, n)));
        });
        self.layer_name(ui, (i, n), layer);
        self.layer_wood(ui, n, layer.id);
        if layer.bands.is_empty() {
            ui.weak("No pattern: the piece's whole shape, uncut.");
            return;
        }
        for why in self.failures(layer) {
            ui.notice(Tone::Error, why);
        }
        for band in &layer.bands {
            self.band_rows(ui, layer.id, band);
        }
    }

    /// What the layer is called.
    fn layer_name(&mut self, ui: &mut Ui, (i, n): (usize, usize), layer: &Layer) {
        const ABOUT: &str = "What you call this layer: here in the list, in the exploded view and in the assembly guide. What's cut stays the same";
        if n < 2 && layer.name.is_none() {
            return;
        }
        let now = layer.name.as_deref().unwrap_or_default();
        let (id, asked) = name_box(layer.id);
        let typed = ui.row("Name", |ui, label| {
            let hint = words::patterns(layer);
            draft(ui, (id, label), (now, ABOUT), |e| e.id(id).hint_text(hint))
        });
        if ui.data_mut(|d| d.remove_temp::<bool>(asked)).is_some() {
            select_all(ui.ctx(), id, now);
        }
        // (There's another Name in the window that renames the piece.)
        let whose = format!("Name of layer {}", i + 1);
        ui.ctx().accesskit_node_builder(id, |b| b.set_label(whose));
        if let Some(typed) = typed {
            let name = Layer::named(&typed);
            self.send_edit(Edit::NameLayer {
                layer: layer.id,
                name,
            });
        }
    }

    /// The wood the layer is cut from: the piece's, or one of its own.
    fn layer_wood(&mut self, ui: &mut Ui, n: usize, layer: LayerId) {
        const PIECES: &str = "The piece's wood";
        const ABOUT: &str = "The wood of this layer alone, say a walnut front on ply. It's checked for what that wood can hold, and gets a sheet of its own, cut with that wood's kerf, speed and passes";
        let own = self.doc.project.setup.stock_by_layer.get(&layer).cloned();
        if n < 2 && own.is_none() {
            return;
        }
        let pieces = self.stock().map(|s| s.own().id.clone());
        // The piece's by name only where it was chosen by name.
        let woods: Vec<(String, String, String)> = self
            .woods_here()
            .filter(|m| pieces.as_ref() != Some(&m.id) || own.as_ref() == Some(&m.id))
            .map(|m| (m.id.clone(), m.name.clone(), wood::state_words(m)))
            .collect();
        let back = own
            .is_some()
            .then_some(Edit::SetStock { layer, stock: None });
        let to = self.with_way_back(ui, (layer, "wood"), (back, "its wood"), |app, ui| {
            let mut to = None;
            ui.row("Wood", |ui, id| {
                let name = own.as_ref().map(|w| app.wood_name(w));
                let name = name.unwrap_or_else(|| PIECES.to_owned());
                let combo = ComboBox::from_id_salt("layer_wood").selected_text(name);
                let r = ui.pick(combo, |ui| {
                    if ui.selectable_label(own.is_none(), PIECES).clicked() {
                        to = Some(None);
                    }
                    for (wood, name, state) in &woods {
                        let r = ui.selectable_label(own.as_ref() == Some(wood), name);
                        if r.tip(state).clicked() {
                            to = Some(Some(wood.clone()));
                        }
                    }
                });
                r.response.labelled_by(id).tip(ABOUT);
            });
            to
        });
        if let Some(stock) = to.filter(|t| *t != own) {
            self.send_edit(Edit::SetStock { layer, stock });
        }
    }

    /// What the last evaluation knows of `band`: the settings its family
    /// read, and which family that was. It isn't the one the band has now
    /// until that has been drawn.
    fn read_of(&self, band: &Band) -> Option<&BandRead> {
        let (_, _, e) = self.eval.as_ref()?;
        let mut all = e.layers.iter().flat_map(|l| &l.geom.layer().read);
        all.find(|r| r.band == band.id)
    }

    /// Why the layer's patterns couldn't be drawn, if they couldn't.
    pub(super) fn failures(&self, layer: &Layer) -> Vec<String> {
        let Some((_, _, e)) = &self.eval else {
            return Vec::new();
        };
        let own = |l: &&ll_engine::pipeline::LayerResult| {
            l.geom
                .layer()
                .read
                .iter()
                .any(|r| layer.bands.iter().any(|b| b.id == r.band))
        };
        e.layers
            .iter()
            .find(own)
            .map(|l| l.geom.layer().failures.clone())
            .unwrap_or_default()
    }

    /// A band's pattern, and a row for each of its settings.
    fn band_rows(&mut self, ui: &mut Ui, layer: LayerId, band: &Arc<Band>) {
        let offered = words::GROUPS
            .iter()
            .any(|(_, list)| list.iter().any(|(f, _)| *f == band.family));
        let family = band.family.as_str();
        // As the recipe made it, where it did.
        let made = self.doc.project.made_layer(layer).and_then(|l| {
            let own = l.bands.iter().find(|b| b.id == band.id);
            own.cloned()
        });
        let part = made.as_ref().and_then(|w| {
            if w.family != band.family {
                Some(Part::Band(band.id))
            } else if w.seed != band.seed {
                Some(Part::Draw(band.id))
            } else {
                None
            }
        });
        // The draw of a drawing on several layers is under Pattern.
        let there = drawing::in_step(band) && part.is_none() && made.is_some() && {
            let recipe = self.doc.project.recipe.as_deref();
            recipe.is_some_and(|r| choice::open(r).iter().any(|c| c.of == Of::Roll))
        };
        let dice = by_chance(family) && !there;
        ui.add_space(2.0);
        let known = (layer, (band.id.get(), "its pattern".to_owned()));
        let back = part.map(|part| Edit::PutBack { layer, part });
        self.with_way_back(ui, known, (back, "its pattern"), |app, ui| {
            if offered {
                ui.row("Pattern", |ui, id| {
                    if dice {
                        let button = 26.0 + ui.spacing().item_spacing.x;
                        ui.spacing_mut().combo_width -= button;
                    }
                    if let Some(to) = pattern_picker(ui, id, band) {
                        app.send_edit(Edit::SetFamily {
                            layer,
                            band: band.id,
                            family: to.to_owned(),
                        });
                    }
                    if dice {
                        app.reroll(ui, layer, band);
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(theme::strong(words::family(family).unwrap_or(family)));
                    if dice {
                        app.reroll(ui, layer, band);
                    }
                });
            }
        });
        let Rows {
            family,
            list,
            shared,
            live,
        } = self.band_settings(band, made.as_deref());
        let made = made.filter(|w| w.family == band.family);
        for (k, Setting { key, value, range }) in list.into_iter().enumerate() {
            let Some(words) = words::setting(&family, &key.0) else {
                continue;
            };
            if let Some((_, n)) = shared.filter(|(at, _)| *at == k) {
                ui.add_space(4.0);
                let words = match n {
                    2 => "On both layers in step".to_owned(),
                    _ => format!("On all {} in step", count(n, "layer")),
                };
                ui.label(theme::small(words, ui));
            }
            let yours = made
                .as_ref()
                .filter(|_| live)
                .is_some_and(|w| w.params.get(&key) != band.params.get(&key));
            let back = yours.then(|| Edit::PutBack {
                layer,
                part: Part::Setting(band.id, key.clone()),
            });
            let known = (layer, (band.id.get(), key.0.clone()));
            let to = self.with_way_back(ui, known, (back, words.name), |app, ui| {
                if !live {
                    // It's for a moment, so it needn't look any different.
                    ui.visuals_mut().disabled_alpha = 1.0;
                    ui.disable();
                }
                app.setting_row(ui, &family, &key, &value, range, &words)
            });
            if let Some(v) = to {
                self.send_edit(Edit::SetParam {
                    layer,
                    band: band.id,
                    key,
                    value: v,
                });
            }
        }
    }

    /// Lays `add` out, and at its right end, for what was changed by hand, a
    /// button for the way `back`: as the recipe made it, or the piece's own
    /// wood. `what` names it; `known` tells it from everything else in the
    /// layer.
    fn with_way_back<R>(
        &mut self,
        ui: &mut Ui,
        (layer, known): (LayerId, impl std::hash::Hash + std::fmt::Debug),
        (back, what): (Option<Edit>, &str),
        add: impl FnOnce(&mut Self, &mut Ui) -> R,
    ) -> R {
        let name = format!("Put back {what}");
        let about = if matches!(back, Some(Edit::SetStock { .. })) {
            "A wood of its own. Click to cut it from the piece's again"
        } else {
            "Changed by you. Click to put it back as the recipe made it"
        };
        let button = back.is_some().then_some((name.as_str(), about));
        let known = (layer.get(), known);
        let (got, pressed) = way_back(ui, known, button, |ui| add(self, ui));
        if let Some(back) = back.filter(|_| pressed) {
            self.send_edit(back);
        }
        got
    }

    /// The rows for the settings of `band`, what's the pattern's own first.
    /// Those of a drawing on several layers that are under Pattern aren't
    /// here too, while they're as the recipe `made` them.
    fn band_settings(&self, band: &Band, made: Option<&Band>) -> Rows {
        let read = self.read_of(band);
        // Where another pattern was chosen and isn't drawn yet, the old one's
        // rows stay till it is. So they change once, all together, and never
        // under a click.
        let old = read.filter(|r| r.family != band.family);
        let mut list: Vec<_> = read
            .iter()
            .flat_map(|r| &r.settings)
            .map(|s| Setting {
                value: match old {
                    Some(_) => s.value.clone(),
                    None => band.params.get(&s.key).unwrap_or(&s.value).clone(),
                },
                ..s.clone()
            })
            .collect();
        // While it hasn't been drawn, or couldn't be, what the project says.
        let whole = old.is_some() || read.is_some() && !self.is_broken(band);
        for (k, v) in band.params.iter().filter(|_| !whole) {
            if !list.iter().any(|s| s.key == *k) {
                list.push(Setting {
                    key: k.clone(),
                    value: v.clone(),
                    range: None,
                });
            }
        }
        let family = old.map_or(&band.family, |r| &r.family).clone();
        // The layer as its rows have it.
        let mut shown = band.clone();
        if old.is_some() {
            shown.family.clone_from(&family);
            let values = list.iter().map(|s| (s.key.clone(), s.value.clone()));
            shown.params.extend(values);
        }
        let mut shared = None;
        if drawing::in_step(&shown) {
            let recipe = self.doc.project.recipe.as_deref();
            let there = recipe.map(choice::open).unwrap_or_default();
            let made = made.filter(|w| w.family == family);
            list.retain(|s| {
                let by = choice::decides(&family, &s.key.0);
                let as_made = made.is_some_and(|w| match w.params.get(&s.key) {
                    None if old.is_some() => true,
                    was => was == shown.params.get(&s.key),
                });
                !as_made || !there.iter().any(|c| Some(c.key) == by)
            });
            let mates = self.doc.project.piece.in_step(&shown).len() + usize::from(old.is_some());
            shared = (mates > 1).then_some(mates);
        }
        // What there are no words for isn't anyone's to change.
        list.retain(|s| words::setting(&family, &s.key.0).is_some());
        // How many are in step is where a layer steps out of line.
        let ours = |s: &Setting| {
            shared.is_some() && s.key.0 != "levels" && drawing::is_shared(&family, &s.key)
        };
        list.sort_by_key(|s| {
            let last = LAST.iter().position(|l| *l == s.key.0);
            (ours(s), last.map_or(0, |at| at + 1))
        });
        let at = list.iter().position(ours);
        Rows {
            shared: at.zip(shared),
            family,
            list,
            live: read.is_some() && old.is_none(),
        }
    }

    /// Whether `band` was drawn, but not to the end.
    fn is_broken(&self, band: &Band) -> bool {
        self.eval.as_ref().is_some_and(|(_, _, e)| {
            e.layers.iter().any(|l| {
                let g = l.geom.layer();
                !g.failures.is_empty() && g.read.iter().any(|r| r.band == band.id)
            })
        })
    }

    /// Another draw of the same pattern, which chance draws.
    fn reroll(&mut self, ui: &mut Ui, layer: LayerId, band: &Band) {
        if ui
            .add(IconButton::new(Icon::DICE_FIVE, "Re-roll"))
            .tip("Re-roll: the same settings, another draw")
            .clicked()
        {
            self.send_edit(Edit::RerollBand {
                layer,
                band: band.id,
                seed: crate::io::now_ms() ^ (u64::from(band.id.get()) << 40),
            });
        }
    }

    /// One setting's row; its new value when it changed.
    fn setting_row(
        &mut self,
        ui: &mut Ui,
        family: &str,
        key: &ParamKey,
        value: &ParamValue,
        range: Option<(i64, i64)>,
        words: &Words,
    ) -> Option<ParamValue> {
        match value {
            ParamValue::Int(v) if words.unit == Unit::Switch => {
                let (off, most) = range.unwrap_or((0, 1));
                let mut on = *v != off;
                let r = hover(ui.check(&mut on, words.name), words.about);
                r.changed()
                    .then_some(ParamValue::Int(if on { most } else { off }))
            }
            ParamValue::Int(v) => {
                let to = self.number(ui, words, (*v, range), shown(words.unit))?;
                Some(ParamValue::Int(to))
            }
            ParamValue::Len(um) => {
                let now = i64::from(um.get());
                let to = self.number(ui, words, (now, range), shown(Unit::Length))?;
                Um::new_checked(to).ok().map(ParamValue::Len)
            }
            ParamValue::Bool(b) => {
                let mut on = *b;
                let r = hover(ui.check(&mut on, words.name), words.about);
                r.changed().then_some(ParamValue::Bool(on))
            }
            ParamValue::Text(t) if key.0 == "motifs" => motif_rows(ui, t).map(ParamValue::Text),
            ParamValue::Text(t) => {
                let list = words::choices(family, &key.0);
                let to = if list.is_empty() {
                    draft_row(ui, (family, &key.0), t, words)
                } else {
                    ui.row(words.name, |ui, id| {
                        let credit = |o: &str| {
                            let p = ll_gen::folk::preset(o).filter(|_| key.0 == "folk");
                            p.map_or("", |p| p.credit)
                        };
                        let shown = list
                            .iter()
                            .find(|(o, _)| o == t)
                            .map_or(t.as_str(), |o| o.1);
                        let mut to = None;
                        let r = ui.pick(
                            ComboBox::from_id_salt(("setting", key.0.as_str()))
                                .selected_text(shown),
                            |ui| {
                                for (o, name) in list {
                                    let r = ui.selectable_label(o == t, *name);
                                    if hover(r, credit(o)).clicked() {
                                        to = Some((*o).to_owned());
                                    }
                                }
                            },
                        );
                        let about = [words.about, credit(t)].join(" ");
                        hover(r.response.labelled_by(id), about.trim());
                        to
                    })
                };
                to.filter(|new| new != t).map(ParamValue::Text)
            }
        }
    }

    /// A number's row, its box filled as far as it is through `range`.
    fn number(
        &mut self,
        ui: &mut Ui,
        words: &Words,
        now: (i64, Option<(i64, i64)>),
        shown: (f64, &str),
    ) -> Option<i64> {
        ui.row(words.name, |ui, id| {
            ui.spacing_mut().interact_size.x = ui.available_width();
            self.number_box(ui, id, words.about, now, shown)
        })
    }

    /// A length's row, in mm: its new value in µm when it changed.
    pub(super) fn mm_row(
        &mut self,
        ui: &mut Ui,
        (label, about): (&str, &str),
        now: i32,
        range: core::ops::RangeInclusive<i32>,
    ) -> Option<i32> {
        ui.row(label, |ui, id| {
            ui.spacing_mut().interact_size.x = ui.available_width();
            self.mm_box(ui, id, about, now, range)
        })
    }

    /// [`Self::number_box`] for a length in mm.
    pub(super) fn mm_box(
        &mut self,
        ui: &mut Ui,
        label: egui::Id,
        about: &str,
        now: i32,
        range: core::ops::RangeInclusive<i32>,
    ) -> Option<i32> {
        let range = Some((i64::from(*range.start()), i64::from(*range.end())));
        let now = (i64::from(now), range);
        let to = self.number_box(ui, label, about, now, (1_000.0, " mm"))?;
        i32::try_from(to).ok()
    }

    /// A number to drag or type, `per` of its units to one shown; its new
    /// value when it changed. Dragging it is one undo step.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "lengths in µm and angles in millidegrees, far below 2⁵²"
    )]
    pub(super) fn number_box(
        &mut self,
        ui: &mut Ui,
        label: egui::Id,
        about: &str,
        (now, range): (i64, Option<(i64, i64)>),
        (per, unit): (f64, &str),
    ) -> Option<i64> {
        let mut shown = now as f64 / per;
        let range = range.map(|(lo, hi)| (lo as f64 / per, hi as f64 / per));
        let decimals = if per > 1.0 { 2 } else { 0 };
        let r = number(ui, label, about, &mut shown, range, (decimals, unit));
        self.track_gesture(&r);
        let to = (shown * per).round() as i64;
        (r.changed() && to != now).then_some(to)
    }
}

/// The patterns a layer can have, by kind; the one that was picked.
fn pattern_picker(ui: &mut Ui, label: egui::Id, band: &Band) -> Option<&'static str> {
    let mut to = None;
    let now = band.family.as_str();
    let r = ui.pick(
        ComboBox::from_id_salt(("family", band.id.get()))
            .selected_text(words::family(now).unwrap_or(now))
            .height(520.0),
        |ui| {
            ui.set_min_width(360.0);
            ui.columns_const(|[left, right]| {
                for (k, (group, list)) in words::GROUPS.iter().enumerate() {
                    let ui = if k < 2 { &mut *left } else { &mut *right };
                    ui.label(theme::small(*group, ui));
                    for (f, name) in *list {
                        if ui.selectable_label(*f == now, *name).clicked() {
                            to = Some(*f);
                        }
                    }
                    ui.add_space(6.0);
                }
            });
        },
    );
    r.response
        .labelled_by(label)
        .tip("Another pattern for this layer: its rim, walls and hang hole stay");
    to.filter(|f| *f != now)
}

/// A rosette's rings, each with its motif, from the middle out.
fn motif_rows(ui: &mut Ui, t: &str) -> Option<String> {
    const MOST: usize = 6;
    let all = words::choices("rosette", "motifs");
    let mut list: Vec<String> = t.split(',').map(str::to_owned).collect();
    let mut changed = false;
    let mut out = None;
    let n = list.len();
    for (k, m) in list.iter_mut().enumerate() {
        ui.row(&format!("Ring {}", k + 1), |ui, id| {
            ui.spacing_mut().combo_width -= 26.0 + ui.spacing().item_spacing.x;
            let shown = all.iter().find(|(o, _)| o == m).map_or(m.as_str(), |o| o.1);
            let combo = ComboBox::from_id_salt(("motif", k)).selected_text(shown);
            let r = ui.pick(combo, |ui| {
                for (o, name) in all {
                    if ui.selectable_label(m == o, *name).clicked() && m != o {
                        (*o).clone_into(m);
                        changed = true;
                    }
                }
            });
            r.response
                .labelled_by(id)
                .tip("Its motif. Ring 1 is the innermost");
            let name = format!("Remove ring {}", k + 1);
            if ui
                .add_enabled(n > 1, IconButton::new(Icon::MINUS, &name))
                .tip(&name)
                .clicked()
            {
                out = Some(k);
            }
        });
    }
    if let Some(k) = out {
        list.remove(k);
        changed = true;
    }
    if n < MOST {
        ui.row("", |ui, _| {
            if ui.button("Add a ring").clicked() {
                list.push(all[n % all.len()].0.to_owned());
                changed = true;
            }
        });
    }
    changed.then(|| list.join(","))
}

/// Words of your own (a shape's formula, a map's title).
fn draft_row(ui: &mut Ui, of: (&str, &str), t: &str, words: &Words) -> Option<String> {
    let label = ui.label(words.name).id;
    let id = ui.make_persistent_id(("draft", of));
    let formula = of.0 != ll_model::imported::FAMILY;
    let font = if formula {
        TextStyle::Monospace
    } else {
        TextStyle::Body
    };
    draft(ui, (id, label), (t, words.about), |e| e.font(font))
}

/// A box with `now` in it, to type in: a draft that's kept as `id` while you
/// type, and given back on Enter or on leaving the box. Esc drops it.
fn draft(
    ui: &mut Ui,
    (id, label): (egui::Id, egui::Id),
    (now, about): (&str, &str),
    dressed: impl FnOnce(TextEdit<'_>) -> TextEdit<'_>,
) -> Option<String> {
    let id = id.with("draft");
    let typed = ui.data(|d| d.get_temp::<String>(id));
    let mut words = typed.unwrap_or_else(|| now.to_owned());
    let e = TextEdit::singleline(&mut words).desired_width(f32::INFINITY);
    let r = hover(ui.field(dressed(e)).labelled_by(label), about);
    if r.changed() {
        ui.data_mut(|d| d.insert_temp(id, words));
    }
    if r.gained_focus() {
        r.scroll_to_me(None);
    }
    if !r.lost_focus() {
        return None;
    }
    let typed = ui.data_mut(|d| d.remove_temp::<String>(id));
    let dropped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    typed.filter(|t| t != now && !dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name too long for its column would end in "…".
    #[test]
    fn every_settings_name_fits_its_column() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        theme::one_frame(&ctx);
        let round = ll_model::project::Outline::Circle {
            diameter: ll_model::units::Um::new_checked(120_000).unwrap(),
        };
        let with = ll_gen::family::Ctx {
            min_gap: 2_500,
            tol: 50,
            cover: None,
            grain: ll_gen::family::Grain::PLY,
        };
        let font = TextStyle::Body.resolve(&ctx.global_style());
        let mut long = std::collections::BTreeSet::new();
        // By itself, and as one of a few layers in step.
        let alone = std::collections::BTreeMap::new();
        let shares = [(ParamKey("levels".to_owned()), ParamValue::Int(4))];
        let all = [alone, shares.into()];
        let each = ll_gen::family::FAMILIES.iter();
        for (family, params) in each.flat_map(|f| all.iter().map(move |p| (*f, p.clone()))) {
            let band = Band {
                id: ll_model::ids::BandId::new(1),
                family: family.to_owned(),
                params,
                seed: 7,
            };
            for s in ll_gen::family::settings(&band, &round, &with) {
                let Some(w) = words::setting(family, &s.key.0) else {
                    continue;
                };
                // A tick box has the whole row.
                if w.unit == Unit::Switch {
                    continue;
                }
                let wide = ctx.fonts_mut(|f| {
                    f.layout_no_wrap(w.name.to_owned(), font.clone(), egui::Color32::WHITE)
                        .size()
                        .x
                });
                if wide > crate::controls::LABEL {
                    long.insert(w.name);
                }
            }
        }
        assert!(long.is_empty(), "{long:?}");
    }

    #[test]
    fn a_dragged_layer_lands_where_the_line_is() {
        // Four layers: the front, 3, at the top.
        let rows: Vec<Rect> = [0.0, 50.0, 100.0, 150.0]
            .into_iter()
            .map(|y| Rect::from_min_size(pos2(0.0, y), vec2(200.0, 46.0)))
            .collect();
        // The front to the very back, past the last row's middle.
        assert_eq!(landing(&rows, 3, 190.0), (0, 197.0));
        // The back to the very front.
        assert_eq!(landing(&rows, 0, 5.0), (3, -1.0));
        // One place each way.
        assert_eq!(landing(&rows, 3, 80.0).0, 2);
        assert_eq!(landing(&rows, 2, 10.0).0, 3);
        // Let go near where it was: it stays.
        for (i, y) in [(3, 20.0), (3, 60.0), (2, 60.0), (2, 100.0), (0, 170.0)] {
            assert_eq!(landing(&rows, i, y).0, i, "layer {i} at {y}");
        }
    }

    use crate::app::testing::{Window, click, drawn, piece_window, type_in, until};
    use crate::app::{Style, um};
    use egui::{Key, Modifiers, Role};
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    use ll_engine::export::PartKind;
    use ll_model::project::Project;
    use ll_model::recipe::Recipe;

    fn open(style: Style) -> Window {
        piece_window(Recipe::new(style.id(), 4, um(200_000)))
    }

    fn project(h: &Window) -> Arc<Project> {
        Arc::clone(&h.state().doc.project)
    }

    /// The number called `name` in the selected layer.
    fn number_in(h: &Window, layer: usize, key: &str) -> i64 {
        let p = project(h);
        let band = &p.piece.layers[layer].bands[0];
        band.params[&ParamKey(key.to_owned())].number().unwrap()
    }

    /// The box that's dragged narrows and gets its way back only once it's
    /// let go: a drag from the recipe's own number goes all the way.
    #[test]
    fn a_setting_can_be_dragged_from_where_the_recipe_had_it() {
        let mut h = open(Style::Lace);
        let was = project(&h);
        let front = was.piece.layers.len() - 1;
        let before = number_in(&h, front, "hub");
        let centre = |h: &Window| h.get_by_role_and_label(Role::SpinButton, "Centre").rect();
        let (at, wide) = (centre(&h).center(), centre(&h).width());
        h.drag_at(at);
        h.run_steps(1);
        let mut seen = vec![before];
        for k in 1..=30_u8 {
            h.hover_at(pos2(at.x - 2.0 * f32::from(k), at.y));
            h.run_steps(2);
            std::thread::sleep(std::time::Duration::from_millis(4));
            seen.push(number_in(&h, front, "hub"));
        }
        assert!(
            (centre(&h).width() - wide).abs() < 0.5,
            "it keeps its width"
        );
        assert!(h.query_by_label("Put back Centre").is_none());
        let far = pos2(at.x - 60.0, at.y);
        h.drop_at(far);
        h.run_steps(3);
        until(&mut h, "let go", |a| a.doc.project.made.is_some());
        seen.dedup();
        assert!(seen.len() > 8, "it followed the pointer: {seen:?}");
        assert!(centre(&h).width() < wide - 20.0);
        assert!(h.query_by_label("Put back Centre").is_some());
        // The whole drag is one undo step.
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        until(&mut h, "undone", |a| a.doc.project == was);
        assert!(h.query_by_label("Put back Centre").is_none());
    }

    #[test]
    fn what_you_changed_is_marked_and_can_be_put_back() {
        let mut h = open(Style::Lace);
        let was = project(&h);
        type_in(&mut h, "Walls", "4");
        type_in(&mut h, "Rim", "22");
        until(&mut h, "two changes", |a| {
            let p = &a.doc.project;
            let front = p.piece.layers.last().unwrap();
            p.since_made(front) == Since::Changed && front.bands[0] != was.piece.layers[3].bands[0]
        });
        h.run_steps(3);
        // One of them.
        click(&mut h, "Put back Walls");
        until(&mut h, "the walls", |a| {
            let b = &a.doc.project.piece.layers[3].bands[0];
            let was = &was.piece.layers[3].bands[0];
            let wall = ParamKey("wall".to_owned());
            b.params.get(&wall) == was.params.get(&wall)
        });
        assert!(h.query_by_label("Put back Walls").is_none());
        assert_eq!(number_in(&h, 3, "rim"), 22_000);
        // Another pattern, back to the recipe's.
        h.state_mut().send_edit(Edit::SetFamily {
            layer: was.piece.layers[3].id,
            band: was.piece.layers[3].bands[0].id,
            family: "voronoi".to_owned(),
        });
        until(&mut h, "cells", |a| {
            a.doc.project.piece.layers[3].bands[0].family == "voronoi"
        });
        assert!(h.query_by_label("Re-roll").is_some(), "drawn by chance");
        click(&mut h, "Put back its pattern");
        until(&mut h, "the web", |a| {
            a.doc.project.piece.layers[3].bands[0].family == "web"
        });
        assert!(h.query_by_label("Re-roll").is_none(), "no chance in a web");
        drawn(&mut h);
        // All of it at once.
        type_in(&mut h, "Rim", "24");
        until(&mut h, "changed", |a| {
            let front = &a.doc.project.piece.layers[3];
            front.bands[0].params[&ParamKey("rim".to_owned())].number() == Some(24_000)
        });
        click(&mut h, "Put back layer 4");
        until(&mut h, "as it was made", |a| {
            a.doc.project.piece == was.piece && a.doc.project.made.is_none()
        });
    }

    /// The rows for another pattern's settings are there once it's drawn,
    /// all at once. Until then the old one's stay where they are, and take
    /// no click that was meant for what comes in their place.
    #[test]
    fn another_patterns_settings_come_all_at_once() {
        let mut h = open(Style::Lace);
        // The numbers on the right, by name, and whether they're held.
        let names = |h: &Window| -> Vec<(String, bool)> {
            h.query_all_by_role(Role::SpinButton)
                .filter(|n| n.rect().left() > 1_100.0)
                .map(|n| n.accesskit_node())
                .map(|n| (n.label().unwrap_or_default(), n.is_disabled()))
                .collect()
        };
        let before = names(&h);
        let is = |list: &[(String, bool)], name: &str| list.iter().any(|(n, _)| n == name);
        assert!(is(&before, "Rings") && before.iter().all(|(_, off)| !off));
        let front = &project(&h).piece.layers[3];
        let cells = Edit::SetFamily {
            layer: front.id,
            band: front.bands[0].id,
            family: "voronoi".to_owned(),
        };
        h.state().engine.hold();
        h.state_mut().send_edit(cells);
        h.run_steps(3);
        // The same rows, in the same places.
        let held = names(&h);
        let only =
            |list: &[(String, bool)]| list.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        assert_eq!(only(&held), only(&before));
        let rim = |list: &[(String, bool)]| list.iter().rfind(|(n, _)| n == "Rim").unwrap().1;
        assert!(rim(&held), "it takes no change yet");
        h.state().engine.go_on();
        drawn(&mut h);
        let after = names(&h);
        assert!(!is(&after, "Rings") && is(&after, "Cell size"), "{after:?}");
        assert!(after.iter().all(|(_, off)| !off), "{after:?}");
        type_in(&mut h, "Rim", "24");
        assert_eq!(number_in(&h, 3, "rim"), 24_000);
    }

    /// A layer's name is a line under its place, there on Enter and one step
    /// to undo; without one it's the pattern that's there.
    #[test]
    fn a_layer_can_be_named() {
        let mut h = open(Style::Lace);
        let back = project(&h).piece.layers[0].clone();
        let was = words::patterns(&back);
        let row = |words: &str| format!("1 Back, {words}");
        // Double-clicked, its name is there to type.
        let twice = |h: &mut Window, row: &str| {
            let pos = h.get_by_label(row).rect().center();
            h.hover_at(pos);
            h.run_steps(1);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let clicks = [true, false, true, false].map(button);
            h.input_mut().events.extend(clicks);
            h.run_steps(3);
        };
        twice(&mut h, &row(&was));
        assert_eq!(h.state().selected, 0);
        const NAME: &str = "Name of layer 1";
        assert!(h.get_by_role_and_label(Role::TextInput, NAME).is_focused());
        h.event(egui::Event::Text("Petals".to_owned()));
        h.run_steps(2);
        assert!(project(&h).piece.layers[0].name.is_none(), "a draft yet");
        h.key_press(Key::Enter);
        h.run_steps(3);
        let _ = h.get_by_label(&row(&format!("Petals ({was})")));
        assert_eq!(
            project(&h).since_made(&project(&h).piece.layers[0]),
            Since::Made
        );
        // Double-clicked again, all of it is there to type over; Esc drops
        // what was typed, and nothing else.
        twice(&mut h, &row(&format!("Petals ({was})")));
        h.event(egui::Event::Text("Leaves".to_owned()));
        h.run_steps(2);
        let typed = |h: &Window| h.get_by_role_and_label(Role::TextInput, NAME).value();
        assert_eq!(typed(&h).as_deref(), Some("Leaves"));
        h.key_press(Key::Escape);
        h.run_steps(3);
        assert!(!h.get_by_role_and_label(Role::TextInput, NAME).is_focused());
        assert_eq!(typed(&h).as_deref(), Some("Petals"));
        // It's what the exploded view and the sheets call it, too.
        let (_, contents) = h.state().sheet_name(0, &[PartKind::Layer(0)]);
        assert_eq!(contents, "layer 1 (Petals)");
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        let _ = h.get_by_label(&row(&was));
    }

    /// A street map's title is words of your own: typed over, there on
    /// Enter, and one step to undo.
    #[test]
    fn a_maps_title_can_be_changed() {
        let ring = |a: i32, b: i32| vec![(a, a), (b, a), (b, b), (a, b)];
        let layers = [
            ("back".to_owned(), vec![ring(0, 140_000)]),
            (
                "roads".to_owned(),
                vec![ring(0, 140_000), ring(30_000, 110_000)],
            ),
        ];
        let made = ll_engine::byo::piece(
            &layers,
            ll_model::project::Assembly::Spaced { gap: um(6_000) },
            ll_engine::byo::Opts::default(),
        );
        let mut piece = made.unwrap().piece;
        let front = Arc::make_mut(piece.layers.last_mut().unwrap());
        front.bands[0] = ll_model::imported::with_title(&front.bands[0], "Hakney", false);
        let doc = crate::app::document_of(piece, "A map");
        let mut h = crate::app::testing::window_with(|app| {
            app.enter(crate::app::document::Opening::made(doc));
        });
        h.set_size(egui::vec2(1440.0, 1500.0));
        drawn(&mut h);
        let title = |a: &App| {
            let front = a.doc.project.piece.layers.last().unwrap();
            ll_model::imported::title(&front.bands[0]).map(|(t, _)| t)
        };
        assert_eq!(title(h.state()).as_deref(), Some("Hakney"));
        // By its name in the drawing; there's nothing to lock against Shuffle.
        let _ = h.get_by_label("1 Back, back");
        assert!(h.query_by_label("Lock layer 1").is_none());
        h.get_by_role_and_label(Role::TextInput, "Title").focus();
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run_steps(1);
        h.event(egui::Event::Text("Hackney".to_owned()));
        h.run_steps(2);
        assert_eq!(title(h.state()).as_deref(), Some("Hakney"), "a draft yet");
        h.key_press(Key::Enter);
        h.run_steps(3);
        until(&mut h, "the title", |a| {
            title(a).as_deref() == Some("Hackney")
        });
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(3);
        until(&mut h, "the old one", |a| {
            title(a).as_deref() == Some("Hakney")
        });
    }

    /// What the drawing's layers have for a setting, from the back; the back
    /// itself is plain.
    fn each(p: &Project, key: &str) -> Vec<Option<i64>> {
        let key = ParamKey(key.to_owned());
        let of = |l: &Arc<Layer>| l.bands[0].params.get(&key).and_then(ParamValue::number);
        p.piece.layers[1..].iter().map(of).collect()
    }

    /// The names of the boxes in the right panel.
    fn boxes(h: &Window) -> Vec<String> {
        h.query_all_by_role(Role::SpinButton)
            .filter(|n| n.rect().left() > 1_100.0)
            .filter_map(|n| n.accesskit_node().label())
            .collect()
    }

    #[test]
    fn layers_that_are_one_drawing_change_together() {
        let mut h = open(Style::Tracery);
        let was = project(&h);
        // Its windows are under Pattern, and only there.
        let own = ["Layers in step", "Its place", "Hang hole"];
        let all = ["Bars", "Turn", "Walls", "Rim"];
        assert_eq!(boxes(&h), [&own[..], &all].concat());
        let _ = h.get_by_label("On all 3 layers in step");
        assert!(h.query_by_label("Windows").is_some());
        type_in(&mut h, "Rim", "22");
        until(&mut h, "all of them", |a| {
            each(&a.doc.project, "rim") == [Some(22_000); 3]
        });
        // One of its own, and the pattern's with them: one step back each.
        type_in(&mut h, "Its place", "2");
        until(&mut h, "the front alone", |a| {
            each(&a.doc.project, "level") == [Some(1), Some(2), Some(2)]
        });
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        until(&mut h, "undone", |a| a.doc.project == was);
        drawn(&mut h);
        // Out of line it has a window of its own to change.
        type_in(&mut h, "Layers in step", "0");
        until(&mut h, "alone", |a| {
            each(&a.doc.project, "levels") == [Some(3), Some(3), Some(0)]
        });
        drawn(&mut h);
        assert!(h.query_by_label("On all 3 layers in step").is_none());
        let now = boxes(&h);
        assert_eq!(now[..4], ["Windows", "Centre lobes", "Centre", "Bars"]);
        type_in(&mut h, "Rim", "25");
        until(&mut h, "its rim", |a| {
            each(&a.doc.project, "rim") == [Some(18_000), Some(18_000), Some(25_000)]
        });
        // And back, as the others are.
        click(&mut h, "Put back Layers in step");
        until(&mut h, "in line", |a| {
            each(&a.doc.project, "rim") == [Some(18_000); 3]
        });
    }

    /// A landscape's sky, whose first setting nobody is shown.
    #[test]
    fn a_sky_on_two_layers_is_one_drawing() {
        let mut h = open(Style::Landscape);
        click(&mut h, "1 Back, Landscape");
        drawn(&mut h);
        let first = ["Layers in step", "Its place", "Hang hole", "Sun"];
        assert_eq!(boxes(&h)[..4], first);
        let own = h
            .get_by_role_and_label(Role::SpinButton, "Hang hole")
            .rect();
        let shared = h.get_by_label("On both layers in step").rect();
        let sun = h.get_by_role_and_label(Role::SpinButton, "Sun").rect();
        assert!(own.bottom() < shared.top() && shared.bottom() < sun.top());
        type_in(&mut h, "Sun", "12");
        until(&mut h, "both", |a| {
            let key = ParamKey("sun".to_owned());
            let of = |l: &Arc<Layer>| l.bands[0].params.get(&key).and_then(ParamValue::number);
            let suns: Vec<_> = a.doc.project.piece.layers.iter().map(of).collect();
            suns == [Some(12_000), Some(12_000), None, None]
        });
    }

    /// Another draw is a change of its own, and can be put back too.
    #[test]
    fn a_reroll_can_be_put_back() {
        let mut h = open(Style::Voronoi);
        let was = project(&h);
        click(&mut h, "Re-roll");
        until(&mut h, "another draw", |a| a.doc.project.piece != was.piece);
        click(&mut h, "Put back its pattern");
        until(&mut h, "the first draw", |a| {
            a.doc.project.piece == was.piece
        });
    }
}
