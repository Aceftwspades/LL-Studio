//! The checks (UI_DESIGN §3.8): what was found on the piece, in plain words
//! and worst first, one row for each kind of finding on a layer. Show brings
//! its places into view one after the other; a note is accepted ("cut as
//! it is"), which the export asks of every note. Last comes what's only to
//! know: a layer that hardly shows.

use super::App;
use crate::controls::{BESIDE, Controls, IconButton, Tip, Tone};
use crate::icon::Icon;
use crate::io;
use crate::theme::{self, colors};
use eframe::egui;
use egui::{Align, Label, Layout, Ui, Vec2};
use ll_core::geom::Point;
use ll_engine::document::Change;
use ll_engine::pipeline::{LayerIssue, ProfilesIn};
use ll_export::svg::write::mm;
use ll_model::edit::Edit;
use ll_model::imported::{BRIDGE, FAMILY, bridged};
use ll_model::issue::{IssueCode, IssueId, Severity, hidden};
use ll_model::project::{Band, ParamKey, ParamValue};
use ll_model::words::{capital, count};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The findings of one kind on one layer.
pub(super) struct Found {
    /// The layer, 0 at the back.
    pub(super) layer: usize,
    pub(super) code: IssueCode,
    /// Each place it was found at.
    pub(super) places: Vec<(IssueId, Point)>,
}

/// Findings by layer and kind: errors first, then the notes, then what's to
/// know, each from the back layer to the front.
pub(super) fn grouped(
    list: impl Iterator<Item = (usize, IssueCode, IssueId, Point)>,
) -> Vec<Found> {
    let mut by: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for (layer, code, id, at) in list {
        let rank = match code.severity() {
            Severity::Hard => 0,
            Severity::Advisory => 1,
            Severity::Info => 2,
        };
        by.entry((rank, layer, code)).or_default().push((id, at));
    }
    by.into_iter()
        .map(|((_, layer, code), places)| Found {
            layer,
            code,
            places,
        })
        .collect()
}

/// How bad a finding is that nobody has accepted.
pub(super) fn tone_of(code: IssueCode) -> Tone {
    match code.severity() {
        Severity::Hard => Tone::Error,
        Severity::Advisory => Tone::Warning,
        Severity::Info => Tone::Info,
    }
}

/// What's wrong at so `many` places of a layer, in a sentence: `limits` is
/// what the wood it's cut from asks for, and `area` how much of the layer
/// shows, if that's what it's about.
pub(super) fn in_words(
    code: IssueCode,
    many: usize,
    limits: Option<ProfilesIn>,
    area: i64,
) -> String {
    let one = many == 1;
    match (code, limits) {
        (IssueCode::ThinWall, Some(p)) => {
            let walls = if one { "A wall" } else { "Walls" };
            let least = mm(p.min_width);
            if p.grain_milli > 1_000 {
                let across = i64::from(p.min_width) * i64::from(p.grain_milli) / 1_000;
                let across = mm(i32::try_from(across).unwrap_or(i32::MAX));
                format!(
                    "{walls} too thin for this wood: it needs {least} mm along the grain, {across} mm across it."
                )
            } else {
                format!("{walls} under {least} mm, too thin for this wood.")
            }
        }
        (IssueCode::NarrowGap, Some(p)) => {
            let gaps = if one { "A gap" } else { "Gaps" };
            let least = mm(p.min_gap);
            format!("{gaps} under {least} mm, too narrow to cut cleanly in this wood.")
        }
        (IssueCode::NotConnected, _) if !one => {
            "Pieces would fall out: they aren't connected to the rest of the layer.".to_owned()
        }
        (IssueCode::ThinBridge, _) if !one => {
            "Parts hang by walls too thin for how far they reach: a touch at their far ends can snap them."
                .to_owned()
        }
        (IssueCode::LayerHidden, _) => sentence(&hidden(area)),
        (code, _) => sentence(code.words()),
    }
}

