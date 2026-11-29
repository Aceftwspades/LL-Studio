//! Offcuts (PLAN §2.3): what is left of a stock sheet after a cut, kept so
//! small parts (spacers, fence arcs) can be nested into it later instead of
//! into a fresh sheet.
//!
//! An offcut is the sheet it came from with its free rectangles, in that
//! sheet's coordinates: put the sheet back on the bed in the same corner it
//! was cut from, and a file of the sheet's size cuts only the free areas.

use serde::{Deserialize, Serialize};

/// A free rectangle on a sheet, µm: left, top, width, height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Free {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

/// One saved offcut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offcut {
    /// Unique id (date and the file it was cut by, e.g. `2026-11-29_03_mandala_L3of5-MID`).
    pub id: String,
    /// Material profile id.
    pub material: String,
    /// Stock thickness, µm.
    pub thickness: i32,
    /// The sheet's size, µm.
    pub sheet: (i32, i32),
    /// The file that cut it (so it can be found on the shelf).
    pub from: String,
    /// Free rectangles, in the sheet's coordinates.
    pub free: Vec<Free>,
}

/// The smallest free rectangle worth keeping, µm (each side).
pub const MIN_FREE: i32 = 20_000;

impl Free {
    /// Worth keeping: both sides at least [`MIN_FREE`].
    pub const fn useful(&self) -> bool {
        self.w >= MIN_FREE && self.h >= MIN_FREE
    }

    /// Area, µm².
    pub const fn area(&self) -> i64 {
        self.w as i64 * self.h as i64
    }
}

impl Offcut {
    /// Free area, mm² (for listings).
    pub fn free_mm2(&self) -> i64 {
        self.free.iter().map(Free::area).sum::<i64>() / 1_000_000
    }
}
