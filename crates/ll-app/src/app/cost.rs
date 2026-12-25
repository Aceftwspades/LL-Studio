//! What a piece takes to cut: how many sheets, and the time at the laser.
//! Worked out from the very files an export would write, on a thread of its
//! own, as soon as the whole of a piece is.

use eframe::egui;
use ll_engine::export::{NestBlocked, NestedSheet, Woods, export_copies, export_sheets_woods};
use ll_engine::pipeline::Evaluation;
use ll_export::time::{CutSettings, Estimate, Motion, estimate, sum};
use ll_model::profiles::LaserSoftware;
use ll_model::project::Piece;
use ll_model::words::count;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// What it depends on beside the piece.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Job {
    pub(super) stock: (i32, i32),
    pub(super) copies: usize,
    pub(super) woods: Woods,
    pub(super) software: LaserSoftware,
    /// How fast each of the woods is cut, and how often.
    pub(super) cuts: Vec<CutSettings>,
    pub(super) motion: Motion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cost {
    pub(super) sheets: usize,
    pub(super) time: Estimate,
}

impl Cost {
    /// "2 sheets, about 54 min to cut".
    pub(super) fn words(&self) -> String {
        let sheets = count(self.sheets, "sheet");
        format!("{sheets}, {} to cut", self.time.words())
    }
}

/// What a piece takes to cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Takes {
    Cut(Cost),
    /// It doesn't fit the sheet.
    TooBig,
    /// There's something to put right first.
    Unknown,
}

/// What `piece` takes, worked out whole as `e`.
pub(super) fn work_out(piece: &Piece, e: &Evaluation, job: &Job) -> Takes {
    // As if every note were accepted: they don't change what's cut.
    let acks = e.issues.iter().map(|i| i.id).collect();
    let sheets = if job.copies > 1 && piece.layers.len() == 1 {
        export_copies(piece, e, &acks, job.stock, job.copies)
    } else {
        export_sheets_woods(piece, e, &acks, job.stock, &[], &job.woods)
    };
    let sheets = match sheets {
        Ok(Ok(sheets)) => sheets,
        Ok(Err(NestBlocked::TooBig(_))) => return Takes::TooBig,
        Ok(Err(_)) | Err(_) => return Takes::Unknown,
    };
    let time = |s: &NestedSheet| {
        let doc = ll_export::adapter::adapt(&s.doc, job.software);
        Some(estimate(&doc, *job.cuts.get(s.wood)?, &job.motion))
    };
    let Some(times) = sheets.iter().map(time).collect::<Option<Vec<Estimate>>>() else {
        return Takes::Unknown;
    };
    Takes::Cut(Cost {
        sheets: sheets.len(),
        time: sum(&times),
    })
}

/// What a sum was worked out for.
type Of = (Arc<Evaluation>, Job);

/// The newest cost there is.
#[derive(Default)]
pub(super) struct Costs {
    known: Option<(Of, Takes)>,
    /// The one being worked out: one at a time.
    working: Option<(Of, Receiver<Takes>)>,
}

impl Costs {
    /// What `piece` takes, worked out whole as `e`: `None` until that's
    /// known.
    pub(super) fn of(
        &mut self,
        ctx: &egui::Context,
        piece: &Arc<Piece>,
        e: &Arc<Evaluation>,
        job: Job,
    ) -> Option<Takes> {
        self.take_in();
        let same = |of: &Of| Arc::ptr_eq(&of.0, e) && of.1 == job;
        if let Some((of, cost)) = &self.known
            && same(of)
        {
            return Some(*cost);
        }
        if self.working.is_none() {
            let (tx, rx) = channel();
            let (piece, ctx) = (Arc::clone(piece), ctx.clone());
            let of = (Arc::clone(e), job);
            let (eval, job) = of.clone();
            std::thread::spawn(move || {
                let _ignored = tx.send(work_out(&piece, &eval, &job));
                ctx.request_repaint();
            });
            self.working = Some((of, rx));
        }
        None
    }

    fn take_in(&mut self) {
        let Some((of, rx)) = self.working.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(cost) => self.known = Some((of, cost)),
            Err(TryRecvError::Empty) => self.working = Some((of, rx)),
            // It failed: so would another try.
            Err(TryRecvError::Disconnected) => self.known = Some((of, Takes::Unknown)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Style;
    use crate::app::testing::takes;

    fn cut(t: Takes) -> (usize, f64) {
        let Takes::Cut(c) = t else {
            panic!("{t:?}");
        };
        (c.sheets, c.time.total())
    }

    #[test]
    fn a_smaller_piece_takes_fewer_sheets_and_less_time() {
        let (one_each, long) = cut(takes(Style::Lace, 3, 200, 305, 1));
        let (shared, short) = cut(takes(Style::Lace, 3, 120, 305, 1));
        assert_eq!((one_each, shared), (3, 1));
        assert!(short < long, "{short} and {long}");
        assert_eq!(takes(Style::Lace, 3, 200, 180, 1), Takes::TooBig);
    }

    #[test]
    fn four_ornaments_take_four_times_as_long_as_one() {
        let (_, one) = cut(takes(Style::Ornament, 1, 80, 305, 1));
        let (sheets, four) = cut(takes(Style::Ornament, 1, 80, 305, 4));
        assert_eq!(sheets, 1);
        assert!((3.0 * one..5.0 * one).contains(&four), "{one}, then {four}");
    }
}
