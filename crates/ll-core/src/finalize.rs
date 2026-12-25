//! Finalize (ARCHITECTURE §4, S7): turn polylines back into true arcs for the
//! written file (ADR-0007: arcs first).
//!
//! From each point, the longest run of sides that one arc or one line fits is
//! written as that. An arc runs through the run's first and last point, and
//! of all such arcs it's the one that passes nearest the points between. It
//! turns by under 170°, and stands for at least 3 sides.
//!
//! - **Wobble:** where lines cross, the pattern's points are rounded to a
//!   10 µm grid, so a smooth curve's points wobble a few µm to either side
//!   of it. A run may bend the other way here and there, as long as it stays
//!   within `tol`: the arc goes through the middle of the wobble.
//! - **Accuracy:** a line or an arc is accepted only after checking it as
//!   it's **written** (its radius in whole µm): it never strays more than
//!   `tol` + 1 µm from the polyline's points, nor more than 2·`tol` + 1 µm
//!   from any of its sides (checked opposite each side's midpoint).
//! - **Material:** for a circumscribed polygon (material on the outside of the
//!   bend) the fitted circle runs through the vertices, so material is kept;
//!   for an inscribed one it is the true circle.
//! - **Determinism:** IEEE `+ − × ÷ √` plus `libm`, all identical on every
//!   platform.

use crate::geom::{Contour, Point, Seg};

/// Smallest run (in segments) worth turning into an arc.
const MIN_SEGS: usize = 3;
/// Largest sweep per arc, radians (keeps arcs well under 180°).
const MAX_SWEEP: f64 = 170.0 * core::f64::consts::PI / 180.0;
/// Radii above this (µm) are treated as straight (10 m).
const MAX_RADIUS: f64 = 1.0e7;
/// How many ends a run may try in a row that don't fit: the point there may
/// be one that wobbles the most.
const MISSES: usize = 6;

fn f(p: Point) -> (f64, f64) {
    (f64::from(p.x), f64::from(p.y))
}

/// Centre of the arc from `s` to `e` with radius `r` turning `clockwise`
/// (small arc), as the writer and LightBurn will interpret it.
fn arc_centre(s: Point, e: Point, r: f64, clockwise: bool) -> Option<(f64, f64)> {
    let ((sx, sy), (ex, ey)) = (f(s), f(e));
    let (dx, dy) = (ex - sx, ey - sy);
    let chord = (dx * dx + dy * dy).sqrt();
    if chord == 0.0 || chord > 2.0 * r {
        return None;
    }
    let h = (r * r - chord * chord / 4.0).max(0.0).sqrt();
    let (mx, my) = ((sx + ex) / 2.0, (sy + ey) / 2.0);
    // With y down, a clockwise small arc has its centre to the right of s→e.
    let (nx, ny) = (-dy / chord, dx / chord);
    let sign = if clockwise { 1.0 } else { -1.0 };
    Some((mx + sign * h * nx, my + sign * h * ny))
}

/// Half the turn of the arc from the first to the last of `pts` that passes
/// nearest those between (positive if it turns clockwise), if there's one
/// within `tol` µm of them all.
///
/// Seen from any point of a circle's arc, its chord AB spans the same angle,
/// π less half the arc's turn: so each point P says what that half is for an
/// arc through it, the angles PAB and ABP together. Moving P across the arc
/// changes it by |AB| / (|PA|·|PB|) a µm.
fn half_turn(pts: &[Point], tol: f64) -> Option<f64> {
    let (&first, between, &last) = match pts {
        [first, between @ .., last] => (first, between, last),
        _ => return None,
    };
    let ((ax, ay), (bx, by)) = (f(first), f(last));
    let (dx, dy) = (bx - ax, by - ay);
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1.0 {
        return None;
    }
    let (mut least, mut most) = (-MAX_SWEEP / 2.0, MAX_SWEEP / 2.0);
    let (mut sum, mut weights) = (0.0, 0.0);
    for &p in between {
        let (px, py) = f(p);
        let along = ((px - ax) * dx + (py - ay) * dy) / chord;
        let across = ((px - ax) * dy - (py - ay) * dx) / chord;
        let rest = chord - along;
        let half = libm::atan2(across, along) + libm::atan2(across, rest);
        let (from_a, from_b) = (
            (along * along + across * across).sqrt(),
            (rest * rest + across * across).sqrt(),
        );
        let give = tol * chord / (from_a * from_b).max(1.0);
        least = least.max(half - give);
        most = most.min(half + give);
        if least > most {
            return None;
        }
        // What's in the middle says most about it.
        let weight = 1.0 / (give * give);
        sum += weight * half;
        weights += weight;
    }
    let mean = if weights > 0.0 { sum / weights } else { 0.0 };
    Some(mean.clamp(least, most))
}

