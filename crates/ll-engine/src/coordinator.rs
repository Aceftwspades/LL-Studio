//! The coordinator (ARCHITECTURE §5): one thread, one inbound channel, owning
//! the document, the undo timeline and (later) the cache and job scheduling.
//!
//! - **Messages:** every message is handled inside `catch_unwind`. On a panic the
//!   timeline rolls back to its state before the message, the edit is
//!   acknowledged as `Failed` and a toast is posted.
//! - **Safe mode:** after 3 panics within 60 s (by `Tick` time) edits are rejected
//!   while save keeps working.
//! - **Clock:** the engine never reads a clock; `Tick(now_ms)` drives autosave.
//!
//! - **Stages:** after every commit the coordinator steps the [`Evaluator`]:
//!   cached stages are served, stages whose inputs are all present go out as
//!   [`Job`]s for the worker pool, and their results come back as
//!   [`Msg::Done`]. Workers never touch the cache. While a gesture is active
//!   it evaluates at Coarse LOD; on gesture end (or any other commit), Full.
//!   Results for an older rev still land in the cache (content-addressed);
//!   only the current rev's evaluation is published.
//! - **Export** runs on the latest Full evaluation of the current rev, through
//!   the gate (ARCHITECTURE §4, S13).

use crate::document::{EditAck, EditOutcome, GestureId, Timeline};
use crate::export::{Blocked, NestBlocked, NestedSheet, export};
use crate::key::{Lod, StageKey};
use crate::pipeline::{Done, EvalError, Evaluation, Evaluator, Job, ProfilesIn, Step};
use ll_export::svg::write::Document as SvgDocument;
use ll_model::edit::Edit;
use ll_model::ids::ModelRev;
use ll_model::issue::IssueId;
use ll_model::project::Document;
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
    /// An undoable edit with the UI's sequence number and optional gesture.
    Edit {
        /// UI sequence number, echoed in the ack.
        seq: u64,
        /// The edit.
        edit: Edit,
        /// Drag or typing gesture.
        gesture: Option<GestureId>,
    },
    /// The gesture ended.
    GestureEnd(GestureId),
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
    /// Acknowledgement of one edit.
    EditAck(EditAck),
    /// A new committed state for the ViewModel.
    Committed {
        /// Its rev.
        rev: ModelRev,
        /// The document.
        document: Arc<Document>,
        /// Steps there are to undo, and to redo.
        steps: (usize, usize),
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

/// The coordinator's state.
pub struct Coordinator {
    timeline: Timeline,
    now_ms: u64,
    last_autosave_ms: u64,
    autosaved_rev: ModelRev,
    autosave_every_ms: u64,
    panics: VecDeque<u64>,
    safe_mode: bool,
    evaluator: Evaluator,
    profiles: Option<ProfilesIn>,
    /// In-flight keys and their cancel flags.
    in_flight: BTreeMap<StageKey, Arc<AtomicBool>>,
    jobs: Vec<Job>,
    dragging: Option<GestureId>,
    /// The (rev, LOD) currently being evaluated.
    want: Option<(ModelRev, Lod)>,
    /// The newest published evaluation.
    latest: Option<(ModelRev, Arc<Evaluation>)>,
}

/// Default cache budget for unpinned entries (ARCHITECTURE §8 targets).
pub const CACHE_BUDGET: u64 = 512 << 20;

impl Coordinator {
    /// Starts with a loaded document.
    pub fn new(doc: Document) -> Self {
        let timeline = Timeline::new(doc);
        let rev = timeline.rev();
        Self {
            timeline,
            now_ms: 0,
            last_autosave_ms: 0,
            autosaved_rev: rev,
            autosave_every_ms: AUTOSAVE_MS,
            panics: VecDeque::new(),
            safe_mode: false,
            evaluator: Evaluator::new(CACHE_BUDGET).with_meshes(),
            profiles: None,
            in_flight: BTreeMap::new(),
            jobs: Vec::new(),
            dragging: None,
            want: None,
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

    /// Starts (or continues) evaluating the current rev.
    fn schedule(&mut self) -> Vec<Update> {
        let Some(profiles) = self.profiles else {
            return Vec::new();
        };
        let rev = self.timeline.rev();
        let lod = if self.dragging.is_some() {
            Lod::Coarse
        } else {
            Lod::Full
        };
        self.want = Some((rev, lod));
        let piece = Arc::clone(&self.timeline.document().project.piece);
        let flying: BTreeSet<StageKey> = self.in_flight.keys().copied().collect();
        let step = self.evaluator.step(&piece, &profiles, lod, &flying);
        // Cancel in-flight work the current rev no longer needs.
        let demand = self.evaluator.demand();
        for (key, token) in &self.in_flight {
            if !demand.contains(key) {
                token.store(true, Ordering::Relaxed);
            }
        }
        match step {
            Ok(Step::Ready(e)) => {
                self.want = None;
                let evaluation = Arc::new(e);
                self.latest = Some((rev, Arc::clone(&evaluation)));
                vec![Update::Evaluated {
                    rev,
                    lod,
                    evaluation,
                }]
            }
            Ok(Step::Pending(jobs)) => {
                self.in_flight
                    .extend(jobs.iter().map(|j| (j.key, Arc::clone(&j.cancel))));
                self.jobs.extend(jobs);
                Vec::new()
            }
            Err(e) => {
                self.want = None;
                vec![Update::Toast(format!("The checks couldn't run: {e}."))]
            }
        }
    }

    fn after_commit(&mut self, mut out: Vec<Update>) -> Vec<Update> {
        out.push(self.committed());
        out.extend(self.schedule());
        out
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
            rev: self.timeline.rev(),
            document: Arc::new(self.timeline.document().clone()),
            steps: self.timeline.depth(),
        }
    }

    /// Handles one message. Panics are caught by [`Coordinator::handle_guarded`].
    fn handle(&mut self, msg: Msg) -> Vec<Update> {
        match msg {
            Msg::Edit { seq, edit, gesture } => {
                if self.safe_mode {
                    return vec![Update::EditAck(EditAck {
                        seq,
                        outcome: EditOutcome::SafeMode,
                    })];
                }
                let ack = self.timeline.edit(seq, &edit, gesture);
                let applied = matches!(ack.outcome, EditOutcome::Applied(_));
                self.dragging = gesture;
                let out = vec![Update::EditAck(ack)];
                if applied { self.after_commit(out) } else { out }
            }
            Msg::GestureEnd(g) => {
                self.timeline.gesture_end(g);
                if self.dragging == Some(g) {
                    self.dragging = None;
                    return self.schedule();
                }
                Vec::new()
            }
            Msg::Undo | Msg::Redo if self.safe_mode => Vec::new(),
            Msg::Undo => match self.timeline.undo() {
                Some(_) => self.after_commit(Vec::new()),
                None => Vec::new(),
            },
            Msg::Redo => match self.timeline.redo() {
                Some(_) => self.after_commit(Vec::new()),
                None => Vec::new(),
            },
            Msg::SetProfiles(p) => {
                self.profiles = Some(p);
                self.schedule()
            }
            Msg::Done(done) => {
                self.in_flight.remove(&done.key);
                if matches!(done.result, Err(EvalError::Cancelled)) {
                    // Re-schedule in case the key is demanded again after all.
                    return match self.want {
                        Some((rev, _)) if rev == self.timeline.rev() => self.schedule(),
                        _ => Vec::new(),
                    };
                }
                if let Err(e) = self.evaluator.complete(done) {
                    self.want = None;
                    return vec![Update::Toast(format!("The checks couldn't run: {e}."))];
                }
                match self.want {
                    Some((rev, _)) if rev == self.timeline.rev() => self.schedule(),
                    _ => Vec::new(),
                }
            }
            Msg::Export => self.export(),
            Msg::Shutdown => Vec::new(),
            Msg::ExportSheets {
                stock,
                copies,
                offcuts,
                woods,
            } => self.export_sheets(stock, copies, &offcuts, &woods),
            Msg::Ack { issue, at } => {
                self.timeline.ack(issue, at);
                vec![self.committed()]
            }
            Msg::Unack(issue) => {
                if self.timeline.unack(&issue) {
                    vec![self.committed()]
                } else {
                    Vec::new()
                }
            }
            Msg::Save => vec![Update::Save {
                rev: self.rev(),
                document: Arc::new(self.timeline.document().clone()),
            }],
            Msg::Tick { now_ms } => {
                self.now_ms = now_ms;
                let due = now_ms.saturating_sub(self.last_autosave_ms) >= self.autosave_every_ms;
                if due && self.timeline.rev() != self.autosaved_rev {
                    self.last_autosave_ms = now_ms;
                    self.autosaved_rev = self.timeline.rev();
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

    /// Handles one message with panic recovery: rolls back, acks a failed edit,
    /// posts a toast, and enters safe mode after repeated panics.
    pub fn handle_guarded(&mut self, msg: Msg) -> Vec<Update> {
        let seq = match &msg {
            Msg::Edit { seq, .. } => Some(*seq),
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
                self.want = None;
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
    while let Ok(msg) = inbox.recv() {
        if matches!(msg, Msg::Shutdown) {
            return;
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
                return; // the UI is gone
            }
        }
        notify.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_model::ids::{BandId, LayerId};
    use ll_model::project::{History, ParamKey, ParamValue, Project};
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn doc() -> Document {
        let project: Project = ron::from_str(include_str!("../tests/sample_project.ron")).unwrap();
        Document {
            project: Arc::new(project),
            acks: BTreeMap::new(),
            history: History::default(),
        }
    }

    fn folds(seq: u64, n: i64) -> Msg {
        Msg::Edit {
            seq,
            edit: Edit::SetParam {
                layer: LayerId::new(1),
                band: BandId::new(11),
                key: ParamKey("folds".into()),
                value: ParamValue::Int(n),
            },
            gesture: None,
        }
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
        assert!(matches!(&out[1], Update::Committed { .. }));
        let out = c.handle_guarded(folds(2, 16));
        assert!(matches!(
            &out[..],
            [Update::EditAck(EditAck {
                seq: 2,
                outcome: EditOutcome::NoOp
            })]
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
            [Update::EditAck(EditAck {
                seq: 9,
                outcome: EditOutcome::SafeMode
            })]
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
    fn acks_survive_undo_through_the_coordinator() {
        let mut c = Coordinator::new(doc());
        c.handle_guarded(folds(1, 13));
        c.handle_guarded(Msg::Ack {
            issue: IssueId([1; 32]),
            at: "t".into(),
        });
        let out = c.handle_guarded(Msg::Undo);
        let Some(Update::Committed {
            document, steps, ..
        }) = out.first()
        else {
            panic!("expected a commit")
        };
        assert_eq!(*steps, (0, 1), "one step to redo, none to undo");
        assert!(document.acks.contains_key(&IssueId([1; 32])));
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
        tx_in.send(Msg::Undo).unwrap();
        drop(tx_in);
        handle.join().unwrap();
        let updates: Vec<Update> = rx_out.try_iter().collect();
        assert_eq!(updates.len(), 3, "{updates:?}");
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }

    // ---- Stage scheduling ----

    use crate::export::Blocked;
    use crate::pipeline::tests::{profiles, stack_piece};
    use ll_model::project::JobSetup;
    use ll_model::units::Um;

    fn stack_doc(gap: i32) -> Document {
        let mut d = doc();
        let project = Project {
            format: d.project.format,
            name: "Stack".into(),
            piece: Arc::new(stack_piece(gap)),
            recipe: None,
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
        Msg::Edit {
            seq,
            edit: Edit::SetParam {
                layer: LayerId::new(2),
                band: BandId::new(11),
                key: ParamKey("band".into()),
                value: ParamValue::Len(Um::new_checked(i64::from(mm) * 1000).unwrap()),
            },
            gesture,
        }
    }

    #[test]
    fn profiles_start_evaluation_through_jobs() {
        let mut c = Coordinator::new(stack_doc(6_000));
        let out = c.handle_guarded(Msg::SetProfiles(profiles()));
        assert!(out.is_empty(), "nothing is cached yet: {out:?}");
        assert!(c.in_flight() > 0);
        let out = drain(&mut c, out);
        let evs = evaluations(&out);
        assert_eq!(evs.len(), 1);
        let (rev, lod, e) = &evs[0];
        assert_eq!((*rev, *lod), (c.rev(), Lod::Full));
        assert!(e.issues.is_empty(), "{:?}", e.issues);
        assert_eq!(c.in_flight(), 0);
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
        let out = c.handle_guarded(Msg::Undo);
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
        c.handle_guarded(Msg::Ack {
            issue: IssueId([2; 32]),
            at: "t".into(),
        });
        c.handle_guarded(Msg::Tick { now_ms: 1 });
        assert!(jobs.iter().all(|j| !j.cancel.load(Ordering::Relaxed)));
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
        for issue in &e.issues {
            c.handle_guarded(Msg::Ack {
                issue: issue.id,
                at: "t".into(),
            });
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
        assert_eq!(evaluations(&out).len(), 1);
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
                    lod, evaluation, ..
                } => break (lod, evaluation),
                _ => continue,
            }
        };
        assert_eq!(got.0, Lod::Full);
        assert_eq!(got.1.layers.len(), 2);
    }
}
