//! Material-preserving arc flattening (ADR-0007 point 3).
//!
//! **Convention:** material lies on the **right** of the direction of travel,
//! as seen on screen (y down): outer contours run clockwise, holes
//! counter-clockwise.
//!
//! - A **clockwise** arc (turning right) curves around material, so it is
//!   replaced by a **circumscribed** polygon. Every edge is tangent to the
//!   circle and every vertex lies outside it.
//! - A **counter-clockwise** arc curves away from material, so its polygon is
//!   **inscribed**, with vertices on the circle.
//!
//! In both cases the flattened material contains the true material, and the
//! boundary is never more than `tol` away from the true curve. The only
//! exception is quantisation to 1 µm, which can move a vertex by ≤ 0.71 µm.
//! Transcendental maths uses `libm` (deterministic on every platform,
//! ENGINEERING §8).

use crate::geom::{Contour, Point, Seg};

/// A flattened closed or open polyline.
pub type Polyline = Vec<Point>;

fn to_um(v: f64) -> i32 {
    // Coordinates are validated to ±2³⁰ µm, so the rounded value fits.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "values are within ±2^30 µm"
    )]
    let r = v.round_ties_even() as i32;
    r
}

/// Centre and start/sweep angles (radians, screen frame) of an SVG-style arc.
fn arc_geometry(
    s: Point,
    e: Point,
    r: f64,
    large: bool,
    clockwise: bool,
) -> Option<(f64, f64, f64, f64, f64)> {
    let (sx, sy, ex, ey) = (
        f64::from(s.x),
        f64::from(s.y),
        f64::from(e.x),
        f64::from(e.y),
    );
    let (mx, my) = ((sx + ex) / 2.0, (sy + ey) / 2.0);
    let (dx, dy) = (ex - sx, ey - sy);
    let chord = (dx * dx + dy * dy).sqrt();
    if chord == 0.0 {
        return None;
    }
    let r = r.max(chord / 2.0);
    let h = (r * r - chord * chord / 4.0).max(0.0).sqrt();
    let (nx, ny) = (-dy / chord, dx / chord);
    let tau = 2.0 * core::f64::consts::PI;
    for sign in [1.0, -1.0] {
        let (cx, cy) = (mx + sign * h * nx, my + sign * h * ny);
        let a0 = libm::atan2(sy - cy, sx - cx);
        let a1 = libm::atan2(ey - cy, ex - cx);
        // With y down, a visually clockwise turn increases the screen angle.
        let mut sweep = if clockwise { a1 - a0 } else { a0 - a1 };
        while sweep < 0.0 {
            sweep += tau;
        }
        let is_large = sweep > core::f64::consts::PI + 1e-12;
        if is_large == large || h == 0.0 {
            let signed = if clockwise { sweep } else { -sweep };
            return Some((cx, cy, r, a0, signed));
        }
    }
    None
}

/// Points of one arc (excluding its start, including its end).
fn flatten_arc(
    s: Point,
    e: Point,
    radius: i32,
    large: bool,
    clockwise: bool,
    tol: i32,
) -> Vec<Point> {
    let Some((cx, cy, r, a0, sweep)) = arc_geometry(s, e, f64::from(radius), large, clockwise)
    else {
        return vec![e];
    };
    let tol = f64::from(tol.max(1));
    let abs = sweep.abs();
    let mut out = Vec::new();
    if clockwise {
        // Circumscribed: vertices at radius r / cos(Δ/2), between tangent points.
        let max_step = 2.0 * libm::acos(r / (r + tol));
        let n = libm::ceil(abs / max_step).max(1.0);
        let delta = sweep / n;
        let rr = r / libm::cos(delta / 2.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "n is a small positive count"
        )]
        let count = n as u32;
        for k in 0..count {
            let a = a0 + delta * (f64::from(k) + 0.5);
            out.push(Point::new(
                to_um(cx + rr * libm::cos(a)),
                to_um(cy + rr * libm::sin(a)),
            ));
        }
    } else {
        // Inscribed: vertices on the circle, chord sagitta ≤ tol.
        let max_step = 2.0 * libm::acos((1.0 - tol / r).max(-1.0));
        let n = libm::ceil(abs / max_step).max(1.0);
        let delta = sweep / n;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "n is a small positive count"
        )]
        let count = n as u32;
        for k in 1..count {
            let a = a0 + delta * f64::from(k);
            out.push(Point::new(
                to_um(cx + r * libm::cos(a)),
                to_um(cy + r * libm::sin(a)),
            ));
        }
    }
    out.push(e);
    out
}

/// Flattens a contour to a polyline (start point first; a closed contour does
/// not repeat its start at the end). `tol` is the maximum deviation, µm.
pub fn flatten(c: &Contour, tol: i32) -> Polyline {
    let mut out = vec![c.start];
    let mut cur = c.start;
    for seg in &c.segs {
        match *seg {
            Seg::Line { to } => out.push(to),
            Seg::Arc {
                to,
                radius,
                large,
                clockwise,
            } => out.extend(flatten_arc(cur, to, radius, large, clockwise, tol)),
        }
        cur = seg.to();
    }
    if c.closed && out.len() > 1 && out.last() == out.first() {
        out.pop();
    }
    out
}

