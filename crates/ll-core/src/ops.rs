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
///
/// i_overlay moves each side out along its own normal, rounded to whole µm,
/// and at a corner it takes for an inner one (where the offset folds back
/// over itself) joins the two sides with spokes, in to the corner and out
/// again. Where spokes nearly coincide, as beside a side a few µm long or
/// at a corner that barely turns, rounding the points where lines cross
/// them can set them crossed, and a sliver back toward the corner comes out
/// as a ring of its own: a speck of hole inside grown wood, or an island of
/// wood a shrink should have taken. A closing or opening would blow it up
/// to a disc of radius `delta` (a knob of wood in a hole, a bite out of a
/// wall), so such rings are dropped ([`drop_strays`]).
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
        let result = from_int(to_int(s).outline(&style).map_err(|_| OpError::OutOfRange)?);
        if delta > 0 {
            out.extend(result);
        } else {
            // Each shape shrinks on its own, so its strays are judged by
            // its own boundary.
            out.extend(drop_strays(std::slice::from_ref(s), delta, tol, result));
        }
    }
    if delta > 0 {
        // Shapes grown into each other must merge into one.
        if shapes.len() > 1 {
            out = boolean(&out, &[], Bool::Union)?;
        }
        out = drop_strays(shapes, delta, tol, out);
    }
    Ok(out)
}