/// `words` as a sentence.
fn sentence(words: &str) -> String {
    if words.is_empty() {
        return String::new();
    }
    capital(words) + "."
}

impl App {
    /// What the checks last found, each with its layer (0 at the back). Until
    /// they've been through the last change, that's what they found before it:
    /// the quick look that comes first doesn't know, and an error that's still
    /// there mustn't vanish and come back.
    pub(super) fn issues(&self) -> impl Iterator<Item = (usize, &LayerIssue)> {
        let layers = &self.doc.project.piece.layers;
        let on = |i: &LayerIssue| layers.iter().position(|l| l.id == i.layer);
        let all = self.issues.iter().flatten();
        all.filter_map(move |i| Some((on(i)?, i)))
    }

    /// The errors on the open piece, and the notes nobody has accepted.
    pub(super) fn found(&self) -> (usize, usize) {
        self.tally(|_| true)
    }

    /// The same on layer `i` alone.
    pub(super) fn found_on(&self, i: usize) -> (usize, usize) {
        self.tally(|layer| layer == i)
    }

    fn tally(&self, of: impl Fn(usize) -> bool) -> (usize, usize) {
        let (mut errors, mut notes) = (0, 0);
        for (_, issue) in self.issues().filter(|(layer, _)| of(*layer)) {
            match issue.finding.code.severity() {
                Severity::Hard => errors += 1,
                Severity::Advisory if !self.accepted(&issue.id) => notes += 1,
                _ => {}
            }
        }
        (errors, notes)
    }

    /// Whether a note was accepted.
    pub(super) fn accepted(&self, id: &IssueId) -> bool {
        self.doc.acks.contains_key(id)
    }

    /// Accepts the notes `ids`, or takes that back.
    fn accept(&mut self, ids: impl IntoIterator<Item = IssueId>, on: bool) {
        for issue in ids {
            if self.accepted(&issue) != on {
                self.change(if on {
                    let at = io::now_iso();
                    Change::Ack { issue, at }
                } else {
                    Change::Unack(issue)
                });
            }
        }
    }

    /// Accepts every note there is.
    pub(super) fn accept_all(&mut self) {
        let notes = self
            .issues()
            .filter(|(_, i)| i.finding.code.severity() == Severity::Advisory);
        let notes: Vec<IssueId> = notes.map(|(_, i)| i.id).collect();
        self.accept(notes, true);
        self.say("Every note is accepted: the piece is cut as it is");
    }

