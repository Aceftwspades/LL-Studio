//! The engine side of the shell (ARCHITECTURE §5): the coordinator thread,
//! the worker pool that runs stage jobs, and the repaint hook. The UI talks to
//! it only through `Msg` (in) and `Update` (out).

use eframe::egui;
use ll_engine::coordinator::{Coordinator, Msg, Notify, Update, run};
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
    /// The rev of the document the coordinator started with.
    pub(crate) first_rev: ModelRev,
}

impl Engine {
    /// Starts a coordinator for `doc` with `workers` stage threads.
    pub(crate) fn start(doc: Document, ctx: &egui::Context, workers: usize) -> Self {
        let (tx, inbox) = channel::<Msg>();
        let (out, rx) = channel::<Update>();
        let (job_tx, job_rx) = channel::<Job>();
        let jobs = Arc::new(Mutex::new(job_rx));
        for _ in 0..workers.max(2) {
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
        let first_rev = coord.rev();
        std::thread::spawn(move || {
            let spawn = move |job: Job| {
                let _ignored = job_tx.send(job);
            };
            run(coord, &inbox, &out, &notify, &spawn);
        });
        Self { tx, rx, first_rev }
    }

    /// Sends one message (a closed engine is ignored: the window is closing).
    pub(crate) fn send(&self, msg: Msg) {
        let _ignored = self.tx.send(msg);
    }

    /// Every update that has arrived since the last call.
    pub(crate) fn poll(&self) -> Vec<Update> {
        self.rx.try_iter().collect()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.send(Msg::Shutdown);
    }
}
