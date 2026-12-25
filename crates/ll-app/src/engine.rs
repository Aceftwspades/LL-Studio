//! The engine side of the shell (ARCHITECTURE §5): the coordinator thread,
//! the worker pool that runs stage jobs, and the repaint hook. The UI talks to
//! it only through `Msg` (in) and `Update` (out).

use crate::io;
use eframe::egui;
use ll_engine::coordinator::{Coordinator, Msg, Notify, Update, run};
use ll_engine::document::GestureId;
use ll_engine::pipeline::Job;
use ll_model::ids::ModelRev;
use ll_model::project::Document;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// Wakes egui after the coordinator sends updates.
struct Repaint(egui::Context);

impl Notify for Repaint {
    fn notify(&self) {
        self.0.request_repaint();
    }
}

/// A running engine: send messages, poll updates.
pub(crate) struct Engine {
    tx: Sender<Msg>,
    rx: Receiver<Update>,
    /// The rev its document was opened at.
    rev: ModelRev,
    /// What's about an older one is about another piece: nothing for
    /// whoever has the engine now.
    since: ModelRev,
    /// In the tests of a busy engine, what it hasn't got to yet.
    #[cfg(test)]
    held: std::cell::RefCell<Option<Vec<Msg>>>,
}

/// The rev an update is about.
fn rev_of(u: &Update) -> Option<ModelRev> {
    match u {
        Update::Committed { now, .. } => Some(now.rev()),
        Update::Evaluated { rev, .. }
        | Update::ExportedSheets { rev, .. }
        | Update::Save { rev, .. }
        | Update::Autosave { rev, .. } => Some(*rev),
        _ => None,
    }
}

impl Engine {
    /// Starts a coordinator for `doc`, and its workers: two cores stay
    /// free for the window and the rest of the computer.
    pub(crate) fn start(doc: Document, ctx: &egui::Context) -> Self {
        let (tx, inbox) = channel::<Msg>();
        let (out, rx) = channel::<Update>();
        let (job_tx, job_rx) = channel::<Job>();
        let jobs = Arc::new(Mutex::new(job_rx));
        for _ in 0..io::cores().saturating_sub(2).max(2) {
            let jobs = Arc::clone(&jobs);
            let done = tx.clone();
            std::thread::spawn(move || {
                loop {
                    // One job at a time; the lock is held only to receive.
                    let job = match jobs.lock() {
                        Ok(rx) => rx.recv(),
                        Err(_) => return,
                    };
                    let Ok(job) = job else { return };
                    if done.send(Msg::Done(job.run())).is_err() {
                        return;
                    }
                }
            });
        }
        let notify = Repaint(ctx.clone());
        let coord = Coordinator::new(doc);
        let rev = coord.rev();
        std::thread::spawn(move || {
            let spawn = move |job: Job| {
                let _ignored = job_tx.send(job);
            };
            run(coord, &inbox, &out, &notify, &spawn);
        });
        Self {
            tx,
            rx,
            rev,
            since: rev,
            #[cfg(test)]
            held: std::cell::RefCell::default(),
        }
    }

    /// Busy with something else until [`Engine::go_on`]: whatever it's sent
    /// waits.
    #[cfg(test)]
    pub(crate) fn hold(&self) {
        *self.held.borrow_mut() = Some(Vec::new());
    }

    /// Gets to everything it was sent since [`Engine::hold`].
    #[cfg(test)]
    pub(crate) fn go_on(&self) {
        for msg in self.held.take().unwrap_or_default() {
            self.send(msg);
        }
    }

    /// The rev its document was opened at.
    pub(crate) fn rev(&self) -> ModelRev {
        self.rev
    }

    /// Puts another document in its place and returns the rev it gets. With
    /// a `gesture` there are only coarse looks at it until that ends; what
    /// there's still to come about the one before may come too.
    pub(crate) fn open(&mut self, doc: Document, gesture: Option<GestureId>) -> ModelRev {
        self.rev = ModelRev(self.rev.0 + 1);
        self.send(Msg::Open {
            document: Box::new(doc),
            rev: self.rev,
            gesture,
        });
        self.rev
    }

    /// Opens `doc` for good: nothing more comes about any before it.
    pub(crate) fn settle(&mut self, doc: Document) -> ModelRev {
        self.since = self.open(doc, None);
        self.rev
    }

    /// Sends one message (a closed engine is ignored: the window is closing).
    pub(crate) fn send(&self, msg: Msg) {
        #[cfg(test)]
        if let Some(held) = self.held.borrow_mut().as_mut() {
            held.push(msg);
            return;
        }
        let _ignored = self.tx.send(msg);
    }

    /// Every update that has arrived since the last call.
    pub(crate) fn poll(&self) -> Vec<Update> {
        self.rx
            .try_iter()
            .filter(|u| rev_of(u).is_none_or(|r| r >= self.since))
            .collect()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.send(Msg::Shutdown);
    }
}
