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
//! M1 v0: edits, undo/redo, acks, autosave and save. Stage scheduling arrives
//! with the stages.

use crate::document::{EditAck, EditOutcome, GestureId, Timeline};
use ll_model::edit::Edit;
use ll_model::ids::ModelRev;
use ll_model::issue::IssueId;
use ll_model::project::Document;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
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
}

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
            rev: self.timeline.rev(),
            document: Arc::new(self.timeline.document().clone()),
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
                let mut out = vec![Update::EditAck(ack)];
                if applied {
                    out.push(self.committed());
                }
                out
            }
            Msg::GestureEnd(g) => {
                self.timeline.gesture_end(g);
                Vec::new()
            }
            Msg::Undo | Msg::Redo if self.safe_mode => Vec::new(),
            Msg::Undo => self
                .timeline
                .undo()
                .map(|_| vec![self.committed()])
                .unwrap_or_default(),
            Msg::Redo => self
                .timeline
                .redo()
                .map(|_| vec![self.committed()])
                .unwrap_or_default(),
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
                    "Something went wrong applying that change. [Report]".to_owned(),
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
pub fn run(
    mut coord: Coordinator,
    inbox: &Receiver<Msg>,
    outbox: &Sender<Update>,
    notify: &dyn Notify,
) {
    while let Ok(msg) = inbox.recv() {
        let updates = coord.handle_guarded(msg);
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
        let Some(Update::Committed { document, .. }) = out.first() else {
            panic!("expected a commit")
        };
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
        let handle =
            std::thread::spawn(move || run(Coordinator::new(doc()), &rx_in, &tx_out, &notifier));
        tx_in.send(folds(1, 16)).unwrap();
        tx_in.send(Msg::Undo).unwrap();
        drop(tx_in);
        handle.join().unwrap();
        let updates: Vec<Update> = rx_out.try_iter().collect();
        assert_eq!(updates.len(), 3, "{updates:?}");
        assert_eq!(count.load(Ordering::SeqCst), 2);
    }
}
