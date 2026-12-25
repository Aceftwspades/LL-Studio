//! The committed model and its undo history (ARCHITECTURE §5, §6; ADR-0005).
//!
//! - Undo is a ring of `Arc<Project>` roots (cap 200).
//! - **Every committed root gets a new, strictly increasing rev**, including
//!   undo and redo; revs are never reused.
//! - Edits sharing a gesture id coalesce into one undo step.
//! - Every change is acknowledged ([`EditAck`]), no-ops and rejections included.
//! - Acks and history live in the `Document`, outside undo: Ctrl+Z never changes
//!   checks; `ack`/`unack` are the only way.
//! - There are two of these for one open piece. The coordinator's is the one
//!   that counts. The window makes every [`Change`] in a copy at once, where
//!   the next change builds on it, and the coordinator's answer takes the
//!   copy's place: two changes in a row never undo each other, however long
//!   the first one's answer takes.

use ll_model::edit::{Applied, Edit, EditError, apply_since};
use ll_model::history::Design;
use ll_model::ids::ModelRev;
use ll_model::issue::IssueId;
use ll_model::project::{Ack, Document, Project};
use std::collections::VecDeque;
use std::sync::Arc;

/// Undo depth (ARCHITECTURE §6).
pub const UNDO_CAP: usize = 200;

/// Identifies one drag or typing gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GestureId(pub u64);

/// A change to the document.
#[derive(Clone, Debug)]
pub enum Change {
    /// An undoable edit.
    Edit {
        /// The edit.
        edit: Edit,
        /// The drag or typing gesture it's part of.
        gesture: Option<GestureId>,
    },
    /// An edit that puts another design in this one's place (a shuffle, a
    /// variation, an earlier design): both are there to go back to.
    Draw(Edit),
    /// Give a design a star, or take it away.
    Star {
        /// The design.
        design: Design,
        /// Whether it's to have one.
        on: bool,
    },
    /// Undo one step.
    Undo,
    /// Redo one step.
    Redo,
    /// "Cut as is".
    Ack {
        /// The issue.
        issue: IssueId,
        /// Shell-supplied timestamp text.
        at: String,
    },
    /// "Undo check".
    Unack(IssueId),
}

/// How a change ended (sent to the UI as `EditAck`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOutcome {
    /// It was made, and this is the rev now (a check or a star keeps the
    /// rev).
    Applied(ModelRev),
    /// Nothing changed.
    NoOp,
    /// The edit didn't apply.
    Rejected(EditError),
    /// Editing is paused after repeated internal errors (safe mode).
    SafeMode,
    /// An internal error interrupted it; the document is unchanged.
    Failed,
}

/// The acknowledgement for one change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditAck {
    /// The UI's number for the change.
    pub seq: u64,
    /// What happened.
    pub outcome: EditOutcome,
}

/// The document and its undo history. Cloning is cheap (≤ 200 `Arc`s): the
/// coordinator rolls back to a clone after a panic, and sends the window one
/// after every change.
#[derive(Clone, Debug)]
pub struct Timeline {
    doc: Document,
    rev: ModelRev,
    next_rev: u64,
    past: VecDeque<Arc<Project>>,
    future: Vec<Arc<Project>>,
    open_gesture: Option<GestureId>,
}

impl Timeline {
    /// Starts from a loaded document at rev 1.
    pub fn new(doc: Document) -> Self {
        Self::at(doc, ModelRev(1))
    }

    /// Starts from a document opened at `rev`, with nothing to undo.
    pub fn at(doc: Document, rev: ModelRev) -> Self {
        Self {
            doc,
            rev,
            next_rev: rev.0 + 1,
            past: VecDeque::new(),
            future: Vec::new(),
            open_gesture: None,
        }
    }

    /// Starts over with another document, with nothing to undo, at rev `at`
    /// (or the next one that's free: revs are never reused).
    pub fn open(&mut self, doc: Document, at: ModelRev) -> ModelRev {
        let rev = ModelRev(at.0.max(self.next_rev));
        *self = Self::at(doc, rev);
        rev
    }

    /// The current document.
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// The current rev.
    pub fn rev(&self) -> ModelRev {
        self.rev
    }

    /// Steps available to undo / redo.
    pub fn depth(&self) -> (usize, usize) {
        (self.past.len(), self.future.len())
    }

    fn commit_root(&mut self, root: Arc<Project>) -> ModelRev {
        self.doc.project = root;
        self.rev = ModelRev(self.next_rev);
        self.next_rev += 1;
        self.rev
    }

    fn push_past(&mut self, root: Arc<Project>) {
        self.past.push_back(root);
        if self.past.len() > UNDO_CAP {
            self.past.pop_front();
        }
    }

    /// Makes one change.
    pub fn change(&mut self, change: &Change) -> EditOutcome {
        let to = match change {
            Change::Edit { edit, gesture } => return self.edit(edit, *gesture),
            Change::Draw(edit) => return self.draw(edit),
            Change::Star { design, on } => self.doc.history.star(design, *on).then_some(self.rev),
            Change::Undo => self.undo(),
            Change::Redo => self.redo(),
            Change::Ack { issue, at } => {
                self.ack(*issue, at.clone());
                Some(self.rev)
            }
            Change::Unack(issue) => self.unack(issue).then_some(self.rev),
        };
        to.map_or(EditOutcome::NoOp, EditOutcome::Applied)
    }

