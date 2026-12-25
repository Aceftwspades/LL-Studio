//! The coordinator (ARCHITECTURE §5): one thread, one inbound channel, owning
//! the document, the undo timeline and (later) the cache and job scheduling.
//!
//! - **Messages:** every message is handled inside `catch_unwind`. On a panic the
//!   timeline rolls back to its state before the message, the change is
//!   acknowledged as `Failed` and a toast is posted.
//! - **Changes** are numbered by the window, and each is answered with the
//!   document as it is then, also when nothing came of it: the window has
//!   made it in a copy already, and this is what counts.
//! - **Safe mode:** after 3 panics within 60 s (by `Tick` time) edits are rejected
//!   while save keeps working.
//! - **Clock:** the engine never reads a clock; `Tick(now_ms)` drives autosave.
//!
//! - **Stages:** after every commit the coordinator steps the [`Evaluator`]:
//!   cached stages are served, stages whose inputs are all present go out as
//!   [`Job`]s for the worker pool, and their results come back as
//!   [`Msg::Done`]. Workers never touch the cache. While a gesture is active
//!   it evaluates at Coarse LOD, each look to its end before the next one
//!   starts, so the view keeps up with the mouse as well as it can; on
//!   gesture end (or any other commit), Full. With more than one layer to
//!   make, a Coarse look comes first there too. Results for an older rev
//!   still land in the cache (content-addressed); without a gesture only the
//!   current rev's evaluation is published.
//! - **Export** runs on the latest Full evaluation of the current rev, through
//!   the gate (ARCHITECTURE §4, S13).

use crate::document::{Change, EditAck, EditOutcome, GestureId, Timeline};
use crate::export::{Blocked, NestBlocked, NestedSheet, export};
use crate::key::{Lod, StageKey};
use crate::pipeline::{Done, EvalError, Evaluation, Evaluator, Job, ProfilesIn, Step};
use ll_export::svg::write::Document as SvgDocument;
use ll_model::ids::ModelRev;
use ll_model::project::{Document, Piece};
use std::collections::VecDeque;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

/// Default autosave interval (Preference: "Autosave every 1 min").
pub const AUTOSAVE_MS: u64 = 60_000;
/// Panics within this window…
pub const SAFE_MODE_WINDOW_MS: u64 = 60_000;
/// …this many times enter safe mode.
pub const SAFE_MODE_PANICS: usize = 3;

/// Inbound messages (UI and shell clock; workers join in when stages exist).
#[derive(Clone, Debug)]
pub enum Msg {
    /// A change to the document.
    Change {
        /// The window's number for it, echoed in the answer.
        seq: u64,
        /// The change.
        change: Change,
    },
    /// The gesture ended.
    GestureEnd(GestureId),
    /// Another document in this one's place, with nothing to undo. What the
    /// two have in common isn't worked out again: the New piece window looks
    /// at one piece after another this way, and opens the last.
    Open {
        /// The document.
        document: Box<Document>,
        /// The rev it gets (a later one if that's taken).
        rev: ModelRev,
        /// Only coarse looks at it until this gesture ends.
        gesture: Option<GestureId>,
    },
    /// Explicit save (allowed in safe mode).
    Save,
    /// The shell clock, once a second.
    Tick {
        /// Milliseconds on the shell's monotonic clock.
        now_ms: u64,
    },
    /// The resolved profile inputs for the current job setup (the shell loads
    /// profiles; the engine has no filesystem).
    SetProfiles(ProfilesIn),
    /// A worker finished a stage job.
    Done(Done),
    /// Export the current rev (the shell lints and writes the bytes).
    Export,
    /// Export the current rev nested onto stock sheets of this size (µm).
    ExportSheets {
        /// Sheet width and height.
        stock: (i32, i32),
        /// Copies of a one-layer piece (an ornament set); 1 otherwise.
        copies: usize,
        /// Saved offcuts of this material, offered to spacers and fence arcs.
        offcuts: Vec<ll_model::offcut::Offcut>,
        /// Layers cut from other woods (default: all one wood).
        woods: crate::export::Woods,
    },
    /// Stop the coordinator thread (window closed, or a new project replaces
    /// this one). Workers hold senders to the inbox, so it never closes on its own.
    Shutdown,
    /// Test-only fault injection.
    #[cfg(test)]
    Panic,
}

/// Outbound updates to the UI and the IO thread.
#[derive(Clone, Debug)]
pub enum Update {
    /// Acknowledgement of one change.
    EditAck(EditAck),
    /// The document as it is now: after every change, whatever came of it,
    /// and when another document was opened.
    Committed {
        /// The last change that's in it. A window that has made another
        /// since is ahead of this, and waits for the answer to that one.
        seq: u64,
        /// The document, its rev and what there is to undo.
        now: Timeline,
    },
    /// Hand to the IO thread: write the recovery sidecar.
    Autosave {
        /// Rev being saved.
        rev: ModelRev,
        /// Snapshot.
        document: Arc<Document>,
    },
    /// Hand to the IO thread: write the project file.
    Save {
        /// Rev being saved.
        rev: ModelRev,
        /// Snapshot.
        document: Arc<Document>,
    },
    /// A message for the toast area.
    Toast(String),
    /// Safe mode switched on.
    SafeMode,
    /// The current rev's evaluation at one LOD (state topic: keep the newest
    /// `(rev, lod)`, Full over Coarse at equal rev).
    Evaluated {
        /// Its rev.
        rev: ModelRev,
        /// Its LOD.
        lod: Lod,
        /// Geometry and issues.
        evaluation: Arc<Evaluation>,
    },
    /// Export finished: hand the document to the IO thread (lint, then write).
    Exported {
        /// The rev exported.
        rev: ModelRev,
        /// The sheet.
        doc: SvgDocument,
    },
    /// Export refused, with the reasons (the "why" message).
    ExportBlocked(Vec<Blocked>),
    /// Nested export finished: one document per sheet, in cut order.
    ExportedSheets {
        /// The rev exported.
        rev: ModelRev,
        /// The sheets.
        sheets: Vec<NestedSheet>,
        /// Glue-dot maps for the assembly sheet (glued pieces).
        glue_maps: Vec<ll_export::assembly::GlueMap>,
        /// Assembly steps for the assembly sheet.
        steps: Vec<String>,
    },
}

