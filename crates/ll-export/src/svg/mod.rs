//! The LightBurn SVG contract (PLAN §7.1, ADR-0007).
//!
//! - **Units:** `width`/`height` in mm with a matching `viewBox`, so 1 user unit = 1 mm.
//! - **Elements:** `<path>` elements only, in **cut order** (file order is the cut
//!   order with LightBurn's optimisation off).
//! - **Colours:** exactly the LightBurn layer colours 00–03 ([`Op`]).
//! - **Paths:** cut and release paths are closed.
//! - **Curves:** circular arcs as SVG `A`.
//! - **Numbers:** written from integer µm with at most 3 decimals; LF line endings.

pub mod lint;
pub mod write;

/// A LightBurn operation, i.e. its layer colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Op {
    /// 00: engrave (fill comes from the LightBurn template, ADR-0007).
    Engrave,
    /// 01: score.
    Score,
    /// 02: cut (holes and inner cuts).
    Cut,
    /// 03: release cut (final outlines, last).
    Release,
}

impl Op {
    /// The exact layer colour.
    pub const fn colour(self) -> &'static str {
        match self {
            Op::Engrave => "#000000",
            Op::Score => "#0000FF",
            Op::Cut => "#FF0000",
            Op::Release => "#00E000",
        }
    }

    /// The op for a contract colour.
    pub fn from_colour(c: &str) -> Option<Op> {
        [Op::Engrave, Op::Score, Op::Cut, Op::Release]
            .into_iter()
            .find(|op| op.colour() == c)
    }

    /// Cut and release paths must be closed.
    pub const fn must_close(self) -> bool {
        matches!(self, Op::Cut | Op::Release)
    }
}
