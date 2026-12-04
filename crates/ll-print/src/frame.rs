//! Printed frames for small pieces (PLAN §9.2's part table: frame /
//! shadow box, "laser for ≥ 230 mm; print for small pieces"): the
//! stacked-ring frame's shape in one printed part.
//!
//! It prints front face down: the bottom [`LIP`] is the lip, its window
//! [`OVERLAP`] inside the outline so it holds the front layer's rim; the
//! walls rise from it to the stack's depth, [`FIT`] clear of the outline
//! and [`WALL`] thick. Every layer stands on the one below, so there are no
//! overhangs, and the window and walls are the print's accurate XY faces.
//! The stack drops in from the back, front layer first.

use ll_core::ops::{Bool, Shape, boolean, offset};
use ll_mesh::solid::{SlabSpec, Solid, slab_stack};

/// The walls' thickness, µm (the laser frame's ring width).
pub const WALL: i32 = 8_000;
/// Clearance between the walls and the layers' edges, µm (the laser
/// fence's).
pub const FIT: i32 = 200;
/// The lip's thickness, µm.
pub const LIP: i32 = 2_000;
/// How far the lip reaches over the front layer's rim, µm (the laser
/// frame's lip).
pub const OVERLAP: i32 = 3_000;
/// Arc tolerance, µm.
const TOL: i32 = 5;

/// The frame around `outline` (µm, y up, positive rings) for a stack
/// `depth` deep: the lip, then the walls, with the combs' first-layer
/// relief.
///
/// # Errors
/// When `depth` is out of 1–250 mm, or an offset or meshing fails.
pub fn frame(outline: &[Shape], depth: i32) -> Result<Solid, String> {
    slab_stack(&slabs(outline, depth)?).map_err(|e| e.to_string())
}

/// [`frame`]'s slabs, bottom up, for the print check.
///
/// # Errors
/// As [`frame`], bar meshing.
pub fn slabs(outline: &[Shape], depth: i32) -> Result<Vec<SlabSpec>, String> {
    if !(1_000..=250_000).contains(&depth) {
        return Err(format!("a frame must be 1–250 mm deep, not {depth} µm"));
    }
    let e = |e: ll_core::ops::OpError| e.to_string();
    let outer = offset(outline, FIT + WALL, TOL).map_err(e)?;
    let slot = offset(outline, FIT, TOL).map_err(e)?;
    let window = offset(outline, -OVERLAP, TOL).map_err(e)?;
    let walls = boolean(&outer, &slot, Bool::Difference).map_err(e)?;
    let lip = boolean(&outer, &window, Bool::Difference).map_err(e)?;
    let relief = crate::comb::RELIEF;
    let relieved = offset(&lip, -relief.1, TOL).map_err(e)?;
    Ok(vec![
        SlabSpec {
            shapes: relieved,
            z0: 0,
            z1: relief.0,
        },
        SlabSpec {
            shapes: lip,
            z0: relief.0,
            z1: LIP,
        },
        SlabSpec {
            shapes: walls,
            z0: LIP,
            z1: LIP + depth,
        },
    ])
}

/// The frame's footprint across, µm, for an outline `size` across.
#[must_use]
pub const fn across(size: i32) -> i32 {
    size + 2 * (FIT + WALL)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ll_core::geom::Point;

    #[test]
    fn a_square_frame_has_its_lip_walls_and_depth() {
        let sq = vec![vec![vec![
            Point::new(-50_000, -50_000),
            Point::new(50_000, -50_000),
            Point::new(50_000, 50_000),
            Point::new(-50_000, 50_000),
        ]]];
        let f = frame(&sq, 15_000).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(f.is_closed());
        let (lo, hi) = f.bounds();
        let r = 50_000 + FIT + WALL;
        assert_eq!((lo[2], hi[2]), (0, LIP + 15_000));
        assert!(
            (lo[0] + r).abs() <= 10 && (hi[0] - r).abs() <= 10,
            "{lo:?} {hi:?}"
        );
        assert_eq!(across(100_000), 2 * r);
        // The window's corner 3 mm inside the outline's, on the lip's top.
        let w = 50_000 - OVERLAP;
        assert!(
            f.vertices
                .iter()
                .any(|v| v[2] == LIP && (v[0] - w).abs() <= 10 && (v[1] - w).abs() <= 10)
        );
        // Volume: the walls' ring × depth plus the lip's, less a little
        // relief (rounded outer corners make it a touch less).
        let side = |s: i64| s * s;
        let ring = side(2 * i64::from(r)) - side(2 * i64::from(50_000 + FIT));
        let lip = side(2 * i64::from(r)) - side(2 * i64::from(50_000 - OVERLAP));
        let want = i128::from(ring) * 15_000 + i128::from(lip) * i128::from(LIP);
        let got = f.volume6() / 6;
        assert!(got < want && got > want * 98 / 100, "{got} vs {want}");
        assert!(frame(&sq, 0).is_err());
    }
}