/// Wakes the UI after updates are sent (in the app: `egui::Context::request_repaint`).
pub trait Notify: Send {
    /// Called after every batch of sent updates.
    fn notify(&self);
}

/// What's being evaluated: a rev's piece, at one LOD.
struct Doing {
    rev: ModelRev,
    lod: Lod,
    piece: Arc<Piece>,
}

/// The coordinator's state.
pub struct Coordinator {
    timeline: Timeline,
    /// The number of the last change.
    seq: u64,
    now_ms: u64,
    last_autosave_ms: u64,
    /// The document has changed since it was last autosaved.
    changed: bool,
    autosave_every_ms: u64,
    panics: VecDeque<u64>,
    safe_mode: bool,
    evaluator: Evaluator,
    profiles: Option<ProfilesIn>,
    /// In-flight keys and their cancel flags.
    in_flight: BTreeMap<StageKey, Arc<AtomicBool>>,
    jobs: Vec<Job>,
    dragging: Option<GestureId>,
    doing: Option<Doing>,
    /// The rev there's been a coarse look at, or that doesn't need one.
    looked: Option<ModelRev>,
    /// The newest published evaluation.
    latest: Option<(ModelRev, Arc<Evaluation>)>,
}

/// Default cache budget for unpinned entries (ARCHITECTURE §8 targets).
pub const CACHE_BUDGET: u64 = 512 << 20;

impl Coordinator {
    /// Starts with a loaded document.
    pub fn new(doc: Document) -> Self {
        Self {
            timeline: Timeline::new(doc),
            seq: 0,
            now_ms: 0,
            last_autosave_ms: 0,
            changed: false,
            autosave_every_ms: AUTOSAVE_MS,
            panics: VecDeque::new(),
            safe_mode: false,
            evaluator: Evaluator::new(CACHE_BUDGET).with_meshes(),
            profiles: None,
            in_flight: BTreeMap::new(),
            jobs: Vec::new(),
            dragging: None,
            doing: None,
            looked: None,
            latest: None,
        }
    }

    /// Jobs to hand to the worker pool (taken after each message).
    pub fn take_jobs(&mut self) -> Vec<Job> {
        std::mem::take(&mut self.jobs)
    }

    /// Stage keys being computed right now.
    pub fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// Starts evaluating the current rev.
    fn schedule(&mut self) -> Vec<Update> {
        let rev = self.timeline.rev();
        let dragging = self.dragging.is_some();
        // While something's dragged, a look that's begun is finished and
        // shown before the next one starts. Beginning again at every change,
        // none would be done until the mouse stood still.
        let begun = |d: &Doing| d.lod == Lod::Coarse && d.rev != rev;
        if dragging && self.doing.as_ref().is_some_and(begun) {
            return Vec::new();
        }
        self.doing = Some(Doing {
            rev,
            lod: if dragging { Lod::Coarse } else { Lod::Full },
            piece: Arc::clone(&self.timeline.document().project.piece),
        });
        self.advance()
    }

    /// Takes the evaluation as far as it goes without waiting.
    fn advance(&mut self) -> Vec<Update> {
        let (Some(profiles), Some(mut d)) = (self.profiles, self.doing.take()) else {
            return Vec::new();
        };
        let flying: BTreeSet<StageKey> = self.in_flight.keys().copied().collect();
        let mut step = self.evaluator.step(&d.piece, &profiles, d.lod, &flying);
        if d.lod == Lod::Full && self.looked != Some(d.rev) {
            self.looked = Some(d.rev);
            // A coarse look takes about a quarter of the time the whole
            // does: worth having first when there's more than a layer to make.
            if self.evaluator.unmade() > 1 {
                d.lod = Lod::Coarse;
                step = self.evaluator.step(&d.piece, &profiles, d.lod, &flying);
            }
        }
        // In-flight work that isn't needed any more is cancelled (and what's
        // needed again after all isn't).
        let demand = self.evaluator.demand();
        for (key, token) in &self.in_flight {
            token.store(!demand.contains(key), Ordering::Relaxed);
        }
        let behind = d.rev != self.timeline.rev();
        let (mut out, more) = match step {
            Ok(Step::Pending(jobs)) => {
                self.in_flight
                    .extend(jobs.iter().map(|j| (j.key, Arc::clone(&j.cancel))));
                self.jobs.extend(jobs);
                self.doing = Some(d);
                return Vec::new();
            }
            Ok(Step::Ready(e)) => {
                let evaluation = Arc::new(e);
                self.latest = Some((d.rev, Arc::clone(&evaluation)));
                self.looked = Some(d.rev);
                let shown = Update::Evaluated {
                    rev: d.rev,
                    lod: d.lod,
                    evaluation,
                };
                // It was only a look: now the whole.
                let look = d.lod == Lod::Coarse && self.dragging.is_none();
                (vec![shown], behind || look)
            }
            Err(e) => (vec![Self::couldnt_run(&e)], behind),
        };
        if more {
            out.extend(self.schedule());
        }
        out
    }