/// The line or arc for `pts` (its sides in a row), if one fits.
fn fit(pts: &[Point], tol: f64) -> Option<Seg> {
    let half = half_turn(pts, tol)?;
    let (&first, &last) = (pts.first()?, pts.last()?);
    let ((ax, ay), (bx, by)) = (f(first), f(last));
    let (dx, dy) = (bx - ax, by - ay);
    let chord = (dx * dx + dy * dy).sqrt();
    // How far the arc bulges from its chord: hardly at all is a line.
    let bulge = chord / 2.0 * libm::tan(half.abs() / 2.0);
    let radius = chord / (2.0 * libm::sin(half.abs()).max(1e-12));
    if bulge <= tol / 3.0 || radius > MAX_RADIUS {
        let off = |p: Point| ((f(p).0 - ax) * dy - (f(p).1 - ay) * dx).abs() / chord;
        let on = |p: Point| (f(p).0 - ax) * dx + (f(p).1 - ay) * dy;
        let straight =
            pts.iter().all(|&p| off(p) <= tol + 1.0) && pts.windows(2).all(|w| on(w[1]) > on(w[0]));
        return straight.then_some(Seg::Line { to: last });
    }
    if pts.len() <= MIN_SEGS {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "r < MAX_RADIUS (10 m in µm)"
    )]
    let radius = radius.round_ties_even() as i32;
    let clockwise = half > 0.0;
    // Check it as it will be written (rounded radius).
    let r = f64::from(radius);
    let (wx, wy) = arc_centre(first, last, r, clockwise)?;
    let near = pts.iter().all(|&p| {
        let (px, py) = f(p);
        (((px - wx) * (px - wx) + (py - wy) * (py - wy)).sqrt() - r).abs() <= tol + 1.0
    });
    // And between them: over each edge, the written arc's point opposite the
    // edge's midpoint must lie within 2·tol + 1 of the edge (a flattened arc's
    // edges already sit up to tol inside its vertex circle). Without this, a
    // run whose vertices bunch at its ends fits a small circle through every
    // vertex that strays far in between. And each edge goes on along it.
    let hugs = pts.windows(2).all(|w| {
        let ((ax, ay), (bx, by)) = (f(w[0]), f(w[1]));
        let (mx, my) = ((ax + bx) / 2.0, (ay + by) / 2.0);
        let (ux, uy) = (mx - wx, my - wy);
        let len = (ux * ux + uy * uy).sqrt();
        let (dx, dy) = (bx - ax, by - ay);
        let onward = ux * dy - uy * dx;
        if len < 1.0 || (onward > 0.0) != clockwise {
            return false; // a half circle over one edge, or back the way it came
        }
        let (px, py) = (wx + ux / len * r, wy + uy / len * r);
        // Distance from (px, py) to the edge.
        let l2 = dx * dx + dy * dy;
        let t = if l2 == 0.0 {
            0.0
        } else {
            (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0)
        };
        let (qx, qy) = (ax + t * dx, ay + t * dy);
        ((px - qx) * (px - qx) + (py - qy) * (py - qy)).sqrt() <= 2.0 * tol + 1.0
    });
    (near && hugs).then_some(Seg::Arc {
        to: last,
        radius,
        large: false,
        clockwise,
    })
}