/// Twice the signed area (positive = clockwise on screen with y down), exact.
pub fn area2(poly: &[Point]) -> i64 {
    (0..poly.len())
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            i64::from(a.x) * i64::from(b.y) - i64::from(b.x) * i64::from(a.y)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(cx: i32, cy: i32, r: i32, clockwise: bool) -> Contour {
        let arc = |to| Seg::Arc {
            to,
            radius: r,
            large: false,
            clockwise,
        };
        Contour {
            start: Point::new(cx + r, cy),
            segs: vec![arc(Point::new(cx - r, cy)), arc(Point::new(cx + r, cy))],
            closed: true,
        }
    }

    fn dist(p: Point, cx: i32, cy: i32) -> f64 {
        let (dx, dy) = (f64::from(p.x - cx), f64::from(p.y - cy));
        (dx * dx + dy * dy).sqrt()
    }

    #[test]
    fn outer_circle_is_circumscribed_within_tolerance() {
        let p = flatten(&circle(50_000, 50_000, 25_000, true), 10);
        assert!(p.len() > 20);
        for v in &p {
            let d = dist(*v, 50_000, 50_000);
            assert!((25_000.0 - 0.71..=25_010.71).contains(&d), "vertex at {d}");
        }
        assert!(area2(&p) > 0, "clockwise on screen = positive");
        // Material never smaller: area ≥ π r² (within quantisation).
        let area = area2(&p) as f64 / 2.0;
        assert!(
            area >= core::f64::consts::PI * 25_000.0 * 25_000.0 - 50.0,
            "{area}"
        );
    }

    #[test]
    fn hole_circle_is_inscribed_within_tolerance() {
        // A hole runs counter-clockwise: vertices on the circle, chords inside the hole.
        let c = Contour {
            start: Point::new(75_000, 50_000),
            segs: vec![
                Seg::Arc {
                    to: Point::new(25_000, 50_000),
                    radius: 25_000,
                    large: false,
                    clockwise: false,
                },
                Seg::Arc {
                    to: Point::new(75_000, 50_000),
                    radius: 25_000,
                    large: false,
                    clockwise: false,
                },
            ],
            closed: true,
        };
        let p = flatten(&c, 10);
        for v in &p {
            let d = dist(*v, 50_000, 50_000);
            assert!((24_999.29..=25_000.71).contains(&d), "vertex at {d}");
        }
        // Each chord's midpoint lies within tol inside the circle (hole never larger).
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            let m = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
            let d = dist(m, 50_000, 50_000);
            assert!(
                (25_000.0 - 10.71..=25_000.71).contains(&d),
                "chord midpoint at {d}"
            );
        }
        assert!(area2(&p) < 0, "counter-clockwise on screen = negative");
    }

    #[test]
    fn endpoints_are_kept_exactly() {
        let c = Contour {
            start: Point::new(75_000, 25_000),
            segs: vec![
                Seg::Line {
                    to: Point::new(105_000, 25_000),
                },
                Seg::Arc {
                    to: Point::new(110_000, 30_000),
                    radius: 5_000,
                    large: false,
                    clockwise: true,
                },
                Seg::Line {
                    to: Point::new(110_000, 50_000),
                },
            ],
            closed: false,
        };
        let p = flatten(&c, 10);
        assert_eq!(p.first(), Some(&Point::new(75_000, 25_000)));
        assert!(p.contains(&Point::new(105_000, 25_000)));
        assert!(p.contains(&Point::new(110_000, 30_000)));
        assert_eq!(p.last(), Some(&Point::new(110_000, 50_000)));
    }

    #[test]
    fn rounded_rectangle_never_loses_material() {
        // The T5 rounded rectangle: 40 × 30 mm, r = 5 mm, clockwise (outer).
        let arc = |to| Seg::Arc {
            to,
            radius: 5_000,
            large: false,
            clockwise: true,
        };
        let line = |x, y| Seg::Line {
            to: Point::new(x, y),
        };
        let c = Contour {
            start: Point::new(75_000, 25_000),
            segs: vec![
                line(105_000, 25_000),
                arc(Point::new(110_000, 30_000)),
                line(110_000, 50_000),
                arc(Point::new(105_000, 55_000)),
                line(75_000, 55_000),
                arc(Point::new(70_000, 50_000)),
                line(70_000, 30_000),
                arc(Point::new(75_000, 25_000)),
            ],
            closed: true,
        };
        for tol in [5, 10, 30] {
            let p = flatten(&c, tol);
            let area = area2(&p) as f64 / 2.0;
            let truth = 40_000.0 * 30_000.0 - (4.0 - core::f64::consts::PI) * 5_000.0 * 5_000.0;
            assert!(area >= truth - 20.0, "tol {tol}: {area} < {truth}");
            // ...and not by more than tol × perimeter.
            let perimeter = 2.0 * (30_000.0 + 20_000.0) + 2.0 * core::f64::consts::PI * 5_000.0;
            assert!(area - truth <= f64::from(tol) * perimeter, "tol {tol}");
        }
    }

    #[test]
    fn large_arcs_are_respected() {
        // A 270° clockwise arc from (10, 0) to (0, -10) around (0, 0), r = 10 mm.
        let c = Contour {
            start: Point::new(10_000, 0),
            segs: vec![Seg::Arc {
                to: Point::new(0, -10_000),
                radius: 10_000,
                large: true,
                clockwise: true,
            }],
            closed: false,
        };
        let p = flatten(&c, 10);
        // It must pass through the bottom and left sides (y > 0 and x < 0 regions).
        assert!(p.iter().any(|v| v.y > 9_000) && p.iter().any(|v| v.x < -9_000));
    }

    #[test]
    fn deterministic_across_platforms() {
        let c = circle(0, 0, 33_333, true);
        let p = flatten(&c, 7);
        assert_eq!(p, flatten(&c, 7));
        // libm is the same Rust code everywhere: CI asserts this hash on Windows too.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325; // FNV-1a over the coordinates
        for v in &p {
            for b in v.x.to_le_bytes().into_iter().chain(v.y.to_le_bytes()) {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        assert_eq!((p.len(), h), EXPECTED);
    }

    const EXPECTED: (usize, u64) = (156, 16_774_704_508_029_676_139);
}