    fn couldnt_run(e: &EvalError) -> Update {
        Update::Toast(format!("The checks couldn't run: {e}."))
    }

    /// Whatever hasn't been started isn't wanted any more.
    fn cancel_all(&self) {
        for token in self.in_flight.values() {
            token.store(true, Ordering::Relaxed);
        }
    }

    /// The current rev.
    pub fn rev(&self) -> ModelRev {
        self.timeline.rev()
    }

    /// In safe mode?
    pub fn safe_mode(&self) -> bool {
        self.safe_mode
    }

    fn committed(&self) -> Update {
        Update::Committed {
            seq: self.seq,
            now: self.timeline.clone(),
        }
    }

    /// Handles one message. Panics are caught by [`Coordinator::handle_guarded`].
    fn handle(&mut self, msg: Msg) -> Vec<Update> {
        match msg {
            Msg::Change { seq, change } => {
                self.seq = seq;
                let was = self.rev();
                // Those that leave the piece as it is.
                let safe = matches!(
                    change,
                    Change::Ack { .. } | Change::Unack(_) | Change::Star { .. }
                );
                let outcome = if self.safe_mode && !safe {
                    EditOutcome::SafeMode
                } else {
                    let outcome = self.timeline.change(&change);
                    match change {
                        Change::Edit { gesture, .. } => self.dragging = gesture,
                        Change::Draw(_) => self.dragging = None,
                        _ => {}
                    }
                    outcome
                };
                self.changed |= matches!(outcome, EditOutcome::Applied(_));
                let ack = Update::EditAck(EditAck { seq, outcome });
                let mut out = vec![ack, self.committed()];
                if self.rev() != was {
                    out.extend(self.schedule());
                }
                out
            }
            Msg::GestureEnd(g) => {
                self.timeline.gesture_end(g);
                if self.dragging == Some(g) {
                    self.dragging = None;
                    return self.schedule();
                }
                Vec::new()
            }
            Msg::Open {
                document,
                rev,
                gesture,
            } => {
                self.timeline.open(*document, rev);
                self.changed = false;
                self.safe_mode = false;
                self.panics.clear();
                self.dragging = gesture;
                let mut out = vec![self.committed()];
                out.extend(self.schedule());
                out
            }
            Msg::SetProfiles(p) => {
                // What was worked out for the last wood has its limits and
                // its kerf: nothing to export as this one's.
                if self.profiles.replace(p) != Some(p) {
                    self.latest = None;
                }
                self.looked = None;
                self.schedule()
            }
            Msg::Done(done) => {
                self.in_flight.remove(&done.key);
                // A cancelled one is only asked for again, if it's wanted
                // after all.
                if !matches!(done.result, Err(EvalError::Cancelled))
                    && let Err(e) = self.evaluator.complete(done)
                {
                    let mut out = vec![Self::couldnt_run(&e)];
                    let was = self.doing.take();
                    if was.is_some_and(|d| d.rev != self.timeline.rev()) {
                        out.extend(self.schedule());
                    }
                    return out;
                }
                self.advance()
            }
            Msg::Export => self.export(),
            Msg::Shutdown => Vec::new(),
            Msg::ExportSheets {
                stock,
                copies,
                offcuts,
                woods,
            } => self.export_sheets(stock, copies, &offcuts, &woods),
            Msg::Save => vec![Update::Save {
                rev: self.rev(),
                document: Arc::new(self.timeline.document().clone()),
            }],
            Msg::Tick { now_ms } => {
                self.now_ms = now_ms;
                let due = now_ms.saturating_sub(self.last_autosave_ms) >= self.autosave_every_ms;
                if due && std::mem::take(&mut self.changed) {
                    self.last_autosave_ms = now_ms;
                    vec![Update::Autosave {
                        rev: self.rev(),
                        document: Arc::new(self.timeline.document().clone()),
                    }]
                } else {
                    Vec::new()
                }
            }
            #[cfg(test)]
            Msg::Panic => panic!("injected fault"),
        }
    }

    fn export_sheets(
        &self,
        stock: (i32, i32),
        copies: usize,
        offcuts: &[ll_model::offcut::Offcut],
        woods: &crate::export::Woods,
    ) -> Vec<Update> {
        let rev = self.timeline.rev();
        let Some((_, eval)) = self
            .latest
            .as_ref()
            .filter(|(r, e)| *r == rev && e.complete())
        else {
            return vec![Update::ExportBlocked(vec![Blocked::NotFull])];
        };
        let doc = self.timeline.document();
        let acks: BTreeSet<_> = doc.acks.keys().copied().collect();
        let piece = &doc.project.piece;
        let result = if copies > 1 && piece.layers.len() == 1 {
            crate::export::export_copies(piece, eval, &acks, stock, copies)
        } else {
            crate::export::export_sheets_woods(piece, eval, &acks, stock, offcuts, woods)
        };
        match result {
            Ok(Ok(sheets)) => {
                let piece = &doc.project.piece;
                vec![Update::ExportedSheets {
                    rev,
                    glue_maps: crate::export::glue_maps(piece, eval),
                    steps: crate::export::assembly_steps(
                        piece,
                        sheets.len(),
                        stock,
                        eval.setup.thickness,
                    ),
                    sheets,
                }]
            }
            Ok(Err(NestBlocked::Gate(why))) => vec![Update::ExportBlocked(why)],
            Ok(Err(NestBlocked::TooBig(why))) => {
                vec![Update::Toast(format!("Not exported: {why}."))]
            }
            Err(e) => vec![Update::Toast(format!("Export failed: {e}."))],
        }
    }