/// Rebuilds a contour from a polyline, fitting arcs within `tol` µm. A closed
/// polyline does not repeat its first point.
pub fn refit(points: &[Point], closed: bool, tol: i32) -> Option<Contour> {
    if points.len() < 2 {
        return None;
    }
    let mut pts: Vec<Point> = points.to_vec();
    if closed {
        pts.push(points[0]);
    }
    let tol = f64::from(tol.max(1));
    let mut segs = Vec::new();
    let mut i = 0;
    let last = pts.len() - 1;
    while i < last {
        let mut best = (i + 1, Seg::Line { to: pts[i + 1] });
        let mut j = i + 2;
        while j <= last && j <= best.0 + MISSES {
            if let Some(seg) = fit(&pts[i..=j], tol) {
                best = (j, seg);
            }
            j += 1;
        }
        i = best.0;
        segs.push(best.1);
    }
    Some(Contour {
        start: pts[0],
        segs,
        closed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatten::flatten;

    fn circle(r: i32, clockwise: bool) -> Contour {
        let arc = |to| Seg::Arc {
            to,
            radius: r,
            large: false,
            clockwise,
        };
        Contour {
            start: Point::new(r, 0),
            segs: vec![arc(Point::new(-r, 0)), arc(Point::new(r, 0))],
            closed: true,
        }
    }

    fn arcs(c: &Contour) -> usize {
        c.segs
            .iter()
            .filter(|s| matches!(s, Seg::Arc { .. }))
            .count()
    }

    #[test]
    fn a_flattened_circle_becomes_a_few_arcs() {
        for cw in [true, false] {
            let poly = flatten(&circle(25_000, cw), 10);
            let c = refit(&poly, true, 10).unwrap();
            assert!(poly.len() > 50);
            assert!(
                c.segs.len() <= 4 && arcs(&c) == c.segs.len(),
                "{} segments",
                c.segs.len()
            );
            // Direction preserved.
            assert!(
                c.segs
                    .iter()
                    .all(|s| matches!(s, Seg::Arc { clockwise, .. } if *clockwise == cw))
            );
        }
    }

    #[test]
    fn a_square_stays_four_lines() {
        let sq = [
            Point::new(0, 0),
            Point::new(10_000, 0),
            Point::new(10_000, 10_000),
            Point::new(0, 10_000),
        ];
        let c = refit(&sq, true, 10).unwrap();
        assert_eq!(c.segs.len(), 4);
        assert_eq!(arcs(&c), 0);
    }

    #[test]
    fn a_rounded_rectangle_gets_four_arcs_and_four_lines() {
        let arc = |to| Seg::Arc {
            to,
            radius: 5_000,
            large: false,
            clockwise: true,
        };
        let line = |x, y| Seg::Line {
            to: Point::new(x, y),
        };
        let rr = Contour {
            start: Point::new(5_000, 0),
            segs: vec![
                line(35_000, 0),
                arc(Point::new(40_000, 5_000)),
                line(40_000, 25_000),
                arc(Point::new(35_000, 30_000)),
                line(5_000, 30_000),
                arc(Point::new(0, 25_000)),
                line(0, 5_000),
                arc(Point::new(5_000, 0)),
            ],
            closed: true,
        };
        let c = refit(&flatten(&rr, 10), true, 10).unwrap();
        assert_eq!(arcs(&c), 4, "{:?}", c.segs);
        assert_eq!(c.segs.len(), 8);
    }

    #[test]
    fn written_arcs_stay_within_tolerance_of_the_vertices() {
        let poly = flatten(&circle(33_333, true), 7);
        let c = refit(&poly, true, 7).unwrap();
        // Every original vertex is within tol + 1 µm of the arc it was folded into.
        let mut cur = c.start;
        let mut k = 0;
        for s in &c.segs {
            if let Seg::Arc {
                to,
                radius,
                clockwise,
                ..
            } = *s
            {
                let (wx, wy) = arc_centre(cur, to, f64::from(radius), clockwise).unwrap();
                while k < poly.len() && poly[k] != to {
                    let (px, py) = f(poly[k]);
                    let d = (((px - wx) * (px - wx) + (py - wy) * (py - wy)).sqrt()
                        - f64::from(radius))
                    .abs();
                    assert!(d <= 8.0, "vertex {k} is {d} µm off");
                    k += 1;
                }
            }
            cur = s.to();
        }
    }

    #[test]
    fn an_arc_never_bulges_between_bunched_vertices() {
        // Nearly straight, with the inner vertices bunched at the ends: all four
        // lie within tol of a 1.25 mm circle that would bulge 0.18 mm between them.
        let pts = [
            Point::new(0, 0),
            Point::new(10, -6),
            Point::new(1_290, -6),
            Point::new(1_300, 0),
        ];
        let c = refit(&pts, false, 10).unwrap();
        assert_eq!(arcs(&c), 0, "{:?}", c.segs);
        assert_eq!(c.segs.len(), 3);
    }

    #[test]
    fn deterministic() {
        let poly = flatten(&circle(12_345, false), 5);
        assert_eq!(refit(&poly, true, 5), refit(&poly, true, 5));
    }

    fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = dx * dx + dy * dy;
        let t = if l2 == 0.0 {
            0.0
        } else {
            (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
        };
        let (qx, qy) = (a.0 + t * dx, a.1 + t * dy);
        ((p.0 - qx) * (p.0 - qx) + (p.1 - qy) * (p.1 - qy)).sqrt()
    }

    /// The largest distance from any written arc (sampled) to the polyline.
    fn worst_arc_distance(poly: &[Point], c: &Contour) -> f64 {
        let mut worst: f64 = 0.0;
        let mut cur = c.start;
        for s in &c.segs {
            if let Seg::Arc {
                to,
                radius,
                clockwise,
                ..
            } = *s
            {
                let r = f64::from(radius);
                let (cx, cy) = arc_centre(cur, to, r, clockwise).unwrap();
                let (a0, a1) = (
                    libm::atan2(f(cur).1 - cy, f(cur).0 - cx),
                    libm::atan2(f(to).1 - cy, f(to).0 - cx),
                );
                let mut d = a1 - a0;
                if d > core::f64::consts::PI {
                    d -= 2.0 * core::f64::consts::PI;
                } else if d < -core::f64::consts::PI {
                    d += 2.0 * core::f64::consts::PI;
                }
                for k in 0..=32 {
                    let a = a0 + d * f64::from(k) / 32.0;
                    let p = (cx + r * libm::cos(a), cy + r * libm::sin(a));
                    let near = (0..poly.len())
                        .map(|i| seg_dist(p, f(poly[i]), f(poly[(i + 1) % poly.len()])))
                        .fold(f64::MAX, f64::min);
                    worst = worst.max(near);
                }
            }
            cur = s.to();
        }
        worst
    }

    proptest::proptest! {
        /// Written arcs hug the polyline everywhere, not just at its vertices:
        /// within 2·tol + 1 µm (the bound in `try_arc`, checked opposite each
        /// edge's midpoint) plus 1 µm for sampling between those points, on
        /// flattened lenses after a kerf-like offset.
        #[test]
        fn written_arcs_hug_the_polyline(
            chord in 2_000i32..40_000,
            width_pct in 10i32..95,
            tol in 5i32..20,
            delta in -150i32..150,
        ) {
            let width = chord * width_pct / 100;
            let s = f64::from(width) / 2.0;
            let c2 = f64::from(chord) / 2.0;
            #[expect(clippy::cast_possible_truncation, reason = "radius < 1 m")]
            let radius = ((c2 * c2 + s * s) / (2.0 * s)).round() as i32;
            let arc = |to| Seg::Arc { to, radius, large: false, clockwise: true };
            let lens = Contour {
                start: Point::new(0, 0),
                segs: vec![arc(Point::new(chord, 0)), arc(Point::new(0, 0))],
                closed: true,
            };
            let mut poly = flatten(&lens, tol);
            if crate::flatten::area2(&poly) < 0 {
                poly.reverse();
            }
            for shape in crate::ops::offset(&[vec![poly]], delta, tol).unwrap() {
                for p in &shape {
                    let c = refit(p, true, tol).unwrap();
                    let worst = worst_arc_distance(p, &c);
                    proptest::prop_assert!(
                        worst <= 2.0 * f64::from(tol) + 2.0,
                        "an arc strays {worst:.1} µm (tol {tol})"
                    );
                }
            }
        }
    }
}
