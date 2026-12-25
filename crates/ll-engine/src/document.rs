//! The committed model and its undo history (ARCHITECTURE §5, §6; ADR-0005).
//!
//! - Undo is a ring of `Arc<Project>` roots (cap 200).
//! - **Every committed root gets a new, strictly increasing rev**, including
//!   undo and redo; revs are never reused.
//! - Edits sharing a gesture id coalesce into one undo step.
//! - Every edit is acknowledged ([`EditAck`]), no-ops and rejections included.
//! - Acks and history live in the `Document`, outside undo: Ctrl+Z never changes
//!   checks; `ack`/`unack` are the only way.

use ll_model::edit::{Applied, Edit, EditError, apply_since};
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

/// How an edit ended (sent to the UI as `EditAck`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOutcome {
    /// Committed as this rev.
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

/// The acknowledgement for one edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditAck {
    /// The UI's edit sequence number.
    pub seq: u64,
    /// What happened.
    pub outcome: EditOutcome,
}

/// The document and its undo history. Cloning is cheap (≤ 200 `Arc`s), which
/// the coordinator uses to roll back after a panic.
#[derive(Clone)]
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
        Self {
            doc,
            rev: ModelRev(1),
            next_rev: 2,
            past: VecDeque::new(),
            future: Vec::new(),
            open_gesture: None,
        }
    }

    /// Starts over with another document, with nothing to undo, at rev `at`
    /// (or the next one that's free: revs are never reused).
    pub fn open(&mut self, doc: Document, at: ModelRev) -> ModelRev {
        let rev = ModelRev(at.0.max(self.next_rev));
        *self = Self {
            rev,
            next_rev: rev.0 + 1,
            ..Self::new(doc)
        };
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

    /// Applies an edit. Edits with the same `gesture` as the open gesture
    /// coalesce into its undo step.
    pub fn edit(&mut self, seq: u64, edit: &Edit, gesture: Option<GestureId>) -> EditAck {
        let continuing = gesture.is_some() && gesture == self.open_gesture;
        // What the gesture began with, or what's there now.
        let began = self.past.back().filter(|_| continuing);
        let since = began.unwrap_or(&self.doc.project);
        let outcome = match apply_since(since, &self.doc.project, edit) {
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
        };
        EditAck { seq, outcome }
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
    use ll_model::project::{History, ParamKey, ParamValue};
    use std::collections::BTreeMap;

    fn timeline() -> Timeline {
        // Build the same 3-layer sample as ll-model's tests, via RON (public API only).
        let text = include_str!("../tests/sample_project.ron");
        let project: Project = ron::from_str(text).unwrap();
        Timeline::new(Document {
            project: Arc::new(project),
            acks: BTreeMap::new(),
            history: History::default(),
        })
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
            if let EditOutcome::Applied(r) = t.edit(n.unsigned_abs(), &folds(n), None).outcome {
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
                keep: Keep::YOURS,
            }
        };
        let mut t = timeline();
        t.edit(1, &at(200), None);
        let front = Arc::clone(t.document().project.piece.layers.last().unwrap());
        let hub = ParamKey("hub".into());
        let yours = Edit::SetParam {
            layer: front.id,
            band: front.bands[0].id,
            key: hub.clone(),
            value: ParamValue::Len(Um::new_checked(61_237).unwrap()),
        };
        t.edit(2, &yours, None);
        let was = Arc::clone(&t.document().project);
        let g = GestureId(7);
        let sizes = (1..=20)
            .map(|k| 200 + 3 * k)
            .chain((0..20).rev().map(|k| 200 + 3 * k));
        for (seq, mm) in (3..).zip(sizes) {
            t.edit(seq, &at(mm), Some(g));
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
        for (seq, n) in [(1, 13), (2, 14), (3, 15)] {
            assert!(matches!(
                t.edit(seq, &folds(n), Some(g)).outcome,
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
        assert_eq!(
            t.edit(7, &folds(12), None),
            EditAck {
                seq: 7,
                outcome: EditOutcome::NoOp
            }
        );
        let bad = Edit::RemoveLayer {
            layer: LayerId::new(42),
        };
        assert!(matches!(
            t.edit(8, &bad, None).outcome,
            EditOutcome::Rejected(_)
        ));
        assert_eq!(t.depth(), (0, 0));
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut t = timeline();
        t.edit(1, &folds(13), None);
        t.undo();
        assert_eq!(t.depth(), (0, 1));
        t.edit(2, &folds(20), None);
        assert_eq!(t.depth(), (1, 0));
    }

    #[test]
    fn undo_never_changes_checks() {
        let mut t = timeline();
        t.edit(1, &folds(13), None);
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
    fn undo_is_capped() {
        let mut t = timeline();
        for n in 0..(UNDO_CAP as i64 + 25) {
            t.edit(n.unsigned_abs(), &folds(100 + n), None);
        }
        assert_eq!(t.depth().0, UNDO_CAP);
    }
}