    fn export(&self) -> Vec<Update> {
        let rev = self.timeline.rev();
        let current = self
            .latest
            .as_ref()
            .filter(|(r, e)| *r == rev && e.complete());
        let Some((_, eval)) = current else {
            return vec![Update::ExportBlocked(vec![Blocked::NotFull])];
        };
        let doc = self.timeline.document();
        let acks: BTreeSet<_> = doc.acks.keys().copied().collect();
        match export(&doc.project.piece, eval, &acks) {
            Ok(Ok(sheet)) => vec![Update::Exported {
                rev,
                doc: sheet.doc,
            }],
            Ok(Err(why)) => vec![Update::ExportBlocked(why)],
            Err(e) => vec![Update::Toast(format!("Export failed: {e}."))],
        }
    }

    /// Handles one message with panic recovery: rolls back, acks a failed
    /// change, posts a toast, and enters safe mode after repeated panics.
    pub fn handle_guarded(&mut self, msg: Msg) -> Vec<Update> {
        let seq = match &msg {
            Msg::Change { seq, .. } => Some(*seq),
            _ => None,
        };
        let snapshot = self.timeline.clone();
        match catch_unwind(AssertUnwindSafe(|| self.handle(msg))) {
            Ok(updates) => updates,
            Err(_) => {
                self.timeline = snapshot;
                // Content-addressed, so clearing only costs time (ARCHITECTURE §5).
                self.evaluator.clear();
                self.in_flight.clear();
                self.jobs.clear();
                self.doing = None;
                self.panics.push_back(self.now_ms);
                while self
                    .panics
                    .front()
                    .is_some_and(|&t| self.now_ms.saturating_sub(t) > SAFE_MODE_WINDOW_MS)
                {
                    self.panics.pop_front();
                }
                let mut out = Vec::new();
                if let Some(seq) = seq {
                    out.push(Update::EditAck(EditAck {
                        seq,
                        outcome: EditOutcome::Failed,
                    }));
                    out.push(self.committed());
                }
                out.push(Update::Toast(
                    "Something went wrong with that change, so it wasn't made.".to_owned(),
                ));
                if !self.safe_mode && self.panics.len() >= SAFE_MODE_PANICS {
                    self.safe_mode = true;
                    out.push(Update::SafeMode);
                }
                out
            }
        }
    }
}