    pub(super) fn checks_panel(&mut self, ui: &mut Ui) {
        let focus = std::mem::take(&mut self.checks_focus);
        let list = grouped(
            self.issues()
                .map(|(layer, i)| (layer, i.finding.code, i.id, i.finding.at)),
        );
        if list.is_empty() && !focus {
            return;
        }
        ui.add_space(4.0);
        ui.separator();
        let (_, open) = self.found();
        let heading = ui
            .horizontal(|ui| {
                let heading = ui.heading("Checks");
                if open > 0 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let r = ui.button("Accept all notes");
                        if r.tip("Cut the piece as it is: accepts every note on it")
                            .clicked()
                        {
                            self.accept_all();
                        }
                    });
                }
                heading
            })
            .inner;
        if focus {
            heading.scroll_to_me(Some(Align::TOP));
        }
        if list.is_empty() {
            ui.weak(match self.issues {
                Some(_) => "Nothing to fix or look at.",
                None => "Checking…",
            });
        }
        for found in &list {
            self.found_row(ui, found);
        }
    }

    /// One kind of finding on one layer.
    fn found_row(&mut self, ui: &mut Ui, found: &Found) {
        let c = colors(ui);
        let ids = || found.places.iter().map(|p| p.0);
        let severity = found.code.severity();
        let mut ok = ids().all(|id| self.accepted(&id));
        let tone = match severity {
            Severity::Advisory if ok => Tone::Ok,
            _ => tone_of(found.code),
        };
        let n = found.places.len();
        // Which of its places is in view.
        let now = found.places.iter().position(|p| Some(p.0) == self.looking);
        let place = match now {
            Some(k) if n > 1 => format!(" · place {} of {n}", k + 1),
            _ if n > 1 => format!(" · {}", count(n, "place")),
            _ => String::new(),
        };
        let mut show = false;
        let row = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let side = Vec2::new(BESIDE, ui.spacing().interact_size.y);
            let (at, _) = ui.allocate_exact_size(side, egui::Sense::hover());
            tone.icon().paint(ui.painter(), at, tone.color(c));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let name = format!("Layer {}{place}", found.layer + 1);
                ui.horizontal(|ui| {
                    ui.label(theme::strong(name.as_str()));
                    if severity == Severity::Info {
                        // About the layer as a whole: no place to show.
                        return;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (what, about) = if now.is_some() && n > 1 {
                            (
                                "Show the next place",
                                "The next of these places on the piece",
                            )
                        } else {
                            ("Show the place", "Where it is on the piece")
                        };
                        let b = IconButton::new(Icon::TARGET, what).small();
                        show = ui.add(b).tip(about).clicked();
                    });
                });
                for words in self.found_words(found) {
                    ui.add(Label::new(theme::small(words, ui)).wrap());
                }
                if let Some((name, edits)) = self.fix(found)
                    && ui.button(name).clicked()
                {
                    self.in_one_step(edits);
                }
                // The back one holds the piece together, seen or not.
                if found.code == IssueCode::LayerHidden && found.layer > 0 {
                    let r = ui.button(format!("Delete layer {}", found.layer + 1));
                    if r.tip("The piece looks much the same without it, and takes a sheet less to cut (Undo brings it back)")
                        .clicked()
                    {
                        self.delete_layer(found.layer);
                    }
                }
                if severity == Severity::Advisory {
                    let r = ui.check(&mut ok, "Accept").tip(
                        "Cut it as it is: once accepted, a note doesn't hold up the export",
                    );
                    if r.changed() {
                        self.accept(ids(), ok);
                    }
                }
            });
        });
        // Over its row the mouse brings its layer out on the piece, as it
        // does over the layer's own.
        if ui.rect_contains_pointer(row.response.rect) {
            self.hover_layer = Some(found.layer);
        }
        ui.add_space(2.0);
        if show {
            let next = now.map_or(0, |k| (k + 1) % n);
            self.look_at(found.layer, found.places[next]);
        }
    }

    /// What's wrong, in a sentence or two: a pattern that couldn't be drawn
    /// says why.
    fn found_words(&self, found: &Found) -> Vec<String> {
        if found.code == IssueCode::FeatureFailed
            && let Some(layer) = self.doc.project.piece.layers.get(found.layer)
        {
            let why = self.failures(layer);
            if !why.is_empty() {
                return why;
            }
        }
        // What the wood the layer is cut from asks for.
        let layer = self.doc.project.piece.layers.get(found.layer);
        let limits = self.limits().zip(layer).map(|(l, layer)| *l.of(layer.id));
        let first = found.places.first().map(|p| p.0);
        let mut mine = self.issues().filter(|(_, i)| Some(i.id) == first);
        let area = mine.next().map_or(0, |(_, i)| i.finding.area);
        vec![in_words(found.code, found.places.len(), limits, area)]
    }

    /// The change that puts a finding right, when there's one that does: its
    /// button's words and its edits.
    fn fix(&self, found: &Found) -> Option<(String, Vec<Edit>)> {
        let thicker = || {
            let (edits, wall) = self.thicken(found.layer)?;
            Some((format!("Thicken its walls to {} mm", mm(wall)), edits))
        };
        match found.code {
            IssueCode::ThinWall => thicker(),
            IssueCode::NotConnected => self.bridge(found.layer, "Tie it back with bars"),
            IssueCode::ThinBridge => {
                let bars = self.bridge(found.layer, "Hold it with more bars");
                bars.or_else(thicker)
            }
            _ => None,
        }
    }

    /// The change that has layer `i`'s loose pieces bridged, its button named
    /// `words`; `None` when they are, or it isn't a drawing of one's own.
    fn bridge(&self, i: usize, words: &str) -> Option<(String, Vec<Edit>)> {
        let layer = self.doc.project.piece.layers.get(i)?;
        let drawn = |b: &&Arc<Band>| b.family == FAMILY && !bridged(b);
        let band = layer.bands.iter().find(drawn)?.id;
        let edit = Edit::SetParam {
            layer: layer.id,
            band,
            key: ParamKey(BRIDGE.to_owned()),
            value: ParamValue::Bool(true),
        };
        Some((words.to_owned(), vec![edit]))
    }

    /// Brings a finding's place into view on the Stack, its layer selected.
    pub(super) fn look_at(&mut self, layer: usize, (id, at): (IssueId, Point)) {
        self.selected = layer;
        // A hidden layer shows again.
        if let Some(l) = self.doc.project.piece.layers.get(layer).map(|l| l.id)
            && !self.layer_shown(l)
        {
            self.hidden.remove(&l);
            self.solo = self.solo.filter(|s| *s == l);
        }
        self.looking = Some(id);
        self.look_to = Some(at);
        self.view = super::View::Stack;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_come_together_by_layer_and_kind_errors_first() {
        let at = |k: i32| Point::new(k, 0);
        let id = |k: u8| IssueId([k; 32]);
        let list = grouped(
            [
                (2, IssueCode::ThinWall, id(1), at(1)),
                (1, IssueCode::LayerHidden, id(2), at(2)),
                (2, IssueCode::NotConnected, id(3), at(3)),
                (0, IssueCode::ThinWall, id(4), at(4)),
                (2, IssueCode::ThinWall, id(5), at(5)),
            ]
            .into_iter(),
        );
        let told: Vec<_> = list
            .iter()
            .map(|f| (f.layer, f.code, f.places.len()))
            .collect();
        assert_eq!(
            told,
            [
                (2, IssueCode::NotConnected, 1),
                (0, IssueCode::ThinWall, 1),
                (2, IssueCode::ThinWall, 2),
                (1, IssueCode::LayerHidden, 1),
            ]
        );
        assert_eq!(list[2].places, [(id(1), at(1)), (id(5), at(5))]);
    }

    #[test]
    fn every_finding_reads_as_a_sentence() {
        for code in IssueCode::ALL {
            let s = sentence(code.words());
            assert!(s.starts_with(char::is_uppercase) && s.ends_with('.'), "{s}");
        }
        assert_eq!(sentence(""), "");
    }

    /// A drawing of one's own, 140 mm square, its layers from back to front:
    /// a square on a 3 mm bar in its window, and one that's loose.
    fn drawing() -> ll_model::project::Document {
        let square = |k: i32| {
            let (a, b) = (k * 1_000, (140 - k) * 1_000);
            vec![(a, a), (b, a), (b, b), (a, b)]
        };
        let (l, r) = (68_500, 71_500);
        let mut round = square(20);
        // Down one side of the bar, round the square and up the other.
        round.extend([(20_000, 20_000), (l, 20_000), (l, 30_000)]);
        let mut inside = square(30);
        inside.reverse();
        inside.rotate_left(3);
        round.extend(inside);
        round.extend([(r, 30_000), (r, 20_000)]);
        let hung = vec![square(0), round];
        let loose = vec![square(0), square(20), square(50)];
        let layers = [("hung".to_owned(), hung), ("loose".to_owned(), loose)];
        let gap = ll_model::units::Um::new_checked(6_000).unwrap();
        let spaced = ll_model::project::Assembly::Spaced { gap };
        let made = ll_engine::byo::piece(&layers, spaced, ll_engine::byo::Opts::default());
        super::super::document_of(made.unwrap().piece, "Mine")
    }

    #[test]
    fn a_layer_that_hardly_shows_is_told_of_and_can_go() {
        use super::super::testing::{click, until, window_with};
        use egui_kittest::kittest::Queryable as _;
        // Frames 140 mm square round square windows: the third layer's is the
        // smallest, and the second has nothing in it.
        let square = |k: i32| {
            let (a, b) = (k * 1_000, (140 - k) * 1_000);
            vec![(a, a), (b, a), (b, b), (a, b)]
        };
        let frame = |name: &str, k: i32| (name.to_owned(), vec![square(0), square(k)]);
        let layers = [frame("back", 30), frame("spare", 18), frame("front", 20)];
        let glued = ll_model::project::Assembly::Glued;
        let made = ll_engine::byo::piece(&layers, glued, ll_engine::byo::Opts::default());
        let document = super::super::document_of(made.unwrap().piece, "Mine");
        let mut h = window_with(|app| {
            app.enter(super::super::document::Opening::made(document));
        });
        h.set_size(egui::vec2(1440.0, 1500.0));
        let hidden = |n: usize| {
            move |a: &App| {
                let e = a
                    .eval
                    .as_ref()
                    .filter(|(r, _, e)| *r == a.rev && e.complete());
                let told =
                    |i: &&ll_engine::pipeline::LayerIssue| i.finding.code == IssueCode::LayerHidden;
                e.is_some_and(|(_, _, e)| e.issues.iter().filter(told).count() == n)
            }
        };
        until(&mut h, "it's told", hidden(1));
        h.run_steps(2);
        let none = "None of it shows past the layers in front.";
        assert!(h.query_by_label(none).is_some());
        // To know: nothing to accept, no place to show, nothing in the way.
        assert_eq!(h.state().found(), (0, 0));
        assert!(h.query_by_label("No errors or notes").is_some());
        assert!(h.query_by_label("1 layer hardly shows").is_some());
        assert!(h.query_by_label("Accept").is_none());
        assert!(h.query_by_label("Show the place").is_none());
        // It can go, and come back.
        click(&mut h, "Delete layer 2");
        until(&mut h, "it's gone", hidden(0));
        h.run_steps(2);
        let names = |a: &App| -> Vec<String> {
            let layers = a.doc.project.piece.layers.iter();
            layers.filter_map(|l| l.name.clone()).collect()
        };
        assert_eq!(names(h.state()), ["back", "front"]);
        assert!(h.query_by_label("1 layer hardly shows").is_none());
        assert_eq!(h.state().notices.last(), "Deleted layer 2");
        h.state_mut().undo();
        until(&mut h, "it's back", hidden(1));
        assert_eq!(names(h.state()), ["back", "spare", "front"]);
        // The one at the back holds the piece together, seen or not.
        let layer = h.state().doc.project.piece.layers[1].id;
        h.state_mut().send_edit(Edit::MoveLayer { layer, index: 0 });
        until(&mut h, "it's at the back", |a| {
            let first = a.eval.as_ref().and_then(|(_, _, e)| e.issues.first());
            hidden(1)(a) && first.is_some_and(|i| i.index == 0)
        });
        h.run_steps(2);
        assert!(h.query_by_label(none).is_some());
        assert!(h.query_by_label("Delete layer 1").is_none());
    }

    /// The quick look at a change doesn't know what the checks will find: what
    /// they found before it stays in view until they've been through it.
    #[test]
    fn what_was_found_stays_in_view_while_its_checked_again() {
        use super::super::testing::{click, until, window_with};
        use egui_kittest::kittest::Queryable as _;
        use ll_engine::key::Lod;
        let mut h = window_with(|app| {
            app.enter(super::super::document::Opening::made(drawing()));
        });
        h.set_size(egui::vec2(1440.0, 1500.0));
        until(&mut h, "it's checked", |a| a.issues.is_some());
        h.run_steps(2);
        assert!(h.query_by_label("1 error").is_some());
        assert!(h.query_by_label("Checked").is_some());
        h.state_mut().engine.hold();
        click(&mut h, "Hold it with more bars");
        // The look is there, and has none of the findings.
        let app = h.state_mut();
        let (rev, _, e) = app.eval.take().unwrap();
        let mut look = ll_engine::pipeline::Evaluation::clone(&e);
        look.issues.clear();
        app.eval = Some((rev, Lod::Coarse, Arc::new(look)));
        h.run_steps(2);
        assert!(h.query_by_label("Checking…").is_some());
        assert!(h.query_by_label("1 error").is_some());
        assert!(h.query_by_label("1 note").is_some());
        assert!(h.query_by_label("Tie it back with bars").is_some());
        assert!(h.query_by_label("No errors or notes").is_none());
        // Of a layer that's gone there's nothing to tell.
        assert_eq!(h.state().found_on(0), (0, 1));
        assert_eq!(h.state().found_on(1), (1, 0));
        let doc = Arc::make_mut(&mut h.state_mut().doc);
        let project = Arc::make_mut(&mut doc.project);
        Arc::make_mut(&mut project.piece).layers.remove(0);
        assert_eq!(h.state().found_on(0), (1, 0));
        assert_eq!(h.state().found(), (1, 0));
        // And before they've been through a piece once, nothing's said of it.
        h.state_mut().issues = None;
        h.run_steps(2);
        assert!(h.query_by_label("Checking…").is_some());
        assert!(h.query_by_label("No errors or notes").is_none());
    }

    #[test]
    fn a_drawing_gets_its_bars_where_its_findings_are_told() {
        use super::super::testing::{click, until, window_with};
        use egui_kittest::kittest::Queryable as _;
        let mut h = window_with(|app| {
            app.enter(super::super::document::Opening::made(drawing()));
        });
        h.set_size(egui::vec2(1440.0, 1500.0));
        let there = |code: IssueCode| {
            move |a: &App| {
                let e = a.eval.as_ref().map(|(_, _, e)| e);
                let found = |e: &ll_engine::pipeline::Evaluation| {
                    e.complete() && e.issues.iter().any(|i| i.finding.code == code)
                };
                e.is_some_and(|e| found(e))
            }
        };
        let gone = |a: &App| {
            let e = a.eval.as_ref().map(|(_, _, e)| e);
            e.is_some_and(|e| {
                let of = |c: IssueCode| e.issues.iter().any(|i| i.finding.code == c);
                e.complete() && !of(IssueCode::NotConnected) && !of(IssueCode::ThinBridge)
            })
        };
        let bridged = |a: &App| -> Vec<bool> {
            let layers = a.doc.project.piece.layers.iter();
            layers.map(|l| super::bridged(&l.bands[0])).collect()
        };
        until(&mut h, "both are told", there(IssueCode::NotConnected));
        assert!(there(IssueCode::ThinBridge)(h.state()));
        assert!(
            h.query_by_label_contains("A part hangs by a wall too thin")
                .is_some()
        );
        assert_eq!(bridged(h.state()), [false, false]);
        // Each has the change that puts it right.
        click(&mut h, "Hold it with more bars");
        click(&mut h, "Tie it back with bars");
        until(&mut h, "both are held", gone);
        assert_eq!(bridged(h.state()), [true, true]);
        assert!(h.query_by_label("Tie it back with bars").is_none());
        // And the front layer has it among its settings, to change again.
        h.state_mut().selected = 1;
        h.run_steps(2);
        click(&mut h, "Bridge loose pieces");
        until(&mut h, "it's loose again", there(IssueCode::NotConnected));
        assert_eq!(bridged(h.state()), [true, false]);
    }
}
