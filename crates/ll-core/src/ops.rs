//! Integer offsets and booleans over i_overlay 9.2.0 (ADR-0003).
//!
//! A [`Shape`] is one outer contour plus its holes. The outer contour has a
//! positive [`area2`] (clockwise on screen, y down) and the holes negative;
//! i_overlay reads the same sign convention. Only the integer API is used, and
//! round-join arc steps are computed from integers.

use crate::flatten::{Polyline, area2};
use crate::geom::Point;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::core::single::SingleIntOverlay;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::{IntLineJoin, IntOutlineStyle};
use i_overlay::mesh::math::MathMode;

/// One outer contour and its holes.
pub type Shape = Vec<Polyline>;

/// Largest coordinate magnitude i_overlay's i32 engine accepts (2³⁰ − 1).
pub const MAX_COORD: i64 = (1 << 30) - 1;

/// Why an operation was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpError {
    /// Coordinates (including the offset distance) would leave the engine's range.
    #[error("geometry is outside the ±1.07 km working range")]
    OutOfRange,
}

fn to_int(shape: &[Polyline]) -> Vec<Vec<IntPoint<i32>>> {
    shape
        .iter()
        .map(|c| c.iter().map(|p| IntPoint::new(p.x, p.y)).collect())
        .collect()
}

fn from_int(shapes: Vec<Vec<Vec<IntPoint<i32>>>>) -> Vec<Shape> {
    shapes
        .into_iter()
        .map(|s| {
            s.into_iter()
                .map(|c| c.into_iter().map(|p| Point::new(p.x, p.y)).collect())
                .collect()
        })
        .collect()
}

fn check_range(shapes: &[Shape], margin: i64) -> Result<(), OpError> {
    let ok = shapes.iter().flatten().flatten().all(|p| {
        i64::from(p.x).abs() + margin <= MAX_COORD && i64::from(p.y).abs() + margin <= MAX_COORD
    });
    if ok { Ok(()) } else { Err(OpError::OutOfRange) }
}

fn isqrt(n: i64) -> i64 {
    if n < 2 {
        return n.max(0);
    }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// Round-join arc step for radius `r` and chord tolerance `tol` (µm), from
/// integers: `2·atan2(√(2·r·tol − tol²), r − tol)` (ADR-0003).
pub fn arc_step(r: i64, tol: i64) -> Angle {
    let tol = tol.clamp(1, r.max(1));
    let y = isqrt(2 * r * tol - tol * tol);
    let half = Angle::atan2(y, r - tol).unwrap_or(ArcOptions::MAX_STEP);
    Angle::from_bits(half.bits().saturating_mul(2))
}

/// Offsets shapes by `delta` µm (positive grows material, negative shrinks it)
/// with round joins flattened to `tol` µm. Shrinking can split or remove shapes.
pub fn offset(shapes: &[Shape], delta: i32, tol: i32) -> Result<Vec<Shape>, OpError> {
    check_range(shapes, i64::from(delta).abs())?;
    if delta == 0 {
        return Ok(shapes.to_vec());
    }
    let style = IntOutlineStyle::new(delta)
        .math(MathMode::Integer)
        .line_join(IntLineJoin::Round(ArcOptions {
            max_step: arc_step(i64::from(delta).abs(), i64::from(tol)),
            rotation_precision: 32,
        }));
    let mut out = Vec::new();
    for s in shapes {
        let result = to_int(s).outline(&style).map_err(|_| OpError::OutOfRange)?;
        out.extend(from_int(result));
    }
    // Shapes grown into each other must merge into one.
    if delta > 0 && shapes.len() > 1 {
        boolean(&out, &[], Bool::Union)
    } else {
        Ok(out)
    }
}

/// A Boolean operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bool {
    /// A ∪ B
    Union,
    /// A ∩ B
    Intersect,
    /// A − B
    Difference,
}

/// Boolean of shape sets A and B (non-zero fill).
pub fn boolean(a: &[Shape], b: &[Shape], op: Bool) -> Result<Vec<Shape>, OpError> {
    check_range(a, 0)?;
    check_range(b, 0)?;
    let flat =
        |s: &[Shape]| -> Vec<Vec<IntPoint<i32>>> { s.iter().flat_map(|sh| to_int(sh)).collect() };
    let (fa, fb) = (flat(a), flat(b));
    let rule = match op {
        Bool::Union => OverlayRule::Union,
        Bool::Intersect => OverlayRule::Intersect,
        Bool::Difference => OverlayRule::Difference,
    };
    Ok(from_int(fa.overlay(&fb, rule, FillRule::NonZero)))
}

/// Total twice-area of shapes (outer positive, holes negative), exact.
pub fn total_area2(shapes: &[Shape]) -> i64 {
    shapes.iter().flatten().map(|c| area2(c)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: i32, y: i32, s: i32) -> Shape {
        vec![vec![
            Point::new(x, y),
            Point::new(x + s, y),
            Point::new(x + s, y + s),
            Point::new(x, y + s),
        ]]
    }

    #[test]
    fn square_insets_exactly() {
        let out = offset(&[square(0, 0, 20_000)], -1_000, 10).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(total_area2(&out) / 2, 18_000 * 18_000);
    }

    #[test]
    fn grow_then_shrink_returns_to_the_square_within_tolerance() {
        let grown = offset(&[square(0, 0, 20_000)], 2_000, 10).unwrap();
        let back = offset(&grown, -2_000, 10).unwrap();
        let a = total_area2(&back) / 2;
        assert!((a - 400_000_000).abs() < 50_000, "area {a}");
    }

    #[test]
    fn growing_overlapping_shapes_merges_them() {
        let out = offset(
            &[square(0, 0, 10_000), square(11_000, 0, 10_000)],
            1_000,
            10,
        )
        .unwrap();
        assert_eq!(out.len(), 1, "a 1 mm gap closes when both grow by 1 mm");
    }

    #[test]
    fn booleans() {
        let a = [square(0, 0, 10_000)];
        let b = [square(5_000, 5_000, 10_000)];
        assert_eq!(
            total_area2(&boolean(&a, &b, Bool::Union).unwrap()) / 2,
            175_000_000
        );
        assert_eq!(
            total_area2(&boolean(&a, &b, Bool::Intersect).unwrap()) / 2,
            25_000_000
        );
        assert_eq!(
            total_area2(&boolean(&a, &b, Bool::Difference).unwrap()) / 2,
            75_000_000
        );
        // A hole: difference of a big and a small square keeps a negative contour.
        let ring = boolean(
            &[square(0, 0, 30_000)],
            &[square(10_000, 10_000, 10_000)],
            Bool::Difference,
        )
        .unwrap();
        assert_eq!(ring.len(), 1);
        assert_eq!(ring[0].len(), 2, "outer + hole");
        assert!(area2(&ring[0][0]) > 0 && area2(&ring[0][1]) < 0);
    }

    #[test]
    fn out_of_range_is_refused_before_i_overlay_sees_it() {
        let huge = square(1_073_500_000, 0, 500_000); // ends at 1_074_000_000 > 2^30 − 1
        assert_eq!(
            offset(std::slice::from_ref(&huge), 1_000_000, 10),
            Err(OpError::OutOfRange)
        );
        assert_eq!(
            boolean(&[huge], &[], Bool::Union).map(|_| ()),
            Err(OpError::OutOfRange)
        );
    }

    #[test]
    fn zero_offset_is_identity() {
        let s = square(0, 0, 5_000);
        assert_eq!(offset(std::slice::from_ref(&s), 0, 10).unwrap(), vec![s]);
    }
}