/// The coordinator thread's loop: runs until the inbound channel closes.
/// `spawn` hands a job to the worker pool; the worker runs it and sends
/// `Msg::Done(job.run())` back to the inbox.
pub fn run(
    mut coord: Coordinator,
    inbox: &Receiver<Msg>,
    outbox: &Sender<Update>,
    notify: &dyn Notify,
    spawn: &dyn Fn(Job),
) {
    'serve: while let Ok(msg) = inbox.recv() {
        if matches!(msg, Msg::Shutdown) {
            break;
        }
        let updates = coord.handle_guarded(msg);
        for job in coord.take_jobs() {
            spawn(job);
        }
        if updates.is_empty() {
            continue;
        }
        for u in updates {
            if outbox.send(u).is_err() {
                break 'serve; // the UI is gone
            }
        }
        notify.notify();
    }
    // What's still waiting for a worker would only be in the way of the next
    // piece's.
    coord.cancel_all();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::edit::Edit;
    use ll_model::ids::{BandId, LayerId};
    use ll_model::issue::IssueId;
    use ll_model::project::{ParamKey, ParamValue};
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn doc() -> Document {
        Document::new(ron::from_str(include_str!("../tests/sample_project.ron")).unwrap())
    }

    /// The change numbered `seq`.
    fn change(seq: u64, change: Change) -> Msg {
        Msg::Change { seq, change }
    }

    fn folds(seq: u64, n: i64) -> Msg {
        let edit = Edit::SetParam {
            layer: LayerId::new(1),
            band: BandId::new(11),
            key: ParamKey("folds".into()),
            value: ParamValue::Int(n),
        };
        change(
            seq,
            Change::Edit {
                edit,
                gesture: None,
            },
        )
    }

    fn ack(seq: u64, issue: IssueId) -> Msg {
        change(
            seq,
            Change::Ack {
                issue,
                at: "t".into(),
            },
        )
    }

    fn quiet_panics<T>(f: impl FnOnce() -> T) -> T {
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let r = f();
        std::panic::set_hook(hook);
        r
    }

    #[test]
    fn edits_ack_and_commit() {
        let mut c = Coordinator::new(doc());
        let out = c.handle_guarded(folds(1, 16));
        assert!(matches!(
            &out[0],
            Update::EditAck(EditAck {
                seq: 1,
                outcome: EditOutcome::Applied(_)
            })
        ));
        assert!(matches!(&out[1], Update::Committed { seq: 1, .. }));
        // Nothing came of this one, and it's answered all the same.
        let out = c.handle_guarded(folds(2, 16));
        assert!(matches!(
            &out[..],
            [
                Update::EditAck(EditAck {
                    seq: 2,
                    outcome: EditOutcome::NoOp
                }),
                Update::Committed { seq: 2, .. }
            ]
        ));
    }

    #[test]
    fn a_panic_rolls_back_and_safe_mode_follows_repeats() {
        let mut c = Coordinator::new(doc());
        c.handle_guarded(folds(1, 16));
        let rev = c.rev();
        let out = quiet_panics(|| c.handle_guarded(Msg::Panic));
        assert!(matches!(out.last(), Some(Update::Toast(_))));
        assert_eq!(c.rev(), rev, "rolled back");
        quiet_panics(|| {
            c.handle_guarded(Msg::Panic);
        });
        assert!(!c.safe_mode());
        let out = quiet_panics(|| c.handle_guarded(Msg::Panic));
        assert!(c.safe_mode() && matches!(out.last(), Some(Update::SafeMode)));
        let out = c.handle_guarded(folds(9, 20));
        assert!(matches!(
            &out[..],
            [
                Update::EditAck(EditAck {
                    seq: 9,
                    outcome: EditOutcome::SafeMode
                }),
                Update::Committed { seq: 9, now }
            ] if now.rev() == rev
        ));
        assert!(
            matches!(&c.handle_guarded(Msg::Save)[..], [Update::Save { .. }]),
            "save still works"
        );
    }

    #[test]
    fn panics_spread_over_time_do_not_trigger_safe_mode() {
        let mut c = Coordinator::new(doc());
        quiet_panics(|| {
            for t in [0, 70_000, 140_000] {
                c.handle_guarded(Msg::Tick { now_ms: t });
                c.handle_guarded(Msg::Panic);
            }
        });
        assert!(!c.safe_mode());
    }

    #[test]
    fn autosave_runs_on_ticks_only_when_changed() {
        let mut c = Coordinator::new(doc());
        assert!(
            c.handle_guarded(Msg::Tick { now_ms: 70_000 }).is_empty(),
            "nothing changed"
        );
        c.handle_guarded(folds(1, 13));
        assert!(
            c.handle_guarded(Msg::Tick { now_ms: 80_000 })
                .iter()
                .any(|u| matches!(u, Update::Autosave { .. }))
        );
        c.handle_guarded(folds(2, 14));
        assert!(
            c.handle_guarded(Msg::Tick { now_ms: 100_000 }).is_empty(),
            "within the interval"
        );
        assert!(
            c.handle_guarded(Msg::Tick { now_ms: 141_000 })
                .iter()
                .any(|u| matches!(u, Update::Autosave { .. }))
        );
    }

    #[test]
    fn a_check_and_a_star_are_autosaved_too() {
        let mut c = Coordinator::new(doc());
        let star = Change::Star {
            design: doc().project.design(),
            on: true,
        };
        let mut now_ms = 0;
        for (seq, msg) in [ack(1, IssueId([1; 32])), change(2, star)]
            .into_iter()
            .enumerate()
        {
            let out = c.handle_guarded(msg);
            assert_eq!(out.len(), 2, "{seq}: nothing to work out");
            now_ms += AUTOSAVE_MS;
            let out = c.handle_guarded(Msg::Tick { now_ms });
            assert!(matches!(&out[..], [Update::Autosave { .. }]), "{seq}");
        }
        now_ms += AUTOSAVE_MS;
        assert!(c.handle_guarded(Msg::Tick { now_ms }).is_empty());
    }

    #[test]
    fn acks_survive_undo_through_the_coordinator() {
        let mut c = Coordinator::new(doc());
        c.handle_guarded(folds(1, 13));
        c.handle_guarded(ack(2, IssueId([1; 32])));
        let out = c.handle_guarded(change(3, Change::Undo));
        let Some(Update::Committed { now, .. }) = out.get(1) else {
            panic!("expected a commit")
        };
        assert_eq!(now.depth(), (0, 1), "one step to redo, none to undo");
        assert!(now.document().acks.contains_key(&IssueId([1; 32])));
    }

    /// A window that makes every change in its own copy at once ends up with
    /// the coordinator's document each time: the same project, checks, rev
    /// and steps to undo.
    #[test]
    fn a_copy_that_makes_the_same_changes_is_the_same_document() {
        use ll_model::rng::Rng;
        let mut c = Coordinator::new(doc());
        let mut copy = Timeline::new(doc());
        let mut rng = Rng::new(5);
        let (mut done, mut nothing) = (0, 0);
        for seq in 1..=600 {
            let edit = |edit: Edit, gesture: u64| Change::Edit {
                edit,
                gesture: (gesture > 0).then_some(GestureId(gesture)),
            };
            let n = i64::try_from(rng.below(5)).unwrap();
            let issue = IssueId([u8::try_from(n).unwrap(); 32]);
            let next = match rng.below(9) {
                0 => Change::Undo,
                1 => Change::Redo,
                2 => Change::Ack {
                    issue,
                    at: "t".into(),
                },
                3 => Change::Unack(issue),
                4 => edit(Edit::Shuffle { salt: seq }, 0),
                // Not every layer it names is there.
                5 => edit(
                    Edit::RemoveLayer {
                        layer: LayerId::new(u32::try_from(n).unwrap()),
                    },
                    0,
                ),
                // Some in a drag, a few after another.
                k => {
                    let edit_it = Edit::SetParam {
                        layer: LayerId::new(1),
                        band: BandId::new(11),
                        key: ParamKey("folds".into()),
                        value: ParamValue::Int(12 + n),
                    };
                    edit(edit_it, (k - 6) * (1 + seq / 7))
                }
            };
            let outcome = copy.change(&next);
            if matches!(outcome, EditOutcome::Applied(_)) {
                done += 1;
            } else {
                nothing += 1;
            }
            let out = c.handle_guarded(change(seq, next));
            let [Update::EditAck(ack), Update::Committed { seq: of, now }] = &out[..] else {
                panic!("one answer: {out:?}")
            };
            assert_eq!((ack.seq, *of), (seq, seq));
            assert_eq!(ack.outcome, outcome);
            assert_eq!(now.document(), copy.document());
            assert_eq!((now.rev(), now.depth()), (copy.rev(), copy.depth()));
        }
        assert!(done > 200 && nothing > 60, "{done} {nothing}");
    }

    struct Count(Arc<AtomicUsize>);
    impl Notify for Count {
        fn notify(&self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn the_thread_loop_sends_updates_and_notifies() {
        let (tx_in, rx_in) = std::sync::mpsc::channel();
        let (tx_out, rx_out) = std::sync::mpsc::channel();
        let count = Arc::new(AtomicUsize::new(0));
        let notifier = Count(Arc::clone(&count));
        let handle = std::thread::spawn(move || {
            run(
                Coordinator::new(doc()),
                &rx_in,
                &tx_out,
                &notifier,
                &|_job| {},
            );
        });
        tx_in.send(folds(1, 16)).unwrap();
        tx_in.send(change(2, Change::Undo)).unwrap();
        drop(tx_in);
        handle.join().unwrap();
        let updates: Vec<Update> = rx_out.try_iter().collect();
        assert_eq!(updates.len(), 4, "{updates:?}");
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    // ---- Stage scheduling ----

    use crate::export::Blocked;
    use crate::pipeline::tests::{profiles, stack_piece};
    use ll_model::project::{JobSetup, Project};
    use ll_model::units::Um;

    fn stack_doc(gap: i32) -> Document {
        let mut d = doc();
        let project = Project {
            format: d.project.format,
            name: "Stack".into(),
            piece: Arc::new(stack_piece(gap)),
            recipe: None,
            made: None,
            setup: Arc::new(JobSetup {
                machine: "a20".into(),
                stock_by_layer: BTreeMap::new(),
                laser_software: d.project.setup.laser_software,
            }),
        };
        d.project = Arc::new(project);
        d
    }

    /// Runs jobs "on workers" (inline) and feeds results back until idle.
    fn drain(c: &mut Coordinator, mut out: Vec<Update>) -> Vec<Update> {
        loop {
            let jobs = c.take_jobs();
            if jobs.is_empty() {
                return out;
            }
            for job in jobs {
                out.extend(c.handle_guarded(Msg::Done(job.run())));
            }
        }
    }

    fn evaluations(out: &[Update]) -> Vec<(ModelRev, Lod, Arc<Evaluation>)> {
        out.iter()
            .filter_map(|u| match u {
                Update::Evaluated {
                    rev,
                    lod,
                    evaluation,
                } => Some((*rev, *lod, Arc::clone(evaluation))),
                _ => None,
            })
            .collect()
    }

    fn band_width(seq: u64, mm: i32, gesture: Option<GestureId>) -> Msg {
        let edit = Edit::SetParam {
            layer: LayerId::new(2),
            band: BandId::new(11),
            key: ParamKey("band".into()),
            value: ParamValue::Len(Um::new_checked(i64::from(mm) * 1000).unwrap()),
        };
        change(seq, Change::Edit { edit, gesture })
    }

    /// The revs and LODs published in `out`.
    fn shown(out: &[Update]) -> Vec<(u64, Lod)> {
        evaluations(out).iter().map(|e| (e.0.0, e.1)).collect()
    }

    /// A coordinator that has shown all of its document.
    fn settled() -> Coordinator {
        let mut c = Coordinator::new(stack_doc(6_000));
        let first = c.handle_guarded(Msg::SetProfiles(profiles()));
        drain(&mut c, first);
        c
    }

    /// The whole stack 1 mm thicker, so every layer is made again.
    fn both_bands(mm: i32) -> Document {
        let mut d = stack_doc(6_000);
        let project = Arc::make_mut(&mut d.project);
        for layer in &mut Arc::make_mut(&mut project.piece).layers {
            for b in &mut Arc::make_mut(layer).bands {
                let width = Um::new_checked(i64::from(mm) * 1_000).unwrap();
                Arc::make_mut(b)
                    .params
                    .insert(ParamKey("band".into()), ParamValue::Len(width));
            }
        }
        d
    }

    #[test]
    fn a_piece_is_looked_at_before_it_is_checked() {
        let mut c = Coordinator::new(stack_doc(6_000));
        let out = c.handle_guarded(Msg::SetProfiles(profiles()));
        assert!(out.is_empty(), "nothing is cached yet: {out:?}");
        assert!(c.in_flight() > 0);
        let out = drain(&mut c, out);
        assert_eq!(shown(&out), [(1, Lod::Coarse), (1, Lod::Full)]);
        let (_, _, e) = &evaluations(&out)[1];
        assert!(e.issues.is_empty(), "{:?}", e.issues);
        assert_eq!(c.in_flight(), 0);
        // One layer's change goes straight to the whole of it.
        let first = c.handle_guarded(band_width(1, 17, None));
        let out = drain(&mut c, first);
        assert_eq!(shown(&out), [(2, Lod::Full)]);
    }

    /// With a change at every step of the mouse, a look that's begun is
    /// still finished and shown; the next is of the newest change.
    #[test]
    fn a_drag_shows_looks_all_the_way() {
        let mut c = settled();
        let g = Some(GestureId(7));
        let (mut seen, mut jobs) = (Vec::new(), Vec::new());
        for k in 0..60 {
            let mut out = c.handle_guarded(band_width(1, 12 + (k % 12), g));
            // Between two changes the workers get one stage done.
            jobs.extend(c.take_jobs());
            if !jobs.is_empty() {
                let job: Job = jobs.remove(0);
                out.extend(c.handle_guarded(Msg::Done(job.run())));
                jobs.extend(c.take_jobs());
            }
            seen.extend(shown(&out));
        }
        assert!(seen.len() >= 4, "{seen:?}");
        assert!(seen.is_sorted() && seen.iter().all(|s| s.1 == Lod::Coarse));
        // It ends with the last change, looked at and then whole.
        let mut out = c.handle_guarded(Msg::GestureEnd(GestureId(7)));
        for job in jobs {
            out.extend(c.handle_guarded(Msg::Done(job.run())));
        }
        let out = drain(&mut c, out);
        assert_eq!(shown(&out).last(), Some(&(c.rev().0, Lod::Full)));
        assert_eq!(c.in_flight(), 0);
    }

    #[test]
    fn another_piece_opens_in_place_with_nothing_to_undo() {
        let mut c = settled();
        c.handle_guarded(band_width(1, 17, None));
        let open = |mm, rev, gesture| Msg::Open {
            document: Box::new(both_bands(mm)),
            rev: ModelRev(rev),
            gesture,
        };
        // Only looks until the gesture ends.
        let g = GestureId(3);
        let first = c.handle_guarded(open(15, 10, Some(g)));
        assert!(matches!(
            &first[0],
            Update::Committed { now, .. }
                if (now.rev(), now.depth()) == (ModelRev(10), (0, 0))
                    && now.document().project.piece == both_bands(15).project.piece
        ));
        let out = drain(&mut c, first);
        assert_eq!(shown(&out), [(10, Lod::Coarse)]);
        let first = c.handle_guarded(Msg::GestureEnd(g));
        let out = drain(&mut c, first);
        assert_eq!(shown(&out), [(10, Lod::Full)]);
        // The same piece under another name: nothing is worked out again.
        let out = c.handle_guarded(open(15, 11, None));
        assert_eq!(shown(&out), [(11, Lod::Full)]);
        assert!(c.take_jobs().is_empty());
        let out = c.handle_guarded(change(2, Change::Undo));
        let noop = EditOutcome::NoOp;
        assert!(
            matches!(&out[0], Update::EditAck(a) if a.outcome == noop) && out.len() == 2,
            "nothing to undo"
        );
        // A rev that's been used isn't given out again.
        c.handle_guarded(band_width(3, 18, None));
        c.handle_guarded(open(16, 11, None));
        assert_eq!(c.rev(), ModelRev(13));
    }

    #[test]
    fn work_that_hasnt_begun_stops_with_the_engine() {
        let (tx_in, rx_in) = std::sync::mpsc::channel();
        let (tx_out, _rx_out) = std::sync::mpsc::channel();
        let (tx_job, rx_job) = std::sync::mpsc::channel::<Job>();
        let notifier = Count(Arc::new(AtomicUsize::new(0)));
        tx_in.send(Msg::SetProfiles(profiles())).unwrap();
        tx_in.send(Msg::Shutdown).unwrap();
        let spawn = move |job| tx_job.send(job).unwrap();
        run(
            Coordinator::new(stack_doc(6_000)),
            &rx_in,
            &tx_out,
            &notifier,
            &spawn,
        );
        let left: Vec<Job> = rx_job.try_iter().collect();
        assert!(!left.is_empty());
        for job in left {
            assert!(matches!(job.run().result, Err(EvalError::Cancelled)));
        }
    }

    #[test]
    fn drags_evaluate_coarse_and_gesture_end_evaluates_full() {
        let mut c = Coordinator::new(stack_doc(6_000));
        {
            let first = c.handle_guarded(Msg::SetProfiles(profiles()));
            drain(&mut c, first)
        };
        let g = GestureId(7);
        let first = c.handle_guarded(band_width(1, 17, Some(g)));
        let out = drain(&mut c, first);
        let evs = evaluations(&out);
        assert_eq!(evs.last().map(|e| e.1), Some(Lod::Coarse));
        let end = c.handle_guarded(Msg::GestureEnd(g));
        let out = drain(&mut c, end);
        let evs = evaluations(&out);
        assert_eq!(evs.len(), 1);
        assert_eq!((evs[0].0, evs[0].1), (c.rev(), Lod::Full));
    }

    #[test]
    fn results_for_an_old_rev_are_cached_but_not_published() {
        let mut c = Coordinator::new(stack_doc(6_000));
        {
            let first = c.handle_guarded(Msg::SetProfiles(profiles()));
            drain(&mut c, first)
        };
        c.handle_guarded(band_width(1, 17, None));
        let old_jobs = c.take_jobs();
        assert!(!old_jobs.is_empty());
        // A second edit lands before the first one's jobs finish.
        let mut out = c.handle_guarded(band_width(2, 18, None));
        for job in old_jobs {
            out.extend(c.handle_guarded(Msg::Done(job.run())));
        }
        let out = drain(&mut c, out);
        let evs = evaluations(&out);
        assert!(!evs.is_empty());
        assert!(
            evs.iter().all(|e| e.0 == c.rev()),
            "only the current rev is published"
        );
    }

    #[test]
    fn a_newer_edit_cancels_jobs_it_no_longer_needs() {
        let mut c = Coordinator::new(stack_doc(6_000));
        let first = c.handle_guarded(Msg::SetProfiles(profiles()));
        drain(&mut c, first);
        c.handle_guarded(band_width(1, 17, None));
        let old = c.take_jobs();
        assert!(!old.is_empty());
        // Undo returns to the evaluated design: every result is cached, so
        // nothing that was scheduled for the edit is demanded any more.
        let out = c.handle_guarded(change(2, Change::Undo));
        assert_eq!(evaluations(&out).len(), 1, "served from the cache");
        assert!(old.iter().all(|j| j.cancel.load(Ordering::Relaxed)));
        let mut out = Vec::new();
        for job in old {
            let done = job.run();
            assert!(matches!(done.result, Err(EvalError::Cancelled)));
            out.extend(c.handle_guarded(Msg::Done(done)));
        }
        assert!(out.is_empty(), "cancelled results publish nothing: {out:?}");
        assert_eq!(c.in_flight(), 0);
    }

    #[test]
    fn work_still_demanded_is_not_cancelled() {
        let mut c = Coordinator::new(stack_doc(6_000));
        c.handle_guarded(Msg::SetProfiles(profiles()));
        let jobs = c.take_jobs();
        // Ack changes nothing geometric; re-scheduling keeps the same demand.
        c.handle_guarded(ack(1, IssueId([2; 32])));
        c.handle_guarded(Msg::Tick { now_ms: 1 });
        assert!(jobs.iter().all(|j| !j.cancel.load(Ordering::Relaxed)));
    }

    /// What was worked out for one wood is never exported as another.
    #[test]
    fn an_export_waits_for_the_new_wood() {
        let mut c = Coordinator::new(stack_doc(6_000));
        let first = c.handle_guarded(Msg::SetProfiles(profiles()));
        drain(&mut c, first);
        let sheets = |c: &mut Coordinator| {
            let mut out = c.handle_guarded(Msg::ExportSheets {
                stock: (305_000, 305_000),
                copies: 1,
                offcuts: Vec::new(),
                woods: crate::export::Woods::default(),
            });
            match out.pop() {
                Some(Update::ExportedSheets { sheets, .. }) => Ok(sheets),
                Some(Update::ExportBlocked(why)) => Err(why),
                other => panic!("{other:?}"),
            }
        };
        let before = sheets(&mut c).unwrap();
        let mut wider = profiles();
        for k in [&mut wider.inner.x, &mut wider.inner.y] {
            k.bottom = Um::new_checked(i64::from(k.bottom.get()) + 80).unwrap();
        }
        let more = c.handle_guarded(Msg::SetProfiles(wider));
        assert!(matches!(sheets(&mut c), Err(w) if w == [Blocked::NotFull]));
        drain(&mut c, more);
        assert!(sheets(&mut c).unwrap() != before);
    }

    #[test]
    fn export_needs_a_full_evaluation_and_acks() {
        let mut c = Coordinator::new(stack_doc(24_000));
        assert!(matches!(
            &c.handle_guarded(Msg::Export)[..],
            [Update::ExportBlocked(why)] if why == &vec![Blocked::NotFull]
        ));
        let out = {
            let first = c.handle_guarded(Msg::SetProfiles(profiles()));
            drain(&mut c, first)
        };
        let (_, _, e) = evaluations(&out).pop().unwrap();
        assert!(matches!(
            &c.handle_guarded(Msg::Export)[..],
            [Update::ExportBlocked(why)] if why == &vec![Blocked::Unacked(5)]
        ));
        for (seq, issue) in (1..).zip(&e.issues) {
            c.handle_guarded(ack(seq, issue.id));
        }
        assert!(matches!(
            &c.handle_guarded(Msg::Export)[..],
            [Update::Exported { .. }]
        ));
    }

    #[test]
    fn a_coordinator_panic_clears_the_cache_and_scheduling_recovers() {
        let mut c = Coordinator::new(stack_doc(6_000));
        {
            let first = c.handle_guarded(Msg::SetProfiles(profiles()));
            drain(&mut c, first)
        };
        quiet_panics(|| {
            c.handle_guarded(Msg::Panic);
        });
        assert_eq!(c.in_flight(), 0);
        let out = {
            let first = c.handle_guarded(band_width(1, 17, None));
            drain(&mut c, first)
        };
        assert_eq!(shown(&out).last(), Some(&(2, Lod::Full)));
    }

    #[test]
    fn worker_threads_run_jobs_and_the_ui_gets_an_evaluation() {
        let (tx_in, rx_in) = std::sync::mpsc::channel::<Msg>();
        let (tx_out, rx_out) = std::sync::mpsc::channel();
        let notifier = Count(Arc::new(AtomicUsize::new(0)));
        let workers = tx_in.clone();
        // Detached: the spawn closure keeps a sender, so the loop runs until
        // the test process ends.
        std::thread::spawn(move || {
            let spawn = move |job: Job| {
                let tx = workers.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Done(job.run()));
                });
            };
            run(
                Coordinator::new(stack_doc(6_000)),
                &rx_in,
                &tx_out,
                &notifier,
                &spawn,
            );
        });
        tx_in.send(Msg::SetProfiles(profiles())).unwrap();
        let deadline = std::time::Duration::from_secs(60);
        let got = loop {
            match rx_out.recv_timeout(deadline).unwrap() {
                Update::Evaluated {
                    lod: Lod::Full,
                    evaluation,
                    ..
                } => break evaluation,
                _ => continue,
            }
        };
        assert_eq!(got.layers.len(), 2);
    }
}