    /// Applies an edit. Edits with the same `gesture` as the open gesture
    /// coalesce into its undo step.
    pub fn edit(&mut self, edit: &Edit, gesture: Option<GestureId>) -> EditOutcome {
        let continuing = gesture.is_some() && gesture == self.open_gesture;
        // What the gesture began with, or what's there now.
        let began = self.past.back().filter(|_| continuing);
        let since = began.unwrap_or(&self.doc.project);
        match apply_since(since, &self.doc.project, edit) {
            Err(e) => EditOutcome::Rejected(e),
            Ok(Applied::NoOp) => EditOutcome::NoOp,
            Ok(Applied::Changed(root)) => {
                if !continuing {
                    self.push_past(Arc::clone(&self.doc.project));
                    self.open_gesture = gesture;
                }
                self.future.clear();
                EditOutcome::Applied(self.commit_root(root))
            }
        }
    }

    /// Applies an edit that puts another design in this one's place, and
    /// keeps both to go back to.
    fn draw(&mut self, edit: &Edit) -> EditOutcome {
        let was = self.doc.project.design();
        let outcome = self.edit(edit, None);
        if matches!(outcome, EditOutcome::Applied(_)) {
            self.doc.history.add(&was);
            self.doc.history.add(&self.doc.project.design());
        }
        outcome
    }

    /// Ends a gesture: the next edit starts a new undo step.
    pub fn gesture_end(&mut self, gesture: GestureId) {
        if self.open_gesture == Some(gesture) {
            self.open_gesture = None;
        }
    }

    /// Undoes one step; returns the new rev.
    pub fn undo(&mut self) -> Option<ModelRev> {
        let prev = self.past.pop_back()?;
        self.open_gesture = None;
        self.future.push(Arc::clone(&self.doc.project));
        Some(self.commit_root(prev))
    }

    /// Redoes one step; returns the new rev.
    pub fn redo(&mut self) -> Option<ModelRev> {
        let next = self.future.pop()?;
        self.open_gesture = None;
        self.push_past(Arc::clone(&self.doc.project));
        Some(self.commit_root(next))
    }

    /// "Cut as is" for an issue (not undoable).
    pub fn ack(&mut self, issue: IssueId, at: String) {
        self.doc.acks.insert(issue, Ack { at });
    }

