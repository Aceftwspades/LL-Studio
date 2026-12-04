//! Printed jig corners (PLAN §9.2's part table: "laser ring ≤ 260 mm;
//! printed corners above"): the gluing jig's two L-shaped corner
//! locators, each printed in one piece as tall as the courses it replaces,
//! instead of a laser pair per course.
//!
//! A corner is its footprint extruded straight up, with the first-layer
//! relief of [`crate::comb::RELIEF`] so the squash of the first layer
//! doesn't push its inner face into the layers' clearance.

use ll_core::ops::{Shape, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

/// Arc tolerance of the relief's offset, µm.
const TOL: i32 = 5;

/// A corner: `footprint` (µm, y up) extruded to `height`, relieved at the
/// bed.
///
/// # Errors
/// When `height` is under 1 mm or over 250 mm, or meshing fails.
pub fn corner(footprint: Vec<Shape>, height: i32) -> Result<Solid, String> {
    slab_stack(&corner_slabs(footprint, height)?).map_err(|e| e.to_string())
}

/// [`corner`]'s slabs, bottom up, for the print check.
///
/// # Errors
/// As [`corner`], bar meshing.
pub fn corner_slabs(footprint: Vec<Shape>, height: i32) -> Result<Vec<SlabSpec>, String> {
    let relief = crate::comb::RELIEF;
    if !(1_000..=250_000).contains(&height) {
        return Err(format!(
            "a jig corner must be 1–250 mm tall, not {} µm",
            height
        ));
    }
    let relieved = offset(&footprint, -relief.1, TOL).map_err(|e| e.to_string())?;
    Ok(vec![
        SlabSpec {
            shapes: relieved,
            z0: 0,
            z1: relief.0,
        },
        SlabSpec {
            shapes: footprint,
            z0: relief.0,
            z1: height,
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Point;

    #[test]
    fn an_l_corner_is_closed_and_as_tall_as_asked() {
        // An L, 8 mm legs 60 mm long.
        let l = vec![vec![vec![
            Point::new(0, 0),
            Point::new(60_000, 0),
            Point::new(60_000, 8_000),
            Point::new(8_000, 8_000),
            Point::new(8_000, 60_000),
            Point::new(0, 60_000),
        ]]];
        let s = corner(l, 9_000).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(s.is_closed());
        assert_eq!(s.bounds(), ([0, 0, 0], [60_000, 60_000, 9_000]));
        // 896 mm² × 9 mm, less a sliver of relief.
        let v = s.volume6() / 6;
        let full = 896_000_000i128 * 9_000;
        assert!(v < full && v > full * 99 / 100, "{v}");
        assert!(corner(Vec::new(), 500).is_err());
    }
}