/// `res`, an offset of `shapes` by `delta`, less the rings no true offset
/// has: holes of a grown result, or islands of a shrunk one, with a point
/// nearer the shapes' boundary than |`delta`| less the arc tolerance `tol`
/// and 2 µm of rounding. Every ring of a true offset keeps |`delta`| from
/// the boundary, give or take the arcs' `tol`; i_overlay's slivers reach
/// back toward it (see [`offset`]). Only rings under 32·|`delta`| µm² are
/// tested, since a sliver is thin.
fn drop_strays(shapes: &[Shape], delta: i32, tol: i32, mut res: Vec<Shape>) -> Vec<Shape> {
    let r = i64::from(delta).abs();
    let deep = r - i64::from(tol) - 2;
    if deep <= 0 {
        return res;
    }
    // Twice the area of the largest ring tested: a sliver |delta| long and
    // 32 µm wide.
    let small = |ring: &Polyline| area2(ring).abs() < 64 * r;
    let grow = delta > 0;
    let any = res.iter().any(|s| {
        if grow {
            s[1..].iter().any(&small)
        } else {
            small(&s[0])
        }
    });
    if !any {
        return res;
    }
    let sides: Vec<(Point, Point)> = shapes
        .iter()
        .flatten()
        .flat_map(|ring| (0..ring.len()).map(move |k| (ring[k], ring[(k + 1) % ring.len()])))
        .filter(|(a, b)| a != b)
        .collect();
    #[expect(clippy::cast_precision_loss, reason = "µm, well within f64")]
    let deep2 = (deep * deep) as f64;
    #[expect(clippy::cast_possible_truncation, reason = "deep is under |delta|")]
    let m = deep as i32;
    let reaches = |ring: &Polyline| {
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for p in ring {
            (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
        }
        sides.iter().any(|&(a, b)| {
            a.x.max(b.x) >= x0 - m
                && a.x.min(b.x) <= x1 + m
                && a.y.max(b.y) >= y0 - m
                && a.y.min(b.y) <= y1 + m
                && ring.iter().any(|&p| dist2_to_side(p, a, b) < deep2)
        })
    };
    if grow {
        for s in &mut res {
            let mut first = true;
            s.retain(|ring| {
                let keep = first || !(small(ring) && reaches(ring));
                first = false;
                keep
            });
        }
    } else {
        res.retain(|s| !(small(&s[0]) && reaches(&s[0])));
    }
    res
}

/// The squared distance (µm²) from `p` to the side from `a` to `b`.
fn dist2_to_side(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
    let (px, py) = (f64::from(p.x - a.x), f64::from(p.y - a.y));
    let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let (ex, ey) = (px - t * dx, py - t * dy);
    ex * ex + ey * ey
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

/// Rings read even–odd, as a laser file's cut lines mean (the outline
/// solid, a hole in it, an island in the hole…), whatever their winding,
/// as positive shapes with their holes.
pub fn even_odd(rings: &[Vec<Point>]) -> Result<Vec<Shape>, OpError> {
    let all: Vec<Shape> = rings.iter().map(|r| vec![r.clone()]).collect();
    check_range(&all, 0)?;
    let flat: Vec<Vec<IntPoint<i32>>> = all.iter().flat_map(|sh| to_int(sh)).collect();
    let none: Vec<Vec<IntPoint<i32>>> = Vec::new();
    Ok(from_int(flat.overlay(
        &none,
        OverlayRule::Subject,
        FillRule::EvenOdd,
    )))
}

/// Total twice-area of shapes (outer positive, holes negative), exact.
pub fn total_area2(shapes: &[Shape]) -> i64 {
    shapes.iter().flatten().map(|c| area2(c)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_odd_makes_holes_of_nested_rings_whatever_their_winding() {
        // A 100 square, a 60 square in it, a 20 square in that: wood, hole,
        // island; all wound the same way.
        let sq = |c: i32| {
            vec![
                Point::new(-c, -c),
                Point::new(c, -c),
                Point::new(c, c),
                Point::new(-c, c),
            ]
        };
        let s = even_odd(&[sq(50), sq(30), sq(10)]).unwrap();
        let a = total_area2(&s) / 2;
        assert_eq!(a, 100 * 100 - 60 * 60 + 20 * 20);
    }

    fn square(x: i32, y: i32, s: i32) -> Shape {
        vec![vec![
            Point::new(x, y),
            Point::new(x + s, y),
            Point::new(x + s, y + s),
            Point::new(x, y + s),
        ]]
    }

    /// A field contour's kind of ring: a wavy loop in irregular steps,
    /// some only a few µm long, many of its corners barely turning.
    fn wavy(seed: u64) -> Shape {
        let mut s = seed | 1;
        let mut rnd = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            #[expect(clippy::cast_precision_loss, reason = "53 random bits")]
            let v = (s >> 11) as f64 / (1u64 << 53) as f64;
            v
        };
        let n = 3_000;
        let mut ring: Vec<Point> = Vec::new();
        for k in 0..n {
            let t = (f64::from(k) + 0.6 * rnd()) / f64::from(n) * core::f64::consts::TAU;
            let r = 40_000.0 + 6_000.0 * libm::sin(5.0 * t) + 1_500.0 * libm::sin(13.0 * t + 1.0);
            #[expect(clippy::cast_possible_truncation, reason = "within ±50 mm")]
            let p = |r: f64, t: f64| {
                Point::new(
                    libm::round(r * libm::cos(t)) as i32,
                    libm::round(r * libm::sin(t)) as i32,
                )
            };
            let q = p(r, t);
            if ring.last() != Some(&q) {
                ring.push(q);
            }
            if rnd() < 0.2 {
                // A step of a few µm.
                let q = p(r, t + (2.0 + 6.0 * rnd()) / 40_000.0);
                if ring.last() != Some(&q) {
                    ring.push(q);
                }
            }
        }
        assert!(area2(&ring) > 0);
        vec![ring]
    }

    /// Thin sectors of the disc of radius 0.9·|`delta`| round each vertex,
    /// round the side's normals ± 0.05 rad toward which `delta` moves the
    /// boundary: inside any true offset when growing, outside it when
    /// shrinking.
    fn corner_sectors(ring: &[Point], delta: i32) -> Vec<Shape> {
        let n = ring.len();
        let d = f64::from(delta);
        let normal = |a: Point, b: Point| {
            let (x, y) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
            libm::atan2(-x * d.signum(), y * d.signum())
        };
        (0..n)
            .map(|k| {
                let (a, b, c) = (ring[(k + n - 1) % n], ring[k], ring[(k + 1) % n]);
                let (f, mut g) = (normal(a, b), normal(b, c));
                if g - f > core::f64::consts::PI {
                    g -= core::f64::consts::TAU;
                } else if f - g > core::f64::consts::PI {
                    g += core::f64::consts::TAU;
                }
                let (lo, hi) = (f.min(g) - 0.05, f.max(g) + 0.05);
                let r = 0.9 * d.abs();
                #[expect(clippy::cast_possible_truncation, reason = "within ±50 mm")]
                let at = |t: f64| {
                    Point::new(
                        b.x + libm::round(r * libm::cos(t)) as i32,
                        b.y + libm::round(r * libm::sin(t)) as i32,
                    )
                };
                let mut tri = vec![b, at(lo), at(hi)];
                if area2(&tri) < 0 {
                    tri.reverse();
                }
                vec![tri]
            })
            .collect()
    }

    #[test]
    fn offsets_cover_every_corner_even_one_that_barely_turns() {
        // Where a contour's corner barely turns, or beside a side a few µm
        // long, i_overlay's offset can leave a sliver back toward the
        // corner (a speck of hole when growing, an island when shrinking),
        // which a closing or opening would blow up to a disc.
        for seed in 1..=4 {
            let shape = wavy(seed);
            for delta in [1_210, 1_250, -1_250, 2_000, -2_000] {
                let out = offset(std::slice::from_ref(&shape), delta, 10).unwrap();
                let sectors = corner_sectors(&shape[0], delta);
                let wrong = if delta > 0 {
                    boolean(&sectors, &out, Bool::Difference).unwrap()
                } else {
                    boolean(&sectors, &out, Bool::Intersect).unwrap()
                };
                let a = total_area2(&wrong) / 2;
                assert_eq!(a, 0, "seed {seed}, delta {delta}: {a} µm² wrong");
                if delta > 0 {
                    assert!(
                        out.iter().all(|s| s.len() == 1),
                        "seed {seed}, delta {delta}: specks"
                    );
                }
            }
        }
    }

    /// The parts of the band an offset of `shape` by `delta` sweeps that
    /// `out` gets wrong (left out when growing, kept when shrinking), in
    /// µm²: every side's strip and every corner's sector, out to |`delta`|
    /// less the arc tolerance `tol` and 3 µm, which any true offset covers.
    fn missed(shape: &Shape, delta: i32, tol: i32, out: &[Shape]) -> i64 {
        use core::f64::consts::{PI, TAU};
        let d = f64::from(delta);
        let r = d.abs() - f64::from(tol) - 3.0;
        #[expect(clippy::cast_possible_truncation, reason = "within ±100 mm")]
        let at = |p: Point, x: f64, y: f64| {
            Point::new(p.x + libm::round(x) as i32, p.y + libm::round(y) as i32)
        };
        let mut band: Vec<Shape> = Vec::new();
        for ring in shape {
            let n = ring.len();
            for k in 0..n {
                let (a, b, c) = (ring[k], ring[(k + 1) % n], ring[(k + 2) % n]);
                let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
                let l = libm::hypot(dx, dy);
                // The side's strip, out along its normal toward delta.
                let (nx, ny) = (dy / l * d.signum() * r, -dx / l * d.signum() * r);
                let mut strip = vec![a, b, at(b, nx, ny), at(a, nx, ny)];
                if area2(&strip) < 0 {
                    strip.reverse();
                }
                band.push(vec![strip]);
                // The sector at b, between this side's normal and the next's.
                let (ex, ey) = (f64::from(c.x - b.x), f64::from(c.y - b.y));
                let f = libm::atan2(-dx * d, dy * d);
                let mut g = libm::atan2(-ex * d, ey * d);
                if g - f > PI {
                    g -= TAU;
                } else if f - g > PI {
                    g += TAU;
                }
                let (lo, hi) = (f.min(g), f.max(g));
                let mut sector = vec![b];
                for j in 0..=8 {
                    let t = lo + (hi - lo) * f64::from(j) / 8.0;
                    sector.push(at(b, r * libm::cos(t), r * libm::sin(t)));
                }
                sector.dedup();
                if sector.len() >= 3 && area2(&sector) != 0 {
                    if area2(&sector) < 0 {
                        sector.reverse();
                    }
                    band.push(vec![sector]);
                }
            }
        }
        let op = if delta > 0 {
            Bool::Difference
        } else {
            Bool::Intersect
        };
        total_area2(&boolean(&band, out, op).unwrap()) / 2
    }

    /// A square of wood round the hole in `fixtures/offset/hole-ring.txt`,
    /// whose corner at (29524, 11400) turns by half a degree.
    fn wood_round_the_fixture_hole() -> Shape {
        let hole: Polyline = include_str!("../../../fixtures/offset/hole-ring.txt")
            .lines()
            .map(|l| {
                let (x, y) = l.split_once(',').unwrap();
                Point::new(x.parse().unwrap(), y.parse().unwrap())
            })
            .collect();
        let mut wood = square(10_000, 0, 30_000);
        wood.push(hole);
        wood
    }

    #[test]
    fn growing_wood_leaves_no_speck_of_hole_by_a_corner() {
        // Grown by 1.25 mm, the wood once kept a 3 µm² sliver of the hole by
        // that corner, where i_overlay's rounding crossed the corner's two
        // spokes. A closing would have blown it up to a knob 1.25 mm round.
        let wood = wood_round_the_fixture_hole();
        for delta in [1_210, 1_250, 2_000] {
            let out = offset(std::slice::from_ref(&wood), delta, 10).unwrap();
            assert_eq!(missed(&wood, delta, 10, &out), 0, "delta {delta}");
            assert_eq!(out.len(), 1, "delta {delta}");
            for h in &out[0][1..] {
                let a = area2(h).abs() / 2;
                assert!(a > 1_000_000, "delta {delta}: a hole of {a} µm²");
            }
        }
    }

    #[test]
    fn small_true_holes_and_islands_are_kept() {
        // Four squares 1.853 mm apart, grown by 1.25 mm: the gaps close, but
        // the middle is 1.31 mm from every corner, so a hole a fifth of a
        // millimetre across stays, small enough to be tested as a stray.
        let g = 1_853;
        let squares = [
            square(0, 0, 10_000),
            square(10_000 + g, 0, 10_000),
            square(0, 10_000 + g, 10_000),
            square(10_000 + g, 10_000 + g, 10_000),
        ];
        let out = offset(&squares, 1_250, 10).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].len(), 2, "the middle hole");
        let hole = area2(&out[0][1]).abs() / 2;
        assert!((5_000..32 * 1_250).contains(&hole), "hole {hole} µm²");
        // A square 0.1 mm wider than twice the offset, shrunk: an island
        // 0.1 mm square. Each shape shrinks on its own, so a second shape
        // whose side runs through that island leaves it be.
        for shapes in [
            vec![square(0, 0, 2_600)],
            vec![square(0, 0, 2_600), square(1_300, -5_000, 10_000)],
        ] {
            let out = offset(&shapes, -1_250, 10).unwrap();
            assert_eq!(out.len(), shapes.len());
            assert_eq!(total_area2(&out[..1]) / 2, 100 * 100);
        }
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