    /// Reverses "Cut as is" (UI: Undo check).
    pub fn unack(&mut self, issue: &IssueId) -> bool {
        self.doc.acks.remove(issue).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::ids::{BandId, LayerId};
    use ll_model::project::{ParamKey, ParamValue};

    fn timeline() -> Timeline {
        // Build the same 3-layer sample as ll-model's tests, via RON (public API only).
        let text = include_str!("../tests/sample_project.ron");
        Timeline::new(Document::new(ron::from_str(text).unwrap()))
    }

    fn folds(n: i64) -> Edit {
        Edit::SetParam {
            layer: LayerId::new(1),
            band: BandId::new(11),
            key: ParamKey("folds".into()),
            value: ParamValue::Int(n),
        }
    }

    fn folds_now(t: &Timeline) -> &ParamValue {
        &t.document().project.piece.layers[1].bands[0].params[&ParamKey("folds".into())]
    }

    #[test]
    fn revs_strictly_increase_including_undo_and_redo() {
        let mut t = timeline();
        let mut revs = vec![t.rev()];
        for n in [13_i64, 14] {
            if let EditOutcome::Applied(r) = t.edit(&folds(n), None) {
                revs.push(r);
            }
        }
        revs.push(t.undo().unwrap());
        revs.push(t.redo().unwrap());
        assert!(revs.windows(2).all(|w| w[0] < w[1]), "{revs:?}");
        assert_eq!(folds_now(&t), &ParamValue::Int(14));
    }

    /// Dragged through forty sizes and back to where it was, a piece with a
    /// change of yours is what it was, to the µm.
    #[test]
    fn a_drag_of_the_size_leaves_no_trace() {
        use ll_gen::recipe::Wood;
        use ll_model::again::Keep;
        use ll_model::recipe::Recipe;
        use ll_model::units::Um;
        let at = |mm: i64| -> Edit {
            let size = Um::new_checked(mm * 1_000).unwrap();
            let recipe = Recipe::new("lace", 4, size);
            Edit::Remake {
                piece: Arc::new(ll_gen::style::make(&recipe, Wood::PLY).unwrap()),
                recipe: Arc::new(recipe),
                name: None,
                stain: None,
                keep: Keep::YOURS,
            }
        };
        let mut t = timeline();
        t.edit(&at(200), None);
        let front = Arc::clone(t.document().project.piece.layers.last().unwrap());
        let hub = ParamKey("hub".into());
        let yours = Edit::SetParam {
            layer: front.id,
            band: front.bands[0].id,
            key: hub.clone(),
            value: ParamValue::Len(Um::new_checked(61_237).unwrap()),
        };
        t.edit(&yours, None);
        let was = Arc::clone(&t.document().project);
        let g = GestureId(7);
        let sizes = (1..=20)
            .map(|k| 200 + 3 * k)
            .chain((0..20).rev().map(|k| 200 + 3 * k));
        for mm in sizes {
            t.edit(&at(mm), Some(g));
            let now = t.document().project.piece.layers.last().unwrap();
            // It goes along with the size, as the web's own hub does.
            let hub = now.bands[0].params[&hub].number().unwrap();
            let want = mm * 61_237 / 200;
            assert!((hub - want).abs() < 3_000, "{mm}: {hub}, not {want}");
        }
        t.gesture_end(g);
        assert_eq!(t.document().project.piece, was.piece);
        t.undo();
        assert_eq!(t.document().project, was);
    }

    #[test]
    fn a_gesture_is_one_undo_step() {
        let mut t = timeline();
        let g = GestureId(1);
        for n in [13, 14, 15] {
            assert!(matches!(
                t.edit(&folds(n), Some(g)),
                EditOutcome::Applied(_)
            ));
        }
        t.gesture_end(g);
        assert_eq!(t.depth(), (1, 0));
        t.undo();
        assert_eq!(folds_now(&t), &ParamValue::Int(12));
    }

    #[test]
    fn noops_and_rejections_are_acknowledged() {
        let mut t = timeline();
        assert_eq!(t.edit(&folds(12), None), EditOutcome::NoOp);
        let bad = Edit::RemoveLayer {
            layer: LayerId::new(42),
        };
        assert!(matches!(t.edit(&bad, None), EditOutcome::Rejected(_)));
        assert_eq!(t.depth(), (0, 0));
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut t = timeline();
        t.edit(&folds(13), None);
        t.undo();
        assert_eq!(t.depth(), (0, 1));
        t.edit(&folds(20), None);
        assert_eq!(t.depth(), (1, 0));
    }

    #[test]
    fn undo_never_changes_checks() {
        let mut t = timeline();
        t.edit(&folds(13), None);
        let issue = IssueId([3; 32]);
        t.ack(issue, "2026-11-22T10:00".into());
        t.undo();
        assert!(
            t.document().acks.contains_key(&issue),
            "Ctrl+Z keeps the check"
        );
        assert!(t.unack(&issue));
        assert!(t.document().acks.is_empty());
    }

    #[test]
    fn a_draw_keeps_what_was_there_and_what_came() {
        let mut t = timeline();
        let salt = |salt| Change::Draw(Edit::Shuffle { salt });
        let of = |t: &Timeline| -> Vec<u64> {
            let all = t.document().history.entries.iter();
            all.map(|e| e.piece.layers[1].bands[0].seed).collect()
        };
        let seed = |t: &Timeline| t.document().project.piece.layers[1].bands[0].seed;
        let first = seed(&t);
        assert!(matches!(t.change(&salt(1)), EditOutcome::Applied(_)));
        let second = seed(&t);
        assert_eq!(of(&t), [first, second]);
        // Nothing drawn, nothing kept.
        let bad = Change::Draw(Edit::RemoveLayer {
            layer: LayerId::new(42),
        });
        assert!(matches!(t.change(&bad), EditOutcome::Rejected(_)));
        t.edit(&folds(13), None);
        assert_eq!(of(&t).len(), 2);
        // Undone, it's still there, and there once.
        t.undo();
        t.undo();
        assert_eq!((seed(&t), of(&t)), (first, vec![first, second]));
        t.change(&salt(1));
        assert_eq!(of(&t), [first, second]);
        // An earlier one comes back as a step of its own.
        let design = t.document().history.entries[0].design();
        let back = Change::Draw(Edit::Restore {
            design,
            name: None,
            stain: None,
        });
        assert!(matches!(t.change(&back), EditOutcome::Applied(_)));
        assert_eq!((seed(&t), t.depth()), (first, (2, 0)));
        assert_eq!(t.change(&back), EditOutcome::NoOp, "it's there now");
        assert_eq!(of(&t), [first, second]);
        t.undo();
        assert_eq!(seed(&t), second);
    }

    #[test]
    fn undo_never_changes_stars() {
        let mut t = timeline();
        let star = |t: &Timeline, on| Change::Star {
            design: t.document().project.design(),
            on,
        };
        let rev = t.rev();
        assert_eq!(t.change(&star(&t, true)), EditOutcome::Applied(rev));
        assert_eq!(t.change(&star(&t, true)), EditOutcome::NoOp);
        assert_eq!(t.depth(), (0, 0));
        t.edit(&folds(13), None);
        t.undo();
        assert_eq!(t.document().history.starred().entries.len(), 1);
        assert!(matches!(
            t.change(&star(&t, false)),
            EditOutcome::Applied(_)
        ));
        assert!(t.document().history.starred().entries.is_empty());
    }

    #[test]
    fn undo_is_capped() {
        let mut t = timeline();
        for n in 0..(UNDO_CAP as i64 + 25) {
            t.edit(&folds(100 + n), None);
        }
        assert_eq!(t.depth().0, UNDO_CAP);
    }
}
